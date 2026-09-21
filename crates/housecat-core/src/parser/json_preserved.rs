//! Immutable-byte JSON string editing.
//!
//! This module deliberately does not use `serde_json::Value` to rebuild a
//! document. It scans the original bytes, retaining only private string-token
//! spans, so a patch changes addressed value tokens and leaves every other byte
//! exactly as imported.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy)]
pub struct JsonPreservedLimits {
    pub max_bytes: usize,
    pub max_depth: usize,
    /// Logical storage retained by parser indexes, including pointer/key/source
    /// bytes and a fixed charge for every retained node.
    pub max_retained_bytes: usize,
}

impl Default for JsonPreservedLimits {
    fn default() -> Self {
        Self {
            max_bytes: 16 * 1024 * 1024,
            max_depth: 128,
            max_retained_bytes: 64 * 1024 * 1024,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum JsonPreservedError {
    #[error("JSON input exceeds the configured byte limit ({actual} > {limit})")]
    ByteLimit { actual: usize, limit: usize },
    #[error("JSON input exceeds the configured depth limit ({limit})")]
    DepthLimit { limit: usize },
    #[error(
        "JSON parser retained state exceeds the configured byte limit ({used} + {requested} > {limit})"
    )]
    RetainedLimit {
        used: usize,
        requested: usize,
        limit: usize,
    },
    #[error("JSON input is not valid UTF-8: {0}")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("malformed JSON at byte {offset}: {message}")]
    Malformed { offset: usize, message: String },
    #[error("duplicate decoded object key at {pointer}")]
    DuplicateKey { pointer: String },
    #[error("edit document digest does not match this document")]
    WrongDigest,
    #[error("duplicate edit pointer: {0}")]
    DuplicateEdit(String),
    #[error("unknown JSON pointer: {0}")]
    UnknownPointer(String),
    #[error("JSON pointer does not name a string value: {0}")]
    NonStringDestination(String),
    #[error("stale source text for JSON pointer: {0}")]
    StaleSource(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonStringUnit {
    pub pointer: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonStringEdit {
    pub document_sha256: String,
    pub pointer: String,
    pub expected_source: String,
    pub replacement: String,
}

#[derive(Debug, Clone)]
struct StringSpan {
    range: Range<usize>,
    source: String,
}

/// A validated JSON document with immutable original bytes.
#[derive(Debug, Clone)]
pub struct JsonPreservedDocument {
    bytes: Vec<u8>,
    sha256: String,
    units: Vec<JsonStringUnit>,
    string_spans: HashMap<String, StringSpan>,
    value_pointers: HashSet<String>,
    /// Pointers naming object values — used by callers to tell object members
    /// from array elements and to require an object root.
    objects: HashSet<String>,
    /// Subset of `objects` that have a `message` member (Chrome-extension
    /// message objects), where only `message` is translatable content and
    /// description/placeholders are metadata.
    chrome_objects: HashSet<String>,
}

impl JsonPreservedDocument {
    pub fn parse(bytes: &[u8], limits: JsonPreservedLimits) -> Result<Self, JsonPreservedError> {
        if bytes.len() > limits.max_bytes {
            return Err(JsonPreservedError::ByteLimit {
                actual: bytes.len(),
                limit: limits.max_bytes,
            });
        }
        std::str::from_utf8(bytes)?;
        let mut scanner = Scanner::new(bytes, limits);
        if scanner.bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            scanner.pos = 3;
        }
        scanner.skip_whitespace();
        scanner.parse_value(String::new(), 0)?;
        scanner.skip_whitespace();
        if scanner.pos != scanner.bytes.len() {
            return Err(scanner.error("trailing data after root value"));
        }
        let digest = Sha256::digest(bytes);
        Ok(Self {
            bytes: bytes.to_vec(),
            sha256: format!("{digest:x}"),
            units: scanner.units,
            string_spans: scanner.string_spans,
            value_pointers: scanner.value_pointers,
            objects: scanner.objects,
            chrome_objects: scanner.chrome_objects,
        })
    }

    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    pub fn string_units(&self) -> &[JsonStringUnit] {
        &self.units
    }

    pub fn original_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Whether `pointer` names an object value (`""` is the root).
    pub fn is_object(&self, pointer: &str) -> bool {
        self.objects.contains(pointer)
    }

    /// Whether `pointer` names an object with a `message` member — the Chrome
    /// extension message-object shape whose siblings are metadata, not
    /// translatable strings.
    pub fn is_chrome_object(&self, pointer: &str) -> bool {
        self.chrome_objects.contains(pointer)
    }

    /// Validate all edits before constructing any output bytes.
    pub fn patched_bytes(&self, edits: &[JsonStringEdit]) -> Result<Vec<u8>, JsonPreservedError> {
        let mut seen = HashSet::new();
        let mut replacements = Vec::with_capacity(edits.len());
        for edit in edits {
            if edit.document_sha256 != self.sha256 {
                return Err(JsonPreservedError::WrongDigest);
            }
            if !seen.insert(edit.pointer.clone()) {
                return Err(JsonPreservedError::DuplicateEdit(edit.pointer.clone()));
            }
            let Some(span) = self.string_spans.get(&edit.pointer) else {
                if self.value_pointers.contains(&edit.pointer) {
                    return Err(JsonPreservedError::NonStringDestination(
                        edit.pointer.clone(),
                    ));
                }
                return Err(JsonPreservedError::UnknownPointer(edit.pointer.clone()));
            };
            if span.source != edit.expected_source {
                return Err(JsonPreservedError::StaleSource(edit.pointer.clone()));
            }
            let replacement = if edit.replacement == span.source {
                self.bytes[span.range.clone()].to_vec()
            } else {
                serde_json::to_vec(&edit.replacement).expect("strings always encode")
            };
            replacements.push((span.range.clone(), replacement));
        }
        if replacements.is_empty() {
            return Ok(self.bytes.clone());
        }
        replacements.sort_by_key(|(range, _)| range.start);
        let mut output = Vec::with_capacity(self.bytes.len());
        let mut copied_until = 0;
        for (range, replacement) in replacements {
            output.extend_from_slice(&self.bytes[copied_until..range.start]);
            output.extend_from_slice(&replacement);
            copied_until = range.end;
        }
        output.extend_from_slice(&self.bytes[copied_until..]);
        Ok(output)
    }
}

struct Scanner<'a> {
    bytes: &'a [u8],
    pos: usize,
    limits: JsonPreservedLimits,
    units: Vec<JsonStringUnit>,
    string_spans: HashMap<String, StringSpan>,
    value_pointers: HashSet<String>,
    objects: HashSet<String>,
    chrome_objects: HashSet<String>,
    retained_bytes: usize,
}

const RETAINED_NODE_BYTES: usize = 128;

impl<'a> Scanner<'a> {
    fn new(bytes: &'a [u8], limits: JsonPreservedLimits) -> Self {
        Self {
            bytes,
            pos: 0,
            limits,
            units: Vec::new(),
            string_spans: HashMap::new(),
            value_pointers: HashSet::new(),
            objects: HashSet::new(),
            chrome_objects: HashSet::new(),
            retained_bytes: 0,
        }
    }

    fn error(&self, message: impl Into<String>) -> JsonPreservedError {
        JsonPreservedError::Malformed {
            offset: self.pos,
            message: message.into(),
        }
    }

    fn retained_error(&self, requested: usize) -> JsonPreservedError {
        JsonPreservedError::RetainedLimit {
            used: self.retained_bytes,
            requested,
            limit: self.limits.max_retained_bytes,
        }
    }

    fn reserve_record(&mut self, payload_bytes: usize) -> Result<(), JsonPreservedError> {
        let requested = payload_bytes
            .checked_add(RETAINED_NODE_BYTES)
            .ok_or_else(|| self.retained_error(usize::MAX))?;
        let next = self
            .retained_bytes
            .checked_add(requested)
            .ok_or_else(|| self.retained_error(requested))?;
        if next > self.limits.max_retained_bytes {
            return Err(self.retained_error(requested));
        }
        self.retained_bytes = next;
        Ok(())
    }

    fn track_value_pointer(&mut self, pointer: &str) -> Result<(), JsonPreservedError> {
        if !self.value_pointers.contains(pointer) {
            self.reserve_record(pointer.len())?;
            self.value_pointers.insert(pointer.to_owned());
        }
        Ok(())
    }

    fn child_pointer(&self, parent: &str, component: &str) -> Result<String, JsonPreservedError> {
        let escaped_component_len = component.bytes().try_fold(0usize, |length, byte| {
            length.checked_add(if matches!(byte, b'~' | b'/') { 2 } else { 1 })
        });
        let pointer_len = escaped_component_len
            .and_then(|length| parent.len().checked_add(1)?.checked_add(length))
            .ok_or_else(|| self.retained_error(usize::MAX))?;
        let requested = pointer_len
            .checked_add(RETAINED_NODE_BYTES)
            .ok_or_else(|| self.retained_error(usize::MAX))?;
        if requested
            > self
                .limits
                .max_retained_bytes
                .saturating_sub(self.retained_bytes)
        {
            return Err(self.retained_error(requested));
        }

        let mut pointer = String::with_capacity(pointer_len);
        pointer.push_str(parent);
        pointer.push('/');
        for character in component.chars() {
            match character {
                '~' => pointer.push_str("~0"),
                '/' => pointer.push_str("~1"),
                _ => pointer.push(character),
            }
        }
        Ok(pointer)
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.bytes.get(self.pos), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }

    fn parse_value(&mut self, pointer: String, depth: usize) -> Result<(), JsonPreservedError> {
        self.track_value_pointer(&pointer)?;
        match self.bytes.get(self.pos).copied() {
            Some(b'{') => self.parse_object(pointer, depth + 1),
            Some(b'[') => self.parse_array(pointer, depth + 1),
            Some(b'"') => {
                let (source, range) = self.parse_string()?;
                let unit_payload = pointer
                    .len()
                    .checked_add(source.len())
                    .ok_or_else(|| self.retained_error(usize::MAX))?;
                self.reserve_record(unit_payload)?;
                self.reserve_record(unit_payload)?;
                self.units.push(JsonStringUnit {
                    pointer: pointer.clone(),
                    source: source.clone(),
                });
                self.string_spans
                    .insert(pointer, StringSpan { range, source });
                Ok(())
            }
            Some(b't') => self.literal(b"true"),
            Some(b'f') => self.literal(b"false"),
            Some(b'n') => self.literal(b"null"),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(_) => Err(self.error("expected JSON value")),
            None => Err(self.error("truncated JSON value")),
        }
    }

    fn parse_object(&mut self, pointer: String, depth: usize) -> Result<(), JsonPreservedError> {
        if depth > self.limits.max_depth {
            return Err(JsonPreservedError::DepthLimit {
                limit: self.limits.max_depth,
            });
        }
        self.pos += 1;
        self.skip_whitespace();
        self.reserve_record(pointer.len())?;
        self.objects.insert(pointer.clone());
        if self.bytes.get(self.pos) == Some(&b'}') {
            self.pos += 1;
            return Ok(());
        }
        let mut keys = HashSet::new();
        loop {
            if self.bytes.get(self.pos) != Some(&b'"') {
                return Err(self.error("object key must be a string"));
            }
            let (key, _) = self.parse_string()?;
            if keys.contains(&key) {
                return Err(JsonPreservedError::DuplicateKey {
                    pointer: join_pointer(&pointer, &key),
                });
            }
            self.reserve_record(key.len())?;
            if key == "message" {
                self.reserve_record(pointer.len())?;
                self.chrome_objects.insert(pointer.clone());
            }
            let child_pointer = self.child_pointer(&pointer, &key)?;
            keys.insert(key);
            self.skip_whitespace();
            if self.bytes.get(self.pos) != Some(&b':') {
                return Err(self.error("expected ':' after object key"));
            }
            self.pos += 1;
            self.skip_whitespace();
            self.parse_value(child_pointer, depth)?;
            self.skip_whitespace();
            match self.bytes.get(self.pos) {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_whitespace();
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(());
                }
                _ => return Err(self.error("expected ',' or '}' in object")),
            }
        }
    }

    fn parse_array(&mut self, pointer: String, depth: usize) -> Result<(), JsonPreservedError> {
        if depth > self.limits.max_depth {
            return Err(JsonPreservedError::DepthLimit {
                limit: self.limits.max_depth,
            });
        }
        self.pos += 1;
        self.skip_whitespace();
        if self.bytes.get(self.pos) == Some(&b']') {
            self.pos += 1;
            return Ok(());
        }
        let mut index = 0usize;
        loop {
            let component = index.to_string();
            let child_pointer = self.child_pointer(&pointer, &component)?;
            self.parse_value(child_pointer, depth)?;
            index += 1;
            self.skip_whitespace();
            match self.bytes.get(self.pos) {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_whitespace();
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(());
                }
                _ => return Err(self.error("expected ',' or ']' in array")),
            }
        }
    }

