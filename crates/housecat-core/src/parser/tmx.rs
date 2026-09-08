//! TMX (Translation Memory eXchange) parser

use std::fs::File;
use std::path::Path;

use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

use super::{ParsedTm, ParsedTu, ParserError, ParserResult, TmMetadata, TmParser};

/// TMX 1.4b parser
pub struct TmxParser;

impl Default for TmxParser {
    fn default() -> Self {
        Self::new()
    }
}

impl TmxParser {
    pub fn new() -> Self {
        Self
    }

    /// Serialize a translation memory as TMX to an already-open writer.
    ///
    /// Keeping serialization separate from file creation lets callers choose
    /// their own atomic file replacement strategy while retaining the exact
    /// TMX representation used by [`TmParser::write_file`].
    pub fn write_to<W: std::io::Write>(&self, output: W, tm: &ParsedTm) -> ParserResult<()> {
        let mut writer = Writer::new_with_indent(output, b' ', 2);

        // XML declaration
        writer
            .write_event(Event::Decl(quick_xml::events::BytesDecl::new(
                "1.0",
                Some("UTF-8"),
                None,
            )))
            .map_err(xml_error)?;

        // TMX root
        let mut tmx_start = BytesStart::new("tmx");
        tmx_start.push_attribute(("version", "1.4"));
        writer
            .write_event(Event::Start(tmx_start))
            .map_err(xml_error)?;

        // Header
        let mut header_start = BytesStart::new("header");
        header_start.push_attribute(("creationtool", "HouseCat"));
        header_start.push_attribute(("creationtoolversion", "0.1.0"));
        header_start.push_attribute(("datatype", "plaintext"));
        header_start.push_attribute(("segtype", "sentence"));
        header_start.push_attribute(("adminlang", "en-US"));
        if let Some(ref src) = tm.source_lang {
            push_xml_attribute(&mut header_start, "srclang", src);
        }
        writer
            .write_event(Event::Empty(header_start))
            .map_err(xml_error)?;

        // Body
        writer
            .write_event(Event::Start(BytesStart::new("body")))
            .map_err(xml_error)?;

        // TUs
        for tu in &tm.units {
            let mut tu_start = BytesStart::new("tu");
            if let Some(ref date) = tu.creation_date {
                push_xml_attribute(&mut tu_start, "creationdate", date);
            }
            if let Some(ref by) = tu.created_by {
                push_xml_attribute(&mut tu_start, "creationid", by);
            }
            if let Some(ref date) = tu.change_date {
                push_xml_attribute(&mut tu_start, "changedate", date);
            }
            writer
                .write_event(Event::Start(tu_start))
                .map_err(xml_error)?;

            let mut properties: Vec<_> = tu.properties.iter().collect();
            properties.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
            for (property_type, value) in properties {
                let mut prop_start = BytesStart::new("prop");
                push_xml_attribute(&mut prop_start, "type", property_type);
                writer
                    .write_event(Event::Start(prop_start))
                    .map_err(xml_error)?;
                writer
                    .write_event(Event::Text(BytesText::new(value)))
                    .map_err(xml_error)?;
                writer
                    .write_event(Event::End(BytesEnd::new("prop")))
                    .map_err(xml_error)?;
            }

            write_tuv(&mut writer, &tu.source_lang, &tu.source)?;
            write_tuv(&mut writer, &tu.target_lang, &tu.target)?;

            writer
                .write_event(Event::End(BytesEnd::new("tu")))
                .map_err(xml_error)?;
        }

        // Close elements
        writer
            .write_event(Event::End(BytesEnd::new("body")))
            .map_err(xml_error)?;
        writer
            .write_event(Event::End(BytesEnd::new("tmx")))
            .map_err(xml_error)?;

        Ok(())
    }
}

impl TmParser for TmxParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedTm> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedTm> {
        let content = String::from_utf8_lossy(data);
        let mut reader = Reader::from_str(&content);
        reader.config_mut().trim_text(false);

        let mut units = Vec::new();
        let mut metadata = TmMetadata::default();

