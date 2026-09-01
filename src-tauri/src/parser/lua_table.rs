//! Lua string-table parser
//!
//! Handles the localization format used by LÖVE/MoonScript games (LocJAM kits
//! among them), where all translatable text lives in a Lua table:
//!
//! ```lua
//! local t = {}
//!
//! t[1] = "I can't do that."  -- {TEXT, input.moon}
//! t.glyph_duration = 0.1
//!
//! return t
//! ```
//!
//! Keys are preserved so a translated file drops straight back into the game.
//! Trailing comments carry the speaker tag and defining source file, which are
//! kept as segment context.

use std::path::Path;

use regex::Regex;

use super::common::*;
use crate::models::FileFormat;

/// Key under which the original file is carried through a round trip so export
/// can rewrite strings in place instead of regenerating the file.
pub const TEMPLATE_KEY: &str = "lua_template";

/// Characters that form a valid escape sequence after a backslash.
fn is_escape_char(c: char) -> bool {
    matches!(
        c,
        'n' | 'r' | 't' | 'a' | 'b' | 'f' | 'v' | '\\' | '"' | '\''
    ) || c.is_ascii_digit()
}

pub struct LuaTableParser {
    entry_patterns: Vec<Regex>,
}

impl LuaTableParser {
    pub fn new() -> Self {
        // Keep matching line-oriented: rendering can then replace only the
        // string literal and preserve all unrelated bytes in the template.
        let key = r#"(?<key>-?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?|[A-Za-z_][A-Za-z0-9_]*|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')"#;
        let patterns = [
            format!(
                r#"^(?<indent>\s*)(?<lhs>[A-Za-z_][A-Za-z0-9_]*\s*(?:\[\s*{key}\s*\]|\.\s*(?<key_field>[A-Za-z_][A-Za-z0-9_]*))\s*=\s*)(?<quote>")(?<value>(?:[^"\\]|\\.)*)"(?<trailing>\s*(?:--(?<comment>.*))?)$"#
            ),
            format!(
                r#"^(?<indent>\s*)(?<lhs>[A-Za-z_][A-Za-z0-9_]*\s*(?:\[\s*{key}\s*\]|\.\s*(?<key_field>[A-Za-z_][A-Za-z0-9_]*))\s*=\s*)(?<quote>')(?<value>(?:[^'\\]|\\.)*)'(?<trailing>\s*(?:--(?<comment>.*))?)$"#
            ),
        ];
        Self {
            entry_patterns: patterns
                .into_iter()
                .map(|p| Regex::new(&p).expect("valid entry pattern"))
                .collect(),
        }
    }

