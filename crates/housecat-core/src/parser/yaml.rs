//! YAML parser for i18n/config file translation
//!
//! Extracts string values from YAML files while preserving structure.
//! Commonly used for Rails i18n, Jekyll, Hugo, and config files.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use serde_yaml::{Mapping, Value};

use super::{
    source_metadata, BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError,
    ParserResult,
};
use crate::models::FileFormat;

/// YAML parser
pub struct YamlParser {
    /// Key separator for nested paths
    pub key_separator: String,
    /// Skip keys matching these patterns (e.g., "_comment", "_note")
    pub skip_patterns: Vec<String>,
}

impl YamlParser {
    pub fn new() -> Self {
        Self {
            key_separator: ".".to_string(),
            skip_patterns: vec!["_comment".to_string(), "_note".to_string()],
        }
    }

    /// Recursively extract string values from YAML
    fn extract_strings(
        &self,
        value: &Value,
        path: &str,
        segments: &mut Vec<ParsedSegment>,
        index: &mut u32,
    ) {
        match value {
            Value::String(s) => {
                if !s.trim().is_empty() && !self.should_skip(path) {
                    *index += 1;
                    let mut properties = HashMap::new();
                    properties.insert("key".to_string(), path.to_string());
                    properties.insert("type".to_string(), "string".to_string());
                    properties.insert("yaml_scalar_index".to_string(), index.to_string());

                    segments.push(ParsedSegment {
                        id: Some(index.to_string()),
                        source: s.clone(),
                        target: String::new(),
                        state: None,
                        notes: Vec::new(),
                        context: Some(path.to_string()),
                        max_length: None,
                        speaker: None,
                        properties,
                    });
                }
            }
            Value::Mapping(map) => {
                for (key, val) in map {
                    if let Value::String(key_str) = key {
                        let new_path = if path.is_empty() {
                            key_str.clone()
                        } else {
                            format!("{}{}{}", path, self.key_separator, key_str)
                        };
                        self.extract_strings(val, &new_path, segments, index);
                    }
                }
            }
            Value::Sequence(seq) => {
                for (i, item) in seq.iter().enumerate() {
                    let new_path = format!("{path}[{i}]");
                    self.extract_strings(item, &new_path, segments, index);
                }
            }
            // Skip numbers, booleans, null
            _ => {}
        }
    }

    /// Check if a key path should be skipped
    fn should_skip(&self, path: &str) -> bool {
        for pattern in &self.skip_patterns {
            if path.contains(pattern) {
                return true;
            }
        }
        false
    }

    /// Rebuild YAML structure with translated values
    pub fn rebuild_yaml(&self, original: &Value, segments: &[ParsedSegment]) -> Value {
        // Create a map of key paths to translated values
        let translations: HashMap<String, String> = segments
            .iter()
            .filter_map(|s| {
                let key = s.properties.get("key")?;
                let text = if s.target.is_empty() {
                    &s.source
                } else {
                    &s.target
                };
                Some((key.clone(), text.clone()))
            })
            .collect();

        self.rebuild_value(original, "", &translations)
    }

    pub fn rebuild_value(
        &self,
        value: &Value,
        path: &str,
        translations: &HashMap<String, String>,
    ) -> Value {
        match value {
            Value::String(_) => {
                if let Some(translated) = translations.get(path) {
                    Value::String(translated.clone())
                } else {
                    value.clone()
                }
            }
            Value::Mapping(map) => {
                let mut new_map = Mapping::new();
                for (key, val) in map {
                    if let Value::String(key_str) = key {
                        let new_path = if path.is_empty() {
                            key_str.clone()
                        } else {
                            format!("{}{}{}", path, self.key_separator, key_str)
                        };
                        new_map.insert(
                            key.clone(),
                            self.rebuild_value(val, &new_path, translations),
                        );
                    } else {
                        new_map.insert(key.clone(), val.clone());
                    }
                }
                Value::Mapping(new_map)
            }
            Value::Sequence(seq) => {
                let new_seq: Vec<Value> = seq
                    .iter()
                    .enumerate()
                    .map(|(i, item)| {
                        let new_path = format!("{path}[{i}]");
                        self.rebuild_value(item, &new_path, translations)
                    })
                    .collect();
                Value::Sequence(new_seq)
            }
            _ => value.clone(),
        }
    }
}

