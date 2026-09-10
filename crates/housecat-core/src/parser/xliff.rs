//! XLIFF 1.2 and 2.0 parser

use std::path::Path;
use std::fs::File;

use quick_xml::events::{Event, BytesStart, BytesEnd, BytesText};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

use crate::models::FileFormat;
use super::{
    BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError, ParserResult,
    SOURCE_LANGUAGE_KEY, TARGET_LANGUAGE_KEY,
};

/// Record the language pair a document declared into the file-level property
/// map, so the import adapters persist it and the database projection can
/// hand it back to the writer. XLIFF 1.2 requires `source-language` on
/// `<file>`; without this the pair was read, shown to the caller and dropped.
fn persist_language_pair(
    metadata: &mut FileMetadata,
    source_lang: Option<&String>,
    target_lang: Option<&String>,
) {
    if let Some(lang) = source_lang {
        metadata.properties.insert(SOURCE_LANGUAGE_KEY.to_string(), lang.clone());
    }
    if let Some(lang) = target_lang {
        metadata.properties.insert(TARGET_LANGUAGE_KEY.to_string(), lang.clone());
    }
}

/// XLIFF parser supporting both 1.2 and 2.0
pub struct XliffParser {
    /// Preserve inline tags
    pub preserve_tags: bool,
}

impl Default for XliffParser {
    fn default() -> Self {
        Self { preserve_tags: true }
    }
}

impl XliffParser {
    pub fn new() -> Self {
        Self::default()
    }

