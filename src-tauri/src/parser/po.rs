//! PO (GNU gettext) parser
//!
//! Parses .po and .pot files used in GNU gettext internationalization.
//! Format specification: https://www.gnu.org/software/gettext/manual/html_node/PO-Files.html

use std::fs::File;
use std::io::Write;
use std::path::Path;

use super::{
    source_metadata, BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError,
    ParserResult,
};
use crate::models::FileFormat;

/// PO/POT parser
pub struct PoParser;

impl PoParser {
    pub fn new() -> Self {
        Self
    }

    /// Unescape PO string (handle \n, \", \\, etc.)
    fn unescape(s: &str) -> String {
        let mut result = String::with_capacity(s.len());
        let mut chars = s.chars().peekable();

        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => result.push('\n'),
                    Some('t') => result.push('\t'),
                    Some('r') => result.push('\r'),
                    Some('"') => result.push('"'),
                    Some('\\') => result.push('\\'),
                    Some(other) => {
                        result.push('\\');
                        result.push(other);
                    }
                    None => result.push('\\'),
                }
            } else {
                result.push(c);
            }
        }

        result
    }

    /// Escape string for PO format
    fn escape(s: &str) -> String {
        let mut result = String::with_capacity(s.len() * 2);

        for c in s.chars() {
            match c {
                '\n' => result.push_str("\\n"),
                '\t' => result.push_str("\\t"),
                '\r' => result.push_str("\\r"),
                '"' => result.push_str("\\\""),
                '\\' => result.push_str("\\\\"),
                _ => result.push(c),
            }
        }

        result
    }

    /// Format a multiline string for PO output
    fn format_multiline(prefix: &str, s: &str) -> String {
        let escaped = Self::escape(s);

        // If short enough, single line
        if !escaped.contains("\\n") && escaped.len() < 70 {
            return format!("{} \"{}\"\n", prefix, escaped);
        }

        // Split into multiple lines
        let mut result = format!("{} \"\"\n", prefix);

        for (i, part) in escaped.split("\\n").enumerate() {
            if i > 0 || !part.is_empty() {
                let suffix = if i < escaped.matches("\\n").count() {
                    "\\n"
                } else {
                    ""
                };
                result.push_str(&format!("\"{}{}\"\n", part, suffix));
            }
        }

        result
    }
}

