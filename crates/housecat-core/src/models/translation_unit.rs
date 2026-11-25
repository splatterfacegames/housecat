//! Translation Unit (TU) model - stored in Translation Memory

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::LanguageCode;

/// A Translation Unit stored in TM
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslationUnit {
    /// Unique identifier
    pub id: Uuid,
    /// TM this TU belongs to
    pub tm_id: Uuid,
    /// Source language
    pub source_lang: LanguageCode,
    /// Target language
    pub target_lang: LanguageCode,
    /// Source text
    pub source: String,
    /// Target text (translation)
    pub target: String,
    /// Normalized source for matching
    pub source_normalized: String,
    /// Hash of normalized source (for exact matching)
    pub source_hash: u64,
    /// Context: preceding segment source
    pub context_prev: Option<String>,
    /// Context: following segment source
    pub context_next: Option<String>,
    /// Hash of context_prev (for 101% matching)
    pub context_prev_hash: Option<u64>,
    /// Creation timestamp
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp
    pub modified_at: DateTime<Utc>,
    /// Last used timestamp
    pub last_used_at: Option<DateTime<Utc>>,
    /// Usage count
    pub usage_count: u32,
    /// Creator/source
    pub created_by: Option<String>,
    /// Origin (project name, file name, etc.)
    pub origin: Option<String>,
    /// Quality score (user-assigned, 1-5)
    pub quality: Option<u8>,
    /// Additional metadata
    pub metadata: TuMetadata,
    /// Portable `characters.key` this TU's voice belongs to, if any.
    ///
    /// Stored as text rather than a foreign key on purpose: a TU outlives any
    /// project's character rows, and an `ON DELETE SET NULL` would silently
    /// turn a scoped TU into an unscoped one — which would then be
    /// 100%-eligible everywhere.
    #[serde(default)]
    pub voice_character_key: Option<String>,
    /// Portable `character_phases.key` this TU's voice belongs to, if any.
    #[serde(default)]
    pub voice_phase_key: Option<String>,
}

impl TranslationUnit {
    /// Create a new TU
    pub fn new(
        tm_id: Uuid,
        source_lang: LanguageCode,
        target_lang: LanguageCode,
        source: String,
        target: String,
    ) -> Self {
        let source_normalized = normalize_text(&source);
        let source_hash = hash_text(&source_normalized);
        let now = Utc::now();

        Self {
            id: Uuid::new_v4(),
            tm_id,
            source_lang,
            target_lang,
            source,
            target,
            source_normalized,
            source_hash,
            context_prev: None,
            context_next: None,
            context_prev_hash: None,
            created_at: now,
            modified_at: now,
            last_used_at: None,
            usage_count: 0,
            created_by: None,
            origin: None,
            quality: None,
            metadata: TuMetadata::default(),
            voice_character_key: None,
            voice_phase_key: None,
        }
    }

    /// The voice scope this TU carries, for [`VoiceScope::compare`].
    pub fn voice_scope(&self) -> crate::models::VoiceScope {
        crate::models::VoiceScope {
            character_key: self.voice_character_key.clone(),
            phase_key: self.voice_phase_key.clone(),
        }
    }

    /// Create with context
    pub fn with_context(
        tm_id: Uuid,
        source_lang: LanguageCode,
        target_lang: LanguageCode,
        source: String,
        target: String,
        context_prev: Option<String>,
        context_next: Option<String>,
    ) -> Self {
        let mut tu = Self::new(tm_id, source_lang, target_lang, source, target);
        
        if let Some(ref prev) = context_prev {
            tu.context_prev_hash = Some(hash_text(&normalize_text(prev)));
        }
        tu.context_prev = context_prev;
        tu.context_next = context_next;
        
        tu
    }

    /// Record a use of this TU
    pub fn record_use(&mut self) {
        self.usage_count += 1;
        self.last_used_at = Some(Utc::now());
    }

    /// Update the target translation
    pub fn update_target(&mut self, target: String) {
        self.target = target;
        self.modified_at = Utc::now();
    }

    /// Set context information
    pub fn set_context(&mut self, prev: Option<String>, next: Option<String>) {
        if let Some(ref p) = prev {
            self.context_prev_hash = Some(hash_text(&normalize_text(p)));
        } else {
            self.context_prev_hash = None;
        }
        self.context_prev = prev;
        self.context_next = next;
    }
}

/// TU metadata
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TuMetadata {
    /// Subject/domain
    pub subject: Option<String>,
    /// Client name (for filtering)
    pub client: Option<String>,
    /// Project name
    pub project: Option<String>,
    /// File name where this originated
    pub filename: Option<String>,
    /// User-defined tags
    #[serde(default)]
    pub tags: Vec<String>,
    /// Custom properties
    #[serde(default)]
    pub properties: std::collections::HashMap<String, String>,
}

