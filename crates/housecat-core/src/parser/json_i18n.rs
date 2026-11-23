//! JSON i18n parser (various formats)
//!
//! Parsing and writing go through [`JsonPreservedDocument`]: segment identity
//! is the RFC 6901 pointer of the addressed string token, and export patches
//! translated value spans inside the immutable original bytes. Everything not
//! translated — formatting, key order, escaping, non-translatable scalars,
//! arrays, and Chrome-extension metadata — comes back byte-identical.

use std::collections::HashSet;
use std::fmt;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use serde::de::{DeserializeSeed, Error as _, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};

use super::json_preserved::{
    JsonPreservedDocument, JsonPreservedError, JsonPreservedLimits, JsonStringEdit,
};
use super::{
    source_metadata, BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError,
    ParserResult, SOURCE_TEMPLATE_KEY,
};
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

fn map_preserved_error(error: JsonPreservedError) -> ParserError {
    match error {
        JsonPreservedError::Utf8(e) => {
            ParserError::Encoding(format!("invalid_utf8: {e}"))
        }
        JsonPreservedError::DuplicateKey { pointer } => {
            ParserError::InvalidFormat(format!("duplicate_decoded_key at {pointer}"))
        }
        other => ParserError::InvalidFormat(other.to_string()),
    }
}

/// A JSON Pointer's parent pointer: `/a/b` → `/a`, `/a` → `""`.
fn parent_pointer(pointer: &str) -> Option<&str> {
    pointer.rfind('/').map(|i| &pointer[..i])
}

