//! RESX (.NET Resource) parser
//! 
//! Parses .resx files used in .NET localization.
//! RESX is an XML-based format for storing localized string resources.

use std::path::Path;
use std::fs::File;

use quick_xml::events::{Event, BytesEnd, BytesStart, BytesText};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

use crate::models::FileFormat;
use super::{
    source_metadata, BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserResult,
    ParserError,
};

#[path = "resx_preserved.rs"]
mod preserved;

/// RESX parser for .NET resource files
pub struct ResxParser;

impl ResxParser {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ResxParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for ResxParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let content = String::from_utf8_lossy(data);
        let mut reader = Reader::from_str(&content);
        reader.config_mut().trim_text(false);
        
        let mut segments = Vec::new();
        let mut buf = Vec::new();
        
        // Current data element state
        let mut in_data = false;
        let mut current_name: Option<String> = None;
        let mut current_value: Option<String> = None;
        let mut current_comment: Option<String> = None;
        let mut current_type: Option<String> = None;
        let mut current_mimetype: Option<String> = None;
        let mut in_value = false;
        let mut in_comment = false;
        
        // Metadata
        let metadata = FileMetadata::default();
        
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    match e.name().as_ref() {
                        b"data" => {
                            in_data = true;
                            current_name = None;
                            current_value = None;
                            current_comment = None;
                            current_type = None;
                            current_mimetype = None;
                            
                            // Extract attributes
                            for attr in e.attributes().flatten() {
                                match attr.key.as_ref() {
                                    b"name" => {
                                        current_name = Some(
                                            String::from_utf8_lossy(&attr.value).to_string()
                                        );
                                    }
                                    b"type" => {
                                        current_type = Some(
                                            String::from_utf8_lossy(&attr.value).to_string()
                                        );
                                    }
                                    b"mimetype" => {
                                        current_mimetype = Some(
                                            String::from_utf8_lossy(&attr.value).to_string()
                                        );
                                    }
                                    _ => {}
                                }
                            }
                        }
                        b"value" if in_data => {
                            in_value = true;
                        }
                        b"comment" if in_data => {
                            in_comment = true;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) => {
                    if in_value {
                        let text = e.unescape()
                            .map(|s| s.to_string())
                            .unwrap_or_default();
                        current_value = Some(
                            current_value.map(|v| v + &text).unwrap_or(text)
                        );
                    } else if in_comment {
                        let text = e.unescape()
                            .map(|s| s.to_string())
                            .unwrap_or_default();
                        current_comment = Some(
                            current_comment.map(|v| v + &text).unwrap_or(text)
                        );
                    }
                }
                Ok(Event::CData(ref e)) => {
                    if in_value {
                        let text = String::from_utf8_lossy(e.as_ref()).to_string();
                        current_value = Some(
                            current_value.map(|v| v + &text).unwrap_or(text)
                        );
                    }
                }
                Ok(Event::End(ref e)) => {
                    match e.name().as_ref() {
                        b"data" => {
                            // Skip non-string resources (images, icons, etc.)
                            let is_string = current_type.is_none() 
                                && current_mimetype.is_none();
                            
                            if in_data && is_string {
                                if let Some(name) = current_name.take() {
                                    let value = current_value.take().unwrap_or_default();
                                    
                                    // Skip empty values (likely template entries)
                                    if !value.trim().is_empty() {
                                        let properties = std::collections::HashMap::new();
                                        
                                        segments.push(ParsedSegment {
                                            id: Some(name.clone()),
                                            source: value,
                                            target: String::new(),
                                            target_present: false,
                                            state: None,
                                            notes: current_comment.take()
                                                .map(|c| vec![c])
                                                .unwrap_or_default(),
                                            context: Some(name),
                                            max_length: None,
                                            speaker: None,
                                            properties,
                                        });
                                    }
                                }
                            }
                            
                            in_data = false;
                            current_name = None;
                            current_value = None;
                            current_comment = None;
                            current_type = None;
                            current_mimetype = None;
                        }
                        b"value" => {
                            in_value = false;
                        }
                        b"comment" => {
                            in_comment = false;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => {
                    return Err(ParserError::Xml(format!("Error at position {}: {:?}", reader.buffer_position(), e)));
                }
                _ => {}
            }
            buf.clear();
        }

        Ok(ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Resx,
            metadata: source_metadata(&content, metadata),
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        // An import-time template means the export rewrites translated
        // <value> text in place and every other byte survives verbatim.
        if let Some(template) = file
            .metadata
            .properties
            .get(super::SOURCE_TEMPLATE_KEY)
            .filter(|template| !template.is_empty())
        {
            if preserved::is_resx_document(template) {
                return preserved::write_file(path, file, template);
            }
        }
        let output_file = File::create(path)?;
        let mut writer = Writer::new_with_indent(output_file, b' ', 2);
        
        // XML declaration
        writer.write_event(Event::Decl(quick_xml::events::BytesDecl::new("1.0", Some("utf-8"), None)))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        
        // Root element
        let root = BytesStart::new("root");
        writer.write_event(Event::Start(root.clone()))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        
        // Write RESX schema references (standard header)
        write_resx_header(&mut writer)?;
        
        // Write data elements
        for segment in &file.segments {
            let name = segment.id.as_ref()
                .or(segment.context.as_ref())
                .map(|s| s.as_str())
                .unwrap_or("unnamed");
            
            // <data name="...">
            let mut data = BytesStart::new("data");
            data.push_attribute(("name", name));
            data.push_attribute(("xml:space", "preserve"));
            writer.write_event(Event::Start(data))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            // <value>...</value>
            writer.write_event(Event::Start(BytesStart::new("value")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            let value = segment.export_text();
            writer.write_event(Event::Text(BytesText::new(value)))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            writer.write_event(Event::End(BytesEnd::new("value")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
            
            // <comment>...</comment> if present
            if let Some(note) = segment.notes.first() {
                writer.write_event(Event::Start(BytesStart::new("comment")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
                writer.write_event(Event::Text(BytesText::new(note)))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
                writer.write_event(Event::End(BytesEnd::new("comment")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
            }
            
            // </data>
            writer.write_event(Event::End(BytesEnd::new("data")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
        }
        
        // </root>
        writer.write_event(Event::End(BytesEnd::new("root")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["resx", "resw"]
    }
}

/// Write standard RESX header elements
fn write_resx_header(writer: &mut Writer<File>) -> ParserResult<()> {
    // Write resheader elements for schema compatibility
    let headers = [
        ("resmimetype", "text/microsoft-resx"),
        ("version", "2.0"),
        ("reader", "System.Resources.ResXResourceReader, System.Windows.Forms"),
        ("writer", "System.Resources.ResXResourceWriter, System.Windows.Forms"),
    ];
    
    for (name, value) in headers {
        let mut elem = BytesStart::new("resheader");
        elem.push_attribute(("name", name));
        writer.write_event(Event::Start(elem))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        
        writer.write_event(Event::Start(BytesStart::new("value")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        writer.write_event(Event::Text(BytesText::new(value)))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        writer.write_event(Event::End(BytesEnd::new("value")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
        
        writer.write_event(Event::End(BytesEnd::new("resheader")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;
    }
    
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESX_SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<root>
  <resheader name="resmimetype">
    <value>text/microsoft-resx</value>
  </resheader>
  <resheader name="version">
    <value>2.0</value>
  </resheader>
  <data name="HelloWorld" xml:space="preserve">
    <value>Hello, World!</value>
    <comment>Greeting message</comment>
  </data>
  <data name="ButtonOK" xml:space="preserve">
    <value>OK</value>
  </data>
  <data name="ButtonCancel" xml:space="preserve">
    <value>Cancel</value>
  </data>
</root>"#;

    #[test]
    fn test_parse_resx() {
        let parser = ResxParser::new();
        let result = parser.parse_bytes(RESX_SAMPLE.as_bytes()).unwrap();
        
        assert_eq!(result.segments.len(), 3);
        
        let hello = &result.segments[0];
        assert_eq!(hello.source, "Hello, World!");
        assert_eq!(hello.context.as_deref(), Some("HelloWorld"));
        assert_eq!(hello.notes.first().map(|s| s.as_str()), Some("Greeting message"));
        
        let ok = &result.segments[1];
        assert_eq!(ok.source, "OK");
        assert_eq!(ok.context.as_deref(), Some("ButtonOK"));
    }

    #[test]
    fn test_resx_noop_roundtrip_is_byte_identical() {
        let parser = ResxParser::new();
        let parsed = parser.parse_bytes(RESX_SAMPLE.as_bytes()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("out.xml");
        parser.write_file(tmp.as_path(), &parsed).unwrap();
        assert_eq!(std::fs::read(tmp.as_path()).unwrap(), RESX_SAMPLE.as_bytes());
    }

    #[test]
    fn test_resx_edit_only_replaces_that_value() {
        let parser = ResxParser::new();
        let mut parsed = parser.parse_bytes(RESX_SAMPLE.as_bytes()).unwrap();
        parsed.segments[0].target = "Bonjour le monde".to_string();
        parsed.segments[0].target_present = true;
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("out.xml");
        parser.write_file(tmp.as_path(), &parsed).unwrap();
        let output = String::from_utf8(std::fs::read(tmp.as_path()).unwrap()).unwrap();
        assert!(output.contains("<value>Bonjour le monde</value>"));
        assert!(output.contains("<comment>Greeting message</comment>"));
        assert!(output.contains("<value>OK</value>"));
    }
}
