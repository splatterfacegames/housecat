//! JSON i18n parser (various formats)

use std::collections::HashSet;
use std::fmt;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use serde::de::{DeserializeSeed, Error as _, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

use super::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserResult};
use crate::models::FileFormat;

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

struct StrictJsonSeed;

impl<'de> DeserializeSeed<'de> for StrictJsonSeed {
    type Value = ();

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(StrictJsonVisitor)
    }
}

struct StrictJsonVisitor;

impl<'de> Visitor<'de> for StrictJsonVisitor {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a valid JSON value")
    }

    fn visit_bool<E>(self, _value: bool) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_i64<E>(self, _value: i64) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_u64<E>(self, _value: u64) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_f64<E>(self, _value: f64) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_str<E>(self, _value: &str) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_string<E>(self, _value: String) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(())
    }

    fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(self)
    }

    fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        while sequence.next_element_seed(StrictJsonSeed)?.is_some() {}
        Ok(())
    }

    fn visit_map<A>(self, mut object: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut decoded_keys = HashSet::new();
        while let Some(key) = object.next_key::<String>()? {
            if !decoded_keys.insert(key) {
                return Err(A::Error::custom("duplicate_decoded_key"));
            }
            object.next_value_seed(StrictJsonSeed)?;
        }
        Ok(())
    }
}

fn reject_duplicate_decoded_keys(content: &str) -> Result<(), serde_json::Error> {
    let mut deserializer = serde_json::Deserializer::from_str(content);
    StrictJsonSeed.deserialize(&mut deserializer)?;
    deserializer.end()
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
        let content = std::str::from_utf8(data)
            .map_err(|error| super::ParserError::Encoding(format!("invalid_utf8: {error}")))?;
        reject_duplicate_decoded_keys(content)?;
        let value: Value = serde_json::from_str(content)?;
        // The current segment identity and writer only represent object roots.
        // Reject other roots rather than exporting an empty/restructured object.
        // Root support must be added with the preserved-document writer.
        if !value.is_object() {
            return Err(super::ParserError::Unsupported(
                "unsupported_root_json_shape: expected an object root".to_owned(),
            ));
        }

        let pairs = Self::flatten_json(&value, "");

        let segments: Vec<ParsedSegment> = pairs
            .into_iter()
            .map(|(key, text)| ParsedSegment {
                id: Some(key.clone()),
                source: text,
                target: String::new(),
                target_present: false,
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
            let key = segment
                .id
                .clone()
                .unwrap_or_else(|| segment.context.clone().unwrap_or_default());
            // Presence decides: present-empty writes "", absent writes the source.
            let text = segment.export_text().to_string();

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

    fn assert_duplicate_key_rejected(input: &[u8]) {
        let error = JsonI18nParser::new().parse_bytes(input).unwrap_err();
        assert!(matches!(error, super::super::ParserError::Json(_)));
        assert!(error.to_string().contains("duplicate_decoded_key"));
    }

    #[test]
    fn repeated_top_level_decoded_key_is_rejected() {
        assert_duplicate_key_rejected(br#"{"same":"first","same":"last"}"#);
    }

    #[test]
    fn unrepresentable_root_shapes_fail_before_projection() {
        for input in [
            "[\"first\",\"second\"]", "\"root string\"", "null", "true", "42", "3.5",
        ] {
            let error = JsonI18nParser::new().parse_bytes(input.as_bytes()).unwrap_err();
            assert!(matches!(error, super::super::ParserError::Unsupported(_)), "{input}: {error}");
            assert!(error.to_string().contains("unsupported_root_json_shape"));
        }
        assert!(JsonI18nParser::new().parse_bytes(b"{}").unwrap().segments.is_empty());
    }

    #[test]
    fn escaped_duplicate_key_fixture_is_rejected() {
        let input = include_bytes!(
            "../../../../tests/acceptance/competitive/json-fidelity/fixtures/duplicate-decoded-key.input.json"
        );
        assert_duplicate_key_rejected(input);
    }

    #[test]
    fn nested_duplicate_key_is_rejected() {
        assert_duplicate_key_rejected(br#"{"outer":{"same":1,"same":2}}"#);
    }

    #[test]
    fn array_contained_duplicate_key_is_rejected() {
        assert_duplicate_key_rejected(br#"{"items":[{"same":1,"same":2}]}"#);
    }

    #[test]
    fn repeated_key_names_in_separate_objects_are_allowed() {
        let input = br#"{"first":{"same":"one"},"second":{"same":"two"}}"#;
        let parsed = JsonI18nParser::new().parse_bytes(input).unwrap();
        assert_eq!(parsed.segments.len(), 2);
    }

    #[test]
    fn key_syntax_inside_string_values_is_allowed() {
        let input = br#"{"text":"\"same\": 1, \"same\": 2"}"#;
        let parsed = JsonI18nParser::new().parse_bytes(input).unwrap();
        assert_eq!(parsed.segments[0].source, "\"same\": 1, \"same\": 2");
    }

    #[test]
    fn case_and_unicode_normalization_distinct_keys_are_allowed() {
        let input = "{\"Key\":\"upper\",\"key\":\"lower\",\"é\":\"nfc\",\"e\\u0301\":\"nfd\"}";
        let parsed = JsonI18nParser::new().parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 4);
    }

    #[test]
    fn malformed_trailing_input_is_rejected() {
        let error = JsonI18nParser::new()
            .parse_bytes(br#"{"valid":"object"} trailing"#)
            .unwrap_err();
        assert!(matches!(error, super::super::ParserError::Json(_)));
    }

    #[test]
    fn maintained_deserializer_rejects_excessive_nesting() {
        let input = format!("{}0{}", "[".repeat(256), "]".repeat(256));
        let error = JsonI18nParser::new()
            .parse_bytes(input.as_bytes())
            .unwrap_err();
        assert!(matches!(error, super::super::ParserError::Json(_)));
        assert!(!error.to_string().contains("duplicate_decoded_key"));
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
        assert!(result
            .segments
            .iter()
            .any(|s| s.id.as_deref() == Some("messages.hello")));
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