impl Default for PoParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for PoParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let content = String::from_utf8_lossy(data);
        let mut segments = Vec::new();
        let metadata = FileMetadata::default();

        // Parse state
        let mut current_msgctxt: Option<String> = None;
        let mut current_msgid = String::new();
        let mut current_msgid_plural: Option<String> = None;
        let mut current_msgstr = String::new();
        let mut current_msgstr_plural: Vec<String> = Vec::new();
        let mut current_comments: Vec<String> = Vec::new();
        let mut current_flags: Vec<String> = Vec::new();
        let mut current_references: Vec<String> = Vec::new();
        let mut in_msgid = false;
        let mut in_msgid_plural = false;
        let mut in_msgstr = false;
        let mut in_msgstr_plural: Option<usize> = None;
        let mut in_msgctxt = false;
        let mut header_entry = false;
        let mut header_seen = false;

        let source_lang: Option<String> = None;
        let mut target_lang: Option<String> = None;

        let flush_entry = |segments: &mut Vec<ParsedSegment>,
                           msgctxt: &Option<String>,
                           msgid: &str,
                           msgid_plural: &Option<String>,
                           msgstr: &str,
                           msgstr_plural: &[String],
                           comments: &[String],
                           flags: &[String],
                           references: &[String],
                           header_entry: bool| {
            // Skip empty msgid (header entry)
            if msgid.is_empty() || header_entry {
                return;
            }

            let mut properties = std::collections::HashMap::new();

            if let Some(ctx) = msgctxt {
                properties.insert("msgctxt".to_string(), ctx.clone());
            }

            if let Some(plural) = msgid_plural {
                properties.insert("msgid_plural".to_string(), plural.clone());
            }

            if !msgstr_plural.is_empty() {
                for (i, pl) in msgstr_plural.iter().enumerate() {
                    properties.insert(format!("msgstr_{}", i), pl.clone());
                }
            }

            if !flags.is_empty() {
                properties.insert("flags".to_string(), flags.join(","));
            }

            if !references.is_empty() {
                properties.insert("references".to_string(), references.join(" "));
            }

            segments.push(ParsedSegment {
                id: msgctxt.clone(),
                source: msgid.to_string(),
                target: msgstr.to_string(),
                state: if flags.contains(&"fuzzy".to_string()) {
                    Some("needs-translation".to_string())
                } else if msgstr.is_empty() {
                    Some("initial".to_string())
                } else {
                    Some("translated".to_string())
                },
                notes: comments.to_vec(),
                context: msgctxt.clone(),
                max_length: None,
                properties,
            });
        };

        for line in content.lines() {
            let line = line.trim();

            // Empty line - flush current entry
            if line.is_empty() {
                flush_entry(
                    &mut segments,
                    &current_msgctxt,
                    &current_msgid,
                    &current_msgid_plural,
                    &current_msgstr,
                    &current_msgstr_plural,
                    &current_comments,
                    &current_flags,
                    &current_references,
                    header_entry,
                );

                current_msgctxt = None;
                current_msgid.clear();
                current_msgid_plural = None;
                current_msgstr.clear();
                current_msgstr_plural.clear();
                current_comments.clear();
                current_flags.clear();
                current_references.clear();
                in_msgid = false;
                in_msgid_plural = false;
                in_msgstr = false;
                in_msgstr_plural = None;
                in_msgctxt = false;
                if header_entry {
                    header_seen = true;
                }
                header_entry = false;
                continue;
            }

            // Comments
            if let Some(stripped) = line.strip_prefix('#') {
                if let Some(comment) = stripped.strip_prefix('.') {
                    // Extracted comment
                    current_comments.push(comment.trim().to_string());
                } else if let Some(reference) = stripped.strip_prefix(':') {
                    // Reference
                    current_references.push(reference.trim().to_string());
                } else if let Some(flags) = stripped.strip_prefix(',') {
                    // Flags
                    for flag in flags.split(',') {
                        current_flags.push(flag.trim().to_string());
                    }
                } else if line.starts_with("# ") || line == "#" {
                    // Translator comment
                    current_comments.push(stripped.trim().to_string());
                }
                continue;
            }

            // Message context
            if line.starts_with("msgctxt ") {
                in_msgctxt = true;
                in_msgid = false;
                in_msgid_plural = false;
                in_msgstr = false;
                in_msgstr_plural = None;

                if let Some(quoted) = extract_quoted(line, "msgctxt ") {
                    current_msgctxt = Some(Self::unescape(&quoted));
                }
                continue;
            }

            // Message ID
            if line.starts_with("msgid ") {
                in_msgid = true;
                in_msgctxt = false;
                in_msgid_plural = false;
                in_msgstr = false;
                in_msgstr_plural = None;

                if let Some(quoted) = extract_quoted(line, "msgid ") {
                    current_msgid = Self::unescape(&quoted);
                    header_entry = current_msgid.is_empty() && !header_seen;
                }
                continue;
            }

            // Plural message ID
            if line.starts_with("msgid_plural ") {
                in_msgid_plural = true;
                in_msgid = false;
                in_msgctxt = false;
                in_msgstr = false;
                in_msgstr_plural = None;

                if let Some(quoted) = extract_quoted(line, "msgid_plural ") {
                    current_msgid_plural = Some(Self::unescape(&quoted));
                }
                continue;
            }

            // Message string (singular or indexed)
            if line.starts_with("msgstr") {
                in_msgid = false;
                in_msgid_plural = false;
                in_msgctxt = false;

                if line.starts_with("msgstr[") {
                    // Plural form msgstr[N]
                    if let Some(idx_end) = line.find(']') {
                        if let Ok(idx) = line[7..idx_end].parse::<usize>() {
                            in_msgstr_plural = Some(idx);
                            in_msgstr = false;

                            while current_msgstr_plural.len() <= idx {
                                current_msgstr_plural.push(String::new());
                            }

                            if let Some(quoted) = extract_quoted(line, &format!("msgstr[{}] ", idx))
                            {
                                current_msgstr_plural[idx] = Self::unescape(&quoted);
                            }
                        }
                    }
                } else {
                    // Singular msgstr
                    in_msgstr = true;
                    in_msgstr_plural = None;

                    if let Some(quoted) = extract_quoted(line, "msgstr ") {
                        current_msgstr = Self::unescape(&quoted);
                    }
                }
                continue;
            }

            // Continuation line (quoted string)
            if line.starts_with('"') && line.ends_with('"') && line.len() >= 2 {
                let quoted = &line[1..line.len() - 1];
                let unescaped = Self::unescape(quoted);

                if in_msgctxt {
                    if let Some(ref mut ctx) = current_msgctxt {
                        ctx.push_str(&unescaped);
                    }
                } else if in_msgid {
                    current_msgid.push_str(&unescaped);
                } else if in_msgid_plural {
                    if let Some(ref mut pl) = current_msgid_plural {
                        pl.push_str(&unescaped);
                    }
                } else if in_msgstr {
                    current_msgstr.push_str(&unescaped);
                } else if let Some(idx) = in_msgstr_plural {
                    if idx < current_msgstr_plural.len() {
                        current_msgstr_plural[idx].push_str(&unescaped);
                    }
                }
            }
        }

        // Flush last entry
        flush_entry(
            &mut segments,
            &current_msgctxt,
            &current_msgid,
            &current_msgid_plural,
            &current_msgstr,
            &current_msgstr_plural,
            &current_comments,
            &current_flags,
            &current_references,
            header_entry,
        );

        // Try to parse header for language info
        if let Some(first_segment) = segments.first() {
            if first_segment.source.is_empty() {
                // This is the header entry
                for line in first_segment.target.lines() {
                    if let Some(language) = line.strip_prefix("Language:") {
                        target_lang = Some(language.trim().to_string());
                    }
                }
            }
        }

        Ok(ParsedFile {
            segments,
            source_lang,
            target_lang,
            format: FileFormat::Po,
            metadata: source_metadata(&content, metadata),
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        if !file
            .metadata
            .properties
            .contains_key(super::SOURCE_TEMPLATE_KEY)
        {
            return Err(ParserError::InvalidFormat(
                "PO export requires the imported source template".to_string(),
            ));
        }
        if let Some(template) = file.metadata.properties.get(super::SOURCE_TEMPLATE_KEY) {
            let newline = if file
                .metadata
                .properties
                .get(super::SOURCE_NEWLINE_KEY)
                .map(String::as_str)
                == Some("crlf")
            {
                "\r\n"
            } else {
                "\n"
            };
            let normalized = template.replace("\r\n", "\n");
            let had_terminal_newline = normalized.ends_with('\n');
            let mut blocks = Vec::new();
            let mut segment_index = 0usize;
            let mut header_seen = false;
            for block in normalized.split("\n\n") {
                let has_msgid = block.lines().any(|line| line.starts_with("msgid \""));
                let is_header = !header_seen && block.lines().any(|line| line == "msgid \"\"");
                if is_header {
                    header_seen = true;
                }
                if has_msgid && !is_header {
                    if let Some(segment) = file.segments.get(segment_index) {
                        blocks.push(replace_msgstr(block, segment));
                        segment_index += 1;
                        continue;
                    }
                }
                blocks.push(block.to_string());
            }
            let mut output = blocks.join(&format!("{}{}", newline, newline));
            if had_terminal_newline && !output.ends_with(newline) {
                output.push_str(newline);
            }
            std::fs::write(path, output)?;
            return Ok(());
        }
        let mut output = File::create(path)?;

        // Write header if not present
        let has_header = file
            .segments
            .first()
            .map(|s| s.source.is_empty())
            .unwrap_or(false);

        if !has_header {
            writeln!(output, "# SOME DESCRIPTIVE TITLE.")?;
            writeln!(
                output,
                "# Copyright (C) YEAR THE PACKAGE'S COPYRIGHT HOLDER"
            )?;
            writeln!(
                output,
                "# This file is distributed under the same license as the PACKAGE package."
            )?;
            writeln!(output, "# FIRST AUTHOR <EMAIL@ADDRESS>, YEAR.")?;
            writeln!(output, "#")?;
            writeln!(output, "msgid \"\"")?;
            writeln!(output, "msgstr \"\"")?;
            writeln!(output, "\"Content-Type: text/plain; charset=UTF-8\\n\"")?;
            writeln!(output, "\"Content-Transfer-Encoding: 8bit\\n\"")?;
            if let Some(ref lang) = file.target_lang {
                writeln!(output, "\"Language: {}\\n\"", lang)?;
            }
            writeln!(output)?;
        }

        for segment in &file.segments {
            // Skip header entry in output (already written)
            if segment.source.is_empty() && !has_header {
                continue;
            }

            // Write comments
            for note in &segment.notes {
                writeln!(output, "#. {}", note)?;
            }

            // Write references
            if let Some(refs) = segment.properties.get("references") {
                writeln!(output, "#: {}", refs)?;
            }

            // Write flags
            if let Some(flags) = segment.properties.get("flags") {
                writeln!(output, "#, {}", flags)?;
            } else if segment.state.as_deref() == Some("needs-translation") {
                writeln!(output, "#, fuzzy")?;
            }

            // Write msgctxt
            if let Some(ref ctx) = segment.context {
                write!(output, "{}", Self::format_multiline("msgctxt", ctx))?;
            }

            // Write msgid
            write!(
                output,
                "{}",
                Self::format_multiline("msgid", &segment.source)
            )?;

            // Write msgid_plural if present
            if let Some(plural) = segment.properties.get("msgid_plural") {
                write!(output, "{}", Self::format_multiline("msgid_plural", plural))?;
            }

            // Write msgstr (or msgstr[N] for plurals)
            if segment.properties.contains_key("msgid_plural") {
                // Plural forms
                for i in 0..10 {
                    let key = format!("msgstr_{}", i);
                    if let Some(val) = segment.properties.get(&key) {
                        write!(
                            output,
                            "{}",
                            Self::format_multiline(&format!("msgstr[{}]", i), val)
                        )?;
                    } else if i == 0 {
                        // At least msgstr[0] is required
                        write!(
                            output,
                            "{}",
                            Self::format_multiline("msgstr[0]", &segment.target)
                        )?;
                    } else {
                        break;
                    }
                }
            } else {
                write!(
                    output,
                    "{}",
                    Self::format_multiline("msgstr", &segment.target)
                )?;
            }

            writeln!(output)?;
        }

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["po", "pot"]
    }
}

