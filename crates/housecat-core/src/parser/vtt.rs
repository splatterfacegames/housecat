//! WebVTT (VTT) subtitle parser
//!
//! Parses WebVTT files used for web video subtitles.
//! Supports timestamps, cue identifiers, and basic formatting.

use std::path::Path;
use std::fs::File;
use std::io::Write;

use once_cell::sync::Lazy;
use regex::Regex;

use crate::models::FileFormat;
use super::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserResult, ParserError};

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
    pub fn new() -> Self {
        Self
    }

    /// Parse VTT timecode (HH:MM:SS.mmm or MM:SS.mmm)
    fn parse_timecode(s: &str) -> Option<u64> {
        // Format: HH:MM:SS.mmm or MM:SS.mmm
        let s = s.trim();
        
        // Try HH:MM:SS.mmm format first
        let re_full = Regex::new(r"(\d{2,}):(\d{2}):(\d{2})\.(\d{3})").ok()?;
        if let Some(caps) = re_full.captures(s) {
            let hours: u64 = caps.get(1)?.as_str().parse().ok()?;
            let minutes: u64 = caps.get(2)?.as_str().parse().ok()?;
            let seconds: u64 = caps.get(3)?.as_str().parse().ok()?;
            let millis: u64 = caps.get(4)?.as_str().parse().ok()?;
            return Some(hours * 3600000 + minutes * 60000 + seconds * 1000 + millis);
        }
        
        // Try MM:SS.mmm format
        let re_short = Regex::new(r"(\d{2}):(\d{2})\.(\d{3})").ok()?;
        if let Some(caps) = re_short.captures(s) {
            let minutes: u64 = caps.get(1)?.as_str().parse().ok()?;
            let seconds: u64 = caps.get(2)?.as_str().parse().ok()?;
            let millis: u64 = caps.get(3)?.as_str().parse().ok()?;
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
        
        format!("{:02}:{:02}:{:02}.{:03}", hours, minutes, seconds, millis)
    }

    /// A stored timecode, spelled the WebVTT way.
    ///
    /// The mirror of `SrtParser::as_srt_timecode`: segment properties survive
    /// the database round trip now, so a segment that came from an SRT file
    /// carries `00:00:01,000`, and WebVTT requires a period. Only the
    /// separator is touched; the value is otherwise passed through verbatim.
    fn as_vtt_timecode(raw: &str) -> String {
        raw.replace(',', ".")
    }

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

    /// Strip VTT formatting tags for plain text.
    ///
    /// Deliberately uncalled: `parse_bytes` stores cue text verbatim, and
    /// stripping it would change `source` and break write-back fidelity.
    /// Speaker capture reads the `<v>` tag via [`Self::extract_speaker`]
    /// instead of removing it.
    #[allow(dead_code)]
    fn strip_vtt_tags(text: &str) -> String {
        // Remove VTT formatting tags like <v Speaker>, <c.classname>, <i>, <b>, etc.
        let tag_re = Regex::new(r"<[^>]+>").unwrap();
        tag_re.replace_all(text, "").to_string()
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
        let content = String::from_utf8_lossy(data);
        let mut segments = Vec::new();
        
        // Verify WEBVTT header
        let lines: Vec<&str> = content.lines().collect();
        if lines.is_empty() || !lines[0].starts_with("WEBVTT") {
            return Err(ParserError::InvalidFormat(
                "File does not start with WEBVTT header".to_string()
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
            r"(\d{2}:\d{2}:\d{2}\.\d{3}|\d{2}:\d{2}\.\d{3})\s*-->\s*(\d{2}:\d{2}:\d{2}\.\d{3}|\d{2}:\d{2}\.\d{3})"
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
            
            if let Some(_) = timecode_re.captures(line) {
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
                    
                    // Extract optional cue settings (position, align, etc.)
                    let settings = tc_line
                        .split("-->")
                        .nth(1)
                        .map(|s| {
                            let parts: Vec<&str> = s.trim().splitn(2, char::is_whitespace).collect();
                            if parts.len() > 1 {
                                Some(parts[1].to_string())
                            } else {
                                None
                            }
                        })
                        .flatten();
                    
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
                    if let Some(s) = settings {
                        properties.insert("cue_settings".to_string(), s);
                    }
                    
                    // Read the voice span before storing the text. WebVTT cue
                    // text is stored verbatim by this parser, tags included,
                    // so extraction is purely observational: `source` is not
                    // rewritten and write-back stays byte-identical.
                    let speaker = Self::extract_speaker(&text);

                    segments.push(ParsedSegment {
                        speaker,
                        id: cue_id.or(Some(cue_index.to_string())),
                        source: text,
                        target: String::new(),
                        state: None,
                        notes: Vec::new(),
                        context: None,
                        max_length: None,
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
            metadata,
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        let mut output = File::create(path)?;
        
        // Write WEBVTT header
        writeln!(output, "WEBVTT")?;
        
        // Write language if available
        if let Some(ref lang) = file.target_lang.as_ref().or(file.source_lang.as_ref()) {
            writeln!(output, "Language: {}", lang)?;
        }
        
        writeln!(output)?; // Blank line after header
        
        for (i, segment) in file.segments.iter().enumerate() {
            // Write cue identifier if present and not just a number
            if let Some(ref id) = segment.id {
                if id.parse::<u32>().is_err() {
                    writeln!(output, "{}", id)?;
                }
            }
            
            // Get timecodes
            let start = segment.properties.get("timecode_start")
                .map(|raw| Self::as_vtt_timecode(raw))
                .unwrap_or_else(|| Self::format_timecode((i as u64) * 5000));
            let end = segment.properties.get("timecode_end")
                .map(|raw| Self::as_vtt_timecode(raw))
                .unwrap_or_else(|| Self::format_timecode((i as u64) * 5000 + 4000));
            
            // Get optional cue settings
            let settings = segment.properties.get("cue_settings")
                .map(|s| format!(" {}", s))
                .unwrap_or_default();
            
            writeln!(output, "{} --> {}{}", start, end, settings)?;
            
            // Write text (target if available, otherwise source)
            let text = if segment.target.is_empty() {
                &segment.source
            } else {
                &segment.target
            };
            
            writeln!(output, "{}", text)?;
            writeln!(output)?; // Blank line between cues
        }

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["vtt"]
    }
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

    // ---- Speaker attribution (voice spans) ----

    const VTT_MIXED_SPEAKERS: &str = r#"WEBVTT

00:00:01.000 --> 00:00:04.000
<v Miyako>Good morning.

00:00:05.000 --> 00:00:08.000
A bare cue with nobody attached.

00:00:09.000 --> 00:00:12.000
<v Roland>And then he said
it was over.

00:00:13.000 --> 00:00:16.000
<i>Only formatting, no voice.</i>
"#;

    #[test]
    fn speaker_mixed_file_yields_some_and_none_in_the_right_places() {
        let parser = VttParser::new();
        let result = parser.parse_bytes(VTT_MIXED_SPEAKERS.as_bytes()).unwrap();

        let speakers: Vec<Option<&str>> = result
            .segments
            .iter()
            .map(|s| s.speaker.as_deref())
            .collect();

        assert_eq!(
            speakers,
            vec![Some("Miyako"), None, Some("Roland"), None],
            "only cues with a well-formed voice span are attributed"
        );
    }

    #[test]
    fn speaker_classed_voice_span_extracts_only_the_name() {
        let vtt = "WEBVTT\n\n\
                   00:00:01.000 --> 00:00:04.000\n\
                   <v.loud Miyako>STOP!\n\n\
                   00:00:05.000 --> 00:00:08.000\n\
                   <v.narrator.loud Miyako>And so it ended.\n";

        let result = VttParser::new().parse_bytes(vtt.as_bytes()).unwrap();
        assert_eq!(result.segments.len(), 2);
        assert_eq!(result.segments[0].speaker.as_deref(), Some("Miyako"));
        assert_eq!(result.segments[1].speaker.as_deref(), Some("Miyako"));
    }

    #[test]
    fn speaker_cjk_name_survives_verbatim() {
        let vtt = "WEBVTT\n\n\
                   00:00:01.000 --> 00:00:04.000\n\
                   <v 宮子>おはようございます。\n\n\
                   00:00:05.000 --> 00:00:08.000\n\
                   <v.loud 神楽坂 明日菜>いってきます！\n";

        let result = VttParser::new().parse_bytes(vtt.as_bytes()).unwrap();
        assert_eq!(result.segments[0].speaker.as_deref(), Some("宮子"));
        // Interior whitespace and original script preserved exactly; only the
        // outer whitespace is trimmed.
        assert_eq!(
            result.segments[1].speaker.as_deref(),
            Some("神楽坂 明日菜")
        );
    }

    #[test]
    fn speaker_annotation_is_trimmed_but_not_otherwise_normalized() {
        assert_eq!(
            VttParser::extract_speaker("<v   Dr. Émile  >Bonjour."),
            Some("Dr. Émile".to_string()),
            "trimmed only: casing, punctuation and accents untouched"
        );
    }

    #[test]
    fn speaker_malformed_tags_yield_none_not_a_partial_string() {
        // Each of these is a tag we must refuse to interpret.
        let malformed = [
            "<v>No annotation at all.",
            "<v >Whitespace annotation only.",
            "<v.loud>Classes but no name.",
            "<vMiyako>No separator, so the tag name is not `v`.",
            "<v Miyako Unterminated, no closing angle bracket.",
            "<V Miyako>WebVTT tag names are case-sensitive.",
            "<v.Miyako>A class is not an annotation.",
        ];

        for text in malformed {
            assert_eq!(
                VttParser::extract_speaker(text),
                None,
                "malformed voice span must yield None: {text}"
            );
        }
    }

    #[test]
    fn speaker_ambiguous_cues_yield_none() {
        // Two speakers in one cue: which one owns the segment is a guess.
        assert_eq!(
            VttParser::extract_speaker("<v Miyako>Hello.\n<v Roland>Hello back."),
            None
        );
        // A voice span that does not open the cue leaves text unattributed.
        assert_eq!(
            VttParser::extract_speaker("Narration first. <v Miyako>Then me."),
            None
        );
        // The same speaker twice is not ambiguous.
        assert_eq!(
            VttParser::extract_speaker("<v Miyako>Hello.</v>\n<v Miyako>Still me."),
            Some("Miyako".to_string())
        );
        // A closing tag on its own is not a voice span.
        assert_eq!(VttParser::extract_speaker("</v>Orphan close."), None);
    }

    #[test]
    fn speaker_extraction_does_not_touch_cue_text() {
        // WebVTT cue text is stored verbatim by this parser. Extraction is
        // observational: `source` must be exactly what it was before B7.
        let parser = VttParser::new();
        let result = parser.parse_bytes(VTT_MIXED_SPEAKERS.as_bytes()).unwrap();

        assert_eq!(result.segments[0].source, "<v Miyako>Good morning.");
        assert_eq!(
            result.segments[1].source,
            "A bare cue with nobody attached."
        );
        assert_eq!(
            result.segments[2].source,
            "<v Roland>And then he said\nit was over."
        );
        assert_eq!(
            result.segments[3].source,
            "<i>Only formatting, no voice.</i>"
        );
    }
}
