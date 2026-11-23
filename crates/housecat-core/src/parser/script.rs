//! Generic visual-novel / game-script parser
//!
//! Handles the three line conventions that dominate hand-authored game scripts:
//!
//! | Convention | Example |
//! |---|---|
//! | [`ScriptConvention::Colon`]   | `ミヤコ: おはよう` / `Miyako: Good morning` |
//! | [`ScriptConvention::Bracket`] | `【ミヤコ】おはよう` |
//! | [`ScriptConvention::Corner`]  | `ミヤコ「おはよう」` |
//!
//! Two rules govern everything here.
//!
//! **A file has one convention.** It is either configured, or sniffed from the
//! whole file and reported in [`META_CONVENTION`]. If a file carries markers
//! from more than one convention, the file is `mixed`: nothing is guessed
//! per-line and *every* segment gets `speaker: None`. Ambiguity resolves to
//! absence, always.
//!
//! **Extraction is non-destructive.** `source` is the spoken line with the
//! speaker marker stripped, and the stripped text is retained verbatim in
//! `properties` (`script_prefix` / `script_suffix`), so `write_file`
//! reconstructs the original file byte for byte.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use once_cell::sync::Lazy;
use regex::Regex;

use crate::models::FileFormat;

use super::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserResult};

/// Text stripped from the head of the line (indentation + speaker marker)
pub const PROP_PREFIX: &str = "script_prefix";
/// Text stripped from the tail of the line (closing bracket + trailing space)
pub const PROP_SUFFIX: &str = "script_suffix";
/// This line's terminator (empty when the file does not end with a newline)
pub const PROP_EOL: &str = "script_eol";
/// Raw text skipped immediately before this line (blank lines), terminators included
pub const PROP_LEAD: &str = "script_lead";
/// 0-based line index within the file
pub const PROP_LINE: &str = "script_line";

/// The convention this file was parsed under: `colon`, `bracket`, `corner`,
/// `none` (no markers found) or `mixed` (more than one convention present —
/// no speakers were extracted)
pub const META_CONVENTION: &str = "script_convention";
/// `sniffed` or `configured`
pub const META_CONVENTION_SOURCE: &str = "script_convention_source";
/// Dominant line terminator
pub const META_EOL: &str = "script_eol";
/// `1` when the file started with a UTF-8 BOM
pub const META_BOM: &str = "script_bom";
/// Trailing blank lines after the last content line
pub const META_TAIL: &str = "script_tail";

/// A speaker-marker convention
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptConvention {
    /// `Name: text` (ASCII colon, at least one following space) or
    /// `Name：text` (fullwidth colon, spaces optional)
    Colon,
    /// `【Name】text`
    Bracket,
    /// `Name「text」`
    Corner,
}

impl ScriptConvention {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Colon => "colon",
            Self::Bracket => "bracket",
            Self::Corner => "corner",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s {
            "colon" => Some(Self::Colon),
            "bracket" => Some(Self::Bracket),
            "corner" => Some(Self::Corner),
            _ => None,
        }
    }

    const ALL: [ScriptConvention; 3] = [Self::Colon, Self::Bracket, Self::Corner];
}

/// What the parser concluded about a file
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConventionVerdict {
    /// Exactly one convention is present
    Single(ScriptConvention),
    /// No speaker markers at all — plain narration
    None,
    /// More than one convention present: no speaker is extracted anywhere
    Mixed,
}

impl ConventionVerdict {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Single(c) => c.as_str(),
            Self::None => "none",
            Self::Mixed => "mixed",
        }
    }

    fn convention(&self) -> Option<ScriptConvention> {
        match self {
            Self::Single(c) => Some(*c),
            _ => None,
        }
    }
}

/// Script parser configuration
#[derive(Debug, Clone, Default)]
pub struct ScriptParserConfig {
    /// Force a convention instead of sniffing. This is the escape hatch for a
    /// file the sniffer reports as `mixed`.
    pub convention: Option<ScriptConvention>,
}

// A speaker name: no whitespace at either end, no marker characters inside,
// and short enough to plausibly be a name rather than a sentence.
const NAME: &str = r"[^\s:：「」【】](?:[^:：「」【】]{0,30}[^\s:：「」【】])?";

static COLON_RE: Lazy<Regex> = Lazy::new(|| {
    // The ASCII colon demands a following space, which keeps "12:30" and
    // "http://host" from masquerading as speakers. The fullwidth colon, which
    // only occurs in prose scripts, does not.
    Regex::new(&format!(
        r"^(?P<indent>[ \t]*)(?P<name>{NAME})(?P<sep>[ \t]*(?::[ \t]+|：[ \t]*))(?P<text>.*)$"
    ))
    .expect("colon convention regex")
});