impl TuMetadata {
    /// Interchange refuses fields it cannot preserve instead of silently
    /// replacing them with the legacy decoder's defaults.
    pub(crate) fn from_preserved_json(value: serde_json::Value) -> Result<Self, serde_json::Error> {
        use serde::de::Error;
        let object = value.as_object().ok_or_else(|| serde_json::Error::custom("TU metadata must be an object"))?;
        for key in object.keys() {
            if !matches!(key.as_str(), "subject" | "client" | "project" | "filename" | "tags" | "properties") {
                return Err(serde_json::Error::custom(format!("Unsupported TU metadata field: {key}")));
            }
        }
        serde_json::from_value(value)
    }
}

/// Translation Memory container
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslationMemory {
    /// Unique identifier
    pub id: Uuid,
    /// Human-readable name
    pub name: String,
    /// Description
    pub description: Option<String>,
    /// TM type
    pub tm_type: TmType,
    /// Source language
    pub source_lang: LanguageCode,
    /// Target language
    pub target_lang: LanguageCode,
    /// Creation timestamp
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp
    pub modified_at: DateTime<Utc>,
    /// Entry count
    pub entry_count: u32,
    /// Client ID (for Project TMs)
    pub client_id: Option<Uuid>,
}

impl TranslationMemory {
    /// Create a new Master TM
    pub fn new_master(name: String, source_lang: LanguageCode, target_lang: LanguageCode) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            name,
            description: None,
            tm_type: TmType::Master,
            source_lang,
            target_lang,
            created_at: now,
            modified_at: now,
            entry_count: 0,
            client_id: None,
        }
    }

    /// Create a new Project TM (isolated per client)
    pub fn new_project(
        name: String,
        source_lang: LanguageCode,
        target_lang: LanguageCode,
        client_id: Uuid,
    ) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            name,
            description: None,
            tm_type: TmType::Project,
            source_lang,
            target_lang,
            created_at: now,
            modified_at: now,
            entry_count: 0,
            client_id: Some(client_id),
        }
    }
}

/// TM type for the dual TM system
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TmType {
    /// Master TM - translator's proprietary asset, never shared
    Master,
    /// Project TM - isolated per client, can be exported
    Project,
    /// Reference TM - read-only, for reference
    Reference,
    /// Client TM - a memory the client supplied. Quarantined: a confirm never
    /// writes to it, it is never merged into or exported as part of the
    /// master, and a match from it carries origin `client` so it can be shown
    /// as "client TM (quarantined)".
    Client,
}

impl TmType {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Master => "Master TM",
            Self::Project => "Project TM",
            Self::Reference => "Reference TM",
            Self::Client => "Client TM (quarantined)",
        }
    }

    /// The value stored in `translation_memories.tm_type`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Master => "master",
            Self::Project => "project",
            Self::Reference => "reference",
            Self::Client => "client",
        }
    }

    /// The type a stored value names, if any.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "master" => Some(Self::Master),
            "project" => Some(Self::Project),
            "reference" => Some(Self::Reference),
            "client" => Some(Self::Client),
            _ => None,
        }
    }

    /// Whether the memory is kept apart from the translator's own corpus:
    /// never confirmed into, merged into the master or exported with it.
    pub fn is_quarantined(&self) -> bool {
        matches!(self, Self::Client)
    }

    /// The origin a match from a memory of this type carries.
    pub fn match_origin(&self) -> TmSourceType {
        match self {
            Self::Master => TmSourceType::Master,
            Self::Project => TmSourceType::Project,
            Self::Reference => TmSourceType::Reference,
            Self::Client => TmSourceType::Client,
        }
    }
}

/// Result of a TM lookup
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TmMatch {
    /// The matched TU
    pub tu: TranslationUnit,
    /// Match score (0-102) - after penalties applied
    #[serde(rename = "match_percentage")]
    pub score: u8,
    /// Match type
    pub match_type: TmMatchType,
    /// Differences for fuzzy matches
    #[serde(rename = "diff")]
    pub differences: Option<DiffResult>,
    /// Whether from project TM (vs master)
    pub from_project_tm: bool,
    /// Original score before penalties (if penalty applied)
    #[serde(rename = "original_percentage", skip_serializing_if = "Option::is_none")]
    pub original_score: Option<u8>,
    /// Total penalty applied
    #[serde(skip_serializing_if = "Option::is_none")]
    pub penalty_applied: Option<u8>,
    /// TM source type for display
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tm_source: Option<TmSourceType>,
}