    fn parse_xliff_1_2(&self, reader: &mut Reader<&[u8]>) -> ParserResult<ParsedFile> {
        let mut segments = Vec::new();
        let mut source_lang = None;
        let mut target_lang = None;
        let mut metadata = FileMetadata::default();
        
        let mut buf = Vec::new();
        let mut current_segment: Option<ParsedSegment> = None;
        let mut in_source = false;
        let mut in_target = false;
        let mut in_note = false;
        let mut current_text = String::new();

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    match e.name().as_ref() {
                        b"file" => {
                            // Extract source-language and target-language
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"source-language" => {
                                        source_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"target-language" => {
                                        target_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"original" => {
                                        metadata.original_file = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }
                        }
                        b"trans-unit" => {
                            let mut id = None;
                            let mut resname = None;
                            let mut max_width = None;
                            
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"id" => {
                                        id = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"resname" => {
                                        resname = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"maxwidth" => {
                                        max_width = String::from_utf8_lossy(&attr.value).parse().ok();
                                    }
                                    _ => {}
                                }
                            }
                            
                            current_segment = Some(ParsedSegment {
                                id,
                                source: String::new(),
                                target: String::new(),
                                target_present: false,
                                state: None,
                                notes: Vec::new(),
                                context: resname,
                                max_length: max_width,
                                speaker: None,
                                properties: std::collections::HashMap::new(),
                            });
                        }
                        b"source" => {
                            in_source = true;
                            current_text.clear();
                        }
                        b"target" => {
                            in_target = true;
                            current_text.clear();
                            
                            // Get state attribute
                            if let Some(ref mut seg) = current_segment {
                                for attr in e.attributes().flatten() {
                                    if attr.key.as_ref() == b"state" {
                                        seg.state = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                }
                            }
                        }
                        b"note" => {
                            in_note = true;
                            current_text.clear();
                        }
                        // Handle inline tags
                        b"g" | b"x" | b"bx" | b"ex" | b"bpt" | b"ept" | b"ph" | b"it" | b"mrk"
                            if self.preserve_tags && (in_source || in_target) => {
                                // Reconstruct tag
                                current_text.push('<');
                                current_text.push_str(&String::from_utf8_lossy(e.name().as_ref()));
                                for attr in e.attributes().flatten() {
                                    current_text.push(' ');
                                    current_text.push_str(&String::from_utf8_lossy(attr.key.as_ref()));
                                    current_text.push_str("=\"");
                                    current_text.push_str(&String::from_utf8_lossy(&attr.value));
                                    current_text.push('"');
                                }
                                current_text.push('>');
                            }
                        _ => {}
                    }
                }
                Ok(Event::End(ref e)) => {
                    match e.name().as_ref() {
                        b"trans-unit" => {
                            if let Some(mut seg) = current_segment.take() {
                                if !seg.source.is_empty() {
                                    // Import lift: `<target/>`, `<target></target>`
                                    // and a missing target are all absent; the
                                    // `state` attribute stays metadata.
                                    seg.target_present = !seg.target.is_empty();
                                    segments.push(seg);
                                }
                            }
                        }
                        b"source" => {
                            if let Some(ref mut seg) = current_segment {
                                seg.source = current_text.clone();
                            }
                            in_source = false;
                        }
                        b"target" => {
                            if let Some(ref mut seg) = current_segment {
                                seg.target = current_text.clone();
                            }
                            in_target = false;
                        }
                        b"note" => {
                            if let Some(ref mut seg) = current_segment {
                                if !current_text.is_empty() {
                                    seg.notes.push(current_text.clone());
                                }
                            }
                            in_note = false;
                        }
                        b"g" | b"x" | b"bx" | b"ex" | b"bpt" | b"ept" | b"ph" | b"it" | b"mrk"
                            if self.preserve_tags && (in_source || in_target) => {
                                current_text.push_str("</");
                                current_text.push_str(&String::from_utf8_lossy(e.name().as_ref()));
                                current_text.push('>');
                            }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_source || in_target || in_note {
                        current_text.push_str(&e.unescape().unwrap_or_default());
                    }
                }
                Ok(Event::Empty(ref e)) => {
                    // Self-closing tags like <x/>
                    if self.preserve_tags && (in_source || in_target) {
                        match e.name().as_ref() {
                            b"x" | b"bx" | b"ex" | b"ph" => {
                                current_text.push('<');
                                current_text.push_str(&String::from_utf8_lossy(e.name().as_ref()));
                                for attr in e.attributes().flatten() {
                                    current_text.push(' ');
                                    current_text.push_str(&String::from_utf8_lossy(attr.key.as_ref()));
                                    current_text.push_str("=\"");
                                    current_text.push_str(&String::from_utf8_lossy(&attr.value));
                                    current_text.push('"');
                                }
                                current_text.push_str("/>");
                            }
                            _ => {}
                        }
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ParserError::Xml(format!("Error at position {}: {:?}", reader.buffer_position(), e))),
                _ => {}
            }
            buf.clear();
        }

        persist_language_pair(&mut metadata, source_lang.as_ref(), target_lang.as_ref());
        Ok(ParsedFile {
            segments,
            source_lang,
            target_lang,
            format: FileFormat::Xliff,
            metadata,
        })
    }

    fn parse_xliff_2_0(&self, reader: &mut Reader<&[u8]>) -> ParserResult<ParsedFile> {
        let mut segments = Vec::new();
        let mut source_lang = None;
        let mut target_lang = None;
        let mut metadata = FileMetadata::default();
        
        let mut buf = Vec::new();
        let mut current_segment: Option<ParsedSegment> = None;
        let mut current_unit_id: Option<String> = None;
        let mut in_source = false;
        let mut in_target = false;
        let mut current_text = String::new();

        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    match e.name().as_ref() {
                        b"xliff" => {
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"srcLang" => {
                                        source_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    b"trgLang" => {
                                        target_lang = Some(String::from_utf8_lossy(&attr.value).to_string());
                                    }
                                    _ => {}
                                }
                            }
                        }
                        b"unit" => {
                            // Store the unit ID for use in child segments
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"id" {
                                    current_unit_id = Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                            }
                        }
                        b"segment" => {
                            // Get segment ID, falling back to unit ID
                            let mut segment_id = current_unit_id.clone();
                            for attr in e.attributes().flatten() {
                                if attr.key.as_ref() == b"id" {
                                    segment_id = Some(String::from_utf8_lossy(&attr.value).to_string());
                                }
                            }

                            if current_segment.is_none() {
                                current_segment = Some(ParsedSegment {
                                    id: segment_id,
                                    source: String::new(),
                                    target: String::new(),
                                    target_present: false,
                                    state: None,
                                    notes: Vec::new(),
                                    context: None,
                                    max_length: None,
                                    speaker: None,
                                    properties: std::collections::HashMap::new(),
                                });
                            }
                        }
                        b"source" => {
                            in_source = true;
                            current_text.clear();
                        }
                        b"target" => {
                            in_target = true;
                            current_text.clear();
                        }
                        _ => {}
                    }
                }
                Ok(Event::End(ref e)) => {
                    match e.name().as_ref() {
                        b"unit" => {
                            current_unit_id = None;
                        }
                        b"segment" => {
                            if let Some(mut seg) = current_segment.take() {
                                if !seg.source.is_empty() {
                                    // Import lift, as for 1.2.
                                    seg.target_present = !seg.target.is_empty();
                                    segments.push(seg);
                                }
                            }
                        }
                        b"source" => {
                            if let Some(ref mut seg) = current_segment {
                                seg.source = current_text.clone();
                            }
                            in_source = false;
                        }
                        b"target" => {
                            if let Some(ref mut seg) = current_segment {
                                seg.target = current_text.clone();
                            }
                            in_target = false;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_source || in_target {
                        current_text.push_str(&e.unescape().unwrap_or_default());
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ParserError::Xml(format!("XML error: {e:?}"))),
                _ => {}
            }
            buf.clear();
        }

        persist_language_pair(&mut metadata, source_lang.as_ref(), target_lang.as_ref());
        Ok(ParsedFile {
            segments,
            source_lang,
            target_lang,
            format: FileFormat::Xliff2,
            metadata,
        })
    }
}

impl BilingualParser for XliffParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let content = String::from_utf8_lossy(data);
        let mut reader = Reader::from_str(&content);
        reader.config_mut().trim_text(false);