static BRACKET_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(?P<indent>[ \t]*)【(?P<name>[^】]+)】(?P<text>.*)$")
        .expect("bracket convention regex")
});

static CORNER_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&format!(
        r"^(?P<indent>[ \t]*)(?P<name>{NAME})(?P<gap>[ \t]*)「(?P<text>.*)」(?P<trail>[ \t]*)$"
    ))
    .expect("corner convention regex")
});

/// A line split into the pieces write-back needs
#[derive(Debug, Clone)]
struct SplitLine {
    prefix: String,
    text: String,
    suffix: String,
    speaker: Option<String>,
}

/// Generic game-script parser
#[derive(Debug, Clone, Default)]
pub struct ScriptParser {
    config: ScriptParserConfig,
}

impl ScriptParser {
    pub fn new() -> Self {
        Self::with_config(ScriptParserConfig::default())
    }

    pub fn with_config(config: ScriptParserConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &ScriptParserConfig {
        &self.config
    }

    /// Does this line carry a marker of the given convention?
    fn marker_of(line: &str, convention: ScriptConvention) -> Option<SplitLine> {
        match convention {
            ScriptConvention::Colon => {
                let caps = COLON_RE.captures(line)?;
                let indent = &caps["indent"];
                let name = &caps["name"];
                let sep = &caps["sep"];
                let rest = &caps["text"];
                // A URL is not a speaker.
                if rest.starts_with("//") {
                    return None;
                }
                let (text, suffix) = split_trailing_space(rest);
                Some(SplitLine {
                    prefix: format!("{}{}{}", indent, name, sep),
                    text,
                    suffix,
                    speaker: Some(name.trim().to_string()),
                })
            }
            ScriptConvention::Bracket => {
                let caps = BRACKET_RE.captures(line)?;
                let indent = &caps["indent"];
                let name = &caps["name"];
                let rest = &caps["text"];
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return None;
                }
                let (text, suffix) = split_trailing_space(rest);
                Some(SplitLine {
                    prefix: format!("{}【{}】", indent, name),
                    text,
                    suffix,
                    speaker: Some(trimmed.to_string()),
                })
            }
            ScriptConvention::Corner => {
                let caps = CORNER_RE.captures(line)?;
                let indent = &caps["indent"];
                let name = &caps["name"];
                let gap = &caps["gap"];
                let text = &caps["text"];
                let trailing = &caps["trail"];
                Some(SplitLine {
                    prefix: format!("{}{}{}「", indent, name, gap),
                    text: text.to_string(),
                    suffix: format!("」{}", trailing),
                    speaker: Some(name.trim().to_string()),
                })
            }
        }
    }

    /// A line with no marker: indentation and trailing whitespace are stripped
    /// into prefix/suffix so write-back stays byte-exact.
    fn plain(line: &str) -> SplitLine {
        let trimmed_start = line.trim_start_matches([' ', '\t']);
        let indent_len = line.len() - trimmed_start.len();
        let (text, suffix) = split_trailing_space(trimmed_start);
        SplitLine {
            prefix: line[..indent_len].to_string(),
            text,
            suffix,
            speaker: None,
        }
    }

    /// Sniff which convention a file uses. More than one present is `Mixed`,
    /// never a majority vote.
    pub fn sniff(content: &str) -> ConventionVerdict {
        let mut present: Vec<ScriptConvention> = Vec::new();

        for (line, _) in split_lines(content) {
            if line.trim().is_empty() {
                continue;
            }
            for convention in ScriptConvention::ALL {
                if present.contains(&convention) {
                    continue;
                }
                if Self::marker_of(line, convention).is_some() {
                    present.push(convention);
                }
            }
            if present.len() > 1 {
                return ConventionVerdict::Mixed;
            }
        }

        match present.first() {
            Some(c) => ConventionVerdict::Single(*c),
            None => ConventionVerdict::None,
        }
    }

