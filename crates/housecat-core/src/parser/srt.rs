//! SRT (SubRip) subtitle parser

use std::path::Path;
use std::fs::File;
use std::io::Write;

use regex::Regex;

use crate::models::FileFormat;
use super::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserResult};

/// SRT parser
pub struct SrtParser;

impl SrtParser {
    pub fn new() -> Self {
        Self
    }

    fn parse_timecode(s: &str) -> Option<u64> {
        // Format: HH:MM:SS,mmm
        let re = Regex::new(r"(\d{2}):(\d{2}):(\d{2}),(\d{3})").ok()?;
        let caps = re.captures(s)?;
        
        let hours: u64 = caps.get(1)?.as_str().parse().ok()?;
        let minutes: u64 = caps.get(2)?.as_str().parse().ok()?;
        let seconds: u64 = caps.get(3)?.as_str().parse().ok()?;
        let millis: u64 = caps.get(4)?.as_str().parse().ok()?;
        
        Some(hours * 3600000 + minutes * 60000 + seconds * 1000 + millis)
    }

    fn format_timecode(ms: u64) -> String {
        let hours = ms / 3600000;
        let minutes = (ms % 3600000) / 60000;
        let seconds = (ms % 60000) / 1000;
        let millis = ms % 1000;

        format!("{:02}:{:02}:{:02},{:03}", hours, minutes, seconds, millis)
    }

    /// A stored timecode, spelled the SRT way.
    ///
    /// Segment properties survive the database round trip now, so a segment
    /// that came from a WebVTT file carries `00:00:01.000` — the same instant,
    /// written with WebVTT's millisecond separator. Exporting it as SRT must
    /// not put that spelling in a file no SRT reader accepts. Only the
    /// separator is touched; the value is otherwise passed through verbatim.
    fn as_srt_timecode(raw: &str) -> String {
        raw.replace('.', ",")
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
        let content = String::from_utf8_lossy(data);
        let mut segments = Vec::new();
        
        // Split by blank lines (subtitle blocks)
        let blocks: Vec<&str> = content.split("\n\n").collect();
        
        let timecode_re = Regex::new(r"(\d{2}:\d{2}:\d{2},\d{3})\s*-->\s*(\d{2}:\d{2}:\d{2},\d{3})").unwrap();
        
        for block in blocks {
            let lines: Vec<&str> = block.lines().collect();
            if lines.len() < 3 {
                continue;
            }
            
            // First line is index
            let index = lines[0].trim();
            if index.parse::<u32>().is_err() {
                continue;
            }
            
            // Second line is timecode
            let timecode_line = lines[1];
            let timecodes = if let Some(caps) = timecode_re.captures(timecode_line) {
                Some((
                    caps.get(1).unwrap().as_str().to_string(),
                    caps.get(2).unwrap().as_str().to_string(),
                ))
            } else {
                None
            };
            
            // Rest is subtitle text
            let text = lines[2..].join("\n");
            
            if text.trim().is_empty() {
                continue;
            }
            
            let mut properties = std::collections::HashMap::new();
            if let Some((start, end)) = timecodes {
                properties.insert("timecode_start".to_string(), start);
                properties.insert("timecode_end".to_string(), end);
            }
            
            segments.push(ParsedSegment {
                speaker: None,
                id: Some(index.to_string()),
                source: text,
                target: String::new(),
                state: None,
                notes: Vec::new(),
                context: None,
                max_length: None,
                properties,
            });
        }

        Ok(ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Srt,
            metadata: FileMetadata::default(),
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        let mut output = File::create(path)?;
        
        for (i, segment) in file.segments.iter().enumerate() {
            let index = segment.id.as_ref()
                .and_then(|id| id.parse::<u32>().ok())
                .unwrap_or((i + 1) as u32);
            
            let start = segment.properties.get("timecode_start")
                .map(|raw| Self::as_srt_timecode(raw))
                .unwrap_or_else(|| Self::format_timecode((i as u64) * 5000));
            let end = segment.properties.get("timecode_end")
                .map(|raw| Self::as_srt_timecode(raw))
                .unwrap_or_else(|| Self::format_timecode((i as u64) * 5000 + 4000));
            
            let text = if segment.target.is_empty() {
                &segment.source
            } else {
                &segment.target
            };
            
            writeln!(output, "{}", index)?;
            writeln!(output, "{} --> {}", start, end)?;
            writeln!(output, "{}", text)?;
            writeln!(output)?;
        }

        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["srt"]
    }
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
}
