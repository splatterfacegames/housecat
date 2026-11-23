//! SRT (SubRip) subtitle parser

use std::fs::File;
use std::io::Write;
use std::path::Path;

use regex::Regex;

use super::{
    source_metadata, BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError,
    ParserResult,
};
use crate::models::FileFormat;

/// SRT parser
pub struct SrtParser;

impl SrtParser {
    pub fn new() -> Self {
        Self
    }

    /// Parse a timecode carried in a segment's properties, accepting either
    /// subtitle convention for the millisecond separator.
    ///
    /// [`Self::parse_timecode`] stays strict, because an SRT *file* must use a
    /// comma. But a segment being written as SRT may have been imported from
    /// WebVTT, whose timecodes use a period, and refusing that would fail a
    /// cross-format export on a value this codebase itself stored.
    fn parse_stored_timecode(s: &str) -> Option<u64> {
        Self::parse_timecode(&s.replace('.', ","))
    }

    fn parse_timecode(s: &str) -> Option<u64> {
        // Format: HH:MM:SS,mmm
        let re = Regex::new(r"^(\d{2}):(\d{2}):(\d{2}),(\d{3})$").ok()?;
        let caps = re.captures(s)?;

        let hours: u64 = caps.get(1)?.as_str().parse().ok()?;
        let minutes: u64 = caps.get(2)?.as_str().parse().ok()?;
        let seconds: u64 = caps.get(3)?.as_str().parse().ok()?;
        let millis: u64 = caps.get(4)?.as_str().parse().ok()?;

        if minutes >= 60 || seconds >= 60 {
            return None;
        }
        Some(hours * 3600000 + minutes * 60000 + seconds * 1000 + millis)
    }

    fn format_timecode(ms: u64) -> String {
        let hours = ms / 3600000;
        let minutes = (ms % 3600000) / 60000;
        let seconds = (ms % 60000) / 1000;
        let millis = ms % 1000;

        format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}")
    }
}

