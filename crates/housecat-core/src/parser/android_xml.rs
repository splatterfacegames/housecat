//! Android XML parser for strings.xml, arrays.xml, and plurals.xml
//!
//! Supports parsing and writing Android resource XML files used for localization.
//! Handles:
//! - <string name="key">value</string>
//! - <string-array name="key"><item>value</item></string-array>
//! - <plurals name="key"><item quantity="one">value</item></plurals>
//! - CDATA sections
//! - HTML formatting tags (kept literal inside the segment source)
//! - Escaped characters (\n, \', \", \@, \?)
//!
//! Round-trip is template-based: every segment records the byte span of its
//! element's inner content (`span_start`/`span_end`), and export splices the
//! translated text into the imported document. Comments, `translatable="false"`
//! entries, namespaces, attributes, and indentation all survive untouched.
//! Inline markup stays literal in the segment source so the translator sees
//! (and the editor balances) real tags.

use std::collections::HashMap;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::models::FileFormat;
use super::{
    source_metadata, BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError,
    ParserResult, SOURCE_TEMPLATE_KEY,
};

/// Android XML parser for resource files
pub struct AndroidXmlParser;

/// One translatable element's inner content, located in the source document.
struct InnerUnit {
    /// Display form: markup kept literal, Android escapes decoded.
    display: String,
    /// Byte span of the trimmed inner content within `text`.
    span: (usize, usize),
    /// Whether the inner content contained a CDATA section.
    cdata: bool,
}

impl AndroidXmlParser {
    pub fn new() -> Self {
        Self
    }

    /// Unescape Android-specific escape sequences
    fn unescape_android(text: &str) -> String {
        text.replace("\\'", "'")
            .replace("\\\"", "\"")
            .replace("\\n", "\n")
            .replace("\\t", "\t")
            .replace("\\@", "@")
            .replace("\\?", "?")
    }

    /// Escape one text run for Android XML: Android backslash escapes plus
    /// the entity handling needed for well-formed output — `&` is preserved
    /// when it already opens a valid entity, `<`/`>` are always encoded.
    /// `at_start` marks the beginning of the target, where `@` and `?` must
    /// be escaped (aapt treats a leading bare `@`/`?` as a resource reference).
    fn escape_text_run(text: &str, at_start: bool) -> String {
        let mut result = String::with_capacity(text.len());
        for (i, c) in text.char_indices() {
            match c {
                '&' => {
                    // Preserve entities verbatim; a stray & becomes well-formed.
                    let rest = &text[i..];
                    let looks_entity = rest[1..]
                        .find(';')
                        .map(|semi| {
                            let body = &rest[1..1 + semi];
                            !body.is_empty()
                                && body.len() < 12
                                && !body.contains(|ch: char| ch.is_whitespace() || ch == '&' || ch == '<')
                        })
                        .unwrap_or(false);
                    if looks_entity {
                        result.push('&');
                    } else {
                        result.push_str("&amp;");
                    }
                }
                '<' => result.push_str("&lt;"),
                '>' => result.push_str("&gt;"),
                '\'' => result.push_str("\\'"),
                '"' => result.push_str("\\\""),
                '\n' => result.push_str("\\n"),
                '\t' => result.push_str("\\t"),
                '@' if at_start && result.is_empty() => result.push_str("\\@"),
                '?' if at_start && result.is_empty() => result.push_str("\\?"),
                _ => result.push(c),
            }
        }
        result
    }

    /// Escape a translated target for splicing: inline markup (`<b>`, `<xliff:g>`,
    /// comments) stays literal; text runs are entity- and Android-escaped.
    /// Existing Android escapes in the target are normalized first so a
    /// translator writing `Don\'t` does not double-escape.
    fn escape_target(target: &str) -> String {
        let normalized = Self::unescape_android(target);
        let mut out = String::with_capacity(normalized.len());
        let mut rest = normalized.as_str();
        let mut at_start = true;
        while !rest.is_empty() {
            if let Some(stripped) = rest.strip_prefix('<') {
                // Tag-like markup (`<x>`, `</x>`, `<!--`, `<?`) passes through
                // literal; a bare `<` becomes `&lt;`.
                let tag_like = stripped
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
                    .unwrap_or(false);
                if tag_like {
                    if let Some(end) = stripped.find('>') {
                        out.push('<');
                        out.push_str(&stripped[..=end]);
                        rest = &stripped[end + 1..];
                        at_start = false;
                        continue;
                    }
                }
                out.push_str("&lt;");
                rest = &rest[1..];
                continue;
            }
            let end = rest.find('<').unwrap_or(rest.len());
            out.push_str(&Self::escape_text_run(&rest[..end], at_start));
            at_start = false;
            rest = &rest[end..];
        }
        out
    }

