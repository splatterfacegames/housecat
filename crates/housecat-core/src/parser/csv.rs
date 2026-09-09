//! CSV / TSV parser
//!
//! The dominant real-world game-script deliverable is a sheet like
//! `ID, Speaker, JP, EN`, so this parser is column-mapped rather than
//! convention-sniffing, and it is built for byte-exact write-back:
//! every field of every record is retained verbatim in
//! `ParsedSegment::properties`, along with which fields were quoted, so
//! `write_file` can reproduce the file it parsed byte for byte.
//!
//! Speaker attribution follows the milestone contract: the speaker column is
//! **configured, never guessed**. Its value is recorded raw (trimmed only),
//! with no normalization and no alias resolution.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use crate::models::FileFormat;

use super::{BilingualParser, FileMetadata, ParsedFile, ParsedSegment, ParserResult};

/// Property key prefix for a verbatim copy of record field `i`.
pub const PROP_FIELD_PREFIX: &str = "csv_field_";
/// Property key holding the per-field "was quoted" mask, e.g. `0,1,1,0`.
pub const PROP_QUOTED_MASK: &str = "csv_quoted";
/// Property key holding this record's line terminator (may be empty at EOF).
pub const PROP_EOL: &str = "csv_eol";
/// Property key holding raw text skipped immediately before this record
/// (blank lines), terminators included.
pub const PROP_LEAD: &str = "csv_lead";
/// Property key holding the 0-based index of the record within the file.
pub const PROP_ROW: &str = "csv_row";

/// Metadata keys describing the shape of the parsed file, so a bare
/// `CsvParser::new()` can write it back with the right dialect.
pub const META_DELIMITER: &str = "csv_delimiter";
pub const META_QUOTE: &str = "csv_quote";
pub const META_EOL: &str = "csv_eol";
pub const META_BOM: &str = "csv_bom";
pub const META_HEADER: &str = "csv_header";
pub const META_HEADER_EOL: &str = "csv_header_eol";
pub const META_TAIL: &str = "csv_tail";
/// The column map the file was parsed with, e.g. `source=2,target=3,speaker=1`.
/// Recorded so a bare `CsvParser::new()` — which is what
/// `write_file_by_format` builds — writes back into the columns the file
/// actually came from instead of clobbering columns 0 and 1.
pub const META_COLUMNS: &str = "csv_columns";
/// `1` when the file's first record is a header row
pub const META_HAS_HEADER: &str = "csv_has_header";

/// CSV parser configuration
#[derive(Debug, Clone)]
pub struct CsvParserConfig {
    /// Column index for source text (0-based)
    pub source_column: usize,
    /// Column index for target text (0-based), None if there is no target column
    pub target_column: Option<usize>,
    /// Column index for a stable row ID (0-based)
    pub id_column: Option<usize>,
    /// Column index for the speaker / character name (0-based).
    ///
    /// Explicit opt-in: the parser never sniffs which column holds a speaker.
    /// When set, the cell's value is recorded raw — original script, original
    /// casing, trimmed only — as `ParsedSegment::speaker`. An empty cell is
    /// `None`, never a guess.
    pub speaker_column: Option<usize>,
    /// Column index for context/comment (0-based)
    pub context_column: Option<usize>,
    /// Column index for a max-length constraint (0-based)
    pub max_length_column: Option<usize>,
    /// Field delimiter
    pub delimiter: char,
    /// Quote character
    pub quote_char: char,
    /// Whether the first record is a header row
    pub has_header: bool,
}

impl Default for CsvParserConfig {
    fn default() -> Self {
        Self {
            source_column: 0,
            target_column: Some(1),
            id_column: None,
            speaker_column: None,
            context_column: None,
            max_length_column: None,
            delimiter: ',',
            quote_char: '"',
            has_header: true,
        }
    }
}

impl CsvParserConfig {
    /// `ID, Speaker, Source, Target` — the common game-script sheet.
    pub fn game_script() -> Self {
        Self {
            id_column: Some(0),
            speaker_column: Some(1),
            source_column: 2,
            target_column: Some(3),
            ..Default::default()
        }
    }