        let mut buf = Vec::new();
        let mut current_tu: Option<TempTu> = None;
        let mut current_property: Option<TempProperty> = None;
        let mut element_stack: Vec<Vec<u8>> = Vec::new();
        let mut current_lang: Option<String> = None;
        let mut in_seg = false;
        let mut current_text = String::new();
        let mut saw_tmx_root = false;
        let mut tmx_root_closed = false;

        loop {
            let event = match reader.read_event_into(&mut buf) {
                Ok(event) => event,
                Err(error) => return Err(ParserError::Xml(format!("XML error: {error:?}"))),
            };

            // Validate the XML document envelope before any semantic shortcut.
            // In particular, an empty <seg/> must not bypass root validation.
            match &event {
                Event::Start(e) if element_stack.is_empty() => {
                    if saw_tmx_root {
                        return Err(ParserError::InvalidFormat(
                            "TMX document contains content after its root element".to_string(),
                        ));
                    }
                    if e.name().as_ref() != b"tmx" {
                        return Err(ParserError::InvalidFormat(
                            "TMX document root must be <tmx>".to_string(),
                        ));
                    }
                    saw_tmx_root = true;
                }
                Event::Empty(e) if element_stack.is_empty() => {
                    if saw_tmx_root {
                        return Err(ParserError::InvalidFormat(
                            "TMX document contains content after its root element".to_string(),
                        ));
                    }
                    if e.name().as_ref() != b"tmx" {
                        return Err(ParserError::InvalidFormat(
                            "TMX document root must be <tmx>".to_string(),
                        ));
                    }
                    saw_tmx_root = true;
                    tmx_root_closed = true;
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == b"tmx" => {
                    return Err(ParserError::InvalidFormat(
                        "TMX document contains a nested <tmx> element".to_string(),
                    ));
                }
                Event::End(e) => {
                    let opened = element_stack.last().ok_or_else(|| {
                        ParserError::Xml(
                            "TMX document contains an unexpected closing tag".to_string(),
                        )
                    })?;
                    if opened.as_slice() != e.name().as_ref() {
                        return Err(ParserError::Xml(
                            "TMX document contains mismatched closing tags".to_string(),
                        ));
                    }
                    if element_stack.len() == 1 {
                        tmx_root_closed = true;
                    }
                }
                Event::Text(e)
                    if element_stack.is_empty()
                        && !e
                            .as_ref()
                            .iter()
                            .all(|byte| matches!(*byte, b' ' | b'\t' | b'\r' | b'\n')) =>
                {
                    return Err(ParserError::InvalidFormat(
                        "TMX document contains text outside its root element".to_string(),
                    ));
                }
                Event::CData(_) if element_stack.is_empty() => {
                    return Err(ParserError::InvalidFormat(
                        "TMX document contains CDATA outside its root element".to_string(),
                    ));
                }
                Event::Decl(_) if saw_tmx_root => {
                    return Err(ParserError::InvalidFormat(
                        "TMX document contains an XML declaration after content".to_string(),
                    ));
                }
                Event::Eof => {
                    if !saw_tmx_root || !tmx_root_closed || !element_stack.is_empty() {
                        return Err(ParserError::Xml(
                            "TMX document ended before its root element was closed".to_string(),
                        ));
                    }
                }
                _ => {}
            }

            match event {
                Event::Empty(ref e) if e.name().as_ref() == b"seg" => {
                    reject_nested_property_markup(current_property.as_ref())?;
                    if let (Some(ref mut tu), Some(ref lang)) = (&mut current_tu, &current_lang) {
                        tu.segments.push((lang.clone(), String::new()));
                    }
                }
                Event::Start(ref e) => {
                    reject_nested_property_markup(current_property.as_ref())?;
                    let direct_tu_child = element_stack
                        .last()
                        .is_some_and(|element| element.as_slice() == b"tu");

                    match e.name().as_ref() {
                        b"header" => {
                            parse_header(e, &mut metadata)?;
                        }
                        b"tu" => {
                            let mut creation_date = None;
                            let mut created_by = None;
                            let mut change_date = None;

                            for attr in e.attributes() {
                                let attr = attr.map_err(xml_error)?;
                                let value = attribute_value(&attr)?;
                                match attr.key.as_ref() {
                                    b"creationdate" => {
                                        creation_date = Some(value);
                                    }
                                    b"creationid" => {
                                        created_by = Some(value);
                                    }
                                    b"changedate" => {
                                        change_date = Some(value);
                                    }
                                    _ => {}
                                }
                            }

                            current_tu = Some(TempTu {
                                segments: Vec::new(),
                                creation_date,
                                created_by,
                                change_date,
                                properties: std::collections::HashMap::new(),
                            });
                        }
                        b"tuv" => {
                            for attr in e.attributes() {
                                let attr = attr.map_err(xml_error)?;
                                if attr.key.as_ref() == b"xml:lang"
                                    || attr.key.local_name().as_ref() == b"lang"
                                {
                                    current_lang = Some(attribute_value(&attr)?);
                                }
                            }
                        }
                        b"prop" if current_tu.is_some() && direct_tu_child => {
                            current_property = Some(TempProperty {
                                property_type: property_type(e)?,
                                value: String::new(),
                            });
                        }
                        b"seg" => {
                            in_seg = true;
                            current_text.clear();
                        }
                        _ => {}
                    }
                    element_stack.push(e.name().as_ref().to_vec());
                }
                Event::Empty(ref e) => {
                    reject_nested_property_markup(current_property.as_ref())?;
                    let direct_tu_child = element_stack
                        .last()
                        .is_some_and(|element| element.as_slice() == b"tu");

                    match e.name().as_ref() {
                        b"header" => parse_header(e, &mut metadata)?,
                        b"prop" if current_tu.is_some() && direct_tu_child => {
                            let property_type = property_type(e)?;
                            insert_property(
                                current_tu.as_mut().expect("checked above"),
                                property_type,
                                String::new(),
                            )?;
                        }
                        _ => {}
                    }
                }
                Event::End(ref e) => {
                    match e.name().as_ref() {
                        b"tu" => {
                            if let Some(tu) = current_tu.take() {
                                if let Some((source_idx, target_idx)) =
                                    pick_source_target(&tu.segments, metadata.src_lang.as_deref())
                                {
                                    let (source_lang, source) = &tu.segments[source_idx];
                                    let (target_lang, target) = &tu.segments[target_idx];
                                    units.push(ParsedTu {
                                        source: source.clone(),
                                        target: target.clone(),
                                        source_lang: source_lang.clone(),
                                        target_lang: target_lang.clone(),
                                        creation_date: tu.creation_date.clone(),
                                        created_by: tu.created_by.clone(),
                                        change_date: tu.change_date.clone(),
                                        properties: tu.properties.clone(),
                                    });
                                }
                            }
                        }
                        b"tuv" => {
                            current_lang = None;
                        }
                        b"prop" => {
                            if let Some(property) = current_property.take() {
                                insert_property(
                                    current_tu
                                        .as_mut()
                                        .expect("property only starts within a TU"),
                                    property.property_type,
                                    property.value,
                                )?;
                            }
                        }
                        b"seg" => {
                            if let (Some(ref mut tu), Some(ref lang)) =
                                (&mut current_tu, &current_lang)
                            {
                                tu.segments.push((lang.clone(), current_text.clone()));
                            }
                            in_seg = false;
                        }
                        _ => {}
                    }
                    element_stack.pop();
                }
                Event::Text(ref e) => {
                    if let Some(property) = current_property.as_mut() {
                        property.value.push_str(&e.unescape().map_err(xml_error)?);
                    } else if in_seg {
                        current_text.push_str(&e.unescape().map_err(xml_error)?);
                    }
                }
                Event::CData(ref e) => {
                    let text = std::str::from_utf8(e.as_ref())
                        .map_err(|error| ParserError::Encoding(error.to_string()))?;
                    if let Some(property) = current_property.as_mut() {
                        property.value.push_str(text);
                    } else if in_seg {
                        current_text.push_str(text);
                    }
                }
                Event::Eof => break,
                _ => {}
            }
            buf.clear();
        }

        Ok(ParsedTm {
            units,
            source_lang: metadata.src_lang.clone(),
            target_lang: None, // TMX can have multiple target languages
            metadata,
        })
    }