    fn parse_string(&mut self) -> Result<(String, Range<usize>), JsonPreservedError> {
        let start = self.pos;
        self.pos += 1;
        while let Some(byte) = self.bytes.get(self.pos).copied() {
            match byte {
                b'"' => {
                    self.pos += 1;
                    let range = start..self.pos;
                    let decoded = serde_json::from_slice::<String>(&self.bytes[range.clone()])
                        .map_err(|error| self.error(format!("invalid string: {error}")))?;
                    return Ok((decoded, range));
                }
                0x00..=0x1f => return Err(self.error("unescaped control character in string")),
                b'\\' => self.parse_escape()?,
                _ => self.pos += 1,
            }
        }
        Err(self.error("unterminated string"))
    }

    fn parse_escape(&mut self) -> Result<(), JsonPreservedError> {
        let Some(kind) = self.bytes.get(self.pos + 1).copied() else {
            return Err(self.error("truncated escape"));
        };
        match kind {
            b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {
                self.pos += 2;
                Ok(())
            }
            b'u' => {
                let high = self.hex_quad(self.pos + 2)?;
                self.pos += 6;
                if (0xd800..=0xdbff).contains(&high) {
                    if self.bytes.get(self.pos) != Some(&b'\\')
                        || self.bytes.get(self.pos + 1) != Some(&b'u')
                    {
                        return Err(self.error("unpaired high surrogate"));
                    }
                    let low = self.hex_quad(self.pos + 2)?;
                    if !(0xdc00..=0xdfff).contains(&low) {
                        return Err(self.error("invalid surrogate pair"));
                    }
                    self.pos += 6;
                } else if (0xdc00..=0xdfff).contains(&high) {
                    return Err(self.error("unpaired low surrogate"));
                }
                Ok(())
            }
            _ => Err(self.error("invalid string escape")),
        }
    }

