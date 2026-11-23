//! Common types and traits for parsers

use std::path::Path;
use thiserror::Error;

use crate::models::FileFormat;

#[derive(Error, Debug)]
pub enum ParserError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    
    #[error("XML parsing error: {0}")]
    Xml(String),
    
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    
    #[error("Invalid format: {0}")]
    InvalidFormat(String),
    
    #[error("Unsupported feature: {0}")]
    Unsupported(String),
    
    #[error("Encoding error: {0}")]
    Encoding(String),
}

pub type ParserResult<T> = Result<T, ParserError>;

/// Result of parsing a bilingual file
#[derive(Debug, Clone)]
pub struct ParsedFile {
    /// Extracted segments
    pub segments: Vec<ParsedSegment>,
    /// Source language
    pub source_lang: Option<String>,
    /// Target language  
    pub target_lang: Option<String>,
    /// Original file format
    pub format: FileFormat,
    /// Metadata
    pub metadata: FileMetadata,
}

/// A parsed segment from a file
#[derive(Debug, Clone)]
pub struct ParsedSegment {
    /// Original ID from file
    pub id: Option<String>,
    /// Source text
    pub source: String,
    /// Target text
    pub target: String,
    /// Whether a target exists. A present target may be empty.
    ///
    /// **Import lift:** every parser sets this to `!target.is_empty()`.
    /// Imported text cannot express intent, so an empty parsed target is
    /// absent even when the format proves an empty-target syntax was there
    /// (PO `msgstr ""`, XLIFF `<target/>`, an empty CSV cell); that syntax
    /// stays in `state`/`properties` as round-trip metadata. Presence is not
    /// derived anywhere else: the model projection carries the pair exactly,
    /// and writers choose between target and source fallback on this flag
    /// via [`ParsedSegment::export_text`].
    pub target_present: bool,
    /// Segment state from file
    pub state: Option<String>,
    /// Notes/comments
    pub notes: Vec<String>,
    /// Context (resname, etc.)
    pub context: Option<String>,
    /// Maximum length constraint
    pub max_length: Option<u32>,
    /// Speaker tag exactly as it appeared in the file — original script,
    /// original casing, trimmed only.
    ///
    /// A parser never guesses: no marker, a malformed marker, or a file mixing
    /// conventions all yield `None`. Ambiguity resolves to absence, always.
    /// Normalization and alias resolution happen at import, not here, because
    /// doing them in the parser destroys the evidence.
    pub speaker: Option<String>,
    /// Additional properties
    pub properties: std::collections::HashMap<String, String>,
}

impl ParsedSegment {
    /// The text a monolingual writer puts in the file: the target when one is
    /// present — including a present-empty target, which is written as `""` —
    /// and the source when the target is absent.
    ///
    /// This is the single writer rule. Writers with a source fallback call
    /// this instead of testing `target.is_empty()`, so "the translator
    /// blanked this line" and "this line was never translated" stop looking
    /// identical on export.
    pub fn export_text(&self) -> &str {
        if self.target_present {
            &self.target
        } else {
            &self.source
        }
    }
}

/// File metadata
#[derive(Debug, Clone, Default)]
pub struct FileMetadata {
    /// Original filename
    pub original_file: Option<String>,
    /// Tool that created the file
    pub tool: Option<String>,
    /// Tool version
    pub tool_version: Option<String>,
    /// Creation date
    pub creation_date: Option<String>,
    /// Additional properties
    pub properties: std::collections::HashMap<String, String>,
}

/// Metadata keys used by structured writers to retain the exact imported
/// document and line-ending convention. They are intentionally opaque to the
/// editor and are persisted with the project file record.
pub const SOURCE_TEMPLATE_KEY: &str = "source_template";
pub const SOURCE_NEWLINE_KEY: &str = "source_newline";

pub fn source_metadata(content: &str, mut metadata: FileMetadata) -> FileMetadata {
    metadata.properties.insert(SOURCE_TEMPLATE_KEY.to_string(), content.to_string());
    metadata.properties.insert(
        SOURCE_NEWLINE_KEY.to_string(),
        if content.contains("\r\n") { "crlf" } else { "lf" }.to_string(),
    );
    metadata
}

