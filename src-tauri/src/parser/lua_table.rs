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

use std::{ops::Range, path::Path};

use super::common::*;
use crate::models::FileFormat;

/// Key under which the original file is carried through a round trip so export
/// can rewrite strings in place instead of regenerating the file.
pub const TEMPLATE_KEY: &str = "lua_template";

#[derive(Debug, Clone)]
struct LuaEntry {
    /// Identifier immediately to the left of the assignment (`t` in
    /// `t[1] = ...`).  Keeping it until the file shape is known prevents an
    /// unrelated table such as `config.title` from becoming a segment.
    table: String,
    key: String,
    quote: char,
    value_span: Range<usize>,
    comment: Option<String>,
    line: usize,
}

/// Characters that form a valid escape sequence after a backslash.
fn is_escape_char(c: char) -> bool {
    matches!(
        c,
        'n' | 'r' | 't' | 'a' | 'b' | 'f' | 'v' | '\\' | '"' | '\''
    ) || c.is_ascii_digit()
}

pub struct LuaTableParser;

impl LuaTableParser {
    pub const fn new() -> Self {
        Self
    }

    fn is_identifier_start(byte: u8) -> bool {
        byte == b'_' || byte.is_ascii_alphabetic()
    }

    fn is_identifier_continue(byte: u8) -> bool {
        Self::is_identifier_start(byte) || byte.is_ascii_digit()
    }

    fn next_char_len(content: &str, index: usize) -> usize {
        content[index..]
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(1)
    }

    fn line_break_len(bytes: &[u8], index: usize) -> usize {
        match bytes.get(index) {
            Some(b'\r') if bytes.get(index + 1) == Some(&b'\n') => 2,
            Some(b'\r') | Some(b'\n') => 1,
            _ => 0,
        }
    }

    fn line_break_count(bytes: &[u8], start: usize, end: usize) -> usize {
        let mut count = 0;
        let mut index = start;
        while index < end {
            let width = Self::line_break_len(bytes, index);
            if width > 0 {
                count += 1;
                index += width;
            } else {
                index += 1;
            }
        }
        count
    }

    fn skip_lua_whitespace(bytes: &[u8], mut index: usize) -> usize {
        while let Some(byte) = bytes.get(index) {
            if byte.is_ascii_whitespace() {
                index += 1;
            } else {
                break;
            }
        }
        index
    }

    fn skip_horizontal_whitespace(bytes: &[u8], mut index: usize) -> usize {
        while let Some(byte) = bytes.get(index) {
            if matches!(*byte, b' ' | b'\t' | 0x0b | 0x0c) {
                index += 1;
            } else {
                break;
            }
        }
        index
    }

    fn identifier_end(bytes: &[u8], start: usize) -> usize {
        let mut index = start;
        while bytes
            .get(index)
            .is_some_and(|byte| Self::is_identifier_continue(*byte))
        {
            index += 1;
        }
        index
    }

    /// Scan a Lua short string and return its body span and exclusive end.
    ///
    /// Escaped LF/CRLF are part of a key's source span, so this scanner cannot
    /// be line-oriented. The same lexical handling is used for values so an
    /// escaped line ending cannot make the rest of the source look like a new
    /// assignment.
    fn short_string_end(
        content: &str,
        start: usize,
        quote: u8,
        kind: &str,
    ) -> ParserResult<(usize, usize)> {
        let bytes = content.as_bytes();
        let mut index = start + 1;
        let mut z_whitespace = false;
        while index < bytes.len() {
            match bytes[index] {
                byte if byte == quote => return Ok((start + 1, index)),
                b'\\' => {
                    let Some(next) = bytes.get(index + 1).copied() else {
                        return Err(ParserError::Unsupported(format!(
                            "Lua table contains an unterminated {kind} string literal"
                        )));
                    };
                    index += 2;
                    if next == b'\r' && bytes.get(index) == Some(&b'\n') {
                        index += 1;
                    }
                    z_whitespace = next == b'z';
                }
                b'\r' | b'\n' if z_whitespace => {
                    index += Self::line_break_len(bytes, index);
                }
                byte if z_whitespace && byte.is_ascii_whitespace() => {
                    index += 1;
                }
                b'\r' | b'\n' => {
                    return Err(ParserError::Unsupported(format!(
                        "Lua table contains an unterminated {kind} string literal"
                    )));
                }
                _ => {
                    z_whitespace = false;
                    index += Self::next_char_len(content, index);
                }
            }
        }
        Err(ParserError::Unsupported(format!(
            "Lua table contains an unterminated {kind} string literal"
        )))
    }