fn replace_msgstr(block: &str, segment: &ParsedSegment) -> String {
    let mut lines: Vec<String> = block.lines().map(str::to_string).collect();
    let plural = segment.properties.contains_key("msgid_plural");
    for index in 0.. {
        let prefix = if plural {
            format!("msgstr[{}]", index)
        } else {
            "msgstr".to_string()
        };
        let Some(pos) = lines
            .iter()
            .position(|line| line.starts_with(&format!("{} ", prefix)))
        else {
            break;
        };
        let value = if plural {
            if index == 0 {
                // `target` is the editor's canonical value.  Metadata may be
                // stale after import, so it must not overwrite an edited
                // first plural form.
                segment.target.clone()
            } else {
                segment
                    .properties
                    .get(&format!("msgstr_{}", index))
                    .cloned()
                    .unwrap_or_else(|| segment.target.clone())
            }
        } else {
            segment.target.clone()
        };
        let rendered = PoParser::format_multiline(&prefix, &value);
        let replacement: Vec<String> = rendered.lines().map(str::to_string).collect();
        let mut end = pos + 1;
        while end < lines.len() && lines[end].starts_with('"') {
            end += 1;
        }
        lines.splice(pos..end, replacement);
        if !plural {
            break;
        }
    }
    lines.join("\n")
}