impl Default for SrtParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for SrtParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let raw_content = String::from_utf8_lossy(data);
        let content = raw_content.replace("\r\n", "\n");
        // A leading UTF-8 BOM belongs to the file, not to the first cue's
        // index line; the stored template keeps it so exports reproduce it.
        let content = content.strip_prefix('\u{feff}').unwrap_or(content.as_str());
        let mut segments = Vec::new();

        // Split by blank lines (subtitle blocks). Consecutive blank lines —
        // the shape an exported silent cue leaves behind — separate the same
        // way a single one does, so the following cue keeps its index line.
        let mut blocks: Vec<Vec<&str>> = Vec::new();
        let mut current: Vec<&str> = Vec::new();
        for line in content.lines() {
            if line.trim().is_empty() {
                if !current.is_empty() {
                    blocks.push(std::mem::take(&mut current));
                }
            } else {
                current.push(line);
            }
        }
        if !current.is_empty() {
            blocks.push(current);
        }

        let timecode_re =
            Regex::new(r"^\s*(\d{2}:\d{2}:\d{2},\d{3})\s*-->\s*(\d{2}:\d{2}:\d{2},\d{3})\s*$")
                .unwrap();

        for lines in blocks {
            // An index and a timecode make a cue. A cue with no text line is
            // a deliberately silent line — the export of a present-empty
            // target — and its index and timing survive re-import as a
            // segment; the import lift makes its target absent.
            if lines.len() < 2 {
                continue;
            }

            // First line is index
            let index = lines[0].trim();
            if index.parse::<u32>().is_err() {
                continue;
            }

            // Second line is timecode
            let timecode_line = lines[1];
            let timecodes = timecode_re.captures(timecode_line).map(|caps| {
                (
                    caps.get(1).unwrap().as_str().to_string(),
                    caps.get(2).unwrap().as_str().to_string(),
                )
            });
            let Some((start, end)) = timecodes else {
                return Err(ParserError::InvalidFormat(
                    "Invalid SRT cue timecode".to_string(),
                ));
            };

            // Rest is subtitle text (empty for a silent cue)
            let text = lines[2..].join("\n");

            let mut properties = std::collections::HashMap::new();
            let start_ms = Self::parse_timecode(&start)
                .ok_or_else(|| ParserError::InvalidFormat("Invalid SRT timecode".to_string()))?;
            let end_ms = Self::parse_timecode(&end)
                .ok_or_else(|| ParserError::InvalidFormat("Invalid SRT timecode".to_string()))?;
            if start_ms >= end_ms {
                return Err(ParserError::InvalidFormat(
                    "SRT cue has invalid time range".to_string(),
                ));
            }
            properties.insert("timecode_start".to_string(), start);
            properties.insert("timecode_end".to_string(), end);

            segments.push(ParsedSegment {
                id: Some(index.to_string()),
                source: text,
                target: String::new(),
                target_present: false,
                state: None,
                notes: Vec::new(),
                context: None,
                max_length: None,
                speaker: None,
                properties,
            });
        }

        Ok(ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Srt,
            metadata: source_metadata(&raw_content, FileMetadata::default()),
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        if let Some(template) = file.metadata.properties.get(super::SOURCE_TEMPLATE_KEY) {
            let mut output = template.clone();
            let newline = if template.contains("\r\n") {
                "\r\n"
            } else {
                "\n"
            };
            let lines = line_ranges(&output);
            let timecode_re =
                Regex::new(r"^\s*\d{2}:\d{2}:\d{2},\d{3}\s*-->\s*\d{2}:\d{2}:\d{2},\d{3}\s*$")
                    .unwrap();
            let mut cues = Vec::new();
            let mut i = 0usize;
            while i < lines.len() {
                if timecode_re.is_match(lines[i].content.trim_end()) {
                    let text_start_line = i + 1;
                    let mut text_end_line = text_start_line;
                    while text_end_line < lines.len()
                        && !lines[text_end_line].content.trim().is_empty()
                    {
                        text_end_line += 1;
                    }
                    if text_end_line > text_start_line {
                        cues.push((
                            lines[text_start_line].start,
                            lines[text_end_line - 1].content_end,
                            lines[text_end_line - 1].ending.len(),
                            false,
                        ));
                    } else {
                        // A silent cue. When the export left its empty text
                        // line before the separator (two blank lines), that
                        // line is the slot; otherwise the slot is a zero-width
                        // insertion at the blank line or at end of file.
                        let slot = lines.get(text_start_line);
                        let has_own_line = slot.is_some()
                            && lines
                                .get(text_start_line + 1)
                                .is_some_and(|line| line.content.trim().is_empty());
                        match slot {
                            Some(line) if has_own_line => {
                                cues.push((line.start, line.content_end, line.ending.len(), true));
                            }
                            Some(line) => cues.push((line.start, line.start, 0, true)),
                            None => cues.push((output.len(), output.len(), 0, true)),
                        }
                    }
                    i = text_end_line;
                } else {
                    i += 1;
                }
            }
            if cues.len() != file.segments.len() {
                return Err(ParserError::InvalidFormat(
                    "SRT template cue structure does not match imported segments".to_string(),
                ));
            }
            for (segment, (start, end, ending_len, silent)) in
                file.segments.iter().zip(cues.iter()).rev()
            {
                let value = segment.export_text();
                let start_ms = Self::parse_timecode(
                    segment
                        .properties
                        .get("timecode_start")
                        .map(String::as_str)
                        .unwrap_or(""),
                );
                let end_ms = Self::parse_timecode(
                    segment
                        .properties
                        .get("timecode_end")
                        .map(String::as_str)
                        .unwrap_or(""),
                );
                if let (Some(start_ms), Some(end_ms)) = (start_ms, end_ms) {
                    if start_ms >= end_ms {
                        return Err(ParserError::InvalidFormat(
                            "SRT cue has invalid time range".to_string(),
                        ));
                    }
                }
                let mut replacement = value.replace('\n', newline);
                if *silent {
                    // Leaving it silent writes the slot back unchanged;
                    // filling it puts a text line before the separator.
                    if replacement.is_empty() {
                        replacement = output[*start..*end + ending_len].to_string();
                    } else {
                        if *start == output.len() && !output.ends_with('\n') {
                            replacement.insert_str(0, newline);
                        }
                        replacement.push_str(newline);
                    }
                } else if *ending_len != 0 {
                    replacement.push_str(newline);
                }
                output.replace_range(*start..*end + ending_len, &replacement);
            }
            std::fs::write(path, output)?;
            return Ok(());
        }
        let mut output = File::create(path)?;

        for (i, segment) in file.segments.iter().enumerate() {
            let index = segment
                .id
                .as_ref()
                .and_then(|id| id.parse::<u32>().ok())
                .unwrap_or((i + 1) as u32);

            let start = segment
                .properties
                .get("timecode_start")
                .cloned()
                .unwrap_or_else(|| Self::format_timecode((i as u64) * 5000));
            let end = segment
                .properties
                .get("timecode_end")
                .cloned()
                .unwrap_or_else(|| Self::format_timecode((i as u64) * 5000 + 4000));

            let start_ms = Self::parse_stored_timecode(&start)
                .ok_or_else(|| ParserError::InvalidFormat("Invalid SRT timecode".to_string()))?;
            let end_ms = Self::parse_stored_timecode(&end)
                .ok_or_else(|| ParserError::InvalidFormat("Invalid SRT timecode".to_string()))?;
            if start_ms >= end_ms {
                return Err(ParserError::InvalidFormat(
                    "SRT cue has invalid time range".to_string(),
                ));
            }
            let text = segment.export_text();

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
            // Written from the parsed value, not the stored string: the
            // timecode may have been imported from WebVTT, and an SRT file
            // must use a comma. For a segment that came from SRT this
            // reproduces exactly what was read.
            write!(
                output,
                "{}{}{} --> {}{}{}{}{}",
                index,
                newline,
                Self::format_timecode(start_ms),
                Self::format_timecode(end_ms),
                newline,
                text.replace('\n', newline),
                newline,
                newline
            )?;
        }

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["srt"]
    }
}