    fn hex_quad(&self, start: usize) -> Result<u16, JsonPreservedError> {
        let slice = self
            .bytes
            .get(start..start + 4)
            .ok_or_else(|| self.error("truncated unicode escape"))?;
        let mut value = 0u16;
        for &byte in slice {
            value = value.checked_mul(16).unwrap();
            value += match byte {
                b'0'..=b'9' => (byte - b'0') as u16,
                b'a'..=b'f' => (byte - b'a' + 10) as u16,
                b'A'..=b'F' => (byte - b'A' + 10) as u16,
                _ => return Err(self.error("invalid unicode escape")),
            };
        }
        Ok(value)
    }

    fn literal(&mut self, literal: &[u8]) -> Result<(), JsonPreservedError> {
        if self.bytes.get(self.pos..self.pos + literal.len()) == Some(literal) {
            self.pos += literal.len();
            Ok(())
        } else {
            Err(self.error("invalid literal"))
        }
    }

    fn parse_number(&mut self) -> Result<(), JsonPreservedError> {
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        match self.bytes.get(self.pos) {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(self.error("invalid number integer component")),
        }
        if self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            let start = self.pos;
            while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == start {
                return Err(self.error("number fraction requires digits"));
            }
        }
        if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let start = self.pos;
            while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == start {
                return Err(self.error("number exponent requires digits"));
            }
        }
        if matches!(
            self.bytes.get(self.pos),
            Some(b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
        ) {
            return Err(self.error("invalid number lexeme"));
        }
        Ok(())
    }
}