/// Extract quoted string from a line like 'prefix "content"'
fn extract_quoted(line: &str, prefix: &str) -> Option<String> {
    let rest = line.strip_prefix(prefix)?;
    let trimmed = rest.trim();

    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        Some(trimmed[1..trimmed.len() - 1].to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PO_SAMPLE: &str = r#"# Translation file
# Copyright (C) 2024
msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"
"Language: ja\n"

#: src/main.c:10
#, fuzzy
msgid "Hello, world!"
msgstr "こんにちは、世界！"

#. Developer comment
#: src/main.c:20
msgctxt "menu"
msgid "File"
msgstr "ファイル"

#: src/main.c:30
msgid "One item"
msgid_plural "Multiple items"
msgstr[0] "1件"
msgstr[1] "複数件"
"#;

    #[test]
    fn test_parse_po() {
        let parser = PoParser::new();
        let result = parser.parse_bytes(PO_SAMPLE.as_bytes()).unwrap();

        // Should have 3 entries (header is skipped for empty msgid entries)
        assert!(result.segments.len() >= 2);

        // Check first real entry
        let hello = result
            .segments
            .iter()
            .find(|s| s.source == "Hello, world!")
            .unwrap();
        assert_eq!(hello.target, "こんにちは、世界！");
        assert_eq!(hello.state.as_deref(), Some("needs-translation")); // fuzzy flag

        // Check entry with context
        let file_entry = result.segments.iter().find(|s| s.source == "File").unwrap();
        assert_eq!(file_entry.target, "ファイル");
        assert_eq!(file_entry.context.as_deref(), Some("menu"));
    }

    #[test]
    fn template_export_preserves_header_flags_references_and_plural_fields() {
        let input = "# translator\nmsgid \"\"\nmsgstr \"Language: ja\\n\"\n\n#: menu.rs:1\n#, fuzzy\nmsgctxt \"menu\"\nmsgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[0] \"Old\"\nmsgstr[1] \"Olds\"\n";
        let parser = PoParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        parsed.segments[0].target = "New".into();
        parsed.segments[0]
            .properties
            .insert("msgstr_0".into(), "New".into());
        parsed.segments[0]
            .properties
            .insert("msgstr_1".into(), "News".into());
        let path = std::env::temp_dir().join(format!("housecat-po-{}.po", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.contains("Language: ja"));
        assert!(output.contains("#, fuzzy"));
        assert!(output.contains("#: menu.rs:1"));
        assert!(output.contains("msgstr[1] \"News\""));
    }

    #[test]
    fn template_export_preserves_multiline_msgid_alignment_and_terminal_newline() {
        let input = r#"msgid ""
"header\n"
msgstr ""

msgid ""
"first "
"continued"
msgstr "old"
"#;
        let parser = PoParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        let segment = parsed
            .segments
            .iter_mut()
            .find(|s| s.source == "first continued")
            .unwrap();
        segment.target = "new translation".into();
        assert_eq!(segment.target, "new translation");
        let path =
            std::env::temp_dir().join(format!("housecat-po-multiline-{}.po", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.contains("msgid \"\"\n\"first \"\n\"continued\""));
        assert!(output.contains("msgstr \"new translation\""), "{}", output);
        assert!(output.ends_with('\n'));
    }

    #[test]
    fn template_export_uses_edited_target_for_plural_zero() {
        let input = "msgid \"One\"\nmsgid_plural \"Many\"\nmsgstr[0] \"old zero\"\nmsgstr[1] \"old many\"\n";
        let parser = PoParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 1);
        parsed.segments[0].target = "edited zero".into();
        parsed.segments[0]
            .properties
            .insert("msgstr_0".into(), "stale zero".into());
        parsed.segments[0]
            .properties
            .insert("msgstr_1".into(), "edited many".into());
        let path =
            std::env::temp_dir().join(format!("housecat-po-plural-{}.po", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.contains("msgstr[0] \"edited zero\""), "{output}");
        assert!(!output.contains("stale zero"), "{output}");
        assert!(output.contains("msgstr[1] \"edited many\""), "{output}");
    }

    #[test]
    fn test_escape_unescape() {
        let original = "Hello\nWorld\twith \"quotes\" and \\backslash";
        let escaped = PoParser::escape(original);
        let unescaped = PoParser::unescape(&escaped);
        assert_eq!(original, unescaped);
    }
}