struct LineRange<'a> {
    start: usize,
    content_end: usize,
    ending: &'a str,
    content: &'a str,
}

fn line_ranges<'a>(text: &'a str) -> Vec<LineRange<'a>> {
    let mut result = Vec::new();
    let mut start = 0;
    for (offset, line) in text.split_inclusive('\n').enumerate() {
        let _ = offset;
        let ending = if line.ends_with("\r\n") {
            "\r\n"
        } else if line.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        let content_end = start + line.len() - ending.len();
        result.push(LineRange {
            start,
            content_end,
            ending,
            content: &text[start..content_end],
        });
        start += line.len();
    }
    if start < text.len() || text.is_empty() {
        result.push(LineRange {
            start,
            content_end: text.len(),
            ending: "",
            content: &text[start..],
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRT_SAMPLE: &str = r#"1
00:00:01,000 --> 00:00:04,000
Hello, world!

2
00:00:05,000 --> 00:00:08,000
This is a test.
With multiple lines.
"#;

    #[test]
    fn test_parse_srt() {
        let parser = SrtParser::new();
        let result = parser.parse_bytes(SRT_SAMPLE.as_bytes()).unwrap();

        assert_eq!(result.segments.len(), 2);
        assert_eq!(result.segments[0].source, "Hello, world!");
        assert!(result.segments[1].source.contains("multiple lines"));
    }

    #[test]
    fn test_timecode_parsing() {
        let ms = SrtParser::parse_timecode("01:30:45,500").unwrap();
        assert_eq!(ms, 5445500); // 1h30m45s500ms

        let formatted = SrtParser::format_timecode(ms);
        assert_eq!(formatted, "01:30:45,500");
    }

    #[test]
    fn parses_crlf_blocks_and_rejects_out_of_range_timecodes() {
        let crlf = b"1\r\n00:00:01,000 --> 00:00:02,000\r\nHello\r\n\r\n2\r\n00:00:03,000 --> 00:00:04,000\r\nWorld\r\n";
        assert_eq!(
            SrtParser::new().parse_bytes(crlf).unwrap().segments.len(),
            2
        );
        let invalid = b"1\n00:99:01,000 --> 00:00:02,000\nBad\n";
        assert!(SrtParser::new().parse_bytes(invalid).is_err());
    }

    #[test]
    fn export_keeps_crlf_line_endings_and_original_timing() {
        let input = b"1\r\n00:00:01,000 --> 00:00:02,000\r\nHello\r\n\r\n";
        let parser = SrtParser::new();
        let mut parsed = parser.parse_bytes(input).unwrap();
        parsed.segments[0].target = "Bonjour".into();
        parsed.segments[0].target_present = true;
        let path = std::env::temp_dir().join(format!("housecat-srt-{}.srt", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.windows(2).any(|w| w == b"\r\n"));
        assert!(String::from_utf8_lossy(&output).contains("00:00:01,000 --> 00:00:02,000"));
    }
}