    fn number_end(bytes: &[u8], start: usize) -> Option<usize> {
        let mut index = start;
        if bytes.get(index) == Some(&b'-') {
            index += 1;
        }

        let digits_before = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        let mut has_digits = index > digits_before;

        if bytes.get(index) == Some(&b'.') {
            index += 1;
            let digits_after = index;
            while bytes.get(index).is_some_and(u8::is_ascii_digit) {
                index += 1;
            }
            has_digits |= index > digits_after;
        }

        if !has_digits {
            return None;
        }
        if matches!(bytes.get(index), Some(b'e' | b'E')) {
            let exponent_start = index;
            index += 1;
            if matches!(bytes.get(index), Some(b'+' | b'-')) {
                index += 1;
            }
            let exponent_digits = index;
            while bytes.get(index).is_some_and(u8::is_ascii_digit) {
                index += 1;
            }
            if index == exponent_digits {
                index = exponent_start;
            }
        }
        Some(index)
    }

    fn key_from_parts(key: &str, quote: Option<char>) -> ParserResult<String> {
        if let Some(quote) = quote {
            let value = Self::decode_key_literal(key, quote)?;
            Ok(Self::string_identity_bytes(&value))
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
                    while chars.peek().is_some_and(|next| next.is_ascii_whitespace()) {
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
                return if number == 0.0 {
                    "0".to_string()
                } else {
                    number.to_string()
                };
            }
        }
        key.to_string()
    }

    fn long_string_open_end(bytes: &[u8], start: usize) -> Option<usize> {
        if bytes.get(start) != Some(&b'[') {
            return None;
        }
        let mut index = start + 1;
        while bytes.get(index) == Some(&b'=') {
            index += 1;
        }
        (bytes.get(index) == Some(&b'[')).then_some(index + 1)
    }

    fn long_string_close_end(bytes: &[u8], start: usize, equals: usize) -> Option<usize> {
        let mut index = start;
        while index < bytes.len() {
            if bytes[index] == b']' {
                let mut close = index + 1;
                let mut count = 0;
                while count < equals && bytes.get(close) == Some(&b'=') {
                    count += 1;
                    close += 1;
                }
                if count == equals && bytes.get(close) == Some(&b']') {
                    return Some(close + 1);
                }
            }
            index += 1;
        }
        None
    }

    fn skip_line_comment(bytes: &[u8], start: usize) -> usize {
        let mut index = start;
        while index < bytes.len() && Self::line_break_len(bytes, index) == 0 {
            index += 1;
        }
        index
    }

    fn trailing_comment(content: &str, start: usize) -> ParserResult<(Option<String>, usize)> {
        let bytes = content.as_bytes();
        if !bytes
            .get(start..)
            .is_some_and(|rest| rest.starts_with(b"--"))
        {
            return Ok((None, start));
        }
        let comment_start = start + 2;
        if let Some(open_end) = Self::long_string_open_end(bytes, comment_start) {
            let equals = open_end - comment_start - 2;
            let comment_end = Self::long_string_close_end(bytes, open_end, equals).ok_or_else(
                || {
                    ParserError::Unsupported(
                        "Lua table contains an unterminated trailing comment".to_string(),
                    )
                },
            )?;
            return Ok((
                Some(content[comment_start..comment_end].to_string()),
                comment_end,
            ));
        }
        let comment_end = Self::skip_line_comment(bytes, comment_start);
        Ok((
            Some(content[comment_start..comment_end].to_string()),
            comment_end,
        ))
    }