    fn write_file(&self, path: &Path, tm: &ParsedTm) -> ParserResult<()> {
        self.write_to(File::create(path)?, tm)
    }
}

fn xml_error(error: impl std::fmt::Display) -> ParserError {
    ParserError::Xml(error.to_string())
}

fn attribute_value(attribute: &Attribute<'_>) -> ParserResult<String> {
    attribute
        .unescape_value()
        .map(|value| value.into_owned())
        .map_err(xml_error)
}

fn parse_header(element: &BytesStart<'_>, metadata: &mut TmMetadata) -> ParserResult<()> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(xml_error)?;
        let value = attribute_value(&attribute)?;
        match attribute.key.as_ref() {
            b"creationtool" => metadata.creation_tool = Some(value),
            b"creationdate" => metadata.creation_date = Some(value),
            b"adminlang" => metadata.admin_lang = Some(value),
            b"srclang" => metadata.src_lang = Some(value),
            _ => {}
        }
    }
    Ok(())
}

fn property_type(element: &BytesStart<'_>) -> ParserResult<String> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(xml_error)?;
        if attribute.key.as_ref() == b"type" {
            return attribute_value(&attribute);
        }
    }

    Err(ParserError::InvalidFormat(
        "TMX TU-level prop is missing its required type attribute".to_string(),
    ))
}

