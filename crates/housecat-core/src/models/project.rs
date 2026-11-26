//! Project model and related types

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

use super::{LanguageCode, QaProfile, VoiceProfile};
use super::mt::MtProviderConfig;

/// A translation project
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    /// Unique identifier
    pub id: Uuid,
    /// Human-readable name
    pub name: String,
    /// Source language code
    pub source_lang: LanguageCode,
    /// Target language code
    pub target_lang: LanguageCode,
    /// Creation timestamp
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp
    pub modified_at: DateTime<Utc>,
    /// Project directory path
    pub path: PathBuf,
    /// Project settings
    pub settings: ProjectSettings,
    /// Project statistics
    pub stats: ProjectStats,
}

impl Project {
    /// Create a new project
    pub fn new(
        name: String,
        source_lang: LanguageCode,
        target_lang: LanguageCode,
        path: PathBuf,
    ) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            name,
            source_lang,
            target_lang,
            created_at: now,
            modified_at: now,
            path,
            settings: ProjectSettings::default(),
            stats: ProjectStats::default(),
        }
    }

    /// Update the modification timestamp
    pub fn touch(&mut self) {
        self.modified_at = Utc::now();
    }
}

/// Project settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSettings {
    /// Linked TM IDs (Master TM first, then Project TM)
    pub tm_ids: Vec<Uuid>,
    /// Linked glossary IDs
    pub glossary_ids: Vec<Uuid>,
    /// Machine translation provider configuration
    pub mt_provider: Option<MtProviderConfig>,
    /// QA profile
    pub qa_profile: QaProfile,
    /// Voice profiles for tone assessment
    pub voice_profiles: Vec<VoiceProfile>,
    /// Auto-propagate translations to identical segments
    pub auto_propagate: bool,
    /// Fuzzy match threshold (50-99).
    ///
    /// `fuzzy_threshold` is accepted as an alias for project files written by
    /// older releases, while new JSON uses the frontend's canonical
    /// `match_threshold` name.
    #[serde(alias = "fuzzy_threshold")]
    pub match_threshold: u8,
    /// Lock 100% matches automatically
    pub auto_lock_100: bool,
    /// Lock context matches automatically
    pub auto_lock_context: bool,
    /// Confirm segments on navigation
    pub confirm_on_navigate: bool,
    /// Show character count in editor
    pub show_char_count: bool,
    /// Show word count in editor
    pub show_word_count: bool,
    /// Enable spellcheck
    pub spellcheck_enabled: bool,
    /// Custom metadata fields
    pub custom_fields: Vec<CustomField>,
    /// TM penalty settings
    #[serde(default)]
    pub tm_penalties: TmPenaltySettings,
    /// Voice-scoping settings. Disabled by default: while `voice.enabled` is
    /// false the match engine skips scope resolution entirely and behaviour is
    /// exactly what it was before the voice model existed.
    #[serde(default)]
    pub voice: super::character::VoiceSettings,
    /// Segmentation rules. Inert by default: while `segmentation.enabled` is
    /// false no import calls the sentence segmenter and every format keeps the
    /// units its parser produced, which is exactly what happened before this
    /// setting existed.
    #[serde(default)]
    pub segmentation: SegmentationSettings,
    /// Folder-watcher alert fingerprints explicitly dismissed by the translator (H-32).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dismissed_alerts: Vec<String>,
}

/// A project's own segmentation rules.
///
/// This is the persisted subset of
/// [`crate::core::segmentation::SegmentationConfig`]: a project carries its
/// language, its sentence-vs-paragraph mode and — the reason the setting
/// exists — **its own abbreviation exceptions**, which were previously
/// unreachable because `default_abbreviations()` is a hard-coded list with no
/// model, setting or adapter able to touch it.
///
/// It lives in `ProjectSettings`, which is JSON in `projects.settings`, so it
/// needs no DDL and a project written by an older build decodes with every
/// field defaulted.
///
/// [`crate::services::segmentation::config_for`] is the single place that
/// turns these settings into an engine config; do not rebuild one by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentationSettings {
    /// Run the sentence segmenter at import, for the formats
    /// [`crate::parser::segmentation_policy`] declares eligible.
    ///
    /// **Off by default, and that is load-bearing.** Import has never
    /// segmented anything, so a project that sets nothing must keep producing
    /// the parser's units byte for byte. Turning this on changes how many
    /// units an eligible file yields — see the reconciliation note on
    /// [`crate::services::segmentation::parse_and_segment`].
    #[serde(default)]
    pub enabled: bool,

    /// BCP-47 language whose rules apply. `None` means the project's own
    /// source language, which is what a translator means by "my source".
    #[serde(default)]
    pub language: Option<String>,

    /// Break at sentence boundaries. `false` yields one unit per paragraph.
    #[serde(default = "segmentation_true")]
    pub segment_at_sentences: bool,

    /// Abbreviations this project adds to the built-in list. `Acme.` in a
    /// game script, `Abb.` in a German contract: the exception that was
    /// unreachable before.
    #[serde(default)]
    pub extra_abbreviations: Vec<String>,

    /// Built-in abbreviations this project removes, matched case-sensitively
    /// against [`crate::core::segmentation::default_abbreviations`]. A name
    /// that is not in the built-in list is simply not there to remove.
    #[serde(default)]
    pub removed_abbreviations: Vec<String>,

    /// Replace the built-in abbreviation list outright rather than amending
    /// it. A client whose SRX-equivalent list is authoritative wants this;
    /// most projects do not.
    #[serde(default)]
    pub replace_default_abbreviations: bool,

    /// Advisory minimum unit size. The engine never drops source text to meet
    /// it; see [`crate::core::segmentation::SegmentationConfig`].
    #[serde(default = "segmentation_min_length")]
    pub min_segment_length: usize,

    /// Advisory maximum unit size, on the same terms.
    #[serde(default = "segmentation_max_length")]
    pub max_segment_length: usize,
}

