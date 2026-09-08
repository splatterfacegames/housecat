//! Java Properties parser
//! 
//! Parses .properties files used in Java localization.
//! Format: key=value or key:value pairs, with support for Unicode escapes.

use std::path::Path;
use std::fs::File;
use std::io::{BufWriter, Write};

use crate::models::FileFormat;
use super::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserResult};

/// Java Properties parser
pub struct PropertiesParser;

impl PropertiesParser {
    pub fn new() -> Self {
        Self
    }

    /// Decode Unicode escapes (\uXXXX) and other escape sequences
    fn decode_value(s: &str) -> String {
        let mut result = String::with_capacity(s.len());
        let mut chars = s.chars().peekable();
        
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.peek() {
                    Some('u') => {
                        chars.next(); // consume 'u'
                        // Read 4 hex digits
                        let mut hex = String::with_capacity(4);
                        for _ in 0..4 {
                            if let Some(&h) = chars.peek() {
                                if h.is_ascii_hexdigit() {
                                    hex.push(chars.next().unwrap());
                                } else {
                                    break;
                                }
                            }
                        }
                        
                        if hex.len() == 4 {
                            if let Ok(code) = u32::from_str_radix(&hex, 16) {
                                if let Some(ch) = char::from_u32(code) {
                                    result.push(ch);
                                    continue;
                                }
                            }
                        }
                        // Invalid escape, keep as-is
                        result.push_str("\\u");
                        result.push_str(&hex);
                    }
                    Some('n') => {
                        chars.next();
                        result.push('\n');
                    }
                    Some('r') => {
                        chars.next();
                        result.push('\r');
                    }
                    Some('t') => {
                        chars.next();
                        result.push('\t');
                    }
                    Some('\\') => {
                        chars.next();
                        result.push('\\');
                    }
                    Some('=') | Some(':') | Some(' ') | Some('#') | Some('!') => {
                        result.push(chars.next().unwrap());
                    }
                    _ => {
                        result.push('\\');
                    }
                }
            } else {
                result.push(c);
            }
        }
        
        result
    }

    /// Encode string for properties format (escape special chars)
    fn encode_value(s: &str, escape_unicode: bool) -> String {
        let mut result = String::with_capacity(s.len() * 2);
        
        for c in s.chars() {
            match c {
                '\n' => result.push_str("\\n"),
                '\r' => result.push_str("\\r"),
                '\t' => result.push_str("\\t"),
                '\\' => result.push_str("\\\\"),
                '=' => result.push_str("\\="),
                ':' => result.push_str("\\:"),
                '#' => result.push_str("\\#"),
                '!' => result.push_str("\\!"),
                _ if escape_unicode && c as u32 > 127 => {
                    result.push_str(&format!("\\u{:04X}", c as u32));
                }
                _ => result.push(c),
            }
        }
        
        result
    }

    /// Encode key for properties format
    ///
    /// Every space is escaped: an unescaped space ends the key.
    fn encode_key(s: &str) -> String {
        let mut result = String::with_capacity(s.len() * 2);
        
        for c in s.chars() {
            match c {
                ' ' => result.push_str("\\ "),
                '=' => result.push_str("\\="),
                ':' => result.push_str("\\:"),
                '\\' => result.push_str("\\\\"),
                '#' => result.push_str("\\#"),
                '!' => result.push_str("\\!"),
                '\n' => result.push_str("\\n"),
                '\r' => result.push_str("\\r"),
                '\t' => result.push_str("\\t"),
                _ if c as u32 > 127 => {
                    result.push_str(&format!("\\u{:04X}", c as u32));
                }
                _ => result.push(c),
            }
        }
        
        result
    }
}