    /// Render a `ParsedFile` back to script text
    pub fn render(&self, file: &ParsedFile) -> String {
        let default_eol = file
            .metadata
            .properties
            .get(META_EOL)
            .cloned()
            .unwrap_or_else(|| "\n".to_string());

        let mut out = String::new();

        if file.metadata.properties.get(META_BOM).map(String::as_str) == Some("1") {
            out.push('\u{feff}');
        }

        for segment in &file.segments {
            if let Some(lead) = segment.properties.get(PROP_LEAD) {
                out.push_str(lead);
            }
            if let Some(prefix) = segment.properties.get(PROP_PREFIX) {
                out.push_str(prefix);
            }

            // Monolingual format: the file holds the translated line once it
            // exists — a deliberately blanked one included — and the original
            // until then.
            out.push_str(segment.export_text());

            if let Some(suffix) = segment.properties.get(PROP_SUFFIX) {
                out.push_str(suffix);
            }
            match segment.properties.get(PROP_EOL) {
                Some(eol) => out.push_str(eol),
                None => out.push_str(&default_eol),
            }
        }

        if let Some(tail) = file.metadata.properties.get(META_TAIL) {
            out.push_str(tail);
        }

        out
    }
}

impl BilingualParser for ScriptParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let raw = String::from_utf8_lossy(data);
        let had_bom = raw.starts_with('\u{feff}');
        let content = if had_bom { &raw[3..] } else { raw.as_ref() };

        let (verdict, source_label) = match self.config.convention {
            Some(c) => (ConventionVerdict::Single(c), "configured"),
            None => (Self::sniff(content), "sniffed"),
        };
        let convention = verdict.convention();

        let lines = split_lines(content);
        let dominant_eol = lines
            .iter()
            .find(|(_, eol)| !eol.is_empty())
            .map(|(_, eol)| eol.to_string())
            .unwrap_or_else(|| "\n".to_string());

        let mut metadata = FileMetadata::default();
        metadata
            .properties
            .insert(META_CONVENTION.to_string(), verdict.as_str().to_string());
        metadata.properties.insert(
            META_CONVENTION_SOURCE.to_string(),
            source_label.to_string(),
        );
        metadata
            .properties
            .insert(META_EOL.to_string(), dominant_eol);
        if had_bom {
            metadata
                .properties
                .insert(META_BOM.to_string(), "1".to_string());
        }

        let mut segments: Vec<ParsedSegment> = Vec::new();
        let mut pending_lead = String::new();

        for (index, (line, eol)) in lines.iter().enumerate() {
            if line.trim().is_empty() {
                pending_lead.push_str(line);
                pending_lead.push_str(eol);
                continue;
            }

            let split = convention
                .and_then(|c| Self::marker_of(line, c))
                .unwrap_or_else(|| Self::plain(line));

            let mut properties: HashMap<String, String> = HashMap::new();
            if !split.prefix.is_empty() {
                properties.insert(PROP_PREFIX.to_string(), split.prefix.clone());
            }
            if !split.suffix.is_empty() {
                properties.insert(PROP_SUFFIX.to_string(), split.suffix.clone());
            }
            properties.insert(PROP_EOL.to_string(), eol.to_string());
            properties.insert(PROP_LINE.to_string(), index.to_string());
            if !pending_lead.is_empty() {
                properties.insert(PROP_LEAD.to_string(), std::mem::take(&mut pending_lead));
            }

            segments.push(ParsedSegment {
                id: None,
                source: split.text,
                target: String::new(),
                target_present: false,
                state: None,
                notes: Vec::new(),
                context: None,
                max_length: None,
                speaker: split.speaker,
                properties,
            });
        }

        if !pending_lead.is_empty() {
            metadata
                .properties
                .insert(META_TAIL.to_string(), pending_lead);
        }

        Ok(ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Txt,
            metadata,
        })
    }

    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()> {
        let rendered = self.render(file);
        let mut output = File::create(path)?;
        output.write_all(rendered.as_bytes())?;
        Ok(())
    }

    fn extensions(&self) -> &[&str] {
        &["txt", "ks", "script"]
    }
}

/// Split content into `(line, terminator)` pairs. The final terminator is
/// empty when the file does not end with a newline.
fn split_lines(content: &str) -> Vec<(&str, &str)> {
    let mut lines = Vec::new();
    let bytes = content.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'\n' {
            lines.push((&content[start..i], &content[i..i + 1]));
            i += 1;
            start = i;
        } else if bytes[i] == b'\r' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                lines.push((&content[start..i], &content[i..i + 2]));
                i += 2;
            } else {
                lines.push((&content[start..i], &content[i..i + 1]));
                i += 1;
            }
            start = i;
        } else {
            i += 1;
        }
    }

    if start < bytes.len() {
        lines.push((&content[start..], ""));
    }

    lines
}