/// Source type for TM match origin display
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TmSourceType {
    Master,
    Project,
    /// A client TM: quarantined, shown as "client TM (quarantined)".
    Client,
    Reference,
    Mt,
}

impl TmSourceType {
    /// How a match of this origin is labelled.
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Master => "Master TM",
            Self::Project => "Project TM",
            Self::Client => "Client TM (quarantined)",
            Self::Reference => "Reference TM",
            Self::Mt => "Machine translation",
        }
    }

    /// Whether a match of this origin comes from a quarantined memory.
    pub fn is_quarantined(&self) -> bool {
        matches!(self, Self::Client)
    }
}

/// Type of TM match
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TmMatchType {
    /// Both preceding and following context match (102%)
    #[serde(rename = "context_102")]
    ContextDouble,
    /// Preceding context matches (101%)
    #[serde(rename = "context_101")]
    ContextSingle,
    /// Exact text match (100%)
    Exact,
    /// Exact text match whose stored voice scope conflicts with the querying
    /// segment's speaker or narrative phase.
    ///
    /// Demoted, not dropped: the score carries the out-of-scope penalty while
    /// `original_score` keeps the 100, so the translator still sees that the
    /// words match — it just must not auto-apply.
    ExactOutOfVoice,
    /// Fuzzy match (< 100%)
    Fuzzy,
}

impl TmMatchType {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::ContextDouble => "102% Context Match",
            Self::ContextSingle => "101% Context Match",
            Self::Exact => "100% Match",
            Self::ExactOutOfVoice => "100% Match (different voice)",
            Self::Fuzzy => "Fuzzy Match",
        }
    }

    /// Whether this type means the source text matched exactly.
    ///
    /// Callers deciding whether a match may be auto-applied or auto-locked must
    /// key on the match *type*, never on `score >= 100`: an out-of-voice exact
    /// scores below 100 and must not be treated as exact.
    pub fn is_exact_text(&self) -> bool {
        matches!(
            self,
            Self::ContextDouble | Self::ContextSingle | Self::Exact | Self::ExactOutOfVoice
        )
    }

    /// Whether a match of this type may be applied without review.
    ///
    /// An out-of-voice exact is deliberately excluded: the words match, the
    /// voice does not, and applying it unreviewed is the failure the voice
    /// model exists to prevent.
    pub fn is_auto_appliable(&self) -> bool {
        matches!(self, Self::ContextDouble | Self::ContextSingle | Self::Exact)
    }

    /// Rank for match-list ordering: context matches, then exact, then an
    /// out-of-voice exact (which still surfaces near the top, where it will be
    /// noticed), then fuzzy.
    pub fn sort_rank(&self) -> u8 {
        match self {
            Self::ContextDouble => 0,
            Self::ContextSingle => 1,
            Self::Exact => 2,
            Self::ExactOutOfVoice => 3,
            Self::Fuzzy => 4,
        }
    }
}

/// Diff result for fuzzy matches
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffResult {
    /// Diff operations
    pub operations: Vec<DiffOp>,
    /// Human-readable diff HTML
    pub diff_html: String,
}

/// Diff operation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffOp {
    pub op_type: DiffOpType,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffOpType {
    Equal,
    Insert,
    Delete,
}

/// Normalize text for matching
pub fn normalize_text(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    
    text.nfc() // Unicode NFC normalization
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Hash text for exact matching (xxHash3)
pub fn hash_text(text: &str) -> u64 {
    use xxhash_rust::xxh3::xxh3_64;
    xxh3_64(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_text() {
        assert_eq!(normalize_text("Hello  World"), "hello world");
        assert_eq!(normalize_text("  HELLO   world  "), "hello world");
        assert_eq!(normalize_text("Café"), "café");
    }

    #[test]
    fn test_hash_consistency() {
        let text = "Hello World";
        let hash1 = hash_text(text);
        let hash2 = hash_text(text);
        assert_eq!(hash1, hash2);
    }

    #[test]
    fn test_tu_creation() {
        let tm_id = Uuid::new_v4();
        let source_lang = LanguageCode::new_unchecked("en-US");
        let target_lang = LanguageCode::new_unchecked("ja-JP");
        
        let tu = TranslationUnit::new(
            tm_id,
            source_lang,
            target_lang,
            "Hello World".to_string(),
            "こんにちは世界".to_string(),
        );

        assert_eq!(tu.source, "Hello World");
        assert_eq!(tu.source_normalized, "hello world");
        assert_eq!(tu.usage_count, 0);
    }
}