/// Result of parsing a TM file (TMX)
#[derive(Debug, Clone)]
pub struct ParsedTm {
    /// Translation units
    pub units: Vec<ParsedTu>,
    /// Source language
    pub source_lang: Option<String>,
    /// Target language
    pub target_lang: Option<String>,
    /// TM metadata
    pub metadata: TmMetadata,
}

/// A parsed TU from TMX
#[derive(Debug, Clone)]
pub struct ParsedTu {
    /// Source text
    pub source: String,
    /// Target text
    pub target: String,
    /// Source language
    pub source_lang: String,
    /// Target language
    pub target_lang: String,
    /// Creation date
    pub creation_date: Option<String>,
    /// Creator
    pub created_by: Option<String>,
    /// Change date
    pub change_date: Option<String>,
    /// Additional properties
    pub properties: std::collections::HashMap<String, String>,
}

/// TM metadata
#[derive(Debug, Clone, Default)]
pub struct TmMetadata {
    /// Tool that created the TMX
    pub creation_tool: Option<String>,
    /// Creation date
    pub creation_date: Option<String>,
    /// Admin language
    pub admin_lang: Option<String>,
    /// Source language
    pub src_lang: Option<String>,
}

/// Result of parsing a termbase file (TBX)
#[derive(Debug, Clone)]
pub struct ParsedTermbase {
    /// Terminology entries
    pub entries: Vec<ParsedTermEntry>,
    /// Source language
    pub source_lang: Option<String>,
    /// Target language
    pub target_lang: Option<String>,
}

/// A parsed term entry
#[derive(Debug, Clone, Default)]
pub struct ParsedTermEntry {
    /// Source term
    pub source_term: String,
    /// Additional admitted source-side terms (secondary `tig`s of the source
    /// `langSet`). They still trigger the entry during recognition.
    pub source_synonyms: Vec<String>,
    /// Target term
    pub target_term: String,
    /// Additional admitted/preferred target-side terms.
    pub target_synonyms: Vec<String>,
    /// Target-side terms flagged forbidden, deprecated or superseded. They are
    /// carried so QA can flag their use; they are never suggested.
    pub forbidden_terms: Vec<String>,
    /// Part of speech
    pub pos: Option<String>,
    /// Definition attached to the source-language term
    pub definition: Option<String>,
    /// Definition attached to the target-language term
    pub target_definition: Option<String>,
    /// Subject/domain
    pub subject: Option<String>,
    /// Notes
    pub notes: Option<String>,
}

/// Parser trait for bilingual files
pub trait BilingualParser {
    /// Parse a file from path
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedFile>;
    
    /// Parse from bytes
    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedFile>;
    
    /// Write segments back to file
    fn write_file(&self, path: &Path, file: &ParsedFile) -> ParserResult<()>;
    
    /// Supported file extensions
    fn extensions(&self) -> &[&str];
}

/// Parser trait for TM files
pub trait TmParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedTm>;
    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedTm>;
    fn write_file(&self, path: &Path, tm: &ParsedTm) -> ParserResult<()>;
}

/// Parser trait for termbase files
pub trait TermbaseParser {
    fn parse_file(&self, path: &Path) -> ParserResult<ParsedTermbase>;
    fn parse_bytes(&self, data: &[u8]) -> ParserResult<ParsedTermbase>;
    fn write_file(&self, path: &Path, tb: &ParsedTermbase) -> ParserResult<()>;
}

/// Detect file format from path (considers filename and path patterns for smart detection)
pub fn detect_format(path: &Path) -> FileFormat {
    FileFormat::from_path(path)
}

/// Strip inline tags from text (for display/matching)
pub fn strip_tags(text: &str) -> String {
    let tag_pattern = regex::Regex::new(r"<[^>]+>").unwrap();
    tag_pattern.replace_all(text, "").to_string()
}

/// Extract inline tags from text
pub fn extract_tags(text: &str) -> Vec<String> {
    let tag_pattern = regex::Regex::new(r"<[^>]+>").unwrap();
    tag_pattern.find_iter(text)
        .map(|m| m.as_str().to_string())
        .collect()
}