    fn entry<'a>(&self, line: &'a str) -> Option<regex::Captures<'a>> {
        self.entry_patterns
            .iter()
            .find_map(|pattern| pattern.captures(line))
    }

    fn key(caps: &regex::Captures<'_>) -> ParserResult<String> {
        let key = caps
            .name("key")
            .or_else(|| caps.name("key_field"))
            .map(|m| m.as_str())
            .unwrap_or_default();
        if (key.starts_with('"') && key.ends_with('"'))
            || (key.starts_with('\'') && key.ends_with('\''))
        {
            let quote = key.chars().next().unwrap();
            let value = Self::decode_key_literal(&key[1..key.len() - 1], quote)?;
            Ok(Self::string_identity_bytes(&value))
        } else if let Some(field) = key.strip_prefix('.') {
            Ok(Self::string_identity(field))
        } else if key.parse::<f64>().is_ok() {
            Ok(format!("n:{}", Self::canonical_key(key)))
        } else {
            Ok(Self::string_identity(key))
        }
    }

    fn string_identity(value: &str) -> String {
        Self::string_identity_bytes(value.as_bytes())
    }

    fn string_identity_bytes(value: &[u8]) -> String {
        let mut identity = String::from("s:");
        for byte in value {
            identity.push_str(&format!("{byte:02x}"));
        }
        identity
    }

    fn decode_string_identity_bytes(identity: &str) -> Option<Vec<u8>> {
        let bytes = identity.strip_prefix("s:")?;
        if bytes.len() % 2 != 0 {
            return None;
        }
        (0..bytes.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&bytes[index..index + 2], 16))
            .collect::<Result<Vec<_>, _>>()
            .ok()
    }

    /// Decode a Lua short-string literal used as a table key.
    ///
    /// This deliberately does not share [`Self::unescape`], whose permissive
    /// handling is part of the translation-value round-trip contract. Keys
    /// need strict Lua semantics so equivalent spellings receive one identity
    /// and malformed spellings cannot pass semantic collision validation.
    fn decode_key_literal(value: &str, _quote: char) -> ParserResult<Vec<u8>> {
        let mut out = Vec::with_capacity(value.len());
        let mut chars = value.chars().peekable();

        while let Some(c) = chars.next() {
            if c != '\\' {
                let mut encoded = [0; 4];
                out.extend_from_slice(c.encode_utf8(&mut encoded).as_bytes());
                continue;
            }

            let Some(escaped) = chars.next() else {
                return Err(ParserError::Unsupported(
                    "Lua table contains a key with a trailing escape".to_string(),
                ));
            };

            match escaped {
                'a' => out.push(0x07),
                'b' => out.push(0x08),
                'f' => out.push(0x0c),
                'n' => out.push(b'\n'),
                'r' => out.push(b'\r'),
                't' => out.push(b'\t'),
                'v' => out.push(0x0b),
                '\\' => out.push(b'\\'),
                '"' => out.push(b'"'),
                '\'' => out.push(b'\''),
                '\n' => out.push(b'\n'),
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    out.push(b'\n');
                }
                'z' => {
                    while chars
                        .peek()
                        .is_some_and(|next| next.is_ascii_whitespace())
                    {
                        chars.next();
                    }
                }
                'x' => {
                    let Some(first) = chars.next() else {
                        return Err(ParserError::Unsupported(
                            "Lua table contains an incomplete hexadecimal key escape".to_string(),
                        ));
                    };
                    let Some(second) = chars.next() else {
                        return Err(ParserError::Unsupported(
                            "Lua table contains an incomplete hexadecimal key escape".to_string(),
                        ));
                    };
                    let Some(first) = first.to_digit(16) else {
                        return Err(ParserError::Unsupported(
                            "Lua table contains an invalid hexadecimal key escape".to_string(),
                        ));
                    };
                    let Some(second) = second.to_digit(16) else {
                        return Err(ParserError::Unsupported(
                            "Lua table contains an invalid hexadecimal key escape".to_string(),
                        ));
                    };
                    out.push((first * 16 + second) as u8);
                }
                digit @ '0'..='9' => {
                    let mut number = digit.to_digit(10).unwrap();
                    for _ in 0..2 {
                        let Some(next) = chars.peek().copied() else {
                            break;
                        };
                        let Some(next) = next.to_digit(10) else {
                            break;
                        };
                        chars.next();
                        number = number * 10 + next;
                    }
                    if number > u8::MAX as u32 {
                        return Err(ParserError::Unsupported(
                            "Lua table contains an out-of-range decimal key escape".to_string(),
                        ));
                    }
                    out.push(number as u8);
                }
                _ => {
                    return Err(ParserError::Unsupported(
                        "Lua table contains an invalid key escape".to_string(),
                    ));
                }
            }
        }

        Ok(out)
    }

    /// Encode key bytes deterministically for a standalone double-quoted Lua
    /// string. Unlike [`Self::escape`], every literal backslash is escaped so
    /// a key containing the two characters `\\n` cannot become a newline key.
    fn escape_key(value: &[u8], quote: char) -> String {
        let mut out = String::with_capacity(value.len());
        let mut index = 0;

        while index < value.len() {
            let byte = value[index];
            match byte {
                b'\\' => out.push_str("\\\\"),
                b'\n' => out.push_str("\\n"),
                b'\r' => out.push_str("\\r"),
                b'\t' => out.push_str("\\t"),
                0x07 => out.push_str("\\a"),
                0x08 => out.push_str("\\b"),
                0x0b => out.push_str("\\v"),
                0x0c => out.push_str("\\f"),
                0 => out.push_str("\\x00"),
                b if b == quote as u8 => {
                    out.push('\\');
                    out.push(quote);
                }
                0x20..=0x7e => out.push(byte as char),
                _ => {
                    let remaining = &value[index..];
                    if let Ok(text) = std::str::from_utf8(remaining) {
                        if let Some(character) = text.chars().next() {
                            if !character.is_control() {
                                out.push(character);
                                index += character.len_utf8();
                                continue;
                            }
                        }
                    }
                    out.push_str(&format!("\\x{byte:02X}"));
                }
            }
            index += 1;
        }

        out
    }

    /// Lua compares numeric table keys by value, so equivalent spellings such
    /// as `1`, `01`, `1.0`, and `1e0` must share one semantic key.
    fn canonical_key(key: &str) -> String {
        if let Ok(number) = key.parse::<f64>() {
            if number.is_finite() {
                return if number == 0.0 { "0".to_string() } else { number.to_string() };
            }
        }
        key.to_string()
    }

    fn escape_with_quote(value: &str, quote: char) -> String {
        if quote == '\'' {
            let chars: Vec<char> = value.chars().collect();
            let mut out = String::with_capacity(value.len());
            let mut index = 0;
            while index < chars.len() {
                if chars[index] == '\\' {
                    let start = index;
                    while index < chars.len() && chars[index] == '\\' {
                        index += 1;
                    }
                    if index < chars.len() && chars[index] == quote {
                        // Every literal slash needs two serialized slashes;
                        // the delimiter itself needs one additional escape.
                        for _ in 0..(2 * (index - start) + 1) {
                            out.push('\\');
                        }
                        out.push(quote);
                        index += 1;
                    } else {
                        out.push_str(&Self::escape(&chars[start..index].iter().collect::<String>()));
                    }
                } else {
                    if chars[index] == quote {
                        out.push('\\');
                    }
                    out.push_str(&Self::escape(&chars[index].to_string()));
                    index += 1;
                }
            }
            return out;
        }
        Self::escape(value)
    }

    /// Decode a Lua double-quoted string body.
    pub fn unescape(value: &str) -> String {
        let mut out = String::with_capacity(value.len());
        let mut chars = value.chars();

        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('a') => out.push('\u{7}'),
                Some('b') => out.push('\u{8}'),
                Some('f') => out.push('\u{c}'),
                Some('v') => out.push('\u{b}'),
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('\'') => out.push('\''),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        }

        out
    }

    /// Encode text as the body of a Lua double-quoted string.
    ///
    /// Newlines become `\n` escapes so an entry always stays on one line.
    /// Escape sequences already written out by hand — translators routinely type
    /// `\n` for a line break when working in a spreadsheet — are passed through
    /// rather than doubled, so they reach the game as escapes.
    pub fn escape(value: &str) -> String {
        let mut out = String::with_capacity(value.len());
        let mut chars = value.chars().peekable();

        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.peek() {
                    Some(&next) if is_escape_char(next) => {
                        out.push('\\');
                        out.push(next);
                        chars.next();
                    }
                    _ => out.push_str("\\\\"),
                },
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                _ => out.push(c),
            }
        }

        out
    }

    /// Split a `{TAG, file.moon}` comment into its tag and defining file.
    fn parse_comment(comment: &str) -> (Option<String>, Option<String>) {
        let trimmed = comment.trim();
        let inner = trimmed
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .unwrap_or(trimmed);

        let mut parts = inner.splitn(2, ',');
        let tag = parts
            .next()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let file = parts
            .next()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        (tag, file)
    }

    fn parse_str(&self, content: &str) -> ParserResult<ParsedFile> {
        let mut segments = Vec::new();

        for (index, line) in content.lines().enumerate() {
            let Some(caps) = self.entry(line) else {
                continue;
            };

            let key = Self::key(&caps)?;
            let source = Self::unescape(&caps["value"]);
            let comment = caps.name("comment").map(|m| m.as_str().to_string());
            let (tag, origin) = comment
                .as_deref()
                .map(Self::parse_comment)
                .unwrap_or((None, None));

            let mut properties = std::collections::HashMap::new();
            properties.insert("line".to_string(), (index + 1).to_string());
            if let Some(ref tag) = tag {
                properties.insert("tag".to_string(), tag.clone());
            }
            if let Some(ref origin) = origin {
                properties.insert("origin_file".to_string(), origin.clone());
            }

            let mut notes = Vec::new();
            if let Some(ref tag) = tag {
                notes.push(format!("Tag: {}", tag));
            }
            if let Some(ref origin) = origin {
                notes.push(format!("Defined in: {}", origin));
            }

            // Context shown in the editor: "TAG, file.moon" when available.
            let context = match (&tag, &origin) {
                (Some(tag), Some(origin)) => Some(format!("{}, {}", tag, origin)),
                (Some(tag), None) => Some(tag.clone()),
                _ => None,
            };

            segments.push(ParsedSegment {
                id: Some(key),
                source,
                target: String::new(),
                state: None,
                notes,
                context,
                max_length: None,
                properties,
            });
        }

        let mut metadata = FileMetadata::default();
        metadata
            .properties
            .insert(TEMPLATE_KEY.to_string(), content.to_string());

        Ok(ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Lua,
            metadata,
        })
    }

    /// Rewrite the strings of `template` with the translated text of `file`,
    /// leaving every other line (comments, non-string fields) untouched.
    fn render_with_template(&self, template: &str, file: &ParsedFile) -> ParserResult<String> {
        let translations: std::collections::HashMap<String, (&str, bool)> = file
            .segments
            .iter()
            .filter_map(|s| {
                let key = s.id.as_deref()?;
                let text = if s.target.is_empty() {
                    s.source.as_str()
                } else {
                    s.target.as_str()
                };
                Some((key.to_string(), (text, !s.target.is_empty())))
            })
            .collect();

        let mut out = String::with_capacity(template.len());
        for chunk in template.split_inclusive('\n') {
            let (line, eol) = match chunk.strip_suffix('\n') {
                Some(line) if line.ends_with('\r') => (&line[..line.len() - 1], "\r\n"),
                Some(line) => (line, "\n"),
                None => (chunk, ""),
            };
            match self.entry(line) {
                Some(caps) => match translations.get(&Self::key(&caps)?) {
                    Some((_, false)) => out.push_str(line),
                    Some((text, true)) => {
                        out.push_str(&caps["indent"]);
                        out.push_str(&caps["lhs"]);
                        let quote = caps["quote"].chars().next().unwrap();
                        out.push(quote);
                        out.push_str(&Self::escape_with_quote(text, quote));
                        out.push(quote);
                        out.push_str(&caps["trailing"]);
                    }
                    None => out.push_str(line),
                },
                None => out.push_str(line),
            }
            out.push_str(eol);
        }

        Ok(out)
    }

    /// Build a Lua table file from scratch, used when no template is available.
    fn render_standalone(&self, file: &ParsedFile) -> String {
        let mut out = String::from("local t = {}\n\n");

        for segment in &file.segments {
            let Some(key) = segment.id.as_deref() else {
                continue;
            };
            let text = if segment.target.is_empty() {
                &segment.source
            } else {
                &segment.target
            };
            let rendered_key = if let Some(string_key) = Self::decode_string_identity_bytes(key) {
                format!("\"{}\"", Self::escape_key(&string_key, '"'))
            } else if let Some(number_key) = key.strip_prefix("n:") {
                number_key.to_string()
            } else {
                format!("\"{}\"", Self::escape_key(key.as_bytes(), '"'))
            };
            out.push_str(&format!("t[{}] = \"{}\"", rendered_key, Self::escape(text)));
            if let Some(ref context) = segment.context {
                out.push_str(&format!("  -- {{{}}}", context));
            }
            out.push('\n');
        }

        out.push_str("\nreturn t\n");
        out
    }

    fn validate_shape(&self, content: &str, parsed: &ParsedFile) -> ParserResult<()> {
        let assignment = Regex::new(
            r#"^\s*[A-Za-z_][A-Za-z0-9_]*(?:\s*\.\s*[A-Za-z_][A-Za-z0-9_]*|\s*\[[^\]]+\])\s*=\s*(?<rhs>.*)$"#,
        ).unwrap();
        for line in content.lines() {
            if let Some(caps) = assignment.captures(line) {
                let rhs = caps["rhs"].trim_start();
                if rhs.starts_with('{')
                    || ((rhs.starts_with('"') || rhs.starts_with('\''))
                        && self.entry(line).is_none())
                {
                    return Err(ParserError::Unsupported(
                        "Lua table contains an unsupported or nested assignment".to_string(),
                    ));
                }
            }
        }
        let mut ids = std::collections::HashSet::new();
        for segment in &parsed.segments {
            if !ids.insert(segment.id.clone().unwrap_or_default()) {
                return Err(ParserError::Unsupported(
                    "Lua table contains colliding semantic keys".to_string(),
                ));
            }
        }
        Ok(())
    }
}