fn insert_property(tu: &mut TempTu, property_type: String, value: String) -> ParserResult<()> {
    if tu.properties.contains_key(&property_type) {
        return Err(ParserError::InvalidFormat(format!(
            "TMX TU-level prop has duplicate type '{property_type}'"
        )));
    }
    tu.properties.insert(property_type, value);
    Ok(())
}

fn reject_nested_property_markup(property: Option<&TempProperty>) -> ParserResult<()> {
    if property.is_some() {
        return Err(ParserError::InvalidFormat(
            "TMX TU-level prop cannot contain nested markup".to_string(),
        ));
    }
    Ok(())
}

/// `Writer::write_event` escapes attribute values, so provide the raw value here.
fn push_xml_attribute(element: &mut BytesStart<'_>, key: &str, value: &str) {
    element.push_attribute((key, value));
}

fn write_tuv<W: std::io::Write>(
    writer: &mut Writer<W>,
    language: &str,
    segment: &str,
) -> ParserResult<()> {
    let mut tuv_start = BytesStart::new("tuv");
    push_xml_attribute(&mut tuv_start, "xml:lang", language);
    writer
        .write_event(Event::Start(tuv_start))
        .map_err(xml_error)?;
    writer
        .write_event(Event::Start(BytesStart::new("seg")))
        .map_err(xml_error)?;
    writer
        .write_event(Event::Text(BytesText::new(segment)))
        .map_err(xml_error)?;
    writer
        .write_event(Event::End(BytesEnd::new("seg")))
        .map_err(xml_error)?;
    writer
        .write_event(Event::End(BytesEnd::new("tuv")))
        .map_err(xml_error)?;
    Ok(())
}

/// Pick which `tuv` elements act as source and target.
///
/// The header `srclang` selects the source when it matches a `tuv` language
/// (case-insensitively, and `*all*` means "unspecified"); otherwise the first
/// `tuv` in document order is the source. The target is the first `tuv` in a
/// different language.
fn pick_source_target(
    segments: &[(String, String)],
    src_lang: Option<&str>,
) -> Option<(usize, usize)> {
    if segments.len() < 2 {
        return None;
    }

    let source_idx = src_lang
        .filter(|lang| !lang.eq_ignore_ascii_case("*all*"))
        .and_then(|lang| {
            segments
                .iter()
                .position(|(seg_lang, _)| seg_lang.eq_ignore_ascii_case(lang))
                .or_else(|| {
                    segments
                        .iter()
                        .position(|(seg_lang, _)| lang_matches(seg_lang, lang))
                })
        })
        .unwrap_or(0);

    let source_lang = &segments[source_idx].0;
    let target_idx = segments
        .iter()
        .position(|(lang, _)| !lang.eq_ignore_ascii_case(source_lang))?;

    Some((source_idx, target_idx))
}

