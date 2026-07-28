//! Android XML parser for strings.xml, arrays.xml, and plurals.xml
//!
//! Supports parsing and writing Android resource XML files used for localization.
//! Handles:
//! - <string name="key">value</string>
//! - <string-array name="key"><item>value</item></string-array>
//! - <plurals name="key"><item quantity="one">value</item></plurals>
//! - CDATA sections
//! - HTML formatting tags
//! - Escaped characters (\n, \', \", \@, \?)

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Write};
use std::path::Path;

use quick_xml::events::{BytesCData, BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};

use crate::models::FileFormat;
use super::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError, ParserResult};

/// Android XML parser for resource files
pub struct AndroidXmlParser;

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

    /// Escape text for Android XML
    fn escape_android(text: &str) -> String {
        // First, don't double-escape
        let text = text.replace("\\'", "'").replace("\\\"", "\"");
        
        // Now escape properly
        let mut result = String::with_capacity(text.len());
        let mut chars = text.chars().peekable();
        
        while let Some(c) = chars.next() {
            match c {
                '\'' => result.push_str("\\'"),
                '"' => result.push_str("\\\""),
                '\n' => result.push_str("\\n"),
                '\t' => result.push_str("\\t"),
                '@' => {
                    // Only escape @ at the beginning
                    if result.is_empty() {
                        result.push_str("\\@");
                    } else {
                        result.push('@');
                    }
                }
                '?' => {
                    // Only escape ? at the beginning
                    if result.is_empty() {
                        result.push_str("\\?");
                    } else {
                        result.push('?');
                    }
                }
                _ => result.push(c),
            }
        }
        
        result
    }

    /// Parse string content, handling CDATA and text nodes
    fn parse_string_content(reader: &mut Reader<BufReader<File>>, buf: &mut Vec<u8>) -> ParserResult<String> {
        let mut content = String::new();
        
        loop {
            match reader.read_event_into(buf) {
                Ok(Event::Text(e)) => {
                    let text = e.unescape().map_err(|e| ParserError::Xml(e.to_string()))?;
                    content.push_str(&Self::unescape_android(&text));
                }
                Ok(Event::CData(e)) => {
                    let text = String::from_utf8_lossy(&e);
                    content.push_str(&text);
                }
                Ok(Event::End(_)) => break,
                Ok(Event::Eof) => break,
                Ok(_) => {} // Skip other events like comments
                Err(e) => return Err(ParserError::Xml(e.to_string())),
            }
            buf.clear();
        }
        
        Ok(content.trim().to_string())
    }
}