    /// Tab-separated variant of this configuration
    pub fn tab_separated(mut self) -> Self {
        self.delimiter = '\t';
        self
    }
}

/// One physical record, retained with enough detail to rebuild it byte for byte
#[derive(Debug, Clone)]
struct CsvRecord {
    fields: Vec<String>,
    quoted: Vec<bool>,
    /// Line terminator that followed this record ("" at end of file)
    eol: String,
    /// Raw text of the record, terminator excluded
    raw: String,
}

impl CsvRecord {
    fn is_blank(&self) -> bool {
        self.raw.trim().is_empty()
    }
}

/// CSV / TSV file parser
#[derive(Debug, Clone)]
pub struct CsvParser {
    config: CsvParserConfig,
}

impl CsvParser {
    pub fn new() -> Self {
        Self::with_config(CsvParserConfig::default())
    }

    pub fn with_config(config: CsvParserConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &CsvParserConfig {
        &self.config
    }

    /// Split content into records. Handles quoted fields containing the
    /// delimiter, the quote character (doubled), and embedded newlines.
    fn read_records(&self, content: &str) -> Vec<CsvRecord> {
        let delimiter = self.config.delimiter;
        let quote = self.config.quote_char;

        let mut records = Vec::new();
        let mut chars = content.chars().peekable();

        while chars.peek().is_some() {
            let mut fields: Vec<String> = Vec::new();
            let mut quoted: Vec<bool> = Vec::new();
            let mut raw = String::new();

            loop {
                let mut field = String::new();
                let mut is_quoted = false;

                if chars.peek() == Some(&quote) {
                    is_quoted = true;
                    raw.push(quote);
                    chars.next();

                    loop {
                        match chars.next() {
                            None => break,
                            Some(c) if c == quote => {
                                raw.push(c);
                                if chars.peek() == Some(&quote) {
                                    // Doubled quote: one literal quote
                                    field.push(quote);
                                    raw.push(quote);
                                    chars.next();
                                } else {
                                    // Closing quote
                                    break;
                                }
                            }
                            Some(c) => {
                                field.push(c);
                                raw.push(c);
                            }
                        }
                    }
                }

                // Unquoted remainder (also covers text after a closing quote)
                loop {
                    match chars.peek() {
                        None => break,
                        Some(&c) if c == delimiter => break,
                        Some(&'\n') | Some(&'\r') => break,
                        Some(&c) => {
                            field.push(c);
                            raw.push(c);
                            chars.next();
                        }
                    }
                }

                fields.push(field);
                quoted.push(is_quoted);

                match chars.peek() {
                    Some(&c) if c == delimiter => {
                        raw.push(c);
                        chars.next();
                    }
                    _ => break,
                }
            }

            let mut eol = String::new();
            match chars.peek() {
                Some(&'\r') => {
                    chars.next();
                    eol.push('\r');
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                        eol.push('\n');
                    }
                }
                Some(&'\n') => {
                    chars.next();
                    eol.push('\n');
                }
                _ => {}
            }

            records.push(CsvRecord {
                fields,
                quoted,
                eol,
                raw,
            });
        }

        records
    }