impl Default for PropertiesParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for PropertiesParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        // Properties files can be in various encodings
        // Try UTF-8 first, fall back to ISO-8859-1
        let content = match String::from_utf8(data.to_vec()) {
            Ok(s) => s,
            Err(_) => {
                // ISO-8859-1 decoding (bytes 0-255 map directly to Unicode)
                data.iter().map(|&b| b as char).collect()
            }
        };
        
        let mut segments = Vec::new();
        let mut comments: Vec<String> = Vec::new();
        let mut continuation = String::new();
        let mut in_continuation = false;
        
        for line in content.lines() {
            // Handle line continuation
            if in_continuation {
                let trimmed = line.trim_start();
                if line.ends_with('\\') && !line.ends_with("\\\\") {
                    continuation.push_str(&trimmed[..trimmed.len()-1]);
                    continue;
                } else {
                    continuation.push_str(trimmed);
                    in_continuation = false;
                }
            } else {
                let trimmed = line.trim();
                
                // Skip empty lines
                if trimmed.is_empty() {
                    // Empty line clears accumulated comments for next entry
                    if !comments.is_empty() {
                        comments.clear();
                    }
                    continue;
                }
                
                // Comment lines
                if trimmed.starts_with('#') || trimmed.starts_with('!') {
                    comments.push(trimmed[1..].trim().to_string());
                    continue;
                }
                
                // Check for line continuation
                if trimmed.ends_with('\\') && !trimmed.ends_with("\\\\") {
                    continuation = trimmed[..trimmed.len()-1].to_string();
                    in_continuation = true;
                    continue;
                }
                
                continuation = trimmed.to_string();
            }
            
            // Parse key=value or key:value or key value
            let line_to_parse = &continuation;
            let mut key = String::new();
            let mut chars = line_to_parse.chars().peekable();
            let mut escaped = false;
            
            // Parse key (can contain escaped special chars)
            while let Some(&c) = chars.peek() {
                if escaped {
                    key.push(c);
                    chars.next();
                    escaped = false;
                } else if c == '\\' {
                    chars.next();
                    escaped = true;
                } else if c == '=' || c == ':' || c == ' ' || c == '\t' {
                    break;
                } else {
                    key.push(c);
                    chars.next();
                }
            }
            
            // Skip separator and whitespace
            while let Some(&c) = chars.peek() {
                if c == '=' || c == ':' || c == ' ' || c == '\t' {
                    chars.next();
                    // After = or :, skip only leading whitespace
                    if c == '=' || c == ':' {
                        while chars.peek() == Some(&' ') || chars.peek() == Some(&'\t') {
                            chars.next();
                        }
                        break;
                    }
                } else {
                    break;
                }
            }
            
            // Rest is value
            let raw_value: String = chars.collect();
            let value = Self::decode_value(&raw_value);
            
            if !key.is_empty() {
                let key_decoded = Self::decode_value(&key);
                
                segments.push(ParsedSegment {
                    id: Some(key_decoded.clone()),
                    source: value,
                    target: String::new(),
                    state: None,
                    notes: comments.clone(),
                    context: Some(key_decoded),
                    max_length: None,
                    speaker: None,
                    properties: std::collections::HashMap::new(),
                });
                
                comments.clear();
            }
            
            continuation.clear();
        }

        Ok(ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Properties,
            metadata: FileMetadata::default(),
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        let output_file = File::create(path)?;
        let mut writer = BufWriter::new(output_file);
        
        // Write header comment
        writeln!(writer, "# Generated by HouseCat")?;
        writeln!(writer)?;
        
        for segment in &file.segments {
            // Write comments
            for note in &segment.notes {
                writeln!(writer, "# {note}")?;
            }
            
            let key = segment.id.as_ref()
                .or(segment.context.as_ref())
                .map(|s| s.as_str())
                .unwrap_or("unnamed");
            
            let value = if segment.target.is_empty() {
                &segment.source
            } else {
                &segment.target
            };
            
            // Encode and write
            let encoded_key = Self::encode_key(key);
            let encoded_value = Self::encode_value(value, true); // Escape non-ASCII as \uXXXX
            
            writeln!(writer, "{encoded_key}={encoded_value}")?;
        }

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["properties"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROPERTIES_SAMPLE: &str = r#"# Application strings
# Version 1.0

# Greeting message
hello=Hello, World!

# With Unicode escape
japanese=\u3053\u3093\u306B\u3061\u306F

# Multiline with continuation
long.text=This is a very long text that \
    spans multiple lines in the file.

# Special characters
special=Line1\nLine2\tTabbed

# Key with spaces (escaped)
key\ with\ spaces=Value for spaced key

# Colon separator
colon.key:Value with colon separator
"#;

    #[test]
    fn test_parse_properties() {
        let parser = PropertiesParser::new();
        let result = parser.parse_bytes(PROPERTIES_SAMPLE.as_bytes()).unwrap();
        
        assert!(result.segments.len() >= 4);
        
        // Check basic entry
        let hello = result.segments.iter().find(|s| s.context.as_deref() == Some("hello")).unwrap();
        assert_eq!(hello.source, "Hello, World!");
        
        // Check Unicode decoding
        let japanese = result.segments.iter().find(|s| s.context.as_deref() == Some("japanese")).unwrap();
        assert_eq!(japanese.source, "こんにちは");
        
        // Check line continuation
        let long = result.segments.iter().find(|s| s.context.as_deref() == Some("long.text")).unwrap();
        assert!(long.source.contains("spans multiple lines"));
        
        // Check escape sequences
        let special = result.segments.iter().find(|s| s.context.as_deref() == Some("special")).unwrap();
        assert!(special.source.contains('\n'));
        assert!(special.source.contains('\t'));
    }

    #[test]
    fn test_unicode_encoding() {
        let original = "Hello, 世界!";
        let encoded = PropertiesParser::encode_value(original, true);
        let decoded = PropertiesParser::decode_value(&encoded);
        assert_eq!(original, decoded);
    }

    #[test]
    fn test_key_encoding() {
        let key = "key with spaces=and:special#chars";
        let encoded = PropertiesParser::encode_key(key);
        assert!(encoded.contains("\\ "));
        assert!(!encoded.contains("s ")); // No unescaped space survives
        assert!(encoded.contains("\\="));
        assert!(encoded.contains("\\:"));
        assert!(encoded.contains("\\#"));
    }

    #[test]
    fn test_key_encoding_round_trip() {
        let parser = PropertiesParser::new();
        let key = "key with spaces=and:special#chars";
        let line = format!("{}=value\n", PropertiesParser::encode_key(key));
        let result = parser.parse_bytes(line.as_bytes()).unwrap();
        assert_eq!(result.segments.len(), 1);
        assert_eq!(result.segments[0].context.as_deref(), Some(key));
        assert_eq!(result.segments[0].source, "value");
    }
}