    /// Read one attribute's raw value.
    fn attr_value(e: &quick_xml::events::BytesStart<'_>, name: &str) -> Option<String> {
        e.attributes()
            .flatten()
            .find(|attr| attr.key.as_ref() == name.as_bytes())
            .map(|attr| String::from_utf8_lossy(&attr.value).into_owned())
    }

    /// Consume an element's inner content, returning its display text and the
    /// byte span it occupies in `text`. Nested markup is kept literal in the
    /// display; the element's own end tag terminates the scan (same-name
    /// nesting is tracked so a malformed inner `<string>` cannot end it early).
    fn consume_inner(
        reader: &mut Reader<&[u8]>,
        text: &str,
        tag: &str,
    ) -> ParserResult<InnerUnit> {
        let inner_start = reader.buffer_position() as usize;
        let mut depth = 0usize;
        let mut display = String::new();
        let mut cdata = false;

        loop {
            let ev_start = reader.buffer_position() as usize;
            match reader.read_event() {
                Err(e) => return Err(ParserError::Xml(e.to_string())),
                Ok(Event::Eof) => {
                    return Err(ParserError::Xml(format!(
                        "unterminated <{tag}> element"
                    )))
                }
                Ok(Event::Start(ref e)) => {
                    let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    if name == tag {
                        depth += 1;
                    }
                    let ev_end = reader.buffer_position() as usize;
                    display.push_str(&text[ev_start..ev_end]);
                }
                Ok(Event::End(ref e)) => {
                    let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    if name == tag && depth == 0 {
                        let raw_inner = &text[inner_start..ev_start];
                        let lead = raw_inner.len() - raw_inner.trim_start().len();
                        let trail = raw_inner.trim_end().len();
                        return Ok(InnerUnit {
                            display: display.trim().to_string(),
                            span: (inner_start + lead, inner_start + trail),
                            cdata,
                        });
                    }
                    if name == tag {
                        depth -= 1;
                    }
                    let ev_end = reader.buffer_position() as usize;
                    display.push_str(&text[ev_start..ev_end]);
                }
                Ok(Event::Empty(_)) => {
                    let ev_end = reader.buffer_position() as usize;
                    display.push_str(&text[ev_start..ev_end]);
                }
                Ok(Event::Text(_)) => {
                    let ev_end = reader.buffer_position() as usize;
                    display.push_str(&Self::unescape_android(&text[ev_start..ev_end]));
                }
                Ok(Event::CData(_)) => {
                    cdata = true;
                    let ev_end = reader.buffer_position() as usize;
                    let raw = &text[ev_start..ev_end];
                    let inner = raw
                        .strip_prefix("<![CDATA[")
                        .and_then(|r| r.strip_suffix("]]>"))
                        .unwrap_or(raw);
                    display.push_str(inner);
                }
                Ok(Event::Comment(_) | Event::PI(_) | Event::DocType(_)) => {
                    let ev_end = reader.buffer_position() as usize;
                    display.push_str(&text[ev_start..ev_end]);
                }
                Ok(_) => {}
            }
        }
    }