        // Detect XLIFF version
        let is_xliff_2 = content.contains("urn:oasis:names:tc:xliff:document:2");
        
        if is_xliff_2 {
            self.parse_xliff_2_0(&mut reader)
        } else {
            self.parse_xliff_1_2(&mut reader)
        }
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        // XLIFF 1.2 makes `source-language` required on `<file>`. Emitting the
        // document without it produces a deliverable a client's tool is
        // entitled to refuse, and silence is the defect: fail by name, before
        // anything is created, so no invalid artifact is left behind.
        let source_lang = file.source_lang.as_deref().filter(|lang| !lang.is_empty()).ok_or_else(|| {
            ParserError::InvalidFormat(
                "XLIFF export requires a source language: XLIFF 1.2 makes source-language a \
                 required attribute of <file>. The file declared none at import and the \
                 project has none to fall back on."
                    .to_string(),
            )
        })?;

        let mut output = File::create(path)?;
        let mut writer = Writer::new_with_indent(&mut output, b' ', 2);

        // Write XLIFF 1.2
        writer.write_event(Event::Decl(quick_xml::events::BytesDecl::new("1.0", Some("UTF-8"), None)))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Start xliff element
        let mut xliff_start = BytesStart::new("xliff");
        xliff_start.push_attribute(("version", "1.2"));
        xliff_start.push_attribute(("xmlns", "urn:oasis:names:tc:xliff:document:1.2"));
        writer.write_event(Event::Start(xliff_start))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // File element
        let mut file_start = BytesStart::new("file");
        file_start.push_attribute(("source-language", source_lang));
        if let Some(ref lang) = file.target_lang {
            file_start.push_attribute(("target-language", lang.as_str()));
        }
        file_start.push_attribute(("datatype", "plaintext"));
        file_start.push_attribute(("original", file.metadata.original_file.as_deref().unwrap_or("unknown")));
        writer.write_event(Event::Start(file_start))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Body
        writer.write_event(Event::Start(BytesStart::new("body")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Trans-units
        for (i, seg) in file.segments.iter().enumerate() {
            let mut tu_start = BytesStart::new("trans-unit");
            let id = seg.id.clone().unwrap_or_else(|| format!("{}", i + 1));
            tu_start.push_attribute(("id", id.as_str()));
            if let Some(ref ctx) = seg.context {
                tu_start.push_attribute(("resname", ctx.as_str()));
            }
            writer.write_event(Event::Start(tu_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Source
            writer.write_event(Event::Start(BytesStart::new("source")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::Text(BytesText::new(&seg.source)))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::End(BytesEnd::new("source")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Target
            let mut target_start = BytesStart::new("target");
            if let Some(ref state) = seg.state {
                target_start.push_attribute(("state", state.as_str()));
            }
            writer.write_event(Event::Start(target_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::Text(BytesText::new(&seg.target)))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            writer.write_event(Event::End(BytesEnd::new("target")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Notes
            for note in &seg.notes {
                writer.write_event(Event::Start(BytesStart::new("note")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
                writer.write_event(Event::Text(BytesText::new(note)))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
                writer.write_event(Event::End(BytesEnd::new("note")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
            }

            writer.write_event(Event::End(BytesEnd::new("trans-unit")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
        }

        // Close elements
        writer.write_event(Event::End(BytesEnd::new("body")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        writer.write_event(Event::End(BytesEnd::new("file")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        writer.write_event(Event::End(BytesEnd::new("xliff")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["xlf", "xliff"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XLIFF_12_SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="ja" datatype="plaintext" original="test.txt">
    <body>
      <trans-unit id="1">
        <source>Hello World</source>
        <target>こんにちは世界</target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    #[test]
    fn test_parse_xliff_12() {
        let parser = XliffParser::new();
        let result = parser.parse_bytes(XLIFF_12_SAMPLE.as_bytes()).unwrap();
        
        assert_eq!(result.source_lang, Some("en".to_string()));
        assert_eq!(result.target_lang, Some("ja".to_string()));
        assert_eq!(result.segments.len(), 1);
        assert_eq!(result.segments[0].source, "Hello World");
        assert_eq!(result.segments[0].target, "こんにちは世界");
    }
}
