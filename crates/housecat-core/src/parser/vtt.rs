//! WebVTT (VTT) subtitle parser
//!
//! Parses WebVTT files used for web video subtitles.
//! Supports timestamps, cue identifiers, and basic formatting.

use std::fs::File;
use std::io::Write;
use std::path::Path;

use once_cell::sync::Lazy;
use regex::Regex;

use super::{
    source_metadata, BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserError,
    ParserResult,
};
use crate::models::FileFormat;

/// A WebVTT voice span start tag: `<v Annotation>`, optionally carrying
/// classes (`<v.narrator.loud Annotation>`).
///
/// Deliberately strict, because a parser must never guess:
/// - the tag name is lowercase `v` only (WebVTT tag names are case-sensitive);
/// - at least one whitespace character must separate the tag name (and its
///   classes) from the annotation, so `<vMiyako>` is not a voice span;
/// - the annotation is mandatory and may not contain `<` or `>`, so `<v>`,
///   `<v.loud>` and an unterminated `<v Miyako` do not match at all.
static VOICE_SPAN_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"<v(?:\.[^\s.<>]+)*[ \t\r\n\x0c]+([^<>]+)>").unwrap());

/// WebVTT parser
pub struct VttParser;

impl VttParser {
    /// Extract the speaker from a cue's WebVTT voice span, if the cue carries
    /// one unambiguously.
    ///
    /// The annotation of a `<v ...>` span is the speaker name, and it is
    /// returned **raw**: original script, original casing, whitespace-trimmed
    /// only. No normalization, no romanization, no alias resolution — those
    /// happen at import, and doing them here would destroy the evidence.
    ///
    /// Returns `None` — never a guess — when:
    /// - the cue carries no voice span;
    /// - the tag is malformed: `<v>`, `<v >`, `<v.loud>`, `<vMiyako>`, an
    ///   unterminated `<v Miyako`, or `<V Miyako>` (tag names are
    ///   case-sensitive in WebVTT). A malformed tag yields `None` rather than
    ///   a partial string;
    /// - a voice span exists but does not open the cue, leaving the leading
    ///   text unattributed;
    /// - the cue's voice spans name more than one speaker.
    ///
    /// This inspects the cue text only; it never modifies it.
    fn extract_speaker(text: &str) -> Option<String> {
        let mut speaker: Option<String> = None;

        for (nth, caps) in VOICE_SPAN_RE.captures_iter(text).enumerate() {
            let whole = caps.get(0).expect("group 0 always present");
            let name = caps.get(1).expect("group 1 is mandatory").as_str().trim();

            // The first span must open the cue; anything before it would be
            // text belonging to nobody in particular.
            if nth == 0 && !text[..whole.start()].trim().is_empty() {
                return None;
            }

            // `<v >`: a tag that is present but names nobody.
            if name.is_empty() {
                return None;
            }

            match speaker {
                None => speaker = Some(name.to_string()),
                Some(ref previous) if previous == name => {}
                // Two different speakers in one cue: ambiguous, so absent.
                Some(_) => return None,
            }
        }

        speaker
    }

    pub fn new() -> Self {
        Self
    }

    /// Parse VTT timecode (HH:MM:SS.mmm or MM:SS.mmm)
    fn parse_timecode(s: &str) -> Option<u64> {
        // Format: HH:MM:SS.mmm or MM:SS.mmm
        let s = s.trim();

        // Try HH:MM:SS.mmm format first
        let re_full = Regex::new(r"^(\d{2,}):(\d{2}):(\d{2})\.(\d{3})$").ok()?;
        if let Some(caps) = re_full.captures(s) {
            let hours: u64 = caps.get(1)?.as_str().parse().ok()?;
            let minutes: u64 = caps.get(2)?.as_str().parse().ok()?;
            let seconds: u64 = caps.get(3)?.as_str().parse().ok()?;
            let millis: u64 = caps.get(4)?.as_str().parse().ok()?;
            if minutes >= 60 || seconds >= 60 {
                return None;
            }
            return Some(hours * 3600000 + minutes * 60000 + seconds * 1000 + millis);
        }

        // Try MM:SS.mmm format
        let re_short = Regex::new(r"^(\d{2}):(\d{2})\.(\d{3})$").ok()?;
        if let Some(caps) = re_short.captures(s) {
            let minutes: u64 = caps.get(1)?.as_str().parse().ok()?;
            let seconds: u64 = caps.get(2)?.as_str().parse().ok()?;
            let millis: u64 = caps.get(3)?.as_str().parse().ok()?;
            if seconds >= 60 {
                return None;
            }
            return Some(minutes * 60000 + seconds * 1000 + millis);
        }

        None
    }