    /// Skip an element that is not translatable, tracking same-name nesting.
    fn skip_element(reader: &mut Reader<&[u8]>, tag: &str) -> ParserResult<()> {
        let mut depth = 0usize;
        loop {
            match reader.read_event() {
                Err(e) => return Err(ParserError::Xml(e.to_string())),
                Ok(Event::Eof) => return Ok(()),
                Ok(Event::Start(ref e)) => {
                    if String::from_utf8_lossy(e.name().as_ref()) == tag {
                        depth += 1;
                    }
                }
                Ok(Event::End(ref e))
                    if String::from_utf8_lossy(e.name().as_ref()) == tag =>
                {
                    if depth == 0 {
                        return Ok(());
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
    }

    fn emit(
        segments: &mut Vec<ParsedSegment>,
        id: String,
        context: Option<String>,
        unit: InnerUnit,
        bom_offset: usize,
        mut properties: HashMap<String, String>,
    ) {
        if unit.display.is_empty() {
            return;
        }
        if unit.cdata {
            properties.insert("cdata".to_string(), "true".to_string());
        }
        properties.insert("span_start".to_string(), (unit.span.0 + bom_offset).to_string());
        properties.insert("span_end".to_string(), (unit.span.1 + bom_offset).to_string());
        segments.push(ParsedSegment {
            id: Some(id),
            source: unit.display,
            target: String::new(),
            target_present: false,
            state: None,
            notes: Vec::new(),
            context,
            max_length: None,
            speaker: None,
            properties,
        });
    }

    fn parse_content(&self, content: &str) -> ParserResult<Vec<ParsedSegment>> {
        // The template keeps the BOM; scanning starts after it, so spans are
        // offset into the stored document.
        let (bom_offset, text) = match content.strip_prefix('\u{feff}') {
            Some(stripped) => (3, stripped),
            None => (0, content),
        };

        let mut reader = Reader::from_str(text);
        reader.config_mut().trim_text(false);

        let mut segments = Vec::new();
        let mut array_name: Option<String> = None;
        let mut plural_name: Option<String> = None;
        let mut array_index = 0usize;
        let mut in_array = false;
        let mut in_plurals = false;

        loop {
            match reader.read_event() {
                Err(e) => return Err(ParserError::Xml(e.to_string())),
                Ok(Event::Eof) => break,
                Ok(Event::Start(ref e)) => {
                    let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    match tag.as_str() {
                        "string" => {
                            let name = Self::attr_value(e, "name");
                            let translatable =
                                Self::attr_value(e, "translatable").as_deref() != Some("false");
                            if !translatable {
                                Self::skip_element(&mut reader, "string")?;
                                continue;
                            }
                            let unit = Self::consume_inner(&mut reader, text, "string")?;
                            let mut properties = HashMap::new();
                            properties.insert("type".to_string(), "string".to_string());
                            Self::emit(
                                &mut segments,
                                name.clone().unwrap_or_default(),
                                name,
                                unit,
                                bom_offset,
                                properties,
                            );
                        }
                        "string-array" => {
                            in_array = true;
                            array_index = 0;
                            array_name = Self::attr_value(e, "name");
                            if Self::attr_value(e, "translatable").as_deref() == Some("false") {
                                Self::skip_element(&mut reader, "string-array")?;
                                in_array = false;
                                array_name = None;
                            }
                        }
                        "plurals" => {
                            in_plurals = true;
                            plural_name = Self::attr_value(e, "name");
                            if Self::attr_value(e, "translatable").as_deref() == Some("false") {
                                Self::skip_element(&mut reader, "plurals")?;
                                in_plurals = false;
                                plural_name = None;
                            }
                        }
                        "item" if in_array || in_plurals => {
                            let quantity = if in_plurals {
                                Self::attr_value(e, "quantity")
                            } else {
                                None
                            };
                            let id = if in_array {
                                format!("{}[{}]", array_name.as_deref().unwrap_or(""), array_index)
                            } else {
                                format!(
                                    "{}:{}",
                                    plural_name.as_deref().unwrap_or(""),
                                    quantity.as_deref().unwrap_or("other")
                                )
                            };
                            let unit = Self::consume_inner(&mut reader, text, "item")?;
                            let mut properties = HashMap::new();
                            if in_array {
                                properties.insert("type".to_string(), "string-array".to_string());
                                properties.insert("index".to_string(), array_index.to_string());
                            } else {
                                properties.insert("type".to_string(), "plurals".to_string());
                                if let Some(ref qty) = quantity {
                                    properties.insert("quantity".to_string(), qty.clone());
                                }
                            }
                            let context = if in_array {
                                array_name.clone()
                            } else {
                                plural_name.clone()
                            };
                            Self::emit(&mut segments, id, context, unit, bom_offset, properties);
                            if in_array {
                                array_index += 1;
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Event::End(ref e)) => {
                    let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    match tag.as_str() {
                        "string-array" => {
                            in_array = false;
                            array_name = None;
                        }
                        "plurals" => {
                            in_plurals = false;
                            plural_name = None;
                        }
                        _ => {}
                    }
                }
                Ok(_) => {}
            }
        }

        Ok(segments)
    }
}

impl Default for AndroidXmlParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for AndroidXmlParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data).map(|mut parsed| {
            parsed.metadata.original_file =
                path.file_name().and_then(|n| n.to_str()).map(|s| s.to_string());
            parsed
        })
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        // Android resources are UTF-8 by spec; reject other encodings loudly
        // rather than writing mojibake back over the customer's file.
        let content = std::str::from_utf8(data)
            .map_err(|e| ParserError::Encoding(format!("invalid_utf8: {e}")))?;
        let segments = self.parse_content(content)?;
        Ok(ParsedFile {
            segments,
            source_lang: None, // Android XML doesn't specify language in file
            target_lang: None,
            format: FileFormat::AndroidXml,
            metadata: source_metadata(
                content,
                FileMetadata {
                    tool: Some("HouseCat".to_string()),
                    ..Default::default()
                },
            ),
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        let template = file
            .metadata
            .properties
            .get(SOURCE_TEMPLATE_KEY)
            .ok_or_else(|| {
                ParserError::InvalidFormat(
                    "Android XML export requires the imported source template".to_string(),
                )
            })?;

        let mut rendered = template.clone();
        // Splice only edited segments, from the end of the document so
        // earlier spans stay valid. Untranslated and translatable="false"
        // content ships byte-identical.
        let mut addressed: Vec<&ParsedSegment> = file
            .segments
            .iter()
            .filter(|s| s.target_present)
            .collect();
        addressed.sort_by_key(|s| {
            std::cmp::Reverse(
                s.properties
                    .get("span_start")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(usize::MAX),
            )
        });
        for segment in addressed {
            let (Some(start), Some(end)) = (
                segment
                    .properties
                    .get("span_start")
                    .and_then(|v| v.parse::<usize>().ok()),
                segment
                    .properties
                    .get("span_end")
                    .and_then(|v| v.parse::<usize>().ok()),
            ) else {
                return Err(ParserError::InvalidFormat(format!(
                    "Android XML export cannot locate the span recorded for segment {:?}",
                    segment.id
                )));
            };
            if start > end || end > rendered.len() {
                return Err(ParserError::InvalidFormat(format!(
                    "Android XML export span for segment {:?} is out of bounds",
                    segment.id
                )));
            }
            if !rendered.is_char_boundary(start) || !rendered.is_char_boundary(end) {
                return Err(ParserError::InvalidFormat(format!(
                    "Android XML export span for segment {:?} is not on a character boundary",
                    segment.id
                )));
            }
            let target = Self::unescape_android(&segment.target);
            if target == segment.source {
                continue;
            }
            let replacement = if segment.properties.get("cdata").map(String::as_str) == Some("true")
            {
                format!("<![CDATA[{target}]]>")
            } else {
                Self::escape_target(&segment.target)
            };
            rendered.replace_range(start..end, &replacement);
        }

        std::fs::write(path, rendered.as_bytes())?;
        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["xml"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_escape_unescape() {
        let original = "Hello's \"world\"\nNew line";
        let escaped = AndroidXmlParser::escape_text_run(original, true);
        let unescaped = AndroidXmlParser::unescape_android(&escaped);
        assert_eq!(original, unescaped);
    }

    #[test]
    fn test_parse_simple_strings() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string name="app_name">My App</string>
    <string name="hello">Hello, World!</string>
    <string name="greeting">こんにちは</string>
</resources>"#;

        let temp_dir = std::env::temp_dir();
        let temp_path = temp_dir.join("test_android.xml");
        std::fs::write(&temp_path, xml).unwrap();

        let parser = AndroidXmlParser::new();
        let result = parser.parse_file(&temp_path).unwrap();

        assert_eq!(result.segments.len(), 3);
        assert_eq!(result.segments[0].source, "My App");
        assert_eq!(result.segments[1].source, "Hello, World!");
        assert_eq!(result.segments[2].source, "こんにちは");

        std::fs::remove_file(&temp_path).unwrap();
    }

    #[test]
    fn test_parse_string_array() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string-array name="planets">
        <item>Mercury</item>
        <item>Venus</item>
        <item>Earth</item>
    </string-array>
</resources>"#;

        let temp_dir = std::env::temp_dir();
        let temp_path = temp_dir.join("test_android_array.xml");
        std::fs::write(&temp_path, xml).unwrap();

        let parser = AndroidXmlParser::new();
        let result = parser.parse_file(&temp_path).unwrap();

        assert_eq!(result.segments.len(), 3);
        assert_eq!(result.segments[0].id, Some("planets[0]".to_string()));
        assert_eq!(result.segments[0].source, "Mercury");

        std::fs::remove_file(&temp_path).unwrap();
    }

    #[test]
    fn test_parse_plurals() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<resources>
    <plurals name="items_count">
        <item quantity="one">%d item</item>
        <item quantity="other">%d items</item>
    </plurals>
</resources>"#;

        let temp_dir = std::env::temp_dir();
        let temp_path = temp_dir.join("test_android_plurals.xml");
        std::fs::write(&temp_path, xml).unwrap();

        let parser = AndroidXmlParser::new();
        let result = parser.parse_file(&temp_path).unwrap();

        assert_eq!(result.segments.len(), 2);
        assert_eq!(result.segments[0].properties.get("quantity"), Some(&"one".to_string()));

        std::fs::remove_file(&temp_path).unwrap();
    }

    #[test]
    fn test_skip_non_translatable() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string name="app_name">My App</string>
    <string name="content_desc" translatable="false">image</string>
</resources>"#;

        let temp_dir = std::env::temp_dir();
        let temp_path = temp_dir.join("test_android_skip.xml");
        std::fs::write(&temp_path, xml).unwrap();

        let parser = AndroidXmlParser::new();
        let result = parser.parse_file(&temp_path).unwrap();

        assert_eq!(result.segments.len(), 1);
        assert_eq!(result.segments[0].source, "My App");

        std::fs::remove_file(&temp_path).unwrap();
    }

    #[test]
    fn inline_markup_stays_one_segment() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string name="tap">Tap <b>here</b> to continue</string>
</resources>"#;
        let parsed = AndroidXmlParser::new().parse_bytes(xml.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 1);
        assert_eq!(parsed.segments[0].source, "Tap <b>here</b> to continue");
    }

    #[test]
    fn noop_export_is_byte_identical() {
        let xml = "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<!-- license -->\r\n<resources xmlns:tools=\"http://schemas.android.com/tools\">\r\n    <string name=\"a\">Don\\'t <b>stop</b></string>\r\n    <string name=\"b\" translatable=\"false\" tools:ignore=\"MissingTranslation\">en only</string>\r\n    <string name=\"c\"><![CDATA[<i>html</i>]]></string>\r\n</resources>\r\n";
        let parsed = AndroidXmlParser::new().parse_bytes(xml.as_bytes()).unwrap();
        // 2 segments: "a" and the CDATA string — translatable=false is opaque
        assert_eq!(parsed.segments.len(), 2);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.xml");
        AndroidXmlParser::new().write_file(&path, &parsed).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), xml.as_bytes());
    }

    #[test]
    fn edit_splices_only_the_addressed_span() {
        let xml = "<?xml version=\"1.0\"?>\n<resources>\n    <string name=\"a\">Don't</string>\n    <string name=\"b\">Two</string>\n</resources>\n";
        let mut parsed = AndroidXmlParser::new().parse_bytes(xml.as_bytes()).unwrap();
        parsed.segments[0].target = "Ne <b>fais</b> pas".to_string();
        parsed.segments[0].target_present = true;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.xml");
        AndroidXmlParser::new().write_file(&path, &parsed).unwrap();
        let out = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            out,
            "<?xml version=\"1.0\"?>\n<resources>\n    <string name=\"a\">Ne <b>fais</b> pas</string>\n    <string name=\"b\">Two</string>\n</resources>\n"
        );
    }

    #[test]
    fn apostrophe_in_target_is_android_escaped() {
        let xml = "<?xml version=\"1.0\"?>\n<resources>\n    <string name=\"a\">One</string>\n</resources>\n";
        let mut parsed = AndroidXmlParser::new().parse_bytes(xml.as_bytes()).unwrap();
        parsed.segments[0].target = "L'ami".to_string();
        parsed.segments[0].target_present = true;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.xml");
        AndroidXmlParser::new().write_file(&path, &parsed).unwrap();
        let out = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
        assert!(out.contains(">L\\'ami<"));
    }

    #[test]
    fn export_without_template_errors() {
        let mut parsed = AndroidXmlParser::new()
            .parse_bytes(b"<resources><string name=\"a\">Hi</string></resources>")
            .unwrap();
        parsed.metadata.properties.clear();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.xml");
        assert!(AndroidXmlParser::new().write_file(&path, &parsed).is_err());
    }
}