fn join_pointer(parent: &str, component: &str) -> String {
    format!(
        "{parent}/{}",
        component.replace('~', "~0").replace('/', "~1")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON_TYPED_INPUT: &[u8] =
        include_bytes!("../../../../tests/acceptance/competitive/variants/json-typed.input.json");
    const JSON_TYPED_NOOP: &[u8] = include_bytes!(
        "../../../../tests/acceptance/competitive/variants/json-typed.noop.expected.json"
    );
    const JSON_TYPED_TITLE_EDIT: &[u8] = include_bytes!(
        "../../../../tests/acceptance/competitive/variants/json-typed.edit-title.expected.json"
    );
    const ICU_MESSAGE_INPUT: &[u8] =
        include_bytes!("../../../../tests/acceptance/competitive/variants/icu-message.input.json");
    const ICU_MESSAGE_EDIT: &[u8] = include_bytes!(
        "../../../../tests/acceptance/competitive/variants/icu-message.edit.expected.json"
    );

    fn document(input: &[u8]) -> JsonPreservedDocument {
        JsonPreservedDocument::parse(input, JsonPreservedLimits::default()).unwrap()
    }

    fn edit(
        doc: &JsonPreservedDocument,
        pointer: &str,
        source: &str,
        replacement: &str,
    ) -> JsonStringEdit {
        JsonStringEdit {
            document_sha256: doc.sha256().to_owned(),
            pointer: pointer.into(),
            expected_source: source.into(),
            replacement: replacement.into(),
        }
    }

    #[test]
    fn no_op_and_single_value_patch_preserve_every_other_byte() {
        let input = br#"{ "title" : "old\nvalue", "number":1.2300e+999, "flag":true, "nil":null }"#;
        let doc = document(input);
        assert_eq!(doc.patched_bytes(&[]).unwrap(), input);
        let expected = br#"{ "title" : "new", "number":1.2300e+999, "flag":true, "nil":null }"#;
        assert_eq!(
            doc.patched_bytes(&[edit(&doc, "/title", "old\nvalue", "new")])
                .unwrap(),
            expected
        );
    }

    #[test]
    fn typed_json_fixture_noop_and_title_edit_match_the_oracle_bytes() {
        let doc = document(JSON_TYPED_INPUT);
        assert_eq!(doc.patched_bytes(&[]).unwrap(), JSON_TYPED_NOOP);
        assert_eq!(
            doc.patched_bytes(&[edit(&doc, "/title", "Welcome", "Bienvenue")])
                .unwrap(),
            JSON_TYPED_TITLE_EDIT
        );
    }

    #[test]
    fn icu_fixture_replaces_its_complete_raw_message_leaf() {
        let doc = document(ICU_MESSAGE_INPUT);
        let source = "{count, plural, =0 {No files} one {# file} other {# files}}";
        let replacement = "{count, plural, =0 {Aucun fichier} one {# fichier} other {# fichiers}}";
        assert_eq!(
            doc.string_units(),
            &[JsonStringUnit {
                pointer: "/files".into(),
                source: source.into()
            }]
        );
        assert_eq!(
            doc.patched_bytes(&[edit(&doc, "/files", source, replacement)])
                .unwrap(),
            ICU_MESSAGE_EDIT
        );
    }

    #[test]
    fn pointers_escape_keys_and_distinguish_arrays_from_string_keys() {
        let doc = document(br#"{"a.b":{"~key/part":"v"},"0":"object","items":["array"]}"#);
        assert_eq!(
            doc.string_units()
                .iter()
                .map(|u| u.pointer.as_str())
                .collect::<Vec<_>>(),
            vec!["/a.b/~0key~1part", "/0", "/items/0"]
        );
        let expected = br#"{"a.b":{"~key/part":"v"},"0":"object","items":["changed"]}"#;
        assert_eq!(
            doc.patched_bytes(&[edit(&doc, "/items/0", "array", "changed")])
                .unwrap(),
            expected
        );
    }

    #[test]
    fn supports_bom_unicode_surrogate_pairs_and_explicit_empty_replacements() {
        let input = b"\xef\xbb\xbf{\"title\":\"\\u732b \\ud83d\\udc08\",\"keep\":\"\\u0041\"}";
        let doc = document(input);
        assert_eq!(doc.string_units()[0].source, "猫 🐈");
        assert_eq!(
            doc.patched_bytes(&[edit(&doc, "/title", "猫 🐈", "")])
                .unwrap(),
            b"\xef\xbb\xbf{\"title\":\"\",\"keep\":\"\\u0041\"}"
        );
    }

    #[test]
    fn rejects_duplicate_decoded_keys_and_unpaired_surrogates() {
        for input in [
            br#"{"outer":{"a":1,"\u0061":2}}"#.as_slice(),
            br#"{"x":"\ud800"}"#.as_slice(),
            br#"{"x":"\udc00"}"#.as_slice(),
        ] {
            assert!(JsonPreservedDocument::parse(input, JsonPreservedLimits::default()).is_err());
        }
    }

    #[test]
    fn rejects_malformed_grammar_numbers_and_non_utf8_input() {
        for input in [
            b"{} trailing".as_slice(),
            b"{\"x\": [\"unterminated\"".as_slice(),
            b"{\"x\":\"unterminated".as_slice(),
            b"{\"n\":01}".as_slice(),
            b"{\"n\":1.}".as_slice(),
            b"{\"n\":1e+}".as_slice(),
            b"{\"x\":\xff}".as_slice(),
        ] {
            assert!(
                JsonPreservedDocument::parse(input, JsonPreservedLimits::default()).is_err(),
                "{input:?}"
            );
        }
    }

    #[test]
    fn accepts_extreme_number_lexemes_without_numeric_conversion() {
        let input = br#"[1234567890123456789012345678901234567890,-0.0000000000000000000000001e-999999999999999999999]"#;
        assert_eq!(document(input).patched_bytes(&[]).unwrap(), input);
    }

    #[test]
    fn enforces_byte_and_actual_container_depth_bounds() {
        assert!(matches!(
            JsonPreservedDocument::parse(
                b"{}",
                JsonPreservedLimits {
                    max_bytes: 1,
                    max_depth: 4,
                    ..JsonPreservedLimits::default()
                }
            ),
            Err(JsonPreservedError::ByteLimit { .. })
        ));
        assert!(matches!(
            JsonPreservedDocument::parse(
                br#"[]"#,
                JsonPreservedLimits {
                    max_bytes: 100,
                    max_depth: 0,
                    ..JsonPreservedLimits::default()
                }
            ),
            Err(JsonPreservedError::DepthLimit { .. })
        ));
        assert!(JsonPreservedDocument::parse(
            b"0",
            JsonPreservedLimits {
                max_bytes: 100,
                max_depth: 0,
                ..JsonPreservedLimits::default()
            }
        )
        .is_ok());
        assert!(JsonPreservedDocument::parse(
            br#"[]"#,
            JsonPreservedLimits {
                max_bytes: 100,
                max_depth: 1,
                ..JsonPreservedLimits::default()
            }
        )
        .is_ok());
        assert!(matches!(
            JsonPreservedDocument::parse(
                br#"[[]]"#,
                JsonPreservedLimits {
                    max_bytes: 100,
                    max_depth: 1,
                    ..JsonPreservedLimits::default()
                }
            ),
            Err(JsonPreservedError::DepthLimit { .. })
        ));
        assert!(JsonPreservedDocument::parse(
            br#"[{"empty":{}}]"#,
            JsonPreservedLimits {
                max_bytes: 100,
                max_depth: 3,
                ..JsonPreservedLimits::default()
            }
        )
        .is_ok());
    }

    #[test]
    fn explicit_identical_replacements_keep_the_original_escape_token() {
        let input = br#"{ "title": "\u0061", "keep": "\u0042" }"#;
        let doc = document(input);
        assert_eq!(
            doc.patched_bytes(&[edit(&doc, "/title", "a", "a")])
                .unwrap(),
            input
        );
    }

    #[test]
    fn rejects_cumulative_pointer_retention_before_long_key_fanout_grows() {
        let long_key = "k".repeat(64);
        let input = format!(r#"{{"{long_key}":[0,0,0]}}"#);
        let limits = JsonPreservedLimits {
            max_bytes: 1_000,
            max_depth: 8,
            max_retained_bytes: 900,
        };
        assert!(matches!(
            JsonPreservedDocument::parse(input.as_bytes(), limits),
            Err(JsonPreservedError::RetainedLimit { .. })
        ));
    }

    #[test]
    fn root_strings_use_the_empty_pointer() {
        let doc = document(br#""old""#);
        assert_eq!(
            doc.string_units(),
            &[JsonStringUnit {
                pointer: String::new(),
                source: "old".into()
            }]
        );
        assert_eq!(
            doc.patched_bytes(&[edit(&doc, "", "old", "new")]).unwrap(),
            br#""new""#
        );
    }

    #[test]
    fn rejects_stale_duplicate_unknown_and_non_string_edits_before_patching() {
        let doc = document(br#"{"text":"old","n":1,"nested":{}}"#);
        assert!(matches!(
            doc.patched_bytes(&[edit(&doc, "/text", "wrong", "new")]),
            Err(JsonPreservedError::StaleSource(_))
        ));
        assert!(matches!(
            doc.patched_bytes(&[
                edit(&doc, "/text", "old", "one"),
                edit(&doc, "/text", "old", "two")
            ]),
            Err(JsonPreservedError::DuplicateEdit(_))
        ));
        assert!(matches!(
            doc.patched_bytes(&[edit(&doc, "/missing", "", "x")]),
            Err(JsonPreservedError::UnknownPointer(_))
        ));
        assert!(matches!(
            doc.patched_bytes(&[edit(&doc, "/n", "", "x")]),
            Err(JsonPreservedError::NonStringDestination(_))
        ));
        let mut wrong = edit(&doc, "/text", "old", "new");
        wrong.document_sha256 = "wrong".into();
        assert!(matches!(
            doc.patched_bytes(&[wrong]),
            Err(JsonPreservedError::WrongDigest)
        ));
    }
}
