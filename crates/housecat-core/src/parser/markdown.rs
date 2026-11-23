//! Markdown parser for documentation translation
//!
//! Extracts translatable text from Markdown files while preserving
//! structure and formatting. Segments by paragraph/heading.
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use regex::Regex;

use super::{
    source_metadata, BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError,
    ParserResult,
};
use crate::models::FileFormat;

/// Markdown parser
pub struct MarkdownParser {
    /// Extract code blocks for translation (usually false)
    pub translate_code: bool,
    /// Extract front matter for translation
    pub translate_frontmatter: bool,
}

impl MarkdownParser {
    pub fn new() -> Self {
        Self {
            translate_code: false,
            translate_frontmatter: false,
        }
    }

    /// Create parser with all text extraction enabled
    pub fn extract_all() -> Self {
        Self {
            translate_code: true,
            translate_frontmatter: true,
        }
    }
}

impl Default for MarkdownParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for MarkdownParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let content = String::from_utf8_lossy(data);
        let mut segments = Vec::new();
        let mut segment_index = 0u32;

        let lines: Vec<&str> = content.lines().collect();
        let mut i = 0;

        // Check for YAML front matter
        if !lines.is_empty() && lines[0] == "---" {
            let mut fm_lines = Vec::new();
            i = 1;
            while i < lines.len() && lines[i] != "---" {
                fm_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1; // Skip closing ---
            }

            if self.translate_frontmatter && !fm_lines.is_empty() {
                segment_index += 1;
                let mut properties = HashMap::new();
                properties.insert("type".to_string(), "frontmatter".to_string());
                properties.insert("start_line".to_string(), "2".to_string());
                properties.insert("end_line".to_string(), i.to_string());

                segments.push(ParsedSegment {
                    id: Some(segment_index.to_string()),
                    source: fm_lines.join("\n"),
                    target: String::new(),
                    target_present: false,
                    state: None,
                    notes: Vec::new(),
                    context: Some("YAML front matter".to_string()),
                    max_length: None,
                    speaker: None,
                    properties,
                });
            }
        }

        let heading_re = Regex::new(r"^(#{1,6})\s+(.+)$").unwrap();
        let list_re = Regex::new(r"^(\s*)([-*+]|\d+\.)\s+(.+)$").unwrap();
        let blockquote_re = Regex::new(r"^>\s*(.*)$").unwrap();
        let code_fence_re = Regex::new(r"^```").unwrap();
        let table_row_re = Regex::new(r"^\|(.+)\|$").unwrap();

        while i < lines.len() {
            let line = lines[i];

            // Skip empty lines
            if line.trim().is_empty() {
                i += 1;
                continue;
            }

            // Code blocks
            if code_fence_re.is_match(line) {
                let lang = line.trim_start_matches('`').trim();
                let mut code_lines = Vec::new();
                i += 1;
                while i < lines.len() && !code_fence_re.is_match(lines[i]) {
                    code_lines.push(lines[i]);
                    i += 1;
                }
                if i < lines.len() {
                    i += 1; // Skip closing ```
                }

                if self.translate_code && !code_lines.is_empty() {
                    segment_index += 1;
                    let mut properties = HashMap::new();
                    properties.insert("type".to_string(), "code".to_string());
                    properties.insert(
                        "original_line".to_string(),
                        (i - code_lines.len()).to_string(),
                    );
                    if !lang.is_empty() {
                        properties.insert("language".to_string(), lang.to_string());
                    }

                    segments.push(ParsedSegment {
                        id: Some(segment_index.to_string()),
                        source: code_lines.join("\n"),
                        target: String::new(),
                        target_present: false,
                        state: None,
                        notes: Vec::new(),
                        context: Some(format!(
                            "Code block ({})",
                            if lang.is_empty() { "plain" } else { lang }
                        )),
                        max_length: None,
                        speaker: None,
                        properties,
                    });
                }
                continue;
            }

            // Headings
            if let Some(caps) = heading_re.captures(line) {
                let level = caps.get(1).unwrap().as_str().len() as u8;
                let text = caps.get(2).unwrap().as_str().trim();

                if !text.is_empty() {
                    segment_index += 1;
                    let mut properties = HashMap::new();
                    properties.insert("type".to_string(), format!("h{level}"));
                    properties.insert("original_line".to_string(), (i + 1).to_string());

                    segments.push(ParsedSegment {
                        id: Some(segment_index.to_string()),
                        source: text.to_string(),
                        target: String::new(),
                        target_present: false,
                        state: None,
                        notes: Vec::new(),
                        context: Some(format!("Heading {level}")),
                        max_length: None,
                        speaker: None,
                        properties,
                    });
                }
                i += 1;
                continue;
            }

            // List items
            if let Some(caps) = list_re.captures(line) {
                let indent = caps.get(1).unwrap().as_str();
                let marker = caps.get(2).unwrap().as_str();
                let text = caps.get(3).unwrap().as_str().trim();

                if !text.is_empty() {
                    segment_index += 1;
                    let mut properties = HashMap::new();
                    properties.insert("type".to_string(), "list-item".to_string());
                    properties.insert("indent".to_string(), indent.to_string());
                    properties.insert("marker".to_string(), marker.to_string());
                    properties.insert("original_line".to_string(), (i + 1).to_string());

                    segments.push(ParsedSegment {
                        id: Some(segment_index.to_string()),
                        source: text.to_string(),
                        target: String::new(),
                        target_present: false,
                        state: None,
                        notes: Vec::new(),
                        context: Some("List item".to_string()),
                        max_length: None,
                        speaker: None,
                        properties,
                    });
                }
                i += 1;
                continue;
            }

            // Block quotes - can span multiple lines
            if blockquote_re.is_match(line) {
                let mut quote_lines = Vec::new();
                while i < lines.len() {
                    if let Some(caps) = blockquote_re.captures(lines[i]) {
                        quote_lines.push(caps.get(1).unwrap().as_str());
                        i += 1;
                    } else {
                        break;
                    }
                }

                let text = quote_lines.join("\n").trim().to_string();
                if !text.is_empty() {
                    segment_index += 1;
                    let mut properties = HashMap::new();
                    properties.insert("type".to_string(), "blockquote".to_string());
                    properties.insert(
                        "original_line".to_string(),
                        (i - quote_lines.len() + 1).to_string(),
                    );

                    segments.push(ParsedSegment {
                        id: Some(segment_index.to_string()),
                        source: text,
                        target: String::new(),
                        target_present: false,
                        state: None,
                        notes: Vec::new(),
                        context: Some("Block quote".to_string()),
                        max_length: None,
                        speaker: None,
                        properties,
                    });
                }
                continue;
            }

            // Table rows
            if table_row_re.is_match(line) {
                // Skip separator rows (|---|---|)
                if line.contains("---") || line.contains("===") {
                    i += 1;
                    continue;
                }

                let cells: Vec<&str> = line
                    .trim_start_matches('|')
                    .trim_end_matches('|')
                    .split('|')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .collect();

                for (cell_idx, cell) in cells.iter().enumerate() {
                    if !cell.is_empty() {
                        segment_index += 1;
                        let mut properties = HashMap::new();
                        properties.insert("type".to_string(), "table-cell".to_string());
                        properties.insert("row".to_string(), (i + 1).to_string());
                        properties.insert("column".to_string(), (cell_idx + 1).to_string());

                        segments.push(ParsedSegment {
                            id: Some(segment_index.to_string()),
                            source: cell.to_string(),
                            target: String::new(),
                            target_present: false,
                            state: None,
                            notes: Vec::new(),
                            context: Some(format!(
                                "Table cell (row {}, col {})",
                                i + 1,
                                cell_idx + 1
                            )),
                            max_length: None,
                            speaker: None,
                            properties,
                        });
                    }
                }
                i += 1;
                continue;
            }

            // Regular paragraphs - collect consecutive non-empty, non-special lines
            let mut para_lines = Vec::new();
            let start_line = i;
            while i < lines.len() {
                let current = lines[i];
                if current.trim().is_empty()
                    || heading_re.is_match(current)
                    || list_re.is_match(current)
                    || blockquote_re.is_match(current)
                    || code_fence_re.is_match(current)
                    || table_row_re.is_match(current)
                {
                    break;
                }
                para_lines.push(current);
                i += 1;
            }

            if !para_lines.is_empty() {
                let text = para_lines.join(" ").trim().to_string();
                if !text.is_empty() {
                    segment_index += 1;
                    let mut properties = HashMap::new();
                    properties.insert("type".to_string(), "paragraph".to_string());
                    properties.insert("original_line".to_string(), (start_line + 1).to_string());

                    segments.push(ParsedSegment {
                        id: Some(segment_index.to_string()),
                        source: text,
                        target: String::new(),
                        target_present: false,
                        state: None,
                        notes: Vec::new(),
                        context: Some("Paragraph".to_string()),
                        max_length: None,
                        speaker: None,
                        properties,
                    });
                }
            }
        }

        Ok(ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Markdown,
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
                "Markdown export requires the imported source template".to_string(),
            ));
        }
        if let Some(template) = file.metadata.properties.get(super::SOURCE_TEMPLATE_KEY) {
            let mut output = template.clone();
            let crlf = template.contains("\r\n");
            let eol = if crlf { "\r\n" } else { "\n" };
            // Work from the end of the document so line addresses remain stable.
            let mut addressed: Vec<&ParsedSegment> = file.segments.iter().collect();
            addressed.sort_by_key(|segment| {
                std::cmp::Reverse(
                    segment
                        .properties
                        .get("original_line")
                        .or_else(|| segment.properties.get("start_line"))
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(usize::MAX),
                )
            });
            for segment in addressed {
                let value = segment.export_text();
                if value == &segment.source {
                    continue;
                }
                let kind = segment
                    .properties
                    .get("type")
                    .map(String::as_str)
                    .unwrap_or("");
                let (start, end) = locate_markdown_segment(&output, segment)
                    .ok_or_else(|| ParserError::InvalidFormat("Markdown export could not locate the addressed source segment in the imported template".to_string()))?;
                let normalized = value.replace("\r\n", "\n");
                let replacement = match kind {
                    // The captured span includes each line's `>` marker, so the
                    // translated lines need it re-applied or they escape the
                    // quote block.
                    "blockquote" => {
                        let mut marker = String::from(">");
                        for ch in output[start + 1..].chars() {
                            if matches!(ch, ' ' | '\t') {
                                marker.push(ch);
                            } else {
                                break;
                            }
                        }
                        normalized
                            .split('\n')
                            .map(|line| {
                                let line = line.trim_end_matches('\r');
                                if line.is_empty() {
                                    ">".to_string()
                                } else {
                                    format!("{marker}{line}")
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(eol)
                    }
                    // The span ends where the closing fence begins, so the
                    // replacement must carry its own trailing terminator.
                    "code" => format!("{}{eol}", normalized.replace('\n', eol)),
                    _ => normalized.replace('\n', eol),
                };
                output.replace_range(start..end, &replacement);
            }
            std::fs::write(path, output)?;
            return Ok(());
        }
        let mut output = File::create(path)?;

        // Group segments by type for reconstruction
        // Note: This is a simplified export - for true roundtrip,
        // we'd need to preserve the original structure more carefully

        // Write front matter if present
        for seg in &file.segments {
            if seg.properties.get("type").map(|s| s.as_str()) == Some("frontmatter") {
                writeln!(output, "---")?;
                let text = seg.export_text();
                writeln!(output, "{text}")?;
                writeln!(output, "---")?;
                writeln!(output)?;
            }
        }

        // Write other segments in order
        for seg in &file.segments {
            let seg_type = seg.properties.get("type").map(|s| s.as_str());
            let text = seg.export_text();

            match seg_type {
                Some("frontmatter") => continue, // Already handled
                Some("h1") => writeln!(output, "# {text}\n")?,
                Some("h2") => writeln!(output, "## {text}\n")?,
                Some("h3") => writeln!(output, "### {text}\n")?,
                Some("h4") => writeln!(output, "#### {text}\n")?,
                Some("h5") => writeln!(output, "##### {text}\n")?,
                Some("h6") => writeln!(output, "###### {text}\n")?,
                Some("list-item") => {
                    let indent = seg
                        .properties
                        .get("indent")
                        .map(|s| s.as_str())
                        .unwrap_or("");
                    let marker = seg
                        .properties
                        .get("marker")
                        .map(|s| s.as_str())
                        .unwrap_or("-");
                    writeln!(output, "{indent}{marker} {text}")?;
                }
                Some("blockquote") => {
                    for line in text.lines() {
                        writeln!(output, "> {line}")?;
                    }
                    writeln!(output)?;
                }
                Some("code") => {
                    let lang = seg
                        .properties
                        .get("language")
                        .map(|s| s.as_str())
                        .unwrap_or("");
                    writeln!(output, "```{lang}")?;
                    writeln!(output, "{text}")?;
                    writeln!(output, "```\n")?;
                }
                Some("table-cell") => {
                    // Table cells are tricky - would need to reconstruct the whole table
                    // For now, just output as-is
                    write!(output, "| {text} ")?;
                }
                Some("paragraph") => {
                    writeln!(output, "{text}\n")?;
                }
                _ => {
                    writeln!(output, "{text}\n")?;
                }
            }
        }

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["md", "markdown"]
    }
}

fn locate_markdown_segment(text: &str, segment: &ParsedSegment) -> Option<(usize, usize)> {
    let kind = segment
        .properties
        .get("type")
        .map(String::as_str)
        .unwrap_or("");
    if kind == "frontmatter" {
        let start_line: usize = segment.properties.get("start_line")?.parse().ok()?;
        let end_line: usize = segment.properties.get("end_line")?.parse().ok()?;
        let ranges = markdown_lines(text);
        let start = ranges.get(start_line - 1)?.0;
        let end = ranges.get(end_line - 1)?.1;
        return Some((start, end));
    }
    let line_no: usize = segment.properties.get("original_line")?.parse().ok()?;
    let ranges = markdown_lines(text);
    let (line_start, line_end) = *ranges.get(line_no - 1)?;
    let line = &text[line_start..line_end];
    let source = &segment.source;
    if kind == "blockquote" {
        // The segment joined every consecutive `>` line, so the span runs
        // from the first quote line through the last one — markers included.
        // Column-0 `>` matches the parse-side `^>` rule exactly.
        let mut last = line_no - 1;
        while let Some(next) = ranges.get(last + 1) {
            if text[next.0..next.1].starts_with('>') {
                last += 1;
            } else {
                break;
            }
        }
        Some((line_start, ranges.get(last)?.1))
    } else if kind == "code" {
        // `original_line` is the opening fence; the span is the content
        // lines up to (not including) the closing fence.
        let start = ranges.get(line_no).map(|r| r.0)?;
        let mut cursor = line_no;
        while let Some(range) = ranges.get(cursor) {
            if text[range.0..range.1].trim_start().starts_with("```") {
                return Some((start, range.0));
            }
            cursor += 1;
        }
        Some((start, text.len()))
    } else if kind == "table-cell" {
        let wanted: usize = segment.properties.get("column")?.parse().ok()?;
        let mut cell = 0usize;
        let mut cursor = 0usize;
        for part in line.split('|') {
            if !part.trim().is_empty() {
                cell += 1;
            }
            if cell == wanted {
                let leading = part.len() - part.trim_start().len();
                let content = part.trim();
                let local = content.find(source)?;
                return Some((
                    line_start + cursor + leading + local,
                    line_start + cursor + leading + local + source.len(),
                ));
            }
            cursor += part.len() + 1;
        }
        None
    } else if kind == "paragraph" {
        // Paragraph extraction joins physical lines with spaces for editor
        // ergonomics. Address the whole original paragraph when those lines
        // do not contain that joined spelling verbatim.
        let mut last_line = line_no - 1;
        while let Some(next) = ranges.get(last_line + 1) {
            let next_text = &text[next.0..next.1];
            if next_text.trim().is_empty() || is_markdown_structural_line(next_text) {
                break;
            }
            last_line += 1;
        }
        let end_line = ranges.get(last_line)?;
        let first = line.len() - line.trim_start().len();
        let last_end = end_line.1 - text[end_line.0..end_line.1].len()
            + text[end_line.0..end_line.1].trim_end().len();
        let joined = text[line_start + first..last_end]
            .lines()
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" ");
        if joined.trim() != source.trim() {
            return None;
        }
        Some((line_start + first, last_end))
    } else {
        let local = line.find(source)?;
        Some((line_start + local, line_start + local + source.len()))
    }
}