    fn field<'a>(fields: &'a [String], index: usize) -> &'a str {
        fields.get(index).map(String::as_str).unwrap_or("")
    }

    fn non_empty(value: &str) -> Option<String> {
        if value.is_empty() {
            None
        } else {
            Some(value.to_string())
        }
    }

    /// Escape a field for output. `force_quote` reproduces quoting that was
    /// present in the source file even where it is not strictly required.
    fn escape_field(&self, field: &str, force_quote: bool) -> String {
        let quote = self.config.quote_char;
        let needs_quoting = force_quote
            || field.contains(self.config.delimiter)
            || field.contains(quote)
            || field.contains('\n')
            || field.contains('\r');

        if needs_quoting {
            let escaped = field.replace(quote, &format!("{}{}", quote, quote));
            format!("{}{}{}", quote, escaped, quote)
        } else {
            field.to_string()
        }
    }

    /// Default column header name for a synthesized header row
    fn synthetic_header_name(&self, index: usize) -> String {
        if index == self.config.source_column {
            "source".to_string()
        } else if Some(index) == self.config.target_column {
            "target".to_string()
        } else if Some(index) == self.config.id_column {
            "id".to_string()
        } else if Some(index) == self.config.speaker_column {
            "speaker".to_string()
        } else if Some(index) == self.config.context_column {
            "context".to_string()
        } else if Some(index) == self.config.max_length_column {
            "max_length".to_string()
        } else {
            format!("column_{}", index + 1)
        }
    }

    /// Rebuild the field vector for a segment, preferring the verbatim fields
    /// captured at parse time and falling back to the configured column map
    /// for segments that never came from a CSV (e.g. a database export).
    fn fields_for(&self, segment: &ParsedSegment) -> (Vec<String>, Vec<bool>) {
        let mut fields: Vec<String> = Vec::new();
        let mut quoted: Vec<bool> = Vec::new();

        // Verbatim fields, if this segment was parsed from a CSV
        let mut index = 0usize;
        while let Some(value) = segment.properties.get(&format!("{}{}", PROP_FIELD_PREFIX, index)) {
            fields.push(value.clone());
            index += 1;
        }

        let from_file = !fields.is_empty();

        if from_file {
            if let Some(mask) = segment.properties.get(PROP_QUOTED_MASK) {
                quoted = mask.split(',').map(|c| c == "1").collect();
            }
        } else {
            // Synthesize from the column map
            let mut width = self.config.source_column + 1;
            for column in [
                self.config.target_column,
                self.config.id_column,
                self.config.speaker_column,
                self.config.context_column,
                self.config.max_length_column,
            ]
            .into_iter()
            .flatten()
            {
                width = width.max(column + 1);
            }
            fields = vec![String::new(); width];

            if let Some(column) = self.config.id_column {
                fields[column] = segment.id.clone().unwrap_or_default();
            }
            if let Some(column) = self.config.speaker_column {
                fields[column] = segment.speaker.clone().unwrap_or_default();
            }
            if let Some(column) = self.config.context_column {
                fields[column] = segment.context.clone().unwrap_or_default();
            }
            if let Some(column) = self.config.max_length_column {
                fields[column] = segment
                    .max_length
                    .map(|v| v.to_string())
                    .unwrap_or_default();
            }
        }

        while fields.len() <= self.config.source_column {
            fields.push(String::new());
        }
        fields[self.config.source_column] = segment.source.clone();

        if let Some(column) = self.config.target_column {
            while fields.len() <= column {
                fields.push(String::new());
            }
            fields[column] = segment.target.clone();
        }

        quoted.resize(fields.len(), false);
        (fields, quoted)
    }

    /// Serialize the column map for [`META_COLUMNS`]
    fn columns_property(&self) -> String {
        let mut parts = vec![format!("source={}", self.config.source_column)];
        for (name, column) in [
            ("target", self.config.target_column),
            ("id", self.config.id_column),
            ("speaker", self.config.speaker_column),
            ("context", self.config.context_column),
            ("max_length", self.config.max_length_column),
        ] {
            if let Some(column) = column {
                parts.push(format!("{}={}", name, column));
            }
        }
        parts.join(",")
    }

    /// The configuration to write with: whatever was recorded at parse time,
    /// falling back to this parser's own configuration.
    fn effective_config(&self, metadata: &FileMetadata) -> CsvParserConfig {
        let mut config = self.config.clone();

        if let Some(c) = metadata
            .properties
            .get(META_DELIMITER)
            .and_then(|s| s.chars().next())
        {
            config.delimiter = c;
        }
        if let Some(c) = metadata
            .properties
            .get(META_QUOTE)
            .and_then(|s| s.chars().next())
        {
            config.quote_char = c;
        }

        if let Some(flag) = metadata.properties.get(META_HAS_HEADER) {
            config.has_header = flag == "1";
        }

        if let Some(map) = metadata.properties.get(META_COLUMNS) {
            config.target_column = None;
            config.id_column = None;
            config.speaker_column = None;
            config.context_column = None;
            config.max_length_column = None;

            for entry in map.split(',') {
                let Some((name, value)) = entry.split_once('=') else {
                    continue;
                };
                let Ok(column) = value.parse::<usize>() else {
                    continue;
                };
                match name {
                    "source" => config.source_column = column,
                    "target" => config.target_column = Some(column),
                    "id" => config.id_column = Some(column),
                    "speaker" => config.speaker_column = Some(column),
                    "context" => config.context_column = Some(column),
                    "max_length" => config.max_length_column = Some(column),
                    _ => {}
                }
            }
        }

        config
    }

    /// Render a `ParsedFile` to CSV text
    pub fn render(&self, file: &ParsedFile) -> String {
        let writer = CsvParser::with_config(self.effective_config(&file.metadata));
        let delimiter = writer.config.delimiter;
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

        if let Some(header) = file.metadata.properties.get(META_HEADER) {
            out.push_str(header);
            out.push_str(
                file.metadata
                    .properties
                    .get(META_HEADER_EOL)
                    .map(String::as_str)
                    .unwrap_or(default_eol.as_str()),
            );
        } else if writer.config.has_header {
            let width = file
                .segments
                .iter()
                .map(|s| writer.fields_for(s).0.len())
                .max()
                .unwrap_or(0);
            let names: Vec<String> = (0..width)
                .map(|i| writer.escape_field(&writer.synthetic_header_name(i), false))
                .collect();
            out.push_str(&names.join(&delimiter.to_string()));
            out.push_str(&default_eol);
        }

        for segment in &file.segments {
            if let Some(lead) = segment.properties.get(PROP_LEAD) {
                out.push_str(lead);
            }

            let (fields, quoted) = writer.fields_for(segment);
            let rendered: Vec<String> = fields
                .iter()
                .enumerate()
                .map(|(i, f)| writer.escape_field(f, quoted.get(i).copied().unwrap_or(false)))
                .collect();
            out.push_str(&rendered.join(&delimiter.to_string()));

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

impl Default for CsvParser {
    fn default() -> Self {
        Self::new()
    }
}

impl BilingualParser for CsvParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile> {
        let data = std::fs::read(path)?;
        self.parse_bytes(&data)
    }

    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile> {
        let raw = String::from_utf8_lossy(data);
        let had_bom = raw.starts_with('\u{feff}');
        let content = if had_bom { &raw[3..] } else { raw.as_ref() };

        let mut metadata = FileMetadata::default();
        let records = self.read_records(content);

        let dominant_eol = records
            .iter()
            .find(|r| !r.eol.is_empty())
            .map(|r| r.eol.clone())
            .unwrap_or_else(|| "\n".to_string());

        metadata
            .properties
            .insert(META_DELIMITER.to_string(), self.config.delimiter.to_string());
        metadata
            .properties
            .insert(META_QUOTE.to_string(), self.config.quote_char.to_string());
        metadata
            .properties
            .insert(META_EOL.to_string(), dominant_eol.clone());
        metadata
            .properties
            .insert(META_COLUMNS.to_string(), self.columns_property());
        metadata.properties.insert(
            META_HAS_HEADER.to_string(),
            if self.config.has_header { "1" } else { "0" }.to_string(),
        );
        if had_bom {
            metadata.properties.insert(META_BOM.to_string(), "1".to_string());
        }

        let mut iter = records.into_iter().peekable();

        if self.config.has_header {
            if let Some(header) = iter.next() {
                metadata
                    .properties
                    .insert(META_HEADER.to_string(), header.raw.clone());
                metadata
                    .properties
                    .insert(META_HEADER_EOL.to_string(), header.eol.clone());
            }
        }

        let mut segments: Vec<ParsedSegment> = Vec::new();
        let mut pending_lead = String::new();
        let mut row_index = 0usize;

        while let Some(record) = iter.next() {
            if record.is_blank() {
                pending_lead.push_str(&record.raw);
                pending_lead.push_str(&record.eol);
                row_index += 1;
                continue;
            }

            let fields = &record.fields;
            let source = Self::field(fields, self.config.source_column).to_string();
            let target = self
                .config
                .target_column
                .map(|c| Self::field(fields, c).to_string())
                .unwrap_or_default();

            let id = self
                .config
                .id_column
                .and_then(|c| Self::non_empty(Self::field(fields, c).trim()));

            // Contract: raw, trimmed only, no normalization, never guessed.
            let speaker = self
                .config
                .speaker_column
                .and_then(|c| Self::non_empty(Self::field(fields, c).trim()));

            let context = self
                .config
                .context_column
                .and_then(|c| Self::non_empty(Self::field(fields, c)));

            let max_length = self
                .config
                .max_length_column
                .and_then(|c| Self::field(fields, c).trim().parse::<u32>().ok());

            let mut properties: HashMap<String, String> = HashMap::new();
            for (i, value) in fields.iter().enumerate() {
                properties.insert(format!("{}{}", PROP_FIELD_PREFIX, i), value.clone());
            }
            if record.quoted.iter().any(|q| *q) {
                let mask: Vec<&str> = record
                    .quoted
                    .iter()
                    .map(|q| if *q { "1" } else { "0" })
                    .collect();
                properties.insert(PROP_QUOTED_MASK.to_string(), mask.join(","));
            }
            properties.insert(PROP_EOL.to_string(), record.eol.clone());
            properties.insert(PROP_ROW.to_string(), row_index.to_string());
            if !pending_lead.is_empty() {
                properties.insert(PROP_LEAD.to_string(), std::mem::take(&mut pending_lead));
            }

            segments.push(ParsedSegment {
                id,
                source,
                // Import lift: an empty cell is absent; the verbatim field and quoting
                // mask stay round-trip metadata.
                target_present: !target.is_empty(),
                target,
                state: None,
                notes: Vec::new(),
                context,
                max_length,
                speaker,
                properties,
            });

            row_index += 1;
        }

        // Trailing blank lines belong to the file, not to any segment
        if !pending_lead.is_empty() {
            metadata
                .properties
                .insert(META_TAIL.to_string(), pending_lead);
        }

        Ok(ParsedFile {
            segments,
            source_lang: None,
            target_lang: None,
            format: FileFormat::Csv,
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
        &["csv", "tsv"]
    }
}

/// TSV (tab-separated) parser preset
pub fn tsv_parser() -> CsvParser {
    CsvParser::with_config(CsvParserConfig {
        delimiter: '\t',
        ..Default::default()
    })
}

/// Semicolon-separated parser preset (common in European locales)
pub fn semicolon_parser() -> CsvParser {
    CsvParser::with_config(CsvParserConfig {
        delimiter: ';',
        ..Default::default()
    })
}

/// `ID, Speaker, Source, Target` game-script preset
pub fn game_script_parser() -> CsvParser {
    CsvParser::with_config(CsvParserConfig::game_script())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const GAME_SCRIPT: &str = "id,speaker,jp,en\r\n\
SC01_0010,ミヤコ,\"あら、いらっしゃい。\",\r\n\
SC01_0020,???,「……」,\r\n\
SC01_0030,,ナレーション行です。,\r\n\
SC01_0040,ミヤコ,\"「待って」、と彼女は言った。\",\r\n";

    #[test]
    fn parses_simple_csv() {
        let parser = CsvParser::new();
        let content = "source,target\nHello,Bonjour\nWorld,Monde\n";

        let parsed = parser.parse_bytes(content.as_bytes()).unwrap();

        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].source, "Hello");
        assert_eq!(parsed.segments[0].target, "Bonjour");
        assert_eq!(parsed.segments[1].source, "World");
        assert_eq!(parsed.segments[1].target, "Monde");
        // No speaker column configured: never guessed
        assert!(parsed.segments.iter().all(|s| s.speaker.is_none()));
    }

    #[test]
    fn parses_quoted_fields_and_embedded_delimiters() {
        let parser = CsvParser::new();
        let content = "source,target\n\
\"Hello, World\",\"Bonjour, Monde\"\n\
\"Say \"\"Hello\"\"\",\"Dites \"\"Bonjour\"\"\"\n";

        let parsed = parser.parse_bytes(content.as_bytes()).unwrap();

        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].source, "Hello, World");
        assert_eq!(parsed.segments[0].target, "Bonjour, Monde");
        assert_eq!(parsed.segments[1].source, "Say \"Hello\"");
        assert_eq!(parsed.segments[1].target, "Dites \"Bonjour\"");
    }

    #[test]
    fn parses_embedded_newlines() {
        let parser = CsvParser::new();
        let content = "source,target\n\"line one\nline two\",\"un\ndeux\"\nplain,simple\n";

        let parsed = parser.parse_bytes(content.as_bytes()).unwrap();

        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].source, "line one\nline two");
        assert_eq!(parsed.segments[0].target, "un\ndeux");
        assert_eq!(parsed.segments[1].source, "plain");
    }

    #[test]
    fn tsv_dialect() {
        let parser = tsv_parser();
        let content = "source\ttarget\nHello\tBonjour\nWorld\tMonde\n";

        let parsed = parser.parse_bytes(content.as_bytes()).unwrap();

        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[0].source, "Hello");
        assert_eq!(parsed.segments[0].target, "Bonjour");
    }

    #[test]
    fn speaker_column_is_raw_and_trimmed_only() {
        let parser = game_script_parser();
        let parsed = parser.parse_bytes(GAME_SCRIPT.as_bytes()).unwrap();

        assert_eq!(parsed.segments.len(), 4);
        assert_eq!(parsed.segments[0].speaker.as_deref(), Some("ミヤコ"));
        assert_eq!(parsed.segments[0].id.as_deref(), Some("SC01_0010"));
        // Placeholder tags survive verbatim; resolution is not the parser's job
        assert_eq!(parsed.segments[1].speaker.as_deref(), Some("???"));
        // Empty speaker cell resolves to absence, never to a guess
        assert_eq!(parsed.segments[2].speaker, None);
        assert_eq!(parsed.segments[3].speaker.as_deref(), Some("ミヤコ"));
        assert_eq!(parsed.segments[3].source, "「待って」、と彼女は言った。");
    }

    #[test]
    fn speaker_absent_when_column_not_configured() {
        // Same file, no speaker_column: behavior identical to before the feature
        let parser = CsvParser::with_config(CsvParserConfig {
            id_column: Some(0),
            source_column: 2,
            target_column: Some(3),
            ..Default::default()
        });
        let parsed = parser.parse_bytes(GAME_SCRIPT.as_bytes()).unwrap();
        assert!(parsed.segments.iter().all(|s| s.speaker.is_none()));
    }

    #[test]
    fn game_script_round_trip_is_byte_identical() {
        let parser = game_script_parser();
        let parsed = parser.parse_bytes(GAME_SCRIPT.as_bytes()).unwrap();
        assert_eq!(parser.render(&parsed), GAME_SCRIPT);
    }

    #[test]
    fn round_trip_preserves_bom_crlf_blank_lines_and_extra_columns() {
        let original = "\u{feff}id,speaker,jp,en,notes\r\n\
\r\n\
A1,ミヤコ,\"こんにちは、世界\",,\"note, with comma\"\r\n\
A2,\"Smith, John\",Hello,\"Bonjour\",\r\n\
\r\n";
        let parser = game_script_parser();
        let parsed = parser.parse_bytes(original.as_bytes()).unwrap();

        assert_eq!(parsed.segments.len(), 2);
        assert_eq!(parsed.segments[1].speaker.as_deref(), Some("Smith, John"));
        assert_eq!(parser.render(&parsed), original);
    }

    #[test]
    fn round_trip_survives_a_translation_edit() {
        let parser = game_script_parser();
        let mut parsed = parser.parse_bytes(GAME_SCRIPT.as_bytes()).unwrap();
        parsed.segments[0].target = "Oh, hello there.".to_string();

        let rendered = parser.render(&parsed);
        let reparsed = parser.parse_bytes(rendered.as_bytes()).unwrap();

        assert_eq!(reparsed.segments.len(), 4);
        assert_eq!(reparsed.segments[0].target, "Oh, hello there.");
        assert_eq!(reparsed.segments[0].source, "あら、いらっしゃい。");
        assert_eq!(reparsed.segments[0].speaker.as_deref(), Some("ミヤコ"));
        // Untouched rows are still byte-identical
        assert!(rendered.contains("SC01_0020,???,「……」,\r\n"));
    }

    #[test]
    fn write_file_round_trips_through_disk() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("script.csv");

        let parser = game_script_parser();
        let parsed = parser.parse_bytes(GAME_SCRIPT.as_bytes()).unwrap();
        parser.write_file(&path, &parsed).unwrap();

        let written = std::fs::read(&path).unwrap();
        assert_eq!(String::from_utf8(written).unwrap(), GAME_SCRIPT);
    }

    #[test]
    fn writes_segments_that_never_came_from_a_csv() {
        // The database-export path: properties are empty, so the column map
        // is the only source of shape.
        let parser = game_script_parser();
        let file = ParsedFile {
            segments: vec![ParsedSegment {
                id: Some("A1".to_string()),
                source: "こんにちは".to_string(),
                target: "Hello".to_string(),
                target_present: true,
                state: None,
                notes: Vec::new(),
                context: None,
                max_length: None,
                speaker: Some("ミヤコ".to_string()),
                properties: HashMap::new(),
            }],
            source_lang: None,
            target_lang: None,
            format: FileFormat::Csv,
            metadata: FileMetadata::default(),
        };

        let rendered = parser.render(&file);
        assert_eq!(rendered, "id,speaker,source,target\nA1,ミヤコ,こんにちは,Hello\n");

        let reparsed = parser.parse_bytes(rendered.as_bytes()).unwrap();
        assert_eq!(reparsed.segments[0].speaker.as_deref(), Some("ミヤコ"));
        assert_eq!(reparsed.segments[0].target, "Hello");
    }

    #[test]
    fn a_default_writer_honours_the_column_map_it_was_parsed_with() {
        // write_file_by_format has no configuration to hand, so the file has to
        // carry its own. Without this, a 4-column game script would come back
        // with the source written over its ID column.
        let parsed = game_script_parser()
            .parse_bytes(GAME_SCRIPT.as_bytes())
            .unwrap();
        assert_eq!(CsvParser::new().render(&parsed), GAME_SCRIPT);

        let dir = tempdir().unwrap();
        let path = dir.path().join("script.csv");
        super::super::write_file_by_format(&path, &parsed).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), GAME_SCRIPT);
    }

    #[test]
    fn context_and_max_length_columns() {
        let parser = CsvParser::with_config(CsvParserConfig {
            source_column: 0,
            target_column: Some(1),
            context_column: Some(2),
            max_length_column: Some(3),
            ..Default::default()
        });
        let content = "source,target,context,max\nHello,Bonjour,greeting,40\n";

        let parsed = parser.parse_bytes(content.as_bytes()).unwrap();

        assert_eq!(parsed.segments[0].context.as_deref(), Some("greeting"));
        assert_eq!(parsed.segments[0].max_length, Some(40));
    }

    #[test]
    fn headerless_files_keep_every_row() {
        let parser = CsvParser::with_config(CsvParserConfig {
            has_header: false,
            ..Default::default()
        });
        let content = "Hello,Bonjour\nWorld,Monde";

        let parsed = parser.parse_bytes(content.as_bytes()).unwrap();

        assert_eq!(parsed.segments.len(), 2);
        // No trailing newline in, none out
        assert_eq!(parser.render(&parsed), content);
    }
}