    /// Format milliseconds to VTT timecode (always HH:MM:SS.mmm)
    fn format_timecode(ms: u64) -> String {
        let hours = ms / 3600000;
        let minutes = (ms % 3600000) / 60000;
        let seconds = (ms % 60000) / 1000;
        let millis = ms % 1000;

        format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
    }
}

impl Default for VttParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for VttParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let raw_content = String::from_utf8_lossy(data);
        let content = raw_content.replace("\r\n", "\n");
        // A leading UTF-8 BOM precedes the WEBVTT signature; the stored
        // template keeps it so exports reproduce it.
        let content = content.strip_prefix('\u{feff}').unwrap_or(content.as_str());
        let mut segments = Vec::new();

        // Verify WEBVTT header
        let lines: Vec<&str> = content.lines().collect();
        if lines.is_empty() || !lines[0].starts_with("WEBVTT") {
            return Err(ParserError::InvalidFormat(
                "File does not start with WEBVTT header".to_string(),
            ));
        }

        // Extract metadata from header (language, etc.)
        let mut source_lang = None;
        let metadata = FileMetadata::default();

        // Check for language in header comments
        for line in &lines[..std::cmp::min(10, lines.len())] {
            if line.starts_with("Language:") {
                source_lang = Some(line.trim_start_matches("Language:").trim().to_string());
            }
        }

        // VTT timecode pattern: 00:00:00.000 --> 00:00:00.000 [optional settings]
        let timecode_re = Regex::new(
            r"^\s*(\d{2,}:\d{2}:\d{2}\.\d{3}|\d{2}:\d{2}\.\d{3})\s*-->\s*(\d{2,}:\d{2}:\d{2}\.\d{3}|\d{2}:\d{2}\.\d{3})(?:\s+.*)?$"
        ).unwrap();

        // Parse cue by cue
        let mut i = 1; // Skip WEBVTT header
        let mut cue_index = 0u32;

        while i < lines.len() {
            let line = lines[i].trim();

            // Skip empty lines
            if line.is_empty() {
                i += 1;
                continue;
            }

            // Skip NOTE comments
            if line.starts_with("NOTE") {
                // Skip until empty line
                while i < lines.len() && !lines[i].trim().is_empty() {
                    i += 1;
                }
                continue;
            }

            // Skip STYLE blocks
            if line.starts_with("STYLE") {
                while i < lines.len() && !lines[i].trim().is_empty() {
                    i += 1;
                }
                continue;
            }

            // Skip REGION blocks
            if line.starts_with("REGION") {
                while i < lines.len() && !lines[i].trim().is_empty() {
                    i += 1;
                }
                continue;
            }

            // Try to parse as timecode line or cue identifier + timecode
            let mut cue_id: Option<String> = None;
            let timecode_line: Option<&str>;

            if timecode_re.captures(line).is_some() {
                // This line is a timecode
                timecode_line = Some(line);
            } else if i + 1 < lines.len() {
                // Check if next line is timecode (this line is cue identifier)
                if timecode_re.is_match(lines[i + 1]) {
                    cue_id = Some(line.to_string());
                    i += 1;
                    timecode_line = Some(lines[i].trim());
                } else {
                    // Not a cue, skip
                    i += 1;
                    continue;
                }
            } else {
                i += 1;
                continue;
            }

            if let Some(tc_line) = timecode_line {
                if let Some(caps) = timecode_re.captures(tc_line) {
                    let start = caps.get(1).unwrap().as_str().to_string();
                    let end = caps.get(2).unwrap().as_str().to_string();
                    let start_ms = Self::parse_timecode(&start).ok_or_else(|| {
                        ParserError::InvalidFormat("Invalid VTT timecode".to_string())
                    })?;
                    let end_ms = Self::parse_timecode(&end).ok_or_else(|| {
                        ParserError::InvalidFormat("Invalid VTT timecode".to_string())
                    })?;
                    if start_ms >= end_ms {
                        return Err(ParserError::InvalidFormat(
                            "VTT cue has invalid time range".to_string(),
                        ));
                    }

                    // Extract optional cue settings (position, align, etc.)
                    let settings = tc_line.split("-->").nth(1).and_then(|s| {
                        let parts: Vec<&str> = s.trim().splitn(2, char::is_whitespace).collect();
                        if parts.len() > 1 {
                            Some(parts[1].to_string())
                        } else {
                            None
                        }
                    });

                    // Collect cue text (all lines until empty line or end)
                    i += 1;
                    let mut text_lines = Vec::new();
                    while i < lines.len() && !lines[i].trim().is_empty() {
                        text_lines.push(lines[i]);
                        i += 1;
                    }

                    let text = text_lines.join("\n");
                    if text.trim().is_empty() {
                        continue;
                    }

                    cue_index += 1;
                    let mut properties = std::collections::HashMap::new();
                    properties.insert("timecode_start".to_string(), start);
                    properties.insert("timecode_end".to_string(), end);
                    properties.insert("cue_index".to_string(), cue_index.to_string());
                    if let Some(s) = settings {
                        properties.insert("cue_settings".to_string(), s);
                    }

                    // Read the voice span before the text is moved into the
                    // segment. Observational only: cue text is stored verbatim,
                    // tags included, so write-back stays byte-identical.
                    let speaker = Self::extract_speaker(&text);

                    segments.push(ParsedSegment {
                        id: cue_id.or(Some(cue_index.to_string())),
                        source: text,
                        target: String::new(),
                        state: None,
                        notes: Vec::new(),
                        context: None,
                        max_length: None,
                        speaker,
                        properties,
                    });
                }
            }

            i += 1;
        }

        Ok(ParsedFile {
            segments,
            source_lang,
            target_lang: None,
            format: FileFormat::Vtt,
            metadata: source_metadata(&raw_content, metadata),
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
            let timecode_re = Regex::new(r"^\s*(?:\d{2,}:\d{2}:\d{2}\.\d{3}|\d{2}:\d{2}\.\d{3})\s*-->\s*(?:\d{2,}:\d{2}:\d{2}\.\d{3}|\d{2}:\d{2}\.\d{3})(?:\s+.*)?$").unwrap();
            let mut cues = Vec::new();
            let mut i = 0usize;
            while i < lines.len() {
                let block = lines[i].content.trim();
                if block.starts_with("NOTE") || block == "STYLE" || block == "REGION" {
                    // NOTE/STYLE/REGION bodies are opaque, even if a NOTE
                    // line happens to look exactly like a cue time range.
                    i += 1;
                    while i < lines.len() && !lines[i].content.trim().is_empty() {
                        i += 1;
                    }
                    continue;
                }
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
                        ));
                    }
                    i = text_end_line;
                } else {
                    i += 1;
                }
            }
            if cues.len() != file.segments.len() {
                return Err(ParserError::InvalidFormat(
                    "VTT template cue structure does not match imported segments".to_string(),
                ));
            }
            for (segment, (start, end, ending_len)) in file.segments.iter().zip(cues.iter()).rev() {
                let value = if segment.target.is_empty() {
                    &segment.source
                } else {
                    &segment.target
                };
                let replacement = format!(
                    "{}{}",
                    value.replace('\n', newline),
                    if *ending_len != 0 { newline } else { "" }
                );
                output.replace_range(*start..*end + ending_len, &replacement);
            }
            std::fs::write(path, output)?;
            return Ok(());
        }
        if !file
            .metadata
            .properties
            .contains_key(super::SOURCE_TEMPLATE_KEY)
        {
            return Err(ParserError::InvalidFormat(
                "VTT export requires the imported source template".to_string(),
            ));
        }
        if let Some(template) = file.metadata.properties.get(super::SOURCE_TEMPLATE_KEY) {
            let mut output = template.clone();
            let mut cursor = 0usize;
            for segment in &file.segments {
                let value = if segment.target.is_empty() {
                    &segment.source
                } else {
                    &segment.target
                };
                if value == &segment.source {
                    continue;
                }
                let source = if file
                    .metadata
                    .properties
                    .get(super::SOURCE_NEWLINE_KEY)
                    .map(String::as_str)
                    == Some("crlf")
                {
                    segment.source.replace('\n', "\r\n")
                } else {
                    segment.source.clone()
                };
                let replacement = if file
                    .metadata
                    .properties
                    .get(super::SOURCE_NEWLINE_KEY)
                    .map(String::as_str)
                    == Some("crlf")
                {
                    value.replace('\n', "\r\n")
                } else {
                    value.clone()
                };
                let relative = output[cursor..].find(&source).ok_or_else(|| {
                    ParserError::InvalidFormat(
                        "VTT export could not locate a source cue in the imported template"
                            .to_string(),
                    )
                })?;
                let start = cursor + relative;
                output.replace_range(start..start + source.len(), &replacement);
                cursor = start + replacement.len();
            }
            std::fs::write(path, output)?;
            return Ok(());
        }
        let mut output = File::create(path)?;

        // Write WEBVTT header
        writeln!(output, "WEBVTT")?;

        // Write language if available
        if let Some(ref lang) = file.target_lang.as_ref().or(file.source_lang.as_ref()) {
            writeln!(output, "Language: {lang}")?;
        }

        writeln!(output)?; // Blank line after header

        for (i, segment) in file.segments.iter().enumerate() {
            // Write cue identifier if present and not just a number
            if let Some(ref id) = segment.id {
                if id.parse::<u32>().is_err() {
                    writeln!(output, "{id}")?;
                }
            }

            // Get timecodes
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

            let start_ms = Self::parse_timecode(&start)
                .ok_or_else(|| ParserError::InvalidFormat("Invalid VTT timecode".to_string()))?;
            let end_ms = Self::parse_timecode(&end)
                .ok_or_else(|| ParserError::InvalidFormat("Invalid VTT timecode".to_string()))?;
            if start_ms >= end_ms {
                return Err(ParserError::InvalidFormat(
                    "VTT cue has invalid time range".to_string(),
                ));
            }
            // Get optional cue settings
            let settings = segment
                .properties
                .get("cue_settings")
                .map(|s| format!(" {s}"))
                .unwrap_or_default();

            writeln!(output, "{start} --> {end}{settings}")?;

            // Write text (target if available, otherwise source)
            let text = if segment.target.is_empty() {
                &segment.source
            } else {
                &segment.target
            };

            writeln!(output, "{text}")?;
            writeln!(output)?; // Blank line between cues
        }

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["vtt"]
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
    for line in text.split_inclusive('\n') {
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

    const VTT_SAMPLE: &str = r#"WEBVTT
Language: en

1
00:00:01.000 --> 00:00:04.000
Hello, world!

2
00:00:05.000 --> 00:00:08.000
This is a test.
With multiple lines.

custom-cue-id
00:00:10.000 --> 00:00:15.000 align:center
Centered subtitle
"#;

    #[test]
    fn test_parse_vtt() {
        let parser = VttParser::new();
        let result = parser.parse_bytes(VTT_SAMPLE.as_bytes()).unwrap();

        assert_eq!(result.source_lang, Some("en".to_string()));
        assert_eq!(result.segments.len(), 3);
        assert_eq!(result.segments[0].source, "Hello, world!");
        assert!(result.segments[1].source.contains("multiple lines"));
        assert_eq!(result.segments[2].id, Some("custom-cue-id".to_string()));
    }

    #[test]
    fn test_timecode_parsing() {
        // Full format
        let ms = VttParser::parse_timecode("01:30:45.500").unwrap();
        assert_eq!(ms, 5445500); // 1h30m45s500ms

        let formatted = VttParser::format_timecode(ms);
        assert_eq!(formatted, "01:30:45.500");

        // Short format
        let ms_short = VttParser::parse_timecode("05:30.250").unwrap();
        assert_eq!(ms_short, 330250); // 5m30s250ms
    }

    const VTT_MINIMAL: &str = r#"WEBVTT

00:00:00.000 --> 00:00:03.000
First subtitle

00:00:04.000 --> 00:00:07.000
Second subtitle
"#;

    #[test]
    fn test_parse_minimal_vtt() {
        let parser = VttParser::new();
        let result = parser.parse_bytes(VTT_MINIMAL.as_bytes()).unwrap();

        assert_eq!(result.segments.len(), 2);
        assert_eq!(result.segments[0].source, "First subtitle");
        assert_eq!(result.segments[1].source, "Second subtitle");
    }

    const VTT_WITH_STYLES: &str = r#"WEBVTT

STYLE
::cue {
  background-color: black;
}

NOTE This is a comment

1
00:00:01.000 --> 00:00:04.000
Hello
"#;

    #[test]
    fn test_parse_vtt_with_styles() {
        let parser = VttParser::new();
        let result = parser.parse_bytes(VTT_WITH_STYLES.as_bytes()).unwrap();

        // Should skip STYLE and NOTE blocks
        assert_eq!(result.segments.len(), 1);
        assert_eq!(result.segments[0].source, "Hello");
    }

    #[test]
    fn rejects_unanchored_or_reversed_time_ranges() {
        let parser = VttParser::new();
        let invalid = b"WEBVTT\n\n00:00:05.000 --> 00:00:04.000\nBad\n";
        assert!(parser.parse_bytes(invalid).is_err());
        let malformed = b"WEBVTT\n\nnoise 00:00:01.000 --> 00:00:02.000\nBad\n";
        assert_eq!(parser.parse_bytes(malformed).unwrap().segments.len(), 0);
        assert!(parser
            .parse_bytes(b"WEBVTT\n\n00:99:01.000 --> 00:00:02.000\nBad\n")
            .is_err());
    }

    #[test]
    fn template_export_keeps_header_notes_and_cue_settings() {
        let parser = VttParser::new();
        let input = "WEBVTT\nLanguage: en\n\nNOTE preserve\ncomment\n\ncue\n00:00:01.000 --> 00:00:02.000 align:center\nHello\n";
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        parsed.segments[0].target = "Bonjour".into();
        let path = std::env::temp_dir().join(format!("housecat-vtt-{}.vtt", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(output.contains("NOTE preserve"));
        assert!(output.contains("align:center"));
        assert!(output.contains("Bonjour"));
    }

    #[test]
    fn template_export_does_not_treat_timestamp_looking_note_body_as_cue() {
        let parser = VttParser::new();
        let input = "WEBVTT\n\nNOTE preserve\n00:00:09.000 --> 00:00:10.000\nnot a cue\n\n00:00:01.000 --> 00:00:02.000\nHello\n";
        let mut parsed = parser.parse_bytes(input.as_bytes()).unwrap();
        assert_eq!(parsed.segments.len(), 1);
        parsed.segments[0].target = "Bonjour".into();
        let path =
            std::env::temp_dir().join(format!("housecat-vtt-note-{}.vtt", uuid::Uuid::new_v4()));
        parser.write_file(&path, &parsed).unwrap();
        let output = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(path);
        assert!(
            output.contains("NOTE preserve\n00:00:09.000 --> 00:00:10.000\nnot a cue"),
            "{output}"
        );
        assert!(
            output.contains("00:00:01.000 --> 00:00:02.000\nBonjour"),
            "{output}"
        );
    }
}