fn is_markdown_structural_line(line: &str) -> bool {
    let line = line.trim_start();
    if line.starts_with('>') || line.starts_with("```") || line.starts_with('|') {
        return true;
    }
    let Some(first) = line.chars().next() else {
        return false;
    };
    if first == '#' {
        return line.chars().take_while(|ch| *ch == '#').count() <= 6
            && line.chars().nth(1).is_some_and(char::is_whitespace);
    }
    if matches!(first, '-' | '*' | '+') && line.chars().nth(1).is_some_and(char::is_whitespace) {
        return true;
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    digits > 0
        && line.chars().nth(digits) == Some('.')
        && line
            .chars()
            .nth(digits + 1)
            .is_some_and(char::is_whitespace)
}

fn markdown_lines(text: &str) -> Vec<(usize, usize)> {
    let mut result = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let end = start + line.trim_end_matches(['\r', '\n']).len();
        result.push((start, end));
        start += line.len();
    }
    if start < text.len() {
        result.push((start, text.len()));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const MD_SAMPLE: &str = r#"---
title: Test Document
author: HouseCat
---

# Main Heading

This is a paragraph with some text.
It continues on this line.

## Second Heading

- First item
- Second item
- Third item

> This is a blockquote
> spanning multiple lines

| Header 1 | Header 2 |
|----------|----------|
| Cell 1   | Cell 2   |

```rust
fn main() {
    println!("Hello");
}
```

Final paragraph.
"#;

    #[test]
    fn test_parse_markdown() {
        let parser = MarkdownParser::new();
        let result = parser.parse_bytes(MD_SAMPLE.as_bytes()).unwrap();

        // Should have: 2 headings, 1 paragraph, 3 list items, 1 blockquote, table cells, final para
        assert!(result.segments.len() >= 8);

        // Check first segment is h1
        assert_eq!(
            result.segments[0]
                .properties
                .get("type")
                .map(|s| s.as_str()),
            Some("h1")
        );
        assert_eq!(result.segments[0].source, "Main Heading");
    }

    #[test]
    fn test_parse_markdown_with_frontmatter() {
        let parser = MarkdownParser {
            translate_code: false,
            translate_frontmatter: true,
        };
        let result = parser.parse_bytes(MD_SAMPLE.as_bytes()).unwrap();

        // First segment should be frontmatter
        assert_eq!(
            result.segments[0]
                .properties
                .get("type")
                .map(|s| s.as_str()),
            Some("frontmatter")
        );
    }

    #[test]
    fn template_export_changes_text_without_rebuilding_markdown_structure() {
        let parser = MarkdownParser::new();
        let input = "---\ntitle: Keep me\n---\n\n# Heading\n\nA paragraph.\n\n- Item\n";
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        parsed.segments[0].target = "Translated heading".into();
        parsed.segments[0].target_present = true;
        let path = std::env::temp_dir().join(format!("housecat-md-{}.md", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.contains("# Translated heading"));
        assert!(output.contains("title: Keep me"));
        assert!(output.contains("- Item"));
    }

    #[test]
    fn template_export_addresses_heading_after_frontmatter_duplicate() {
        let parser = MarkdownParser::extract_all();
        let input = "---\ntitle: Hello\n---\n\n# Hello\n";
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        let heading = parsed
            .segments
            .iter_mut()
            .find(|s| s.properties.get("type").map(String::as_str) == Some("h1"))
            .unwrap();
        heading.target = "Bonjour".into();
        heading.target_present = true;
        let path =
            std::env::temp_dir().join(format!("housecat-md-address-{}.md", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.contains("title: Hello"));
        assert!(output.contains("# Bonjour"));
    }

    #[test]
    fn test_parse_markdown_with_code() {
        let parser = MarkdownParser {
            translate_code: true,
            translate_frontmatter: false,
        };
        let result = parser.parse_bytes(MD_SAMPLE.as_bytes()).unwrap();

        // Should have a code segment
        let has_code = result
            .segments
            .iter()
            .any(|s| s.properties.get("type").map(|t| t.as_str()) == Some("code"));
        assert!(has_code);
    }

    const MD_SIMPLE: &str = r#"# Hello

World
"#;

    #[test]
    fn test_parse_simple_markdown() {
        let parser = MarkdownParser::new();
        let result = parser.parse_bytes(MD_SIMPLE.as_bytes()).unwrap();

        assert_eq!(result.segments.len(), 2);
        assert_eq!(result.segments[0].source, "Hello");
        assert_eq!(result.segments[1].source, "World");
    }

    #[test]
    fn template_export_roundtrips_multiline_paragraph() {
        let input = "first line\nsecond line\n\nother paragraph\n";
        let parser = MarkdownParser::new();
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments[0].source, "first line second line");
        assert!(locate_markdown_segment(input, &parsed.segments[0]).is_some());
        parsed.segments[0].target = "Bonjour\nmonde".into();
        parsed.segments[0].target_present = true;
        let path = std::env::temp_dir().join(format!(
            "housecat-markdown-multiline-{}.md",
            uuid::Uuid::new_v4()
        ));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.starts_with("Bonjour\nmonde\n\n"), "{output:?}");
        assert!(output.contains("other paragraph"), "{output:?}");
    }
}