impl Default for YamlParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for YamlParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let content = String::from_utf8_lossy(data);
        let yaml: Value = serde_yaml::from_str(&content)
            .map_err(|e| ParserError::InvalidFormat(format!("YAML parse error: {e}")))?;

        let mut segments = Vec::new();
        let mut index = 0u32;

        self.extract_strings(&yaml, "", &mut segments, &mut index);

        // Try to detect language from top-level key (Rails i18n convention)
        let source_lang = if let Value::Mapping(map) = &yaml {
            if map.len() == 1 {
                map.keys().next().and_then(|k| {
                    if let Value::String(s) = k {
                        // Check if it looks like a language code
                        if s.len() == 2 || s.contains('-') || s.contains('_') {
                            Some(s.clone())
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                })
            } else {
                None
            }
        } else {
            None
        };

        Ok(ParsedFile {
            segments,
            source_lang,
            target_lang: None,
            format: FileFormat::Yaml,
            metadata: source_metadata(&content, FileMetadata::default()),
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        if !file
            .metadata
            .properties
            .contains_key(super::SOURCE_TEMPLATE_KEY)
        {
            return Err(ParserError::InvalidFormat(
                "YAML export requires the imported source template".to_string(),
            ));
        }
        if let Some(template) = file.metadata.properties.get(super::SOURCE_TEMPLATE_KEY) {
            let mut output = template.clone();
            for segment in &file.segments {
                let value = if segment.target.is_empty() {
                    &segment.source
                } else {
                    &segment.target
                };
                if value == &segment.source {
                    continue;
                }
                let index = segment
                    .properties
                    .get("yaml_scalar_index")
                    .and_then(|v| v.parse().ok());
                let (start, end, quote) = locate_yaml_scalar(&output, segment.properties.get("key"), index)
                    .ok_or_else(|| ParserError::InvalidFormat("YAML export could not locate the addressed source scalar in the imported template".to_string()))?;
                let replacement = render_yaml_scalar(value, quote);
                /*
                    Some('"') => {
                        format!("\"{}\"", value.replace('\\', "\\\\").replace('\"', "\\\""))
                    }
                    Some('\'') => format!("'{}'", value.replace('\'', "''")),
                    _ => value.clone(),
                */
                output.replace_range(start..end, &replacement);
            }
            std::fs::write(path, output)?;
            return Ok(());
        }
        // For proper roundtrip, we'd need the original YAML structure
        // Here we create a flat key-value structure as fallback

        let mut output = File::create(path)?;

        // If we have key paths, try to rebuild structure
        // Otherwise, output as flat YAML
        let has_keys = file
            .segments
            .iter()
            .any(|s| s.properties.contains_key("key"));

        if has_keys {
            // Build nested structure from key paths
            let mut root = Value::Mapping(Mapping::new());

            for seg in &file.segments {
                if let Some(key_path) = seg.properties.get("key") {
                    let text = if seg.target.is_empty() {
                        &seg.source
                    } else {
                        &seg.target
                    };
                    self.set_value_at_path(&mut root, key_path, Value::String(text.clone()));
                }
            }

            // Run the same recursive rebuild used by callers that retain the
            // original YAML tree, ensuring nested values follow one path.
            root = self.rebuild_yaml(&root, &file.segments);

            let yaml_str = serde_yaml::to_string(&root)
                .map_err(|e| ParserError::InvalidFormat(format!("YAML write error: {e}")))?;
            write!(output, "{yaml_str}")?;
        } else {
            // Simple key-value format
            for seg in &file.segments {
                let key = seg.id.clone().unwrap_or_default();
                let text = if seg.target.is_empty() {
                    &seg.source
                } else {
                    &seg.target
                };
                writeln!(output, "{}: \"{}\"", key, text.replace('\"', "\\\""))?;
            }
        }

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["yaml", "yml"]
    }
}

impl YamlParser {
    /// Set a value at a path using recursive approach
    fn set_value_at_path(&self, root: &mut Value, path: &str, value: Value) {
        let parts: Vec<&str> = path.split(&self.key_separator).collect();
        Self::set_nested_value(root, &parts, 0, value);
    }

    /// Recursively set a value at a nested path
    fn set_nested_value(current: &mut Value, parts: &[&str], depth: usize, value: Value) {
        if depth >= parts.len() {
            return;
        }

        let part = parts[depth];
        let is_last = depth == parts.len() - 1;

        // Check if it's an array index
        if part.ends_with(']') {
            if let Some(bracket_pos) = part.find('[') {
                let key = &part[..bracket_pos];
                let idx_str = &part[bracket_pos + 1..part.len() - 1];
                if let Ok(idx) = idx_str.parse::<usize>() {
                    // Navigate to/create array
                    if !key.is_empty() {
                        if let Value::Mapping(map) = current {
                            let key_val = Value::String(key.to_string());
                            if !map.contains_key(&key_val) {
                                map.insert(key_val.clone(), Value::Sequence(Vec::new()));
                            }
                            if let Some(arr) = map.get_mut(&key_val) {
                                Self::set_in_array(arr, idx, is_last, parts, depth, value);
                            }
                        }
                    } else {
                        Self::set_in_array(current, idx, is_last, parts, depth, value);
                    }
                }
            }
        } else {
            // Regular key
            if let Value::Mapping(map) = current {
                let key_val = Value::String(part.to_string());
                if is_last {
                    map.insert(key_val, value);
                } else {
                    if !map.contains_key(&key_val) {
                        map.insert(key_val.clone(), Value::Mapping(Mapping::new()));
                    }
                    if let Some(next) = map.get_mut(&key_val) {
                        Self::set_nested_value(next, parts, depth + 1, value);
                    }
                }
            }
        }
    }

    fn set_in_array(
        arr: &mut Value,
        idx: usize,
        is_last: bool,
        parts: &[&str],
        depth: usize,
        value: Value,
    ) {
        if let Value::Sequence(seq) = arr {
            while seq.len() <= idx {
                seq.push(Value::Null);
            }
            if is_last {
                seq[idx] = value;
            } else {
                if matches!(seq[idx], Value::Null) {
                    seq[idx] = Value::Mapping(Mapping::new());
                }
                Self::set_nested_value(&mut seq[idx], parts, depth + 1, value);
            }
        }
    }
}

/// Find a scalar by its parsed mapping path, never by its text. This keeps a
/// comment or an earlier duplicate value from capturing a translation.
fn locate_yaml_scalar(
    text: &str,
    path: Option<&String>,
    ordinal: Option<usize>,
) -> Option<(usize, usize, Option<char>)> {
    let wanted = path?;
    if let Some(found) = locate_yaml_structural(text, wanted, ordinal) {
        return Some(found);
    }
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut scalar_count = 0usize;
    let mut offset = 0usize;
    for raw in text.split_inclusive('\n') {
        let line = raw
            .strip_suffix('\n')
            .unwrap_or(raw)
            .strip_suffix('\r')
            .unwrap_or(raw.strip_suffix('\n').unwrap_or(raw));
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('-') {
            offset += raw.len();
            continue;
        }
        let indent = line.len() - trimmed.len();
        while stack.last().is_some_and(|(level, _)| *level >= indent) {
            stack.pop();
        }
        let colon = trimmed.find(':')?;
        let key = trimmed[..colon].trim().trim_matches(['\"', '\'']);
        if key.is_empty() {
            offset += raw.len();
            continue;
        }
        let current = if stack.is_empty() {
            key.to_string()
        } else {
            format!(
                "{}.{}",
                stack
                    .iter()
                    .map(|(_, k)| k.as_str())
                    .collect::<Vec<_>>()
                    .join("."),
                key
            )
        };
        let value_start_rel =
            colon + 1 + trimmed[colon + 1..].len() - trimmed[colon + 1..].trim_start().len();
        let value_text = trimmed[colon + 1..].trim_start();
        let value_text = value_text
            .split_once(" #")
            .map(|(v, _)| v.trim_end())
            .unwrap_or(value_text);
        if !value_text.is_empty() && !value_text.starts_with('|') && !value_text.starts_with('>') {
            scalar_count += 1;
            if &current == wanted || ordinal == Some(scalar_count) {
                let start = offset + line.len() - trimmed.len() + value_start_rel;
                let end = start + value_text.len();
                let quote = value_text
                    .chars()
                    .next()
                    .filter(|c| *c == '\'' || *c == '"');
                return Some((start, end, quote));
            }
        } else {
            stack.push((indent, key.to_string()));
        }
        offset += raw.len();
    }
    None
}

/// Locate scalars in sequence and flow-container nodes while keeping the
/// imported bytes intact. The ordinary block-map fallback above remains for
/// legacy documents; this scanner handles the paths serde_yaml exposes.
fn locate_yaml_structural(
    text: &str,
    wanted: &str,
    ordinal: Option<usize>,
) -> Option<(usize, usize, Option<char>)> {
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut sequence_indices: HashMap<String, usize> = HashMap::new();
    let mut scalar_count = 0usize;
    let mut offset = 0usize;
    for raw in text.split_inclusive('\n') {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = line.trim_start();
        let leading = line.len() - trimmed.len();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            offset += raw.len();
            continue;
        }
        let indent = leading;
        while stack.last().is_some_and(|(level, _)| *level >= indent) {
            stack.pop();
        }
        let parent = stack
            .iter()
            .map(|(_, key)| key.as_str())
            .collect::<Vec<_>>()
            .join(".");
        if let Some(item) = trimmed.strip_prefix('-') {
            let item = item.trim_start();
            let index = sequence_indices.entry(parent.clone()).or_insert(0);
            let current = format!("{}[{}]", parent, *index);
            *index += 1;
            if item.starts_with('{') {
                let item_offset = offset + leading + trimmed.find(item).unwrap_or(0);
                if let Some(found) = locate_flow_scalar_in(
                    item,
                    item_offset,
                    &current,
                    wanted,
                    ordinal,
                    &mut scalar_count,
                ) {
                    return Some(found);
                }
            } else if !item.is_empty() && !item.starts_with('|') && !item.starts_with('>') {
                let item_offset = offset + leading + trimmed.find(item).unwrap_or(0);
                let span = yaml_plain_span(item, item_offset)?;
                scalar_count += 1;
                if current == wanted || ordinal == Some(scalar_count) {
                    return Some(span);
                }
            }
            offset += raw.len();
            continue;
        }
        let Some(colon) = find_yaml_colon(trimmed) else {
            offset += raw.len();
            continue;
        };
        let key = trimmed[..colon].trim().trim_matches(['"', '\'']);
        if key.is_empty() {
            offset += raw.len();
            continue;
        }
        let current = if parent.is_empty() {
            key.to_string()
        } else {
            format!("{parent}.{key}")
        };
        let value = trimmed[colon + 1..].trim_start();
        let value_offset = offset + leading + colon + 1 + trimmed[colon + 1..].len() - value.len();
        if value.is_empty() || value.starts_with('|') || value.starts_with('>') {
            stack.push((indent, current));
        } else if value.starts_with('{') {
            if let Some(found) = locate_flow_scalar_in(
                value,
                value_offset,
                &current,
                wanted,
                ordinal,
                &mut scalar_count,
            ) {
                return Some(found);
            }
        } else if value.starts_with('[') {
            if let Some(found) = locate_flow_sequence_in(
                value,
                value_offset,
                &current,
                wanted,
                ordinal,
                &mut scalar_count,
            ) {
                return Some(found);
            }
        }
        offset += raw.len();
    }
    None
}

fn find_yaml_colon(text: &str) -> Option<usize> {
    let mut quote = None;
    let mut depth = 0usize;
    for (index, ch) in text.char_indices() {
        match (quote, ch) {
            (Some(q), c) if q == c => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(ch),
            (None, '{' | '[') => depth += 1,
            (None, '}' | ']') => depth = depth.saturating_sub(1),
            (None, ':') if depth == 0 => return Some(index),
            _ => {}
        }
    }
    None
}

fn yaml_plain_span(value: &str, offset: usize) -> Option<(usize, usize, Option<char>)> {
    let value = value
        .split_once(" #")
        .map(|(v, _)| v.trim_end())
        .unwrap_or(value);
    if value.is_empty() {
        return None;
    }
    let quote = value.chars().next().filter(|ch| *ch == '\'' || *ch == '"');
    Some((offset, offset + value.len(), quote))
}

fn locate_flow_scalar_in(
    value: &str,
    offset: usize,
    prefix: &str,
    wanted: &str,
    ordinal: Option<usize>,
    scalar_count: &mut usize,
) -> Option<(usize, usize, Option<char>)> {
    let end = value.rfind('}')?;
    let body = &value[1..end];
    let mut cursor = 0usize;
    while cursor < body.len() {
        while cursor < body.len()
            && (body.as_bytes()[cursor].is_ascii_whitespace() || body.as_bytes()[cursor] == b',')
        {
            cursor += 1;
        }
        if cursor >= body.len() {
            break;
        }
        let colon = find_yaml_colon(&body[cursor..])? + cursor;
        let key = body[cursor..colon].trim().trim_matches(['"', '\'']);
        let value_start =
            colon + 1 + body[colon + 1..].len() - body[colon + 1..].trim_start().len();
        let rest = &body[value_start..];
        let value_end = flow_value_end(rest);
        let child = if prefix.is_empty() {
            key.to_string()
        } else {
            format!("{prefix}.{key}")
        };
        let raw = &rest[..value_end];
        let item = raw.trim();
        let item_offset = offset + 1 + value_start + raw.len() - raw.trim_start().len();
        if item.starts_with('{') {
            if let Some(found) =
                locate_flow_scalar_in(item, item_offset, &child, wanted, ordinal, scalar_count)
            {
                return Some(found);
            }
        } else if item.starts_with('[') {
            if let Some(found) =
                locate_flow_sequence_in(item, item_offset, &child, wanted, ordinal, scalar_count)
            {
                return Some(found);
            }
        } else if let Some(span) = yaml_plain_span(item, item_offset) {
            *scalar_count += 1;
            if child == wanted || ordinal == Some(*scalar_count) {
                return Some(span);
            }
        }
        cursor = value_start + value_end;
        if body.as_bytes().get(cursor) == Some(&b',') {
            cursor += 1;
        }
    }
    None
}

fn locate_flow_sequence_in(
    value: &str,
    offset: usize,
    prefix: &str,
    wanted: &str,
    ordinal: Option<usize>,
    scalar_count: &mut usize,
) -> Option<(usize, usize, Option<char>)> {
    let end = value.rfind(']')?;
    let body = &value[1..end];
    let mut cursor = 0usize;
    let mut index = 0usize;
    while cursor < body.len() {
        while cursor < body.len()
            && (body.as_bytes()[cursor].is_ascii_whitespace() || body.as_bytes()[cursor] == b',')
        {
            cursor += 1;
        }
        if cursor >= body.len() {
            break;
        }
        let end_value = flow_value_end(&body[cursor..]);
        let raw = &body[cursor..cursor + end_value];
        let item = raw.trim();
        let item_offset = offset + 1 + cursor + raw.len() - raw.trim_start().len();
        let child = format!("{prefix}[{index}]");
        if let Some(span) = yaml_plain_span(item, item_offset) {
            *scalar_count += 1;
            if child == wanted || ordinal == Some(*scalar_count) {
                return Some(span);
            }
        }
        index += 1;
        cursor += end_value;
    }
    None
}

fn flow_value_end(value: &str) -> usize {
    let mut quote = None;
    let mut depth = 0usize;
    for (index, ch) in value.char_indices() {
        match (quote, ch) {
            (Some(q), c) if q == c => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(ch),
            (None, '{' | '[') => depth += 1,
            (None, '}' | ']') if depth > 0 => depth -= 1,
            (None, ',') if depth == 0 => return index,
            _ => {}
        }
    }
    value.len()
}

fn render_yaml_scalar(value: &str, quote: Option<char>) -> String {
    match quote {
        Some('"') => format!("\"{}\"", escape_yaml_double_quoted(value)),
        Some('\'') => format!("'{}'", value.replace('\'', "''")),
        _ if is_safe_yaml_plain(value) => value.to_string(),
        _ => format!("\"{}\"", escape_yaml_double_quoted(value)),
    }
}

fn escape_yaml_double_quoted(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn is_safe_yaml_plain(value: &str) -> bool {
    if value.is_empty() || value.trim() != value || value.contains(['\n', '\r']) {
        return false;
    }
    if value.starts_with([
        '-', '?', ':', '{', '}', '[', ']', ',', '&', '*', '#', '!', '|', '>', '\'', '"', '%', '@',
        '`',
    ]) || value.contains(" #")
    {
        return false;
    }
    if value
        .char_indices()
        .any(|(i, c)| c == ':' && value[i + 1..].starts_with(char::is_whitespace))
    {
        return false;
    }
    !matches!(
        serde_yaml::from_str::<Value>(value),
        Ok(Value::Bool(_) | Value::Number(_) | Value::Null)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const YAML_SIMPLE: &str = r#"
greeting: Hello
farewell: Goodbye
"#;

    #[test]
    fn test_parse_simple_yaml() {
        let parser = YamlParser::new();
        let result = parser.parse_bytes(YAML_SIMPLE.as_bytes()).unwrap();

        assert_eq!(result.segments.len(), 2);
        assert!(result.segments.iter().any(|s| s.source == "Hello"));
        assert!(result.segments.iter().any(|s| s.source == "Goodbye"));
    }

    const YAML_NESTED: &str = r#"
messages:
  welcome: Welcome to our app
  errors:
    not_found: Page not found
    server: Server error
  buttons:
    submit: Submit
    cancel: Cancel
"#;

    #[test]
    fn test_parse_nested_yaml() {
        let parser = YamlParser::new();
        let result = parser.parse_bytes(YAML_NESTED.as_bytes()).unwrap();

        assert_eq!(result.segments.len(), 5);

        // Check key paths are preserved
        let welcome = result
            .segments
            .iter()
            .find(|s| s.source == "Welcome to our app")
            .unwrap();
        assert_eq!(
            welcome.properties.get("key"),
            Some(&"messages.welcome".to_string())
        );

        let not_found = result
            .segments
            .iter()
            .find(|s| s.source == "Page not found")
            .unwrap();
        assert_eq!(
            not_found.properties.get("key"),
            Some(&"messages.errors.not_found".to_string())
        );
    }

    const YAML_RAILS: &str = r#"
en:
  hello: Hello World
  views:
    home: Home
    about: About Us
"#;

    #[test]
    fn test_parse_rails_i18n() {
        let parser = YamlParser::new();
        let result = parser.parse_bytes(YAML_RAILS.as_bytes()).unwrap();

        // Should detect language from top-level key
        assert_eq!(result.source_lang, Some("en".to_string()));
        assert_eq!(result.segments.len(), 3);
    }

    const YAML_WITH_ARRAY: &str = r#"
items:
  - First item
  - Second item
  - Third item
"#;

    #[test]
    fn test_parse_yaml_array() {
        let parser = YamlParser::new();
        let result = parser.parse_bytes(YAML_WITH_ARRAY.as_bytes()).unwrap();

        assert_eq!(result.segments.len(), 3);

        let first = result
            .segments
            .iter()
            .find(|s| s.source == "First item")
            .unwrap();
        assert_eq!(first.properties.get("key"), Some(&"items[0]".to_string()));
    }

    #[test]
    fn template_export_changes_scalar_without_losing_comments_or_order() {
        let parser = YamlParser::new();
        let input = "# keep this\nfirst: Hello\nsecond: World\n";
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        parsed.segments[0].target = "Bonjour".into();
        let path =
            std::env::temp_dir().join(format!("housecat-yaml-{}.yaml", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.contains("# keep this"));
        assert!(output.contains("first: Bonjour"));
        assert!(output.contains("second: World"));
    }

    #[test]
    fn template_export_addresses_yaml_key_instead_of_duplicate_comment_text() {
        let input = "# Hello\nroot:\n  greeting: Hello\n";
        let parser = YamlParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        parsed.segments[0].target = "こんにちは".into();
        let path = std::env::temp_dir().join(format!(
            "housecat-yaml-address-{}.yml",
            uuid::Uuid::new_v4()
        ));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.starts_with("# Hello\n"));
        assert!(output.contains("greeting: こんにちは"));
    }

    #[test]
    fn template_export_updates_sequence_scalar_without_relocating_the_item() {
        let input = "items:\n  - first\n  - second\nother: keep\n";
        let parser = YamlParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        let first = parsed
            .segments
            .iter_mut()
            .find(|segment| segment.properties.get("key").map(String::as_str) == Some("items[0]"))
            .unwrap();
        first.target = "Hello: world".into();
        let path = std::env::temp_dir().join(format!(
            "housecat-yaml-sequence-{}.yaml",
            uuid::Uuid::new_v4()
        ));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        let reparsed: serde_yaml::Value = serde_yaml::from_str(&output).unwrap();
        assert_eq!(reparsed["items"][0].as_str(), Some("Hello: world"));
        assert_eq!(reparsed["items"][1].as_str(), Some("second"));
        assert_eq!(reparsed["other"].as_str(), Some("keep"));
    }

    #[test]
    fn template_export_updates_flow_mapping_scalar_without_replacing_siblings() {
        let input = "labels: { greeting: Hello, farewell: Goodbye }\nother: keep\n";
        let parser = YamlParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        let greeting = parsed
            .segments
            .iter_mut()
            .find(|segment| {
                segment.properties.get("key").map(String::as_str) == Some("labels.greeting")
            })
            .unwrap();
        greeting.target = "Hello: world".into();
        let path =
            std::env::temp_dir().join(format!("housecat-yaml-flow-{}.yaml", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        let reparsed: serde_yaml::Value = serde_yaml::from_str(&output).unwrap();
        assert_eq!(
            reparsed["labels"]["greeting"].as_str(),
            Some("Hello: world")
        );
        assert_eq!(reparsed["labels"]["farewell"].as_str(), Some("Goodbye"));
        assert_eq!(reparsed["other"].as_str(), Some("keep"));
    }
}