fn segmentation_true() -> bool {
    true
}
/// Mirrors `SegmentationConfig::default().min_segment_length`; the equality is
/// asserted by `default_settings_reproduce_engine_defaults`.
fn segmentation_min_length() -> usize {
    1
}
/// Mirrors `SegmentationConfig::default().max_segment_length`.
fn segmentation_max_length() -> usize {
    10000
}

impl Default for SegmentationSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            language: None,
            segment_at_sentences: segmentation_true(),
            extra_abbreviations: Vec::new(),
            removed_abbreviations: Vec::new(),
            replace_default_abbreviations: false,
            min_segment_length: segmentation_min_length(),
            max_segment_length: segmentation_max_length(),
        }
    }
}

/// TM penalty settings - penalties are subtracted from match percentage
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TmPenaltySettings {
    /// Penalty for matches from client TM (0-100, default 5)
    pub client_tm_penalty: u8,
    /// Penalty for older entries (per year, 0-100, default 0)
    pub age_penalty_per_year: u8,
    /// Penalty for matches from MT TMs (0-100, default 10)
    pub mt_tm_penalty: u8,
    /// Penalty for matches from reference TMs (0-100, default 2)
    pub reference_tm_penalty: u8,
}

impl Default for TmPenaltySettings {
    fn default() -> Self {
        Self {
            client_tm_penalty: 5,
            age_penalty_per_year: 0,
            mt_tm_penalty: 10,
            reference_tm_penalty: 2,
        }
    }
}

impl Default for ProjectSettings {
    fn default() -> Self {
        Self {
            tm_ids: Vec::new(),
            glossary_ids: Vec::new(),
            mt_provider: None,
            qa_profile: QaProfile::default(),
            voice_profiles: Vec::new(),
            auto_propagate: true,
            match_threshold: 75,
            auto_lock_100: false,
            auto_lock_context: false,
            confirm_on_navigate: true,
            show_char_count: true,
            show_word_count: true,
            spellcheck_enabled: true,
            custom_fields: Vec::new(),
            tm_penalties: TmPenaltySettings::default(),
            voice: Default::default(),
            segmentation: Default::default(),
            dismissed_alerts: Vec::new(),
        }
    }
}

/// MT provider types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MtProviderType {
    DeepL,
    OpenAI,
    Anthropic,
    Ollama,
    GoogleTranslate,
    Custom,
}

/// Custom metadata field definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomField {
    pub name: String,
    pub field_type: CustomFieldType,
    pub required: bool,
    pub default_value: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CustomFieldType {
    Text,
    Number,
    Date,
    Boolean,
    Select,
}

/// Project statistics
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectStats {
    /// Total segment count
    pub total_segments: u32,
    /// Translated segment count
    pub translated_segments: u32,
    /// Reviewed segment count
    pub reviewed_segments: u32,
    /// Approved segment count
    pub approved_segments: u32,
    /// Locked segment count
    pub locked_segments: u32,
    /// Total source word count
    pub total_words: u32,
    /// Translated word count
    pub translated_words: u32,
    /// Total source character count
    pub total_chars: u32,
    /// Progress percentage (0-100)
    pub progress: f32,
}

impl ProjectStats {
    /// Recalculate progress percentage
    pub fn recalculate_progress(&mut self) {
        if self.total_segments > 0 {
            self.progress = (self.translated_segments as f32 / self.total_segments as f32) * 100.0;
        } else {
            self.progress = 0.0;
        }
    }
}