/// Split trailing spaces and tabs off a line body
fn split_trailing_space(s: &str) -> (String, String) {
    let trimmed = s.trim_end_matches([' ', '\t']);
    (trimmed.to_string(), s[trimmed.len()..].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const COLON_SCRIPT: &str = "\
ミヤコ: おはよう、お兄ちゃん。\n\
\n\
静かな朝だった。\n\
Miyako: Good morning.\n\
???: だれ……？\n";

    const BRACKET_SCRIPT: &str = "\
【ミヤコ】おはよう、お兄ちゃん。\r\n\
静かな朝だった。\r\n\
【???】だれ……？\r\n";

    const CORNER_SCRIPT: &str = "\
ミヤコ「おはよう、お兄ちゃん。」\n\
静かな朝だった。\n\
ミヤコ「「引用」も入るよ」\n\
「話者のいない台詞」\n";

    fn speakers(file: &ParsedFile) -> Vec<Option<&str>> {
        file.segments.iter().map(|s| s.speaker.as_deref()).collect()
    }

    #[test]
    fn sniffs_colon_convention() {
        let parsed = ScriptParser::new()
            .parse_bytes(COLON_SCRIPT.as_bytes())
            .unwrap();

        assert_eq!(
            parsed.metadata.properties.get(META_CONVENTION).unwrap(),
            "colon"
        );
        assert_eq!(
            parsed
                .metadata
                .properties
                .get(META_CONVENTION_SOURCE)
                .unwrap(),
            "sniffed"
        );
        assert_eq!(
            speakers(&parsed),
            vec![Some("ミヤコ"), None, Some("Miyako"), Some("???")]
        );
        assert_eq!(parsed.segments[0].source, "おはよう、お兄ちゃん。");
        assert_eq!(parsed.segments[1].source, "静かな朝だった。");
    }

    #[test]
    fn sniffs_bracket_convention() {
        let parsed = ScriptParser::new()
            .parse_bytes(BRACKET_SCRIPT.as_bytes())
            .unwrap();

        assert_eq!(
            parsed.metadata.properties.get(META_CONVENTION).unwrap(),
            "bracket"
        );
        assert_eq!(speakers(&parsed), vec![Some("ミヤコ"), None, Some("???")]);
        assert_eq!(parsed.segments[0].source, "おはよう、お兄ちゃん。");
    }

    #[test]
    fn sniffs_corner_convention() {
        let parsed = ScriptParser::new()
            .parse_bytes(CORNER_SCRIPT.as_bytes())
            .unwrap();

        assert_eq!(
            parsed.metadata.properties.get(META_CONVENTION).unwrap(),
            "corner"
        );
        assert_eq!(
            speakers(&parsed),
            vec![Some("ミヤコ"), None, Some("ミヤコ"), None]
        );
        // Nested corner brackets stay inside the source
        assert_eq!(parsed.segments[2].source, "「引用」も入るよ");
        // A quoted line with no name is not a speaker line
        assert_eq!(parsed.segments[3].source, "「話者のいない台詞」");
    }

    #[test]
    fn mixed_conventions_yield_no_speaker_anywhere() {
        let mixed = "ミヤコ: おはよう。\n【ユキ】おはよう。\n";
        let parsed = ScriptParser::new().parse_bytes(mixed.as_bytes()).unwrap();

        assert_eq!(
            parsed.metadata.properties.get(META_CONVENTION).unwrap(),
            "mixed"
        );
        assert_eq!(speakers(&parsed), vec![None, None]);
        // Non-destructive even when nothing is attributed
        assert_eq!(parsed.segments[0].source, "ミヤコ: おはよう。");
        assert_eq!(ScriptParser::new().render(&parsed), mixed);
    }

    #[test]
    fn a_mixed_file_can_be_rescued_by_configuring_the_convention() {
        let mixed = "ミヤコ: おはよう。\n【ユキ】おはよう。\n";
        let parser = ScriptParser::with_config(ScriptParserConfig {
            convention: Some(ScriptConvention::Colon),
        });
        let parsed = parser.parse_bytes(mixed.as_bytes()).unwrap();

        assert_eq!(
            parsed.metadata.properties.get(META_CONVENTION).unwrap(),
            "colon"
        );
        assert_eq!(
            parsed
                .metadata
                .properties
                .get(META_CONVENTION_SOURCE)
                .unwrap(),
            "configured"
        );
        assert_eq!(speakers(&parsed), vec![Some("ミヤコ"), None]);
        assert_eq!(parser.render(&parsed), mixed);
    }

    #[test]
    fn plain_prose_has_no_convention_and_no_speakers() {
        let prose = "It was a quiet morning.\nThe train left at 12:30 sharp.\n";
        let parsed = ScriptParser::new().parse_bytes(prose.as_bytes()).unwrap();

        assert_eq!(
            parsed.metadata.properties.get(META_CONVENTION).unwrap(),
            "none"
        );
        assert_eq!(speakers(&parsed), vec![None, None]);
        assert_eq!(parsed.segments[1].source, "The train left at 12:30 sharp.");
    }

    #[test]
    fn urls_are_not_speakers() {
        let text = "See https://example.com/docs for details.\n";
        let parsed = ScriptParser::new().parse_bytes(text.as_bytes()).unwrap();
        assert_eq!(
            parsed.metadata.properties.get(META_CONVENTION).unwrap(),
            "none"
        );
        assert_eq!(speakers(&parsed), vec![None]);
    }

    #[test]
    fn speaker_is_recorded_raw_with_original_casing() {
        let text = "  miYAKo  :   hello there  \n";
        let parsed = ScriptParser::new().parse_bytes(text.as_bytes()).unwrap();
        assert_eq!(parsed.segments[0].speaker.as_deref(), Some("miYAKo"));
        assert_eq!(parsed.segments[0].source, "hello there");
        assert_eq!(ScriptParser::new().render(&parsed), text);
    }

    #[test]
    fn round_trip_is_byte_identical_for_every_convention() {
        for (name, sample) in [
            ("colon", COLON_SCRIPT),
            ("bracket", BRACKET_SCRIPT),
            ("corner", CORNER_SCRIPT),
        ] {
            let parser = ScriptParser::new();
            let parsed = parser.parse_bytes(sample.as_bytes()).unwrap();
            assert_eq!(parser.render(&parsed), sample, "{} round-trip", name);
        }
    }

    #[test]
    fn round_trip_preserves_bom_crlf_indentation_and_trailing_blanks() {
        // concat! rather than a line-continued literal: `\<newline>` in a Rust
        // string also eats the next line's indentation, which is exactly what
        // this test is about.
        let sample = concat!(
            "\u{feff}\r\n",
            "    【ミヤコ】おはよう。  \r\n",
            "\r\n",
            "\t静かな朝。\r\n",
            "\r\n\r\n"
        );
        let parser = ScriptParser::new();
        let parsed = parser.parse_bytes(sample.as_bytes()).unwrap();

        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].speaker.as_deref(), Some("ミヤコ"));
        assert_eq!(parsed.segments[0].source, "おはよう。");
        assert_eq!(parsed.segments[1].source, "静かな朝。");
        assert_eq!(parser.render(&parsed), sample);
    }

    #[test]
    fn round_trip_without_trailing_newline() {
        let sample = "ミヤコ「おはよう」\nユキ「おはよう」";
        let parser = ScriptParser::new();
        let parsed = parser.parse_bytes(sample.as_bytes()).unwrap();
        assert_eq!(parser.render(&parsed), sample);
    }

    #[test]
    fn translated_lines_replace_the_source_in_place() {
        let parser = ScriptParser::new();
        let mut parsed = parser.parse_bytes(CORNER_SCRIPT.as_bytes()).unwrap();
        parsed.segments[0].target = "Morning, big brother.".to_string();
        parsed.segments[0].target_present = true;

        let rendered = parser.render(&parsed);
        assert!(rendered.starts_with("ミヤコ「Morning, big brother.」\n"));

        let reparsed = parser.parse_bytes(rendered.as_bytes()).unwrap();
        assert_eq!(reparsed.segments[0].speaker.as_deref(), Some("ミヤコ"));
        assert_eq!(reparsed.segments[0].source, "Morning, big brother.");
    }

    #[test]
    fn write_file_round_trips_through_disk() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("scene.txt");

        let parser = ScriptParser::new();
        let parsed = parser.parse_bytes(COLON_SCRIPT.as_bytes()).unwrap();
        parser.write_file(&path, &parsed).unwrap();

        let written = std::fs::read_to_string(&path).unwrap();
        assert_eq!(written, COLON_SCRIPT);
    }

    #[test]
    fn a_sentence_with_a_colon_is_not_mistaken_for_a_long_name() {
        // Over the 32-char name cap: not a speaker
        let text = "He turned to her and said the following thing: nothing at all.\n";
        let parsed = ScriptParser::new().parse_bytes(text.as_bytes()).unwrap();
        assert_eq!(speakers(&parsed), vec![None]);
    }
}
