//! JSON i18n parser (various formats)

use std::path::Path;
use std::fs::File;
use std::io::Write;

use serde_json::{Value, Map};

use crate::models::FileFormat;
use super::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserResult};

/// JSON i18n parser supporting multiple formats
pub struct JsonI18nParser {
    /// Format variant
    pub format: JsonI18nFormat,
}

/// Supported JSON i18n formats
#[derive(Debug, Clone, Copy, Default)]
pub enum JsonI18nFormat {
    /// Simple key-value: {"key": "value"}
    #[default]
    Simple,
    /// Nested: {"section": {"key": "value"}}
    Nested,
    /// i18next format: {"key": "value", "key_plural": "values"}
    I18next,
    /// Chrome extension format: {"key": {"message": "value"}}
    ChromeExtension,
}

impl JsonI18nParser {
    pub fn new() -> Self {
        Self {
            format: JsonI18nFormat::Simple,
        }
    }

    pub fn with_format(format: JsonI18nFormat) -> Self {
        Self { format }
    }

    fn flatten_json(value: &Value, prefix: &str) -> Vec<(String, String)> {
        let mut result = Vec::new();

        match value {
            Value::Object(map) => {
                for (key, val) in map {
                    let new_key = if prefix.is_empty() {
                        key.clone()
                    } else {
                        format!("{prefix}.{key}")
                    };

                    match val {
                        Value::String(s) => {
                            result.push((new_key, s.clone()));
                        }
                        Value::Object(inner) => {
                            // Check for Chrome extension format
                            if inner.contains_key("message") {
                                if let Some(Value::String(msg)) = inner.get("message") {
                                    result.push((new_key, msg.clone()));
                                }
                            } else {
                                result.extend(Self::flatten_json(val, &new_key));
                            }
                        }
                        _ => {
                            // Convert other types to string
                            result.push((new_key, val.to_string()));
                        }
                    }
                }
            }
            Value::String(s) => {
                result.push((prefix.to_string(), s.clone()));
            }
            _ => {}
        }

        result
    }
}

impl Default for JsonI18nParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for JsonI18nParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let content = std::str::from_utf8(data).map_err(|error| {
            super::ParserError::Encoding(format!("invalid_utf8: {error}"))
        })?;
        let value: Value = serde_json::from_str(content)?;

        let pairs = Self::flatten_json(&value, "");

        let segments: Vec<ParsedSegment> = pairs
            .into_iter()
            .map(|(key, text)| ParsedSegment {
                id: Some(key.clone()),
                source: text,
                target: String::new(),
                state: None,
                notes: Vec::new(),
                context: Some(key),
                max_length: None,
                speaker: None,
                properties: std::collections::HashMap::new(),
            })
            .collect();

        Ok(ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Json,
            metadata: FileMetadata::default(),
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        let mut root = Value::Object(Map::new());

        for segment in &file.segments {
            let key = segment.id.clone().unwrap_or_else(|| segment.context.clone().unwrap_or_default());
            let text = if segment.target.is_empty() {
                segment.source.clone()
            } else {
                segment.target.clone()
            };

            // Handle nested keys using JSON pointer-style insertion
            let parts: Vec<&str> = key.split('.').collect();
            Self::insert_nested(&mut root, &parts, text);
        }

        let json = serde_json::to_string_pretty(&root)?;
        let mut output = File::create(path)?;
        output.write_all(json.as_bytes())?;

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["json"]
    }
}

impl JsonI18nParser {
    /// Helper to insert a value at a nested path
    fn insert_nested(root: &mut Value, parts: &[&str], value: String) {
        if parts.is_empty() {
            return;
        }

        if parts.len() == 1 {
            if let Value::Object(map) = root {
                map.insert(parts[0].to_string(), Value::String(value));
            }
            return;
        }

        // Navigate/create nested structure
        let mut current = root;
        for (i, part) in parts.iter().enumerate() {
            if i == parts.len() - 1 {
                // Last part - insert the value
                if let Value::Object(map) = current {
                    map.insert(part.to_string(), Value::String(value));
                }
                return;
            } else {
                // Intermediate part - ensure object exists
                if let Value::Object(map) = current {
                    if !map.contains_key(*part) {
                        map.insert(part.to_string(), Value::Object(Map::new()));
                    }
                    current = map.get_mut(*part).unwrap();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_utf8_is_rejected_before_json_projection() {
        let input = b"{\"message\":\"bad\xfftext\"}";
        let error = JsonI18nParser::new().parse_bytes(input).unwrap_err();
        assert!(matches!(error, super::super::ParserError::Encoding(_)));
        assert!(error.to_string().contains("invalid_utf8"));
    }

    #[test]
    fn valid_replacement_character_and_multilingual_text_are_retained() {
        let input = "{\"message\":\"猫 🐈 café �\"}";
        let parsed = JsonI18nParser::new().parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments[0].source, "猫 🐈 café �");
    }

    #[test]
    fn test_simple_json() {
        let json = r#"{"hello": "Hello", "world": "World"}"#;
        let parser = JsonI18nParser::new();
        let result = parser.parse_bytes(json.as_bytes()).unwrap();
        
        assert_eq!(result.segments.len(), 2);
    }

    #[test]
    fn test_nested_json() {
        let json = r#"{"messages": {"hello": "Hello", "world": "World"}}"#;
        let parser = JsonI18nParser::new();
        let result = parser.parse_bytes(json.as_bytes()).unwrap();
        
        assert_eq!(result.segments.len(), 2);
        assert!(result.segments.iter().any(|s| s.id.as_deref() == Some("messages.hello")));
    }

    #[test]
    fn test_chrome_extension_format() {
        let json = r#"{"hello": {"message": "Hello World"}}"#;
        let parser = JsonI18nParser::new();
        let result = parser.parse_bytes(json.as_bytes()).unwrap();
        
        assert_eq!(result.segments.len(), 1);
        assert_eq!(result.segments[0].source, "Hello World");
    }
}