    /// Try to parse one supported assignment beginning at a statement's first
    /// identifier. A `None` result means the identifier is not an assignment;
    /// malformed/unsupported assignment shapes are returned as errors so they
    /// cannot silently disappear from an otherwise valid table.
    fn try_entry(
        &self,
        content: &str,
        start: usize,
        line: usize,
    ) -> ParserResult<Option<(LuaEntry, usize)>> {
        let bytes = content.as_bytes();
        let name_end = Self::identifier_end(bytes, start);
        let table = content[start..name_end].to_string();
        let mut cursor = Self::skip_lua_whitespace(bytes, name_end);
        let lhs_key = match bytes.get(cursor).copied() {
            Some(b'.') => {
                cursor += 1;
                cursor = Self::skip_lua_whitespace(bytes, cursor);
                if !bytes
                    .get(cursor)
                    .is_some_and(|byte| Self::is_identifier_start(*byte))
                {
                    return Ok(None);
                }
                let field_end = Self::identifier_end(bytes, cursor);
                let field = &content[cursor..field_end];
                cursor = Self::skip_lua_whitespace(bytes, field_end);
                (field.to_string(), None, false)
            }
            Some(b'[') => {
                cursor += 1;
                cursor = Self::skip_lua_whitespace(bytes, cursor);
                let Some(first) = bytes.get(cursor).copied() else {
                    return Err(ParserError::Unsupported(
                        "Lua table contains an unterminated table key".to_string(),
                    ));
                };
                let (key, quote, key_end, dynamic) = match first {
                    b'"' | b'\'' => {
                        let (body_start, body_end) =
                            Self::short_string_end(content, cursor, first, "key")?;
                        (
                            &content[body_start..body_end],
                            Some(first as char),
                            body_end + 1,
                            false,
                        )
                    }
                    b'_' | b'a'..=b'z' | b'A'..=b'Z' => {
                        let end = Self::identifier_end(bytes, cursor);
                        (&content[cursor..end], None, end, true)
                    }
                    b'-' | b'.' | b'0'..=b'9' => {
                        let Some(end) = Self::number_end(bytes, cursor) else {
                            return Err(ParserError::Unsupported(
                                "Lua table contains an unsupported table key".to_string(),
                            ));
                        };
                        (&content[cursor..end], None, end, false)
                    }
                    _ => {
                        return Err(ParserError::Unsupported(
                            "Lua table contains an unsupported table key".to_string(),
                        ));
                    }
                };
                cursor = Self::skip_lua_whitespace(bytes, key_end);
                if bytes.get(cursor) != Some(&b']') {
                    return Err(ParserError::Unsupported(
                        "Lua table contains an unterminated or malformed key literal".to_string(),
                    ));
                }
                cursor += 1;
                cursor = Self::skip_lua_whitespace(bytes, cursor);
                (key.to_string(), quote, dynamic)
            }
            _ => return Ok(None),
        };

        if !matches!(bytes.get(cursor), Some(b'=')) {
            return Ok(None);
        }
        if lhs_key.2 {
            return Err(ParserError::Unsupported(
                "Lua table uses dynamic keys, which cannot be exported safely".to_string(),
            ));
        }
        cursor += 1;
        cursor = Self::skip_lua_whitespace(bytes, cursor);

        let Some(quote_byte @ (b'"' | b'\'')) = bytes.get(cursor).copied() else {
            if bytes.get(cursor) == Some(&b'{') {
                return Err(ParserError::Unsupported(
                    "Lua table contains an unsupported or nested assignment".to_string(),
                ));
            }
            return Ok(None);
        };
        let (value_start, value_end) =
            Self::short_string_end(content, cursor, quote_byte, "value")?;
        let after_value = Self::skip_horizontal_whitespace(bytes, value_end + 1);
        let (comment, end) = if bytes.get(after_value) == Some(&b'\r')
            || bytes.get(after_value) == Some(&b'\n')
            || after_value == bytes.len()
        {
            (None, after_value)
        } else if bytes
            .get(after_value..)
            .is_some_and(|rest| rest.starts_with(b"--"))
        {
            Self::trailing_comment(content, after_value)?
        } else {
            return Err(ParserError::Unsupported(
                "Lua table contains an unsupported or nested assignment".to_string(),
            ));
        };

        let key = Self::key_from_parts(&lhs_key.0, lhs_key.1)?;
        Ok(Some((
            LuaEntry {
                table,
                key,
                quote: quote_byte as char,
                value_span: value_start..value_end,
                comment,
                line,
            },
            end,
        )))
    }