/// Compare TMX language codes for source-header fallback, tolerating case and
/// `en` vs `en-US` differences when the header has no exact TUV match.
fn lang_matches(a: &str, b: &str) -> bool {
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    let base = |lang: &str| {
        lang.split(['-', '_'])
            .next()
            .unwrap_or(lang)
            .to_ascii_lowercase()
    };
    base(a) == base(b)
}

/// Temporary TU for parsing
struct TempTu {
    segments: Vec<(String, String)>,
    creation_date: Option<String>,
    created_by: Option<String>,
    change_date: Option<String>,
    properties: std::collections::HashMap<String, String>,
}

struct TempProperty {
    property_type: String,
    value: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::{self, Write};
    use std::path::Path;
    use std::process::Command;

    const TMX_SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tmx version="1.4">
  <header creationtool="Test" srclang="en" adminlang="en"/>
  <body>
    <tu>
      <tuv xml:lang="en"><seg>Hello</seg></tuv>
      <tuv xml:lang="ja"><seg>こんにちは</seg></tuv>
    </tu>
  </body>
</tmx>"#;

    #[test]
    fn test_parse_tmx() {
        let parser = TmxParser::new();
        let result = parser.parse_bytes(TMX_SAMPLE.as_bytes()).unwrap();

        assert_eq!(result.units.len(), 1);
        assert_eq!(result.units[0].source, "Hello");
        assert_eq!(result.units[0].target, "こんにちは");
        assert_eq!(result.units[0].source_lang, "en");
        assert_eq!(result.units[0].target_lang, "ja");
    }

    #[test]
    fn test_rejects_eof_after_a_complete_unit_before_container_close() {
        let truncated = r#"<tmx version="1.4"><header srclang="en"/><body>
          <tu><tuv xml:lang="en"><seg>complete source</seg></tuv><tuv xml:lang="ja"><seg>complete target</seg></tuv></tu>"#;

        assert!(matches!(
            TmxParser::new().parse_bytes(truncated.as_bytes()),
            Err(ParserError::Xml(_))
        ));
    }

    #[test]
    fn test_requires_a_tmx_document_root() {
        assert!(matches!(
            TmxParser::new().parse_bytes(b"<body></body>"),
            Err(ParserError::InvalidFormat(_))
        ));
    }

    #[test]
    fn test_rejects_structural_content_outside_or_inside_the_tmx_root() {
        for malformed in [
            "<seg/><tmx/>",
            "<tmx/><seg/>",
            "garbage<tmx/>",
            "<tmx/>garbage",
            "<tmx/><![CDATA[garbage]]>",
            "<tmx><tmx/></tmx>",
        ] {
            assert!(
                TmxParser::new().parse_bytes(malformed.as_bytes()).is_err(),
                "accepted malformed document: {malformed}"
            );
        }

        let valid = r#"<?xml version="1.0"?><!-- before -->
          <tmx version="1.4"><header srclang="en"/><body></body></tmx>
          <!-- after -->"#;
        assert!(TmxParser::new().parse_bytes(valid.as_bytes()).is_ok());
    }