/// Project file (source document within a project)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectFile {
    /// Unique identifier
    pub id: Uuid,
    /// Project this file belongs to
    pub project_id: Uuid,
    /// Original filename
    pub filename: String,
    /// File format
    pub format: FileFormat,
    /// Path relative to project directory
    pub relative_path: PathBuf,
    /// Import timestamp
    pub imported_at: DateTime<Utc>,
    /// Last modification
    pub modified_at: DateTime<Utc>,
    /// File statistics
    pub stats: FileStats,
    /// Parser metadata retained for faithful export (format headers/templates).
    #[serde(default)]
    pub metadata: std::collections::HashMap<String, String>,
}

/// Supported file formats
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileFormat {
    Xliff,
    Xliff2,
    SdlXliff,
    Tmx,
    Tbx,
    Docx,
    Xlsx,
    Pptx,
    Html,
    Xml,
    Json,
    Yaml,
    Po,
    Properties,
    Resx,
    Srt,
    Vtt,
    Txt,
    Csv,
    Markdown,
    Idml,
    Mif,
    /// Android resource XML (strings.xml)
    AndroidXml,
    /// Lua string table (LÖVE / LocJAM game kits)
    Lua,
    Unknown,
}

impl FileFormat {
    /// Detect format from file extension
    pub fn from_extension(ext: &str) -> Self {
        match ext.to_lowercase().as_str() {
            "xlf" | "xliff" => Self::Xliff,
            "sdlxliff" => Self::SdlXliff,
            "tmx" => Self::Tmx,
            "tbx" => Self::Tbx,
            "docx" => Self::Docx,
            "xlsx" => Self::Xlsx,
            "pptx" => Self::Pptx,
            "html" | "htm" | "xhtml" => Self::Html,
            "xml" => Self::Xml,
            "json" => Self::Json,
            "yaml" | "yml" => Self::Yaml,
            "po" | "pot" => Self::Po,
            "properties" => Self::Properties,
            "resx" => Self::Resx,
            "srt" => Self::Srt,
            "vtt" => Self::Vtt,
            "txt" => Self::Txt,
            "csv" => Self::Csv,
            "md" | "markdown" => Self::Markdown,
            "idml" => Self::Idml,
            "mif" => Self::Mif,
            "lua" => Self::Lua,
            _ => Self::Unknown,
        }
    }
    
    /// Detect format from file path, considering both extension and content hints
    pub fn from_path(path: &std::path::Path) -> Self {
        let ext = path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        
        // For XML files, check if it's an Android strings.xml
        if ext.to_lowercase() == "xml" {
            if let Some(filename) = path.file_name().and_then(|n| n.to_str()) {
                // Android resource files are typically named strings.xml, arrays.xml, plurals.xml
                if filename == "strings.xml" || filename == "arrays.xml" || filename == "plurals.xml" {
                    return Self::AndroidXml;
                }
                // Check if path contains /res/values which is Android convention
                if let Some(path_str) = path.to_str() {
                    if path_str.contains("res/values") || path_str.contains("res\\values") {
                        return Self::AndroidXml;
                    }
                }
            }
            // Unconventionally-named files (aegis-strings.xml, foo.xml): sniff
            // the root element — a <resources> root is Android resources.
            if let Ok(data) = std::fs::read(path) {
                let head = String::from_utf8_lossy(&data[..data.len().min(8192)]);
                let mut rest = head.trim_start_matches('\u{feff}');
                loop {
                    rest = rest.trim_start();
                    if let Some(after) = rest.strip_prefix("<?xml") {
                        match after.find("?>") {
                            Some(end) => rest = &after[end + 2..],
                            None => break,
                        }
                    } else if let Some(after) = rest.strip_prefix("<!--") {
                        match after.find("-->") {
                            Some(end) => rest = &after[end + 3..],
                            None => break,
                        }
                    } else {
                        break;
                    }
                }
                if rest.starts_with("<resources")
                    && rest["<resources".len()..]
                        .chars()
                        .next()
                        .map(|c| c.is_whitespace() || c == '>' || c == '/')
                        .unwrap_or(false)
                {
                    return Self::AndroidXml;
                }
            }
        }

        Self::from_extension(ext)
    }