/// Whether a string unit is translatable content rather than opaque data.
///
/// String values are editable when every ancestor between the unit and the
/// root is a plain object. Inside a Chrome-extension message object (any
/// object with a `message` member) only `message` itself is text — the
/// `description`, `placeholders` and friends are metadata. Array elements are
/// never segmented: an array is structural data, not a localization unit.
fn is_editable_unit(doc: &JsonPreservedDocument, pointer: &str) -> bool {
    let mut current = pointer;
    while let Some(parent) = parent_pointer(current) {
        if parent.is_empty() {
            // Root members are always editable — a plain key-value file may
            // legitimately have a top-level "message" key.
            return true;
        }
        if !doc.is_object(parent) {
            return false;
        }
        if doc.is_chrome_object(parent) {
            return current == format!("{parent}/message");
        }
        current = parent;
    }
    true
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

    /// Rebuild a JSON document for segments with no preserved template —
    /// i.e. content authored inside the app rather than imported from a file.
    /// Pointer ids (`/a/b`) decode as RFC 6901; legacy dotted ids (`a.b`) are
    /// still honoured for database rows that predate the preserved parser.
    fn rebuild(file: &ParsedFile) -> ParserResult<Value> {
        let mut root = Value::Object(Map::new());
        for segment in &file.segments {
            let key = segment
                .id
                .clone()
                .or_else(|| segment.context.clone())
                .unwrap_or_default();
            // Presence decides: present-empty writes "", absent writes the source.
            let text = segment.export_text().to_string();
            if let Some(pointer) = key.strip_prefix('/') {
                let parts: Vec<String> = pointer
                    .split('/')
                    .map(|c| c.replace("~1", "/").replace("~0", "~"))
                    .collect();
                Self::insert_pointer_parts(&mut root, &parts, text);
            } else {
                let parts: Vec<&str> = key.split('.').collect();
                Self::insert_nested(&mut root, &parts, text);
            }
        }
        Ok(root)
    }

    fn insert_pointer_parts(root: &mut Value, parts: &[String], value: String) {
        let mut current = root;
        for (i, part) in parts.iter().enumerate() {
            let Value::Object(map) = current else { return };
            if i == parts.len() - 1 {
                map.insert(part.clone(), Value::String(value));
                return;
            }
            current = map
                .entry(part.clone())
                .or_insert_with(|| Value::Object(Map::new()));
        }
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
            .map_err(|error| ParserError::Encoding(format!("invalid_utf8: {error}")))?;
        // The maintained deserializer keeps the strict error contract:
        // duplicate decoded keys and runaway nesting surface as Json errors.
        reject_duplicate_decoded_keys(content)?;
        let doc = JsonPreservedDocument::parse(data, JsonPreservedLimits::default())
            .map_err(map_preserved_error)?;
        // Segment identity is pointer-bound and the writer patches value
        // tokens in place, but only an object root maps onto that contract —
        // reject other roots rather than restructuring them on export.
        if !doc.is_object("") {
            return Err(ParserError::Unsupported(
                "unsupported_root_json_shape: expected an object root".to_owned(),
            ));
        }

        let segments: Vec<ParsedSegment> = doc
            .string_units()
            .iter()
            .filter(|unit| is_editable_unit(&doc, &unit.pointer))
            .map(|unit| ParsedSegment {
                id: Some(unit.pointer.clone()),
                source: unit.source.clone(),
                target: String::new(),
                target_present: false,
                state: None,
                notes: Vec::new(),
                context: Some(unit.pointer.clone()),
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
            metadata: source_metadata(content, FileMetadata::default()),
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        if let Some(template) = file.metadata.properties.get(SOURCE_TEMPLATE_KEY) {
            // The imported document is re-validated, then only the translated
            // string tokens are patched — every other byte ships verbatim.
            let doc =
                JsonPreservedDocument::parse(template.as_bytes(), JsonPreservedLimits::default())
                    .map_err(map_preserved_error)?;
            let edits: Vec<JsonStringEdit> = file
                .segments
                .iter()
                .filter(|segment| segment.target_present)
                .map(|segment| JsonStringEdit {
                    document_sha256: doc.sha256().to_owned(),
                    pointer: segment
                        .id
                        .clone()
                        .or_else(|| segment.context.clone())
                        .unwrap_or_default(),
                    expected_source: segment.source.clone(),
                    replacement: segment.target.clone(),
                })
                .collect();
            let bytes = doc.patched_bytes(&edits).map_err(map_preserved_error)?;
            let mut output = File::create(path)?;
            output.write_all(&bytes)?;
            return Ok(());
        }

        // No template: the content never came from a file, so rebuild it.
        let root = Self::rebuild(file)?;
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
        // Segment identity is the string token's RFC 6901 pointer
        assert!(result
            .segments
            .iter()
            .any(|s| s.id.as_deref() == Some("/messages/hello")));
    }

    #[test]
    fn test_chrome_extension_format() {
        let json = r#"{"hello": {"message": "Hello World"}}"#;
        let parser = JsonI18nParser::new();
        let result = parser.parse_bytes(json.as_bytes()).unwrap();

        assert_eq!(result.segments.len(), 1);
        assert_eq!(result.segments[0].source, "Hello World");
    }

    #[test]
    fn noop_export_is_byte_identical() {
        let input = concat!(
            "{\r\n  \"title\" : \"Hi\\u00e9\" , \"num\": 1.2300e+10,\r\n",
            "  \"arr\": [ \"x\", \"y\" ],\r\n",
            "  \"app\": { \"message\": \"Hello\", \"description\": \"meta\" }\r\n}",
        );
        let parser = JsonI18nParser::new();
        let parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.json");
        parser.write_file(&path, &parsed).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), input.as_bytes());
    }

    #[test]
    fn edit_patches_only_the_addressed_token() {
        let input = r#"{"a": {"b": "one"}, "c": "two"}"#;
        let parser = JsonI18nParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 2);
        let edited = parsed.segments.iter_mut().find(|s| s.id.as_deref() == Some("/a/b")).unwrap();
        edited.target = "un \"quoted\"".to_string();
        edited.target_present = true;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.json");
        parser.write_file(&path, &parsed).unwrap();
        let output = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(output, r#"{"a": {"b": "un \"quoted\""}, "c": "two"}"#);
    }

    #[test]
    fn chrome_metadata_and_arrays_and_scalars_are_opaque() {
        let input = r#"{
            "app": {
                "message": "Hello",
                "description": "shown on hover",
                "placeholders": {"name": {"content": "$1", "example": "Ada"}}
            },
            "tags": ["a", "b"],
            "count": 5,
            "enabled": true,
            "plain": "text"
        }"#;
        let parser = JsonI18nParser::new();
        let parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        let ids: Vec<&str> = parsed
            .segments
            .iter()
            .map(|s| s.id.as_deref().unwrap())
            .collect();
        assert_eq!(ids, ["/app/message", "/plain"]);
    }

    #[test]
    fn escaped_pointer_keys_round_trip() {
        // Keys containing '.', '/' and '~' cannot survive a dotted-path id
        let input = r#"{"a.b": "dot", "x/y": "slash", "t~k": "tilde"}"#;
        let parser = JsonI18nParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        let ids: Vec<&str> = parsed
            .segments
            .iter()
            .map(|s| s.id.as_deref().unwrap())
            .collect();
        assert_eq!(ids, ["/a.b", "/x~1y", "/t~0k"]);

        parsed.segments[1].target = "oblique".to_string();
        parsed.segments[1].target_present = true;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.json");
        parser.write_file(&path, &parsed).unwrap();
        let output = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(output, r#"{"a.b": "dot", "x/y": "oblique", "t~k": "tilde"}"#);
    }
}