    #[test]
    fn test_segment_cdata_preserves_mixed_unicode_and_escaped_text_on_roundtrip() {
        let input = r#"<tmx version="1.4"><header srclang="en"/><body><tu>
          <tuv xml:lang="en"><seg>before &amp; <![CDATA[<日本語&>]]> after</seg></tuv>
          <tuv xml:lang="ja"><seg><![CDATA[訳<&>]]></seg></tuv>
        </tu></body></tmx>"#;
        let parsed = TmxParser::new().parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.units[0].source, "before & <日本語&> after");
        assert_eq!(parsed.units[0].target, "訳<&>");

        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("cdata-roundtrip.tmx");
        TmxParser::new().write_file(&output, &parsed).unwrap();
        let written = std::fs::read_to_string(&output).unwrap();
        assert!(written.contains("before &amp; &lt;日本語&amp;&gt; after"));
        assert!(written.contains("訳&lt;&amp;&gt;"));
        let reparsed = TmxParser::new().parse_file(&output).unwrap();
        assert_eq!(reparsed.units[0].source, parsed.units[0].source);
        assert_eq!(reparsed.units[0].target, parsed.units[0].target);
    }

    #[test]
    fn test_srclang_selects_source_regardless_of_tuv_order() {
        let tmx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tmx version="1.4">
  <header srclang="en-GB"/>
  <body>
    <tu>
      <tuv xml:lang="ja"><seg>こんにちは</seg></tuv>
      <tuv xml:lang="en-US"><seg>Hello</seg></tuv>
    </tu>
  </body>
</tmx>"#;
        let result = TmxParser::new().parse_bytes(tmx.as_bytes()).unwrap();
        assert_eq!(result.units[0].source, "Hello");
        assert_eq!(result.units[0].target, "こんにちは");
    }

    #[test]
    fn test_regional_target_language_is_not_dropped() {
        let tmx = r#"<tmx><header srclang="en-US"/><body><tu>
            <tuv xml:lang="en-US"><seg>US source</seg></tuv>
            <tuv xml:lang="en-GB"><seg>GB target</seg></tuv>
        </tu></body></tmx>"#;

        let result = TmxParser::new().parse_bytes(tmx.as_bytes()).unwrap();
        assert_eq!(result.units[0].source, "US source");
        assert_eq!(result.units[0].target, "GB target");
        assert_eq!(result.units[0].target_lang, "en-GB");
    }

    #[test]
    fn test_srclang_prefers_exact_regional_match() {
        let tmx = r#"<tmx><header srclang="en-GB"/><body><tu>
            <tuv xml:lang="en-US"><seg>US first</seg></tuv>
            <tuv xml:lang="en-GB"><seg>GB exact</seg></tuv>
        </tu></body></tmx>"#;

        let result = TmxParser::new().parse_bytes(tmx.as_bytes()).unwrap();
        assert_eq!(result.units[0].source, "GB exact");
        assert_eq!(result.units[0].target, "US first");
    }

    #[test]
    fn test_all_srclang_retains_first_source_direction() {
        let tmx = r#"<tmx><header srclang="*all*"/><body><tu>
            <tuv xml:lang="fr"><seg>source français</seg></tuv>
            <tuv xml:lang="en"><seg>English target</seg></tuv>
        </tu></body></tmx>"#;

        let result = TmxParser::new().parse_bytes(tmx.as_bytes()).unwrap();
        assert_eq!(result.units[0].source, "source français");
        assert_eq!(result.units[0].source_lang, "fr");
        assert_eq!(result.units[0].target, "English target");
        assert_eq!(result.units[0].target_lang, "en");
    }

    #[test]
    fn test_without_srclang_first_tuv_is_source() {
        let tmx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tmx version="1.4">
  <body>
    <tu>
      <tuv xml:lang="en"><seg>Hello</seg></tuv>
      <tuv xml:lang="ja"><seg>こんにちは</seg></tuv>
    </tu>
  </body>
</tmx>"#;
        let result = TmxParser::new().parse_bytes(tmx.as_bytes()).unwrap();
        assert_eq!(result.units[0].source, "Hello");
        assert_eq!(result.units[0].target, "こんにちは");
    }

    #[test]
    fn test_empty_target_segment_is_preserved() {
        let tmx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tmx version="1.4">
  <header srclang="en"/>
  <body>
    <tu>
      <tuv xml:lang="en"><seg>Untranslated</seg></tuv>
      <tuv xml:lang="ja"><seg/></tuv>
    </tu>
  </body>
</tmx>"#;
        let result = TmxParser::new().parse_bytes(tmx.as_bytes()).unwrap();
        assert_eq!(result.units.len(), 1);
        assert_eq!(result.units[0].source, "Untranslated");
        assert_eq!(result.units[0].target, "");
    }

    #[test]
    fn test_roundtrip_write_then_parse() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.tmx");
        let tm = ParsedTm {
            units: vec![ParsedTu {
                source: "Hello & <goodbye>".to_string(),
                target: "こんにちは".to_string(),
                source_lang: "en".to_string(),
                target_lang: "ja".to_string(),
                creation_date: None,
                created_by: None,
                change_date: None,
                properties: Default::default(),
            }],
            source_lang: Some("en".to_string()),
            target_lang: Some("ja".to_string()),
            metadata: TmMetadata::default(),
        };

        let parser = TmxParser::new();
        parser.write_file(&path, &tm).unwrap();
        let reparsed = parser.parse_file(&path).unwrap();

        assert_eq!(reparsed.units.len(), 1);
        assert_eq!(reparsed.units[0].source, "Hello & <goodbye>");
        assert_eq!(reparsed.units[0].target, "こんにちは");
    }

    #[test]
    fn test_parse_tu_properties_and_dates_without_tuv_leakage() {
        let tmx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tmx version="1.4"><header srclang="en"/><body>
  <tu creationdate="2025-01-02T03:04:05Z" creationid="Author &amp; Co" changedate="2025-02-03T04:05:06Z">
    <prop type="x-housecat:context-prev">previous &amp; context</prop>
    <prop type="custom&amp;kind"><![CDATA[日本語😀 <&>]]></prop>
    <prop type="empty"/>
    <tuv xml:lang="en"><prop type="x-housecat:context-prev">must not leak</prop><seg>Hello</seg></tuv>
    <tuv xml:lang="ja"><seg>こんにちは</seg></tuv>
  </tu>
</body></tmx>"#;

        let parsed = TmxParser::new().parse_bytes(tmx.as_bytes()).unwrap();
        let unit = &parsed.units[0];
        assert_eq!(unit.creation_date.as_deref(), Some("2025-01-02T03:04:05Z"));
        assert_eq!(unit.created_by.as_deref(), Some("Author & Co"));
        assert_eq!(unit.change_date.as_deref(), Some("2025-02-03T04:05:06Z"));
        assert_eq!(
            unit.properties,
            HashMap::from([
                (
                    "x-housecat:context-prev".to_string(),
                    "previous & context".to_string()
                ),
                ("custom&kind".to_string(), "日本語😀 <&>".to_string()),
                ("empty".to_string(), String::new()),
            ])
        );
    }

    #[test]
    fn test_rejects_missing_or_duplicate_tu_property_types() {
        let missing_type = r#"<tmx><body><tu><prop>value</prop><tuv xml:lang="en"><seg>A</seg></tuv><tuv xml:lang="ja"><seg>B</seg></tuv></tu></body></tmx>"#;
        let duplicate_type = r#"<tmx><body><tu><prop type="x">first</prop><prop type="x">second</prop><tuv xml:lang="en"><seg>A</seg></tuv><tuv xml:lang="ja"><seg>B</seg></tuv></tu></body></tmx>"#;

        for input in [missing_type, duplicate_type] {
            assert!(matches!(
                TmxParser::new().parse_bytes(input.as_bytes()),
                Err(ParserError::InvalidFormat(_))
            ));
        }
    }

    #[test]
    fn test_rejects_invalid_entity_in_tu_property() {
        let tmx = r#"<tmx><body><tu><prop type="x">bad &unknown;</prop><tuv xml:lang="en"><seg>A</seg></tuv><tuv xml:lang="ja"><seg>B</seg></tuv></tu></body></tmx>"#;

        assert!(matches!(
            TmxParser::new().parse_bytes(tmx.as_bytes()),
            Err(ParserError::Xml(_))
        ));
    }

    #[test]
    fn test_tuv_property_without_language_does_not_leak_into_tu() {
        let tmx = r#"<tmx><body><tu>
            <prop type="tu-property">keep</prop>
            <tuv xml:lang="en"><seg>source</seg></tuv>
            <tuv><prop type="tuv-property">discard</prop></tuv>
            <tuv xml:lang="ja"><seg>target</seg></tuv>
        </tu></body></tmx>"#;

        let parsed = TmxParser::new().parse_bytes(tmx.as_bytes()).unwrap();
        assert_eq!(
            parsed.units[0].properties,
            HashMap::from([("tu-property".to_string(), "keep".to_string())])
        );
    }

    #[test]
    fn test_rejects_nested_markup_in_tu_property() {
        let tmx = r#"<tmx><body><tu><prop type="x">before<b/>after</prop><tuv xml:lang="en"><seg>A</seg></tuv><tuv xml:lang="ja"><seg>B</seg></tuv></tu></body></tmx>"#;

        assert!(matches!(
            TmxParser::new().parse_bytes(tmx.as_bytes()),
            Err(ParserError::InvalidFormat(_))
        ));
    }

    #[test]
    fn test_roundtrip_preserves_properties_dates_and_escaped_values() {
        let tm = ParsedTm {
            units: vec![ParsedTu {
                source: "Hello & <goodbye>".to_string(),
                target: "こんにちは".to_string(),
                source_lang: "en".to_string(),
                target_lang: "ja".to_string(),
                creation_date: Some("2025-01-02T03:04:05Z & later".to_string()),
                created_by: Some("Author & Co <team>".to_string()),
                change_date: Some("2025-02-03T04:05:06Z & later".to_string()),
                properties: HashMap::from([
                    ("z-custom&kind".to_string(), "日本語😀 <&>".to_string()),
                    ("a-context".to_string(), "previous & context".to_string()),
                    ("empty".to_string(), String::new()),
                ]),
            }],
            source_lang: Some("en".to_string()),
            target_lang: Some("ja".to_string()),
            metadata: TmMetadata::default(),
        };

        let mut output = Vec::new();
        TmxParser::new().write_to(&mut output, &tm).unwrap();
        let xml = String::from_utf8(output).unwrap();
        assert!(xml.contains("changedate=\"2025-02-03T04:05:06Z &amp; later\""));
        assert!(xml.contains("creationid=\"Author &amp; Co &lt;team&gt;\""));
        assert!(xml.find("type=\"a-context\"").unwrap() < xml.find("type=\"empty\"").unwrap());
        assert!(
            xml.find("type=\"empty\"").unwrap() < xml.find("type=\"z-custom&amp;kind\"").unwrap()
        );

        let reparsed = TmxParser::new().parse_bytes(xml.as_bytes()).unwrap();
        assert_eq!(reparsed.units[0].creation_date, tm.units[0].creation_date);
        assert_eq!(reparsed.units[0].created_by, tm.units[0].created_by);
        assert_eq!(reparsed.units[0].change_date, tm.units[0].change_date);
        assert_eq!(reparsed.units[0].properties, tm.units[0].properties);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("properties.tmx");
        std::fs::write(&path, xml).unwrap();
        let verifier = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("tests")
            .join("acceptance")
            .join("competitive")
            .join("tmx_properties.py");
        assert!(Command::new("python")
            .arg(verifier)
            .arg(path)
            .status()
            .unwrap()
            .success());
    }

    #[test]
    fn test_write_to_propagates_writer_error() {
        let tm = ParsedTm {
            units: vec![ParsedTu {
                source: "source".to_string(),
                target: "target".to_string(),
                source_lang: "en".to_string(),
                target_lang: "ja".to_string(),
                creation_date: None,
                created_by: None,
                change_date: None,
                properties: HashMap::new(),
            }],
            source_lang: Some("en".to_string()),
            target_lang: Some("ja".to_string()),
            metadata: TmMetadata::default(),
        };

        assert!(TmxParser::new()
            .write_to(FailingWriter { remaining: 8 }, &tm)
            .is_err());
    }

    struct FailingWriter {
        remaining: usize,
    }

    impl Write for FailingWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.remaining == 0 {
                return Err(io::Error::other("injected writer failure"));
            }
            let written = self.remaining.min(buf.len());
            self.remaining -= written;
            Ok(written)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
}
