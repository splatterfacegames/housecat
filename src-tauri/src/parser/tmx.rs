//! TMX (Translation Memory eXchange) parser

use std::path::Path;
use std::fs::File;

use quick_xml::events::{Event, BytesStart, BytesEnd, BytesText};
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
        let mut current_lang: Option<String> = None;
        let mut in_seg = false;
        let mut current_text = String::new();

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Empty(ref e)) if e.name().as_ref() == b"seg" => {
                    if let (Some(ref mut tu), Some(ref lang)) = (&mut current_tu, &current_lang) {
                        tu.segments.push((lang.clone(), String::new()));
                    }
                }
                Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                    match e.name().as_ref() {
                        b"header" => {
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"creationtool" => {
                                        metadata.creation_tool = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"creationdate" => {
                                        metadata.creation_date = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"adminlang" => {
                                        metadata.admin_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"srclang" => {
                                        metadata.src_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }
                        }
                        b"tu" => {
                            let mut creation_date = None;
                            let mut created_by = None;
                            let mut change_date = None;
                            
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"creationdate" => {
                                        creation_date = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"creationid" => {
                                        created_by = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"changedate" => {
                                        change_date = Some(String::from_utf8_lossy(&attr.value).to_string());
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
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"xml:lang" || attr.key.local_name().as_ref() == b"lang" {
                                    current_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                            }
                        }
                        b"seg" => {
                            in_seg = true;
                            current_text.clear();
                        }
                        _ => {}
                    }
                }
                Ok(Event::End(ref e)) => {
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
                        b"seg" => {
                            if let (Some(ref mut tu), Some(ref lang)) = (&mut current_tu, &current_lang) {
                                tu.segments.push((lang.clone(), current_text.clone()));
                            }
                            in_seg = false;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_seg {
                        current_text.push_str(&e.unescape().unwrap_or_default());
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ParserError::Xml(format!("XML error: {:?}", e))),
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
        let mut output = File::create(path)?;
        let mut writer = Writer::new_with_indent(&mut output, b' ', 2);

        // XML declaration
        writer.write_event(Event::Decl(quick_xml::events::BytesDecl::new("1.0", Some("UTF-8"), None)))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // TMX root
        let mut tmx_start = BytesStart::new("tmx");
        tmx_start.push_attribute(("version", "1.4"));
        writer.write_event(Event::Start(tmx_start))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Header
        let mut header_start = BytesStart::new("header");
        header_start.push_attribute(("creationtool", "HouseCat"));
        header_start.push_attribute(("creationtoolversion", "0.1.0"));
        header_start.push_attribute(("datatype", "plaintext"));
        header_start.push_attribute(("segtype", "sentence"));
        header_start.push_attribute(("adminlang", "en-US"));
        if let Some(ref src) = tm.source_lang {
            header_start.push_attribute(("srclang", src.as_str()));
        }
        writer.write_event(Event::Empty(header_start))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Body
        writer.write_event(Event::Start(BytesStart::new("body")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // TUs
        for tu in &tm.units {
            let mut tu_start = BytesStart::new("tu");
            if let Some(ref date) = tu.creation_date {
                tu_start.push_attribute(("creationdate", date.as_str()));
            }
            if let Some(ref by) = tu.created_by {
                tu_start.push_attribute(("creationid", by.as_str()));
            }
            writer.write_event(Event::Start(tu_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Source TUV
            let mut tuv_start = BytesStart::new("tuv");
            tuv_start.push_attribute(("xml:lang", tu.source_lang.as_str()));
            writer.write_event(Event::Start(tuv_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            writer.write_event(Event::Start(BytesStart::new("seg")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::Text(BytesText::new(&tu.source)))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::End(BytesEnd::new("seg")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            writer.write_event(Event::End(BytesEnd::new("tuv")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Target TUV
            let mut tuv_start = BytesStart::new("tuv");
            tuv_start.push_attribute(("xml:lang", tu.target_lang.as_str()));
            writer.write_event(Event::Start(tuv_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            writer.write_event(Event::Start(BytesStart::new("seg")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::Text(BytesText::new(&tu.target)))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::End(BytesEnd::new("seg")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            writer.write_event(Event::End(BytesEnd::new("tuv")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            writer.write_event(Event::End(BytesEnd::new("tu")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
        }

        // Close elements
        writer.write_event(Event::End(BytesEnd::new("body")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        writer.write_event(Event::End(BytesEnd::new("tmx")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        Ok(())
    }
}

/// Pick which `tuv` elements act as source and target.
///
/// The header `srclang` selects the source when it matches a `tuv` language
/// (case-insensitively, and `*all*` means "unspecified"); otherwise the first
/// `tuv` in document order is the source. The target is the first `tuv` in a
/// different language.
fn pick_source_target(segments: &[(String, String)], src_lang: Option<&str>) -> Option<(usize, usize)> {
    if segments.len() < 2 {
        return None;
    }

    let source_idx = src_lang
        .filter(|lang| !lang.eq_ignore_ascii_case("*all*"))
        .and_then(|lang| {
            segments
                .iter()
                .position(|(seg_lang, _)| lang_matches(seg_lang, lang))
        })
        .unwrap_or(0);

    let source_lang = &segments[source_idx].0;
    let target_idx = segments
        .iter()
        .position(|(lang, _)| !lang_matches(lang, source_lang))?;

    Some((source_idx, target_idx))
}

/// Compare TMX language codes, tolerating case and `en` vs `en-US` differences.
fn lang_matches(a: &str, b: &str) -> bool {
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    let base = |lang: &str| lang.split(['-', '_']).next().unwrap_or(lang).to_ascii_lowercase();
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