    /// Stable string identifier, used for storage and IPC payloads
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Xliff => "xliff",
            Self::Xliff2 => "xliff2",
            Self::SdlXliff => "sdlxliff",
            Self::Tmx => "tmx",
            Self::Tbx => "tbx",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::Html => "html",
            Self::Xml => "xml",
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Po => "po",
            Self::Properties => "properties",
            Self::Resx => "resx",
            Self::Srt => "srt",
            Self::Vtt => "vtt",
            Self::Txt => "txt",
            Self::Csv => "csv",
            Self::Markdown => "markdown",
            Self::Idml => "idml",
            Self::Mif => "mif",
            Self::AndroidXml => "android_xml",
            Self::Lua => "lua",
            Self::Unknown => "unknown",
        }
    }

    /// Parse the identifier produced by [`FileFormat::as_str`]
    pub fn from_id(s: &str) -> Self {
        match s {
            "xliff" => Self::Xliff,
            "xliff2" => Self::Xliff2,
            "sdlxliff" => Self::SdlXliff,
            "tmx" => Self::Tmx,
            "tbx" => Self::Tbx,
            "docx" => Self::Docx,
            "xlsx" => Self::Xlsx,
            "pptx" => Self::Pptx,
            "html" => Self::Html,
            "xml" => Self::Xml,
            "json" => Self::Json,
            "yaml" => Self::Yaml,
            "po" | "pot" => Self::Po,
            "properties" => Self::Properties,
            "resx" => Self::Resx,
            "srt" => Self::Srt,
            "vtt" => Self::Vtt,
            "txt" => Self::Txt,
            "csv" => Self::Csv,
            "markdown" => Self::Markdown,
            "idml" => Self::Idml,
            "mif" => Self::Mif,
            "android_xml" | "androidxml" => Self::AndroidXml,
            "lua" => Self::Lua,
            _ => Self::Unknown,
        }
    }

    /// Get typical file extension
    pub fn extension(&self) -> &'static str {
        match self {
            Self::Xliff | Self::Xliff2 => "xlf",
            Self::SdlXliff => "sdlxliff",
            Self::Tmx => "tmx",
            Self::Tbx => "tbx",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::Html => "html",
            Self::Xml => "xml",
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Po => "po",
            Self::Properties => "properties",
            Self::Resx => "resx",
            Self::Srt => "srt",
            Self::Vtt => "vtt",
            Self::Txt => "txt",
            Self::Csv => "csv",
            Self::Markdown => "md",
            Self::Idml => "idml",
            Self::Mif => "mif",
            Self::AndroidXml => "xml",
            Self::Lua => "lua",
            Self::Unknown => "txt",
        }
    }
}

/// File statistics
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileStats {
    pub total_segments: u32,
    pub translated_segments: u32,
    pub total_words: u32,
    pub translated_words: u32,
}

/// Client information for project organization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Client {
    pub id: Uuid,
    pub name: String,
    pub email: Option<String>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    /// Rate per word (for invoicing)
    pub rate_per_word: Option<f64>,
    /// Currency code
    pub currency: Option<String>,
}

impl Client {
    pub fn new(name: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            name,
            email: None,
            notes: None,
            created_at: Utc::now(),
            rate_per_word: None,
            currency: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ProjectSettings, SegmentationSettings};

    #[test]
    fn a_project_written_before_segmentation_existed_decodes_inert() {
        let mut legacy = serde_json::to_value(ProjectSettings::default()).unwrap();
        legacy.as_object_mut().unwrap().remove("segmentation");
        let decoded: ProjectSettings = serde_json::from_value(legacy).unwrap();
        assert_eq!(decoded.segmentation, SegmentationSettings::default());
        assert!(!decoded.segmentation.enabled);
    }

    #[test]
    fn segmentation_settings_accept_a_partial_object() {
        let decoded: SegmentationSettings =
            serde_json::from_value(serde_json::json!({ "extra_abbreviations": ["Acme"] })).unwrap();
        assert_eq!(decoded.extra_abbreviations, vec!["Acme".to_string()]);
        assert_eq!(
            SegmentationSettings {
                extra_abbreviations: Vec::new(),
                ..decoded
            },
            SegmentationSettings::default()
        );
    }

    #[test]
    fn project_settings_round_trip_uses_match_threshold() {
        let settings = ProjectSettings { match_threshold: 99, ..Default::default() };
        let encoded = serde_json::to_value(&settings).unwrap();
        assert_eq!(encoded.get("match_threshold").and_then(|value| value.as_u64()), Some(99));
        assert!(encoded.get("fuzzy_threshold").is_none());

        let decoded: ProjectSettings = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded.match_threshold, 99);
    }

    #[test]
    fn project_settings_accepts_legacy_fuzzy_threshold() {
        let mut legacy = serde_json::to_value(ProjectSettings::default()).unwrap();
        let object = legacy.as_object_mut().unwrap();
        object.remove("match_threshold");
        object.insert("fuzzy_threshold".into(), serde_json::json!(50));

        let decoded: ProjectSettings = serde_json::from_value(legacy).unwrap();
        assert_eq!(decoded.match_threshold, 50);
    }
}