impl Default for AndroidXmlParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for AndroidXmlParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        let mut xml_reader = Reader::from_reader(reader);
        xml_reader.config_mut().trim_text(false);

        let mut segments = Vec::new();
        let mut buf = Vec::new();
        let mut current_name: Option<String> = None;
        let mut current_translatable = true;
        let mut in_string = false;
        let mut in_string_array = false;
        let mut in_plurals = false;
        let mut array_index = 0;
        let mut plural_quantity: Option<String> = None;

        loop {
            match xml_reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) => {
                    let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    
                    match tag_name.as_str() {
                        "string" => {
                            in_string = true;
                            current_translatable = true;
                            
                            for attr in e.attributes().flatten() {
                                let key = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                                let value = String::from_utf8_lossy(&attr.value).to_string();
                                
                                match key.as_str() {
                                    "name" => current_name = Some(value),
                                    "translatable" => {
                                        current_translatable = value != "false";
                                    }
                                    _ => {}
                                }
                            }
                        }
                        "string-array" => {
                            in_string_array = true;
                            array_index = 0;
                            
                            for attr in e.attributes().flatten() {
                                let key = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                                let value = String::from_utf8_lossy(&attr.value).to_string();
                                
                                if key == "name" {
                                    current_name = Some(value);
                                }
                            }
                        }
                        "plurals" => {
                            in_plurals = true;
                            
                            for attr in e.attributes().flatten() {
                                let key = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                                let value = String::from_utf8_lossy(&attr.value).to_string();
                                
                                if key == "name" {
                                    current_name = Some(value);
                                }
                            }
                        }
                        "item" if in_string_array || in_plurals => {
                            // For plurals, get the quantity attribute
                            if in_plurals {
                                for attr in e.attributes().flatten() {
                                    let key = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                                    let value = String::from_utf8_lossy(&attr.value).to_string();
                                    
                                    if key == "quantity" {
                                        plural_quantity = Some(value);
                                    }
                                }
                            }
                            
                            // Parse item content
                            let content = Self::parse_string_content(&mut xml_reader, &mut buf)?;
                            
                            if !content.is_empty() {
                                let segment_id = if in_string_array {
                                    format!("{}[{}]", current_name.as_deref().unwrap_or(""), array_index)
                                } else if in_plurals {
                                    format!("{}:{}", current_name.as_deref().unwrap_or(""), plural_quantity.as_deref().unwrap_or("other"))
                                } else {
                                    String::new()
                                };
                                
                                let mut properties = HashMap::new();
                                if in_string_array {
                                    properties.insert("type".to_string(), "string-array".to_string());
                                    properties.insert("index".to_string(), array_index.to_string());
                                } else if in_plurals {
                                    properties.insert("type".to_string(), "plurals".to_string());
                                    if let Some(ref qty) = plural_quantity {
                                        properties.insert("quantity".to_string(), qty.clone());
                                    }
                                }
                                
                                segments.push(ParsedSegment {
                                    speaker: None,
                                    id: Some(segment_id),
                                    source: content,
                                    target: String::new(),
                                    state: None,
                                    notes: Vec::new(),
                                    context: current_name.clone(),
                                    max_length: None,
                                    properties,
                                });
                                
                                if in_string_array {
                                    array_index += 1;
                                }
                            }
                            
                            plural_quantity = None;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Text(ref e)) if in_string && current_translatable => {
                    let text = e.unescape().map_err(|e| ParserError::Xml(e.to_string()))?;
                    let content = Self::unescape_android(&text).trim().to_string();
                    
                    if !content.is_empty() {
                        let mut properties = HashMap::new();
                        properties.insert("type".to_string(), "string".to_string());
                        
                        segments.push(ParsedSegment {
                            speaker: None,
                            id: current_name.clone(),
                            source: content,
                            target: String::new(),
                            state: None,
                            notes: Vec::new(),
                            context: current_name.clone(),
                            max_length: None,
                            properties,
                        });
                    }
                }
                Ok(Event::CData(ref e)) if in_string && current_translatable => {
                    let content = String::from_utf8_lossy(&e).trim().to_string();
                    
                    if !content.is_empty() {
                        let mut properties = HashMap::new();
                        properties.insert("type".to_string(), "string".to_string());
                        properties.insert("cdata".to_string(), "true".to_string());
                        
                        segments.push(ParsedSegment {
                            speaker: None,
                            id: current_name.clone(),
                            source: content,
                            target: String::new(),
                            state: None,
                            notes: Vec::new(),
                            context: current_name.clone(),
                            max_length: None,
                            properties,
                        });
                    }
                }
                Ok(Event::End(ref e)) => {
                    let tag_name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    
                    match tag_name.as_str() {
                        "string" => {
                            in_string = false;
                            current_name = None;
                            current_translatable = true;
                        }
                        "string-array" => {
                            in_string_array = false;
                            current_name = None;
                            array_index = 0;
                        }
                        "plurals" => {
                            in_plurals = false;
                            current_name = None;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(ParserError::Xml(e.to_string())),
                _ => {}
            }
            buf.clear();
        }

        Ok(ParsedFile {
            segments,
            source_lang: None, // Android XML doesn't specify language in file
            target_lang: None,
            format: FileFormat::AndroidXml,
            metadata: FileMetadata {
                original_file: path.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()),
                tool: Some("HouseCat".to_string()),
                ..Default::default()
            },
        })
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        // Write to temp file and parse (quick_xml Reader::from_reader needs BufRead)
        let temp_dir = std::env::temp_dir();
        let temp_path = temp_dir.join(format!("housecat_android_{}.xml", uuid::Uuid::new_v4()));
        std::fs::write(&temp_path, data)?;
        let result = self.parse_file(&temp_path);
        let _ = std::fs::remove_file(&temp_path);
        result
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        let output = File::create(path)?;
        let mut writer = Writer::new_with_indent(output, b' ', 4);

        // Write XML declaration
        writer
            .write_event(Event::Decl(BytesDecl::new("1.0", Some("utf-8"), None)))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Write newline after declaration
        writer
            .get_mut()
            .write_all(b"\n")
            .map_err(|e| ParserError::Io(e))?;

        // Start resources element
        let resources_start = BytesStart::new("resources");
        writer
            .write_event(Event::Start(resources_start))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

        // Group segments by their base name (for arrays and plurals)
        let mut string_segments: Vec<&ParsedSegment> = Vec::new();
        let mut array_segments: HashMap<String, Vec<&ParsedSegment>> = HashMap::new();
        let mut plural_segments: HashMap<String, Vec<&ParsedSegment>> = HashMap::new();

        for segment in &file.segments {
            let seg_type = segment.properties.get("type").map(|s| s.as_str()).unwrap_or("string");
            
            match seg_type {
                "string-array" => {
                    let base_name = segment.context.clone().unwrap_or_default();
                    array_segments.entry(base_name).or_default().push(segment);
                }
                "plurals" => {
                    let base_name = segment.context.clone().unwrap_or_default();
                    plural_segments.entry(base_name).or_default().push(segment);
                }
                _ => {
                    string_segments.push(segment);
                }
            }
        }

        // Write string elements
        for segment in string_segments {
            let name = segment.id.clone().unwrap_or_else(|| segment.context.clone().unwrap_or_default());
            let text = if segment.target.is_empty() {
                &segment.source
            } else {
                &segment.target
            };

            let mut string_start = BytesStart::new("string");
            string_start.push_attribute(("name", name.as_str()));
            
            writer
                .write_event(Event::Start(string_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Check if we need CDATA
            let use_cdata = segment.properties.get("cdata").map(|v| v == "true").unwrap_or(false)
                || text.contains('<') || text.contains('>');

            if use_cdata {
                writer
                    .write_event(Event::CData(BytesCData::new(text)))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
            } else {
                let escaped = Self::escape_android(text);
                writer
                    .write_event(Event::Text(BytesText::new(&escaped)))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
            }

            writer
                .write_event(Event::End(BytesEnd::new("string")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
        }

        // Write string-array elements
        for (name, items) in array_segments {
            let mut array_start = BytesStart::new("string-array");
            array_start.push_attribute(("name", name.as_str()));
            
            writer
                .write_event(Event::Start(array_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Sort by index
            let mut sorted_items: Vec<_> = items.iter().collect();
            sorted_items.sort_by_key(|s| {
                s.properties.get("index")
                    .and_then(|i| i.parse::<usize>().ok())
                    .unwrap_or(0)
            });

            for segment in sorted_items {
                let text = if segment.target.is_empty() {
                    &segment.source
                } else {
                    &segment.target
                };

                writer
                    .write_event(Event::Start(BytesStart::new("item")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;

                let escaped = Self::escape_android(text);
                writer
                    .write_event(Event::Text(BytesText::new(&escaped)))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;

                writer
                    .write_event(Event::End(BytesEnd::new("item")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
            }

            writer
                .write_event(Event::End(BytesEnd::new("string-array")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
        }

        // Write plurals elements
        for (name, items) in plural_segments {
            let mut plurals_start = BytesStart::new("plurals");
            plurals_start.push_attribute(("name", name.as_str()));
            
            writer
                .write_event(Event::Start(plurals_start))
                .map_err(|e| ParserError::Xml(e.to_string()))?;

            // Define quantity order for consistent output
            let quantity_order = ["zero", "one", "two", "few", "many", "other"];
            let mut sorted_items: Vec<_> = items.iter().collect();
            sorted_items.sort_by_key(|s| {
                let qty = s.properties.get("quantity").map(|s| s.as_str()).unwrap_or("other");
                quantity_order.iter().position(|&q| q == qty).unwrap_or(99)
            });

            for segment in sorted_items {
                let text = if segment.target.is_empty() {
                    &segment.source
                } else {
                    &segment.target
                };
                let quantity = segment.properties.get("quantity").map(|s| s.as_str()).unwrap_or("other");

                let mut item_start = BytesStart::new("item");
                item_start.push_attribute(("quantity", quantity));
                
                writer
                    .write_event(Event::Start(item_start))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;

                let escaped = Self::escape_android(text);
                writer
                    .write_event(Event::Text(BytesText::new(&escaped)))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;

                writer
                    .write_event(Event::End(BytesEnd::new("item")))
                    .map_err(|e| ParserError::Xml(e.to_string()))?;
            }

            writer
                .write_event(Event::End(BytesEnd::new("plurals")))
                .map_err(|e| ParserError::Xml(e.to_string()))?;
        }

        // End resources element
        writer
            .write_event(Event::End(BytesEnd::new("resources")))
            .map_err(|e| ParserError::Xml(e.to_string()))?;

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
        let escaped = AndroidXmlParser::escape_android(original);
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
}