    fn scan_entries(&self, content: &str) -> ParserResult<Vec<LuaEntry>> {
        let bytes = content.as_bytes();
        let mut entries = Vec::new();
        let mut returned_roots = Vec::new();
        // Unsupported assignment shapes are retained until the returned root
        // is known.  A foreign table is outside the localization contract and
        // must not make an otherwise valid returned-root file fail; the same
        // shape on the returned root remains an error below.
        let mut unsupported_assignments: Vec<(String, String)> = Vec::new();
        let mut index = 0;
        let mut line = 1;
        let mut statement_start = true;

        while index < bytes.len() {
            let newline = Self::line_break_len(bytes, index);
            if newline > 0 {
                index += newline;
                line += 1;
                statement_start = true;
                continue;
            }
            if bytes[index].is_ascii_whitespace() {
                index += 1;
                continue;
            }
            if bytes
                .get(index..)
                .is_some_and(|rest| rest.starts_with(b"--"))
            {
                if bytes.get(index + 2) == Some(&b'[') {
                    if let Some(open_end) = Self::long_string_open_end(bytes, index + 2) {
                        let comment_start = index;
                        let equals = open_end - (index + 2) - 2;
                        index = Self::long_string_close_end(bytes, open_end, equals).ok_or_else(
                            || {
                                ParserError::Unsupported(
                                    "Lua table contains an unterminated comment".to_string(),
                                )
                            },
                        )?;
                        line += Self::line_break_count(bytes, comment_start, index);
                        continue;
                    }
                }
                index = Self::skip_line_comment(bytes, index + 2);
                continue;
            }

            if statement_start && Self::is_identifier_start(bytes[index]) {
                let identifier_end = Self::identifier_end(bytes, index);
                if &content[index..identifier_end] == "return" {
                    let cursor = Self::skip_lua_whitespace(bytes, identifier_end);
                    let Some(first) = bytes.get(cursor).copied() else {
                        return Err(ParserError::Unsupported(
                            "Lua return statement does not identify a table".to_string(),
                        ));
                    };
                    if !Self::is_identifier_start(first) {
                        return Err(ParserError::Unsupported(
                            "Lua return expression is ambiguous; expected a table identifier"
                                .to_string(),
                        ));
                    }
                    let root_end = Self::identifier_end(bytes, cursor);
                    let after_root = Self::skip_horizontal_whitespace(bytes, root_end);
                    let valid_end = after_root == bytes.len()
                        || Self::line_break_len(bytes, after_root) > 0
                        || bytes.get(after_root) == Some(&b';')
                        || bytes
                            .get(after_root..)
                            .is_some_and(|rest| rest.starts_with(b"--"));
                    if !valid_end {
                        return Err(ParserError::Unsupported(
                            "Lua return expression is ambiguous; expected a table identifier"
                                .to_string(),
                        ));
                    }
                    returned_roots.push(content[cursor..root_end].to_string());
                    index = root_end;
                    statement_start = false;
                    continue;
                }
                match self.try_entry(content, index, line) {
                    Ok(Some((entry, end))) => {
                        line += Self::line_break_count(bytes, index, end);
                        index = end;
                        entries.push(entry);
                        statement_start = false;
                        continue;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        unsupported_assignments.push((
                            content[index..identifier_end].to_string(),
                            error.to_string(),
                        ));
                    }
                }
                index = Self::identifier_end(bytes, index);
                statement_start = false;
                continue;
            }

            if bytes[index] == b'"' || bytes[index] == b'\'' {
                let (_, end) = Self::short_string_end(content, index, bytes[index], "unrelated")?;
                line += Self::line_break_count(bytes, index, end + 1);
                index = end + 1;
                statement_start = false;
                continue;
            }
            if bytes[index] == b'[' {
                if let Some(end) = Self::long_string_open_end(bytes, index) {
                    let string_start = index;
                    let equals = end - index - 2;
                    index = Self::long_string_close_end(bytes, end, equals).ok_or_else(|| {
                        ParserError::Unsupported(
                            "Lua table contains an unterminated long string".to_string(),
                        )
                    })?;
                    line += Self::line_break_count(bytes, string_start, index);
                    statement_start = false;
                    continue;
                }
            }
            if bytes[index] == b';' {
                index += 1;
                statement_start = true;
                continue;
            }

            index += Self::next_char_len(content, index);
            statement_start = false;
        }

        if returned_roots.len() > 1 {
            return Err(ParserError::Unsupported(
                "Lua file returns more than one table; the localization root is ambiguous"
                    .to_string(),
            ));
        }

        if let Some(root) = returned_roots.first() {
            if let Some((_, error)) = unsupported_assignments
                .iter()
                .find(|(table, _)| table == root)
            {
                return Err(ParserError::Unsupported(error.clone()));
            }
            entries.retain(|entry| entry.table == *root);
            if entries.is_empty() {
                return Err(ParserError::Unsupported(
                    "Lua table shape is unsupported; returned root has no translatable string entries"
                        .to_string(),
                ));
            }
        } else {
            let mut roots = std::collections::HashSet::new();
            for entry in &entries {
                roots.insert(entry.table.as_str());
            }
            for (table, _) in &unsupported_assignments {
                roots.insert(table.as_str());
            }
            if roots.len() > 1 {
                return Err(ParserError::Unsupported(
                    "Lua executable shape has no return and more than one assignment table"
                        .to_string(),
                ));
            }
            if let Some((_, error)) = unsupported_assignments.first() {
                return Err(ParserError::Unsupported(error.clone()));
            }
        }

        Ok(entries)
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
                        out.push_str(&Self::escape(
                            &chars[start..index].iter().collect::<String>(),
                        ));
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

        for entry in self.scan_entries(content)? {
            let key = entry.key;
            let source = Self::unescape(&content[entry.value_span]);
            let comment = entry.comment;
            let (tag, origin) = comment
                .as_deref()
                .map(Self::parse_comment)
                .unwrap_or((None, None));

            let mut properties = std::collections::HashMap::new();
            properties.insert("line".to_string(), entry.line.to_string());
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

    /// Rewrite only value spans in `template`, leaving every other source byte
    /// (including multiline keys, comments, line endings, and quote style)
    /// untouched.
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

        let entries = self.scan_entries(template)?;
        let mut out = String::with_capacity(template.len());
        let mut cursor = 0;
        for entry in entries {
            out.push_str(&template[cursor..entry.value_span.start]);
            match translations.get(&entry.key) {
                Some((text, true)) => {
                    out.push_str(&Self::escape_with_quote(text, entry.quote));
                }
                _ => {
                    out.push_str(&template[entry.value_span.clone()]);
                }
            }
            cursor = entry.value_span.end;
        }
        out.push_str(&template[cursor..]);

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

    fn validate_shape(&self, parsed: &ParsedFile) -> ParserResult<()> {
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
        self.validate_shape(&parsed)?;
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
    use uuid::Uuid;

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
    fn binds_entries_to_the_returned_root_and_ignores_unrelated_tables() {
        let input = r#"local config = {}
config.title = "Do not export this"
config.options = {
  { "also unrelated" },
}
local t = {}
t[1] = "Source"
return t
"#;
        let parsed = parse(input);
        assert_eq!(parsed.segments.len(), 1);
        assert_eq!(parsed.segments[0].id.as_deref(), Some("n:1"));

        let mut translated = parsed.clone();
        translated.segments[0].target = "翻訳".to_string();
        let output = {
            let path = std::env::temp_dir().join(format!("housecat-lua-root-{}.lua", Uuid::new_v4()));
            LuaTableParser::new().write_file(&path, &translated).unwrap();
            let output = std::fs::read_to_string(&path).unwrap();
            let _ = std::fs::remove_file(path);
            output
        };
        assert!(output.contains("config.title = \"Do not export this\""));
        assert!(output.contains("t[1] = \"翻訳\""));
    }

    #[test]
    fn rejects_unsupported_shapes_on_the_returned_root_but_not_foreign_roots() {
        let parser = LuaTableParser::new();
        let foreign_nested = "config.options = {\n  { \"ignored\" },\n}\nt[1] = \"Source\"\nreturn t\n";
        assert_eq!(parser.parse_bytes(foreign_nested.as_bytes()).unwrap().segments.len(), 1);

        let returned_nested = "t.options = {\n  { \"unsupported\" },\n}\nt[1] = \"Source\"\nreturn t\n";
        assert!(parser.parse_bytes(returned_nested.as_bytes()).is_err());
    }

    #[test]
    fn rejects_ambiguous_return_and_no_return_executable_shapes() {
        assert!(LuaTableParser::new()
            .parse_bytes(b"local a = {}\na.x = \"a\"\nlocal b = {}\nb.x = \"b\"\n")
            .is_err());
        assert!(LuaTableParser::new()
            .parse_bytes(b"local a = {}\na.x = \"a\"\nreturn a, b\n")
            .is_err());
        assert!(LuaTableParser::new()
            .parse_bytes(b"local a = {}\na.x = \"a\"\nreturn build(a)\n")
            .is_err());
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
        assert_eq!(
            parsed.segments[0].id.as_deref(),
            Some("s:6d656e752e706c6179")
        );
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
        assert_eq!(
            reparsed
                .segments
                .iter()
                .map(|s| s.source.as_str())
                .collect::<Vec<_>>(),
            ["N", "S"]
        );
        assert!(reparsed
            .segments
            .iter()
            .any(|s| s.id.as_deref() == Some("n:1")));
        assert!(reparsed
            .segments
            .iter()
            .any(|s| s.id.as_deref() == Some("s:31")));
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
                "t[\"quote\\\" slash\\\\ tab\\t bell\\007 日本語\"] = \"value\"\n".as_bytes(),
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

    #[test]
    fn escaped_lf_key_continuation_collides_with_standard_newline_escape() {
        let parser = LuaTableParser::new();
        let parsed = parser
            .parse_bytes(b"t[\"line\\\nfeed\"] = \"continuation\"\n")
            .unwrap();
        assert_eq!(
            parsed.segments[0].id.as_deref(),
            Some("s:6c696e650a66656564")
        );

        let duplicate =
            b"t[\"line\\\nfeed\"] = \"continuation\"\nt[\"line\\nfeed\"] = \"standard\"\n";
        let err = parser.parse_bytes(duplicate).unwrap_err();
        assert!(err.to_string().contains("colliding semantic keys"));
    }

    #[test]
    fn escaped_crlf_key_continuation_collides_with_decimal_newline_escape() {
        let parser = LuaTableParser::new();
        let parsed = parser
            .parse_bytes(b"t[\"line\\\r\nfeed\"] = \"continuation\"\r\n")
            .unwrap();
        assert_eq!(
            parsed.segments[0].id.as_deref(),
            Some("s:6c696e650a66656564")
        );

        let duplicate =
            b"t[\"line\\\r\nfeed\"] = \"continuation\"\r\nt[\"line\\10feed\"] = \"decimal\"\r\n";
        let err = parser.parse_bytes(duplicate).unwrap_err();
        assert!(err.to_string().contains("colliding semantic keys"));
    }

    #[test]
    fn multiline_lua_z_whitespace_key_collides_with_compact_key() {
        let parser = LuaTableParser::new();
        let parsed = parser
            .parse_bytes(b"t[\"foo\\z\r\n \tbar\"] = \"multiline\"\r\n")
            .unwrap();
        assert_eq!(parsed.segments[0].id.as_deref(), Some("s:666f6f626172"));

        let duplicate =
            b"t[\"foo\\z\r\n \tbar\"] = \"multiline\"\r\nt[\"foobar\"] = \"compact\"\r\n";
        let err = parser.parse_bytes(duplicate).unwrap_err();
        assert!(err.to_string().contains("colliding semantic keys"));
    }

    #[test]
    fn template_export_reparses_multiline_key_and_preserves_crlf_and_quote_bytes() {
        let parser = LuaTableParser::new();
        let input = b"-- header\r\nlocal t = {}\r\n\r\nt[\"line\\\r\n  feed\"] = 'old' -- note\r\nreturn t\r\n";
        let mut parsed = parser.parse_bytes(input).unwrap();
        assert_eq!(parsed.segments.len(), 1);
        parsed.segments[0].target = "new".to_string();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        assert_eq!(
            std::fs::read(&out).unwrap(),
            b"-- header\r\nlocal t = {}\r\n\r\nt[\"line\\\r\n  feed\"] = 'new' -- note\r\nreturn t\r\n"
        );
        let reparsed = parser.parse_file(&out).unwrap();
        assert_eq!(reparsed.segments[0].source, "new");
        assert_eq!(reparsed.segments[0].id, parsed.segments[0].id);
    }

    #[test]
    fn standalone_export_reparses_multiline_key() {
        let parser = LuaTableParser::new();
        let mut parsed = parser
            .parse_bytes(b"t[\"line\\\nfeed\"] = \"source\"\n")
            .unwrap();
        let key = parsed.segments[0].id.clone();
        parsed.metadata.properties.clear();
        parsed.segments[0].target = "translated".to_string();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();
        let reparsed = parser.parse_file(&out).unwrap();
        assert_eq!(reparsed.segments[0].source, "translated");
        assert_eq!(reparsed.segments[0].id, key);
    }

    #[test]
    fn malformed_unterminated_multiline_key_fails_clearly() {
        let parser = LuaTableParser::new();
        let err = parser
            .parse_bytes(b"t[\"unterminated\\\nfeed = \"value\"\nreturn t\n")
            .unwrap_err();
        assert!(err
            .to_string()
            .to_ascii_lowercase()
            .contains("unterminated"));
    }

    #[test]
    fn scanner_ignores_assignment_text_inside_comments_and_strings() {
        let parser = LuaTableParser::new();
        let input = "-- t.hidden = \"comment\"\nlocal text = \"t[\\\"hidden\\\"] = \\\"string\\\"\"\n--[[\n t.blocked = \"long comment\"\n]]\nlocal block = [[\n t.embedded = \"long string\"\n]]\nt.visible = \"value\"\n";
        let parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 1);
        assert_eq!(parsed.segments[0].id.as_deref(), Some("s:76697369626c65"));
    }

    #[test]
    fn trailing_long_comment_consumes_assignment_text_and_preserves_template_bytes() {
        let parser = LuaTableParser::new();
        let input = "local t = {}\nt.ok = \"x\" --[[\nt.fake = \"comment\"\n]]\nt.visible = \"y\"\nreturn t\n";
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();

        assert_eq!(
            parsed
                .segments
                .iter()
                .map(|segment| segment.source.as_str())
                .collect::<Vec<_>>(),
            vec!["x", "y"]
        );
        parsed.segments[0].target = "translated".to_string();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();

        assert_eq!(
            std::fs::read(&out).unwrap(),
            b"local t = {}\nt.ok = \"translated\" --[[\nt.fake = \"comment\"\n]]\nt.visible = \"y\"\nreturn t\n"
        );
    }

    #[test]
    fn trailing_long_comment_with_equal_delimiter_consumes_assignment_text_and_preserves_bytes() {
        let parser = LuaTableParser::new();
        let input = "local t = {}\nt.ok = \"x\" --[=[\nt.fake = \"comment\"\n]=]\nt.visible = \"y\"\nreturn t\n";
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();

        assert_eq!(parsed.segments.len(), 2);
        parsed.segments[0].target = "translated".to_string();

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.lua");
        parser.write_file(&out, &parsed).unwrap();

        assert_eq!(
            std::fs::read(&out).unwrap(),
            b"local t = {}\nt.ok = \"translated\" --[=[\nt.fake = \"comment\"\n]=]\nt.visible = \"y\"\nreturn t\n"
        );
    }
}