impl Default for LuaTableParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for LuaTableParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        let mut parsed = self.parse_bytes(&data)?;
        parsed.metadata.original_file = path.file_name().map(|n| n.to_string_lossy().to_string());
        Ok(parsed)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let content = String::from_utf8(data.to_vec())
            .map_err(|e| ParserError::Encoding(format!("Lua files must be UTF-8: {}", e)))?;
        let parsed = self.parse_str(&content)?;
        if parsed.segments.is_empty() && content.contains("return") {
            return Err(ParserError::Unsupported(
                "Lua table shape is unsupported; no translatable string entries were found"
                    .to_string(),
            ));
        }
        let dynamic =
            Regex::new(r"(?m)^\s*[A-Za-z_][A-Za-z0-9_]*\s*\[\s*[A-Za-z_][A-Za-z0-9_]*\s*\]\s*=")
                .unwrap();
        if dynamic.is_match(&content) {
            return Err(ParserError::Unsupported(
                "Lua table uses dynamic keys, which cannot be exported safely".to_string(),
            ));
        }
        self.validate_shape(&content, &parsed)?;
        Ok(parsed)
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        let output = match file.metadata.properties.get(TEMPLATE_KEY) {
            Some(template) => self.render_with_template(template, file)?,
            None => self.render_standalone(file),
        };
        std::fs::write(path, output)?;
        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["lua"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"-- header comment
local t = {}

t.glyph_duration = 0.1

t[1] = "I can't do that."  -- {TEXT, input.moon}
t[10] = "Here it is."  -- {INES, rooms/present.moon}
t[99] = "He said \"hi\".\nThen left."  -- {LEE, rooms/present.moon}
t[100] = "no comment here"

return t
"#;

    const OFFICIAL_LIKE_CREDITS: &str = r#"local t = {}
t.credits = {
  { "HouseCat", "Localization tool" },
  { "Ada Lovelace", "Writer" },
  { "Grace Hopper", "Engineering" },
  { "日本語", "翻訳" },
}
t.version = "1.0"
return t
"#;

    fn parse(content: &str) -> ParsedFile {
        LuaTableParser::new()
            .parse_bytes(content.as_bytes())
            .unwrap()
    }

    #[test]
    fn parses_entries_and_skips_other_statements() {
        let parsed = parse(SAMPLE);
        assert_eq!(parsed.segments.len(), 4);
        assert_eq!(
            parsed
                .segments
                .iter()
                .map(|s| s.id.clone().unwrap())
                .collect::<Vec<_>>(),
            vec!["n:1", "n:10", "n:99", "n:100"]
        );
        assert_eq!(parsed.segments[0].source, "I can't do that.");
        assert!(parsed.segments.iter().all(|s| s.target.is_empty()));
    }

    #[test]
    fn decodes_escapes() {
        let parsed = parse(SAMPLE);
        assert_eq!(parsed.segments[2].source, "He said \"hi\".\nThen left.");
    }

    #[test]
    fn keeps_tag_and_origin_as_context() {
        let parsed = parse(SAMPLE);
        assert_eq!(
            parsed.segments[1].context.as_deref(),
            Some("INES, rooms/present.moon")
        );
        assert_eq!(
            parsed.segments[1].properties.get("tag").map(String::as_str),
            Some("INES")
        );
        assert_eq!(
            parsed.segments[1]
                .properties
                .get("origin_file")
                .map(String::as_str),
            Some("rooms/present.moon")
        );
        assert!(parsed.segments[3].context.is_none());
    }

    #[test]
    fn export_rewrites_strings_and_preserves_everything_else() {
        let parser = LuaTableParser::new();
        let mut parsed = parse(SAMPLE);
        parsed.segments[0].target = "それはできない。".to_string();
        parsed.segments[2].target = "「やあ」と言って\n去った。".to_string();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("text_translated.lua");
        parser.write_file(&out, &parsed).unwrap();
        let written = std::fs::read_to_string(&out).unwrap();

        assert!(written.contains(r#"t[1] = "それはできない。"  -- {TEXT, input.moon}"#));
        // Newlines stay escaped so each entry remains a single line.
        assert!(written
            .contains(r#"t[99] = "「やあ」と言って\n去った。"  -- {LEE, rooms/present.moon}"#));
        // Untranslated entries keep their source text.
        assert!(written.contains(r#"t[10] = "Here it is.""#));
        assert!(written.contains("t.glyph_duration = 0.1"));
        assert!(written.starts_with("-- header comment\n"));
        assert!(written.ends_with("return t\n"));
    }

    #[test]
    fn hand_written_escapes_survive_export() {
        let parser = LuaTableParser::new();
        let mut parsed = parse(SAMPLE);
        // Typed as two characters in a spreadsheet, meant as a line break.
        parsed.segments[0].target = r"一行目\n二行目".to_string();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        let written = std::fs::read_to_string(&out).unwrap();

        assert!(
            written.contains(r#"t[1] = "一行目\n二行目""#),
            "{}",
            written
        );
    }

    #[test]
    fn export_round_trips_through_the_parser() {
        let parser = LuaTableParser::new();
        let mut parsed = parse(SAMPLE);
        parsed.segments[0].target = "テスト \"引用\" \\ 終わり".to_string();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();

        let reparsed = parser.parse_file(&out).unwrap();
        assert_eq!(reparsed.segments.len(), parsed.segments.len());
        assert_eq!(reparsed.segments[0].source, "テスト \"引用\" \\ 終わり");
        assert_eq!(reparsed.segments[2].source, parsed.segments[2].source);
    }

    #[test]
    fn writes_a_valid_table_without_a_template() {
        let parser = LuaTableParser::new();
        let mut parsed = parse(SAMPLE);
        parsed.metadata.properties.clear();
        parsed.segments[0].target = "はい".to_string();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        let written = std::fs::read_to_string(&out).unwrap();

        assert!(written.starts_with("local t = {}\n"));
        assert!(written.contains(r#"t[1] = "はい"  -- {TEXT, input.moon}"#));
        assert!(written.ends_with("return t\n"));
        assert_eq!(
            parser
                .parse_bytes(written.as_bytes())
                .unwrap()
                .segments
                .len(),
            4
        );
    }

    #[test]
    fn parses_common_named_and_quoted_keys_without_changing_untranslated_source() {
        let input = "local t = {}\n  t[\"menu.play\"] = 'Play \\\'now\\\'' -- menu\n t.pause = \"Pause\"\nreturn t\n";
        let parser = LuaTableParser::new();
        let parsed = parser.parse_bytes(input.as_bytes()).unwrap();

        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].id.as_deref(), Some("s:6d656e752e706c6179"));
        assert_eq!(parsed.segments[0].source, "Play 'now'");
        assert_eq!(parsed.segments[1].id.as_deref(), Some("s:7061757365"));

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        assert_eq!(std::fs::read_to_string(out).unwrap(), input);
    }

    #[test]
    fn rejects_nested_credit_tables_instead_of_succeeding_empty() {
        let err = LuaTableParser::new()
            .parse_bytes(OFFICIAL_LIKE_CREDITS.as_bytes())
            .unwrap_err();
        assert!(err.to_string().contains("unsupported"));
    }

    #[test]
    fn preserves_crlf_and_single_quote_style_when_translating() {
        let input = "t[1] = 'Hello'\r\nt[2] = \"Keep\"\r\n";
        let parser = LuaTableParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        parsed.segments[0].target = "こんにちは".to_string();
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        assert_eq!(
            std::fs::read_to_string(out).unwrap(),
            "t[1] = 'こんにちは'\r\nt[2] = \"Keep\"\r\n"
        );
    }

    #[test]
    fn rejects_dynamic_keys_and_colliding_semantic_ids() {
        assert!(LuaTableParser::new()
            .parse_bytes(b"t[key] = \"dynamic\"\n")
            .is_err());
        assert!(LuaTableParser::new()
            .parse_bytes(b"t[1] = \"one\"\nt[1.0] = \"also one\"\n")
            .is_err());
    }

    #[test]
    fn keeps_numeric_and_string_keys_distinct_and_round_trippable() {
        let parser = LuaTableParser::new();
        let mut parsed = parser
            .parse_bytes(b"t[1] = \"number\"\nt[\"1\"] = \"string\"\n")
            .unwrap();
        assert_eq!(parsed.segments[0].id.as_deref(), Some("n:1"));
        assert_eq!(parsed.segments[1].id.as_deref(), Some("s:31"));
        parsed.segments[0].target = "N".to_string();
        parsed.segments[1].target = "S".to_string();
        parsed.metadata.properties.clear();
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        let reparsed = parser.parse_file(&out).unwrap();
        assert_eq!(reparsed.segments.iter().map(|s| s.source.as_str()).collect::<Vec<_>>(), ["N", "S"]);
        assert!(reparsed.segments.iter().any(|s| s.id.as_deref() == Some("n:1")));
        assert!(reparsed.segments.iter().any(|s| s.id.as_deref() == Some("s:31")));
    }

    #[test]
    fn canonicalizes_negative_zero_numeric_keys() {
        assert!(LuaTableParser::new()
            .parse_bytes(b"t[-0] = \"a\"\nt[0.0] = \"b\"\n")
            .is_err());
    }

    #[test]
    fn string_identity_is_reversible_and_identifier_aliases_collide() {
        let parser = LuaTableParser::new();
        assert!(parser
            .parse_bytes(b"t.foo = \"a\"\nt[\"foo\"] = \"b\"\n")
            .is_err());
        let mut parsed = parser
            .parse_bytes("t[\"s:1|\u{65e5}\u{672c}\"] = \"value\"\n".as_bytes())
            .unwrap();
        parsed.metadata.properties.clear();
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        assert_eq!(parser.parse_file(&out).unwrap().segments[0].source, "value");
    }

    #[test]
    fn quotes_named_keys_in_standalone_output() {
        let parser = LuaTableParser::new();
        let mut parsed = parser
            .parse_bytes(b"t[\"menu.play\"] = \"Play\"\n")
            .unwrap();
        parsed.metadata.properties.clear();
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        assert!(std::fs::read_to_string(out)
            .unwrap()
            .contains("t[\"menu.play\"] = \"Play\""));
    }

    #[test]
    fn preserves_even_backslash_runs_before_single_quote() {
        let parser = LuaTableParser::new();
        let mut parsed = parser.parse_bytes(b"t[1] = 'old'\n").unwrap();
        parsed.segments[0].target = "slashes \\\\' quote".to_string();
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        let written = std::fs::read_to_string(out).unwrap();
        assert_eq!(written, "t[1] = 'slashes \\\\\\\\\\\' quote'\n");
    }

    #[test]
    fn round_trips_all_backslash_runs_before_single_quote() {
        let parser = LuaTableParser::new();
        for count in 0..=8 {
            let value = format!("prefix {}' suffix", "\\".repeat(count));
            let input = "t[1] = 'old'\n";
            let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
            parsed.segments[0].target = value.clone();
            let dir = tempfile::tempdir().unwrap();
            let out = dir.path().join("out.lua");
            parser.write_file(&out, &parsed).unwrap();
            let reparsed = parser.parse_file(&out).unwrap();
            assert_eq!(reparsed.segments[0].source, value, "slash count {count}");
        }
    }

    #[test]
    fn rejects_equivalent_numeric_key_spellings() {
        for input in [
            "t[1] = \"one\"\nt[01] = \"also one\"\n",
            "t[1] = \"one\"\nt[1.0] = \"also one\"\n",
            "t[1] = \"one\"\nt[1e0] = \"also one\"\n",
        ] {
            assert!(LuaTableParser::new().parse_bytes(input.as_bytes()).is_err());
        }
    }

    #[test]
    fn identifier_and_decimal_escaped_string_keys_collide() {
        let parser = LuaTableParser::new();
        assert!(parser
            .parse_bytes(b"t.foo = \"identifier\"\nt[\"\\102oo\"] = \"escaped\"\n")
            .is_err());
    }

    #[test]
    fn equivalent_decimal_and_hex_key_escapes_collide() {
        let parser = LuaTableParser::new();
        for input in [
            b"t[\"A\"] = \"literal\"\nt[\"\\65\"] = \"short decimal\"\n".as_slice(),
            b"t[\"A\"] = \"literal\"\nt[\"\\065\"] = \"padded decimal\"\n".as_slice(),
            b"t[\"foo\"] = \"literal\"\nt[\"\\x66oo\"] = \"hex\"\n".as_slice(),
        ] {
            assert!(parser.parse_bytes(input).is_err());
        }
    }

    #[test]
    fn decodes_lua_z_whitespace_key_escape() {
        let parser = LuaTableParser::new();
        let parsed = parser
            .parse_bytes(b"t[\"a\\z   b\"] = \"value\"\n")
            .unwrap();
        assert_eq!(parsed.segments[0].id.as_deref(), Some("s:6162"));
    }

    #[test]
    fn rejects_invalid_or_out_of_range_key_escapes() {
        let parser = LuaTableParser::new();
        for input in [
            b"t[\"bad\\q\"] = \"unknown\"\n".as_slice(),
            b"t[\"bad\\256\"] = \"out of range\"\n".as_slice(),
            b"t[\"bad\\x0\"] = \"short hex\"\n".as_slice(),
            b"t[\"bad\\xGG\"] = \"invalid hex\"\n".as_slice(),
        ] {
            assert!(parser.parse_bytes(input).is_err());
        }
    }

    #[test]
    fn standalone_key_codec_keeps_newline_and_literal_backslash_n_distinct() {
        let parser = LuaTableParser::new();
        let mut parsed = parser
            .parse_bytes(b"t[\"line\\n\"] = \"newline\"\nt[\"line\\\\n\"] = \"slash-n\"\n")
            .unwrap();
        assert_ne!(parsed.segments[0].id, parsed.segments[1].id);
        parsed.metadata.properties.clear();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        let written = std::fs::read_to_string(&out).unwrap();
        assert!(written.contains(r#"t["line\n"] = "newline""#));
        assert!(written.contains(r#"t["line\\n"] = "slash-n""#));

        let reparsed = parser.parse_file(&out).unwrap();
        assert_eq!(reparsed.segments.len(), 2);
        assert_eq!(reparsed.segments[0].id, parsed.segments[0].id);
        assert_eq!(reparsed.segments[1].id, parsed.segments[1].id);
    }

    #[test]
    fn standalone_key_codec_round_trips_quotes_backslashes_controls_and_unicode() {
        let parser = LuaTableParser::new();
        let mut parsed = parser
            .parse_bytes(
                "t[\"quote\\\" slash\\\\ tab\\t bell\\007 日本語\"] = \"value\"\n"
                    .as_bytes(),
            )
            .unwrap();
        parsed.metadata.properties.clear();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        let reparsed = parser.parse_file(&out).unwrap();
        assert_eq!(reparsed.segments[0].id, parsed.segments[0].id);
    }

    #[test]
    fn standalone_key_codec_preserves_typed_prefix_text() {
        let parser = LuaTableParser::new();
        let mut parsed = parser
            .parse_bytes(
                b"t[\"n:1\"] = \"string n\"\nt[\"s:31\"] = \"string s\"\nt[1] = \"number\"\n",
            )
            .unwrap();
        parsed.metadata.properties.clear();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        let reparsed = parser.parse_file(&out).unwrap();
        let ids = reparsed
            .segments
            .iter()
            .map(|segment| segment.id.as_deref().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(ids, vec!["s:6e3a31", "s:733a3331", "n:1"]);
    }

    #[test]
    fn template_translation_uses_decoded_key_identity() {
        let parser = LuaTableParser::new();
        let mut parsed = parser
            .parse_bytes(b"t[\"\\102oo\"] = \"source\"\n")
            .unwrap();
        assert_eq!(parsed.segments[0].id.as_deref(), Some("s:666f6f"));
        parsed.segments[0].target = "translated".to_string();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        assert_eq!(
            std::fs::read_to_string(&out).unwrap(),
            "t[\"\\102oo\"] = \"translated\"\n"
        );
    }
}
