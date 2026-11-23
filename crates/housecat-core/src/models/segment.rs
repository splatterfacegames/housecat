//! Segment model - the core working unit in translation

use super::character::{AttributionSource, PhaseSource};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use super::operation_v2::{TargetState, TargetStateError};

/// A translation segment (source + target pair)
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Segment {
    /// Unique identifier
    pub id: Uuid,
    /// Parent file ID
    pub file_id: Uuid,
    /// Project ID
    pub project_id: Uuid,
    /// Sequential index within file (for ordering)
    #[serde(rename = "segment_number")]
    pub index: u32,
    /// Source text
    pub source: String,
    /// Target text (translation)
    pub target: String,
    /// Whether a target exists. A present target may intentionally be empty.
    pub target_present: bool,
    /// Segment status
    pub status: SegmentStatus,
    /// Whether the segment is locked
    pub locked: bool,
    /// Whether the segment is staged for commit
    #[serde(default)]
    pub staged: bool,
    /// TM match that was applied (if any)
    pub match_info: Option<MatchInfo>,
    /// Segment-level notes
    pub notes: Vec<SegmentNote>,
    /// Custom metadata
    pub metadata: SegmentMetadata,
    /// Creation timestamp
    pub created_at: DateTime<Utc>,
    /// Last modification timestamp
    pub modified_at: DateTime<Utc>,
    /// Who last modified (for future collaboration)
    pub modified_by: Option<String>,
    /// Optimistic-concurrency token, mirroring `segments.edit_revision`.
    ///
    /// A revision-checked write presents the value it read; if the stored one
    /// has moved, the write is rejected rather than silently overwriting
    /// somebody else's edit.
    ///
    /// serde_json encodes `i64` as a plain JSON number, so the wire type is
    /// `number` rather than ts-rs's default `bigint` for 64-bit ints.
    #[serde(default)]
    #[ts(type = "number")]
    pub revision: i64,
    /// Speaker tag exactly as it appeared in the source file — the evidence.
    ///
    /// Never normalized, never alias-resolved. `None` means the file carried no
    /// unambiguous speaker marker; a parser never guesses.
    #[serde(default)]
    pub speaker_raw: Option<String>,
    /// Character this segment is attributed to, once an alias resolved it.
    #[serde(default)]
    pub speaker_id: Option<Uuid>,
    /// How [`Segment::speaker_id`] was arrived at.
    #[serde(default)]
    pub speaker_source: Option<AttributionSource>,
    /// Narrative phase in force for this segment's speaker.
    #[serde(default)]
    pub phase_id: Option<Uuid>,
    /// How [`Segment::phase_id`] was arrived at.
    #[serde(default)]
    pub phase_source: Option<PhaseSource>,
}

#[derive(Deserialize)]
struct SegmentWire {
    id: Uuid,
    file_id: Uuid,
    project_id: Uuid,
    #[serde(rename = "segment_number")]
    index: u32,
    source: String,
    target: String,
    target_present: bool,
    status: SegmentStatus,
    locked: bool,
    #[serde(default)]
    staged: bool,
    match_info: Option<MatchInfo>,
    notes: Vec<SegmentNote>,
    metadata: SegmentMetadata,
    created_at: DateTime<Utc>,
    modified_at: DateTime<Utc>,
    modified_by: Option<String>,
    #[serde(default)]
    revision: i64,
    #[serde(default)]
    speaker_raw: Option<String>,
    #[serde(default)]
    speaker_id: Option<Uuid>,
    #[serde(default)]
    speaker_source: Option<AttributionSource>,
    #[serde(default)]
    phase_id: Option<Uuid>,
    #[serde(default)]
    phase_source: Option<PhaseSource>,
}

impl<'de> Deserialize<'de> for Segment {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = SegmentWire::deserialize(deserializer)?;
        TargetState::try_new(raw.target.clone(), raw.target_present)
            .map_err(serde::de::Error::custom)?;
        Ok(Self {
            id: raw.id,
            file_id: raw.file_id,
            project_id: raw.project_id,
            index: raw.index,
            source: raw.source,
            target: raw.target,
            target_present: raw.target_present,
            status: raw.status,
            locked: raw.locked,
            staged: raw.staged,
            match_info: raw.match_info,
            notes: raw.notes,
            metadata: raw.metadata,
            created_at: raw.created_at,
            modified_at: raw.modified_at,
            modified_by: raw.modified_by,
            revision: raw.revision,
            speaker_raw: raw.speaker_raw,
            speaker_id: raw.speaker_id,
            speaker_source: raw.speaker_source,
            phase_id: raw.phase_id,
            phase_source: raw.phase_source,
        })
    }
}

impl Segment {
    /// Create a new segment
    pub fn new(file_id: Uuid, project_id: Uuid, index: u32, source: String) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            file_id,
            project_id,
            index,
            source,
            target: String::new(),
            target_present: false,
            status: SegmentStatus::Draft,
            locked: false,
            staged: false,
            match_info: None,
            notes: Vec::new(),
            metadata: SegmentMetadata::default(),
            created_at: now,
            modified_at: now,
            modified_by: None,
            revision: 0,
            speaker_raw: None,
            speaker_id: None,
            speaker_source: None,
            phase_id: None,
            phase_source: None,
        }
    }

    /// Check if segment has translation
    pub fn is_translated(&self) -> bool {
        self.target_present
    }

    /// Get source word count
    pub fn source_word_count(&self) -> u32 {
        count_words(&self.source)
    }

    /// Get target word count
    pub fn target_word_count(&self) -> u32 {
        count_words(&self.target)
    }

    /// Get source character count (excluding spaces)
    pub fn source_char_count(&self) -> u32 {
        self.source.chars().filter(|c| !c.is_whitespace()).count() as u32
    }

    /// Get target character count (excluding spaces)
    pub fn target_char_count(&self) -> u32 {
        self.target.chars().filter(|c| !c.is_whitespace()).count() as u32
    }

    /// Update the target and touch timestamp.
    ///
    /// Temporary schema-1 bridge: empty means absent and nonempty means
    /// present. Presence-aware callers use [`Segment::set_target_state`].
    pub fn set_target(&mut self, target: String) {
        self.set_target_state(TargetState::from_legacy(target));
    }

    /// Return the checked target state. Public fields are revalidated because
    /// programmatic struct construction can bypass deserialization.
    pub fn target_state(&self) -> Result<TargetState, TargetStateError> {
        TargetState::try_new(self.target.clone(), self.target_present)
    }

    /// Set target text and presence as one semantic state.
    pub fn set_target_state(&mut self, state: TargetState) {
        self.target = state.target().to_owned();
        self.target_present = state.is_present();
        self.modified_at = Utc::now();
        if self.target_present && self.status == SegmentStatus::Draft {
            self.status = SegmentStatus::Translated;
        }
    }

    /// Confirm the segment (mark as reviewed)
    pub fn confirm(&mut self) {
        if self.is_translated() {
            self.status = SegmentStatus::Reviewed;
            self.modified_at = Utc::now();
        }
    }
}

/// Count words in a string (handles CJK properly)
fn count_words(text: &str) -> u32 {
    if text.is_empty() {
        return 0;
    }

    // Check if text contains CJK characters
    let has_cjk = text.chars().any(|c| {
        matches!(c,
            '\u{4E00}'..='\u{9FFF}' |  // CJK Unified Ideographs
            '\u{3400}'..='\u{4DBF}' |  // CJK Unified Ideographs Extension A
            '\u{3040}'..='\u{309F}' |  // Hiragana
            '\u{30A0}'..='\u{30FF}' |  // Katakana
            '\u{AC00}'..='\u{D7AF}'    // Hangul Syllables
        )
    });

    if has_cjk {
        // For CJK, count characters (excluding spaces and punctuation)
        text.chars()
            .filter(|c| {
                !c.is_whitespace()
                    && !c.is_ascii_punctuation()
                    && !matches!(c,
                        '\u{3000}'..='\u{303F}' |  // CJK Punctuation
                        '\u{FF00}'..='\u{FFEF}'    // Fullwidth Forms
                    )
            })
            .count() as u32
    } else {
        // For alphabetic languages, split by whitespace
        text.split_whitespace().count() as u32
    }
}

/// Segment status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
#[ts(export)]
pub enum SegmentStatus {
    /// Not yet translated
    #[default]
    Draft,
    /// Has translation but not reviewed
    Translated,
    /// Reviewed by translator
    Reviewed,
    /// Approved by reviewer/client
    Approved,
    /// Rejected - needs revision
    Rejected,
}

impl SegmentStatus {
    /// Get display name
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Translated => "Translated",
            Self::Reviewed => "Reviewed",
            Self::Approved => "Approved",
            Self::Rejected => "Rejected",
        }
    }

    /// Get CSS color class
    pub fn color_class(&self) -> &'static str {
        match self {
            Self::Draft => "status-draft",
            Self::Translated => "status-translated",
            Self::Reviewed => "status-reviewed",
            Self::Approved => "status-approved",
            Self::Rejected => "status-rejected",
        }
    }
}

/// Information about the TM match applied to a segment
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MatchInfo {
    /// Match type
    pub match_type: MatchType,
    /// Match percentage (0-102)
    #[serde(rename = "match_percentage", alias = "score")]
    pub score: u8,
    /// Source TM ID
    pub tm_id: Uuid,
    /// Source TU ID
    pub tu_id: Uuid,
    /// Whether this came from client TM (vs master TM)
    pub from_client_tm: bool,
    /// Original source text from TM (for fuzzy matches)
    pub original_source: Option<String>,
}

/// Type of TM match
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum MatchType {
    /// 102% - both preceding and following context match
    #[serde(rename = "context_102", alias = "contextdouble")]
    ContextDouble,
    /// 101% - preceding context matches
    #[serde(rename = "context_101", alias = "contextsingle")]
    ContextSingle,
    /// 100% - exact text match
    Exact,
    /// 100% on the words, but recorded against a conflicting speaker or
    /// narrative phase, so it carries the out-of-scope penalty.
    #[serde(rename = "exact_out_of_voice")]
    ExactOutOfVoice,
    /// 75-99% - fuzzy match
    Fuzzy,
    /// Machine translation
    #[serde(rename = "mt", alias = "machinetranslation")]
    MachineTranslation,
    /// No match found
    #[serde(rename = "none", alias = "nomatch")]
    NoMatch,
}

impl MatchType {
    /// Get the base score for this match type
    pub fn base_score(&self) -> u8 {
        match self {
            Self::ContextDouble => 102,
            Self::ContextSingle => 101,
            Self::Exact => 100,
            // Variable: the words scored 100 and the out-of-scope penalty was
            // then subtracted, so the stored score is the authority.
            Self::ExactOutOfVoice => 0,
            Self::Fuzzy => 0, // Variable
            Self::MachineTranslation => 0,
            Self::NoMatch => 0,
        }
    }
}

/// Segment note/comment
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SegmentNote {
    pub id: Uuid,
    pub content: String,
    pub author: Option<String>,
    pub created_at: DateTime<Utc>,
    pub note_type: NoteType,
}

impl SegmentNote {
    pub fn new(content: String, note_type: NoteType) -> Self {
        Self {
            id: Uuid::new_v4(),
            content,
            author: None,
            created_at: Utc::now(),
            note_type,
        }
    }
}

/// Type of segment note
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum NoteType {
    /// General comment
    Comment,
    /// Instruction from client/PM
    Instruction,
    /// Warning or issue
    Warning,
    /// Context information
    Context,
}

/// Segment metadata
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SegmentMetadata {
    /// Original segment ID from source file (e.g., XLIFF trans-unit id)
    pub original_id: Option<String>,
    /// Context group (e.g., for software strings)
    pub context_group: Option<String>,
    /// Resname or key
    pub resname: Option<String>,
    /// Maximum length constraint
    pub max_length: Option<u32>,
    /// Size unit for max_length (char, byte, pixel)
    pub size_unit: Option<String>,
    /// State qualifier from XLIFF
    pub state_qualifier: Option<String>,
    /// Custom properties
    #[serde(default)]
    pub properties: std::collections::HashMap<String, String>,
}

/// Inline tag within segment text
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InlineTag {
    /// Tag type
    pub tag_type: InlineTagType,
    /// Tag ID for pairing
    pub id: String,
    /// Original markup
    pub original: String,
    /// Position in source text
    pub source_position: usize,
    /// Position in target text (if placed)
    pub target_position: Option<usize>,
}

/// Type of inline tag
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InlineTagType {
    /// Paired begin tag (e.g., <b>)
    Begin,
    /// Paired end tag (e.g., </b>)
    End,
    /// Standalone tag (e.g., <br/>)
    Standalone,
    /// Placeholder (e.g., {0}, %s)
    Placeholder,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_word_count_english() {
        assert_eq!(count_words("Hello world"), 2);
        assert_eq!(count_words("The quick brown fox"), 4);
        assert_eq!(count_words(""), 0);
        assert_eq!(count_words("   "), 0);
    }

    #[test]
    fn test_word_count_cjk() {
        assert_eq!(count_words("こんにちは"), 5); // 5 hiragana characters
        assert_eq!(count_words("你好世界"), 4); // 4 Chinese characters
        assert_eq!(count_words("안녕하세요"), 5); // 5 Korean syllables
    }

    #[test]
    fn test_segment_status() {
        let file_id = Uuid::new_v4();
        let project_id = Uuid::new_v4();
        let mut segment = Segment::new(file_id, project_id, 0, "Hello".to_string());

        assert_eq!(segment.status, SegmentStatus::Draft);
        assert!(!segment.is_translated());

        segment.set_target("Bonjour".to_string());
        assert_eq!(segment.status, SegmentStatus::Translated);
        assert!(segment.is_translated());

        segment.set_target(String::new());
        assert!(!segment.target_present);

        segment.status = SegmentStatus::Draft;
        segment.set_target_state(TargetState::present(String::new()));
        assert!(segment.is_translated());
        assert_eq!(segment.target, "");

        segment.confirm();
        assert_eq!(segment.status, SegmentStatus::Reviewed);
    }

    #[test]
    fn serialized_shape_matches_shared_typescript_fixture() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../../src/types/segment.contract.json"))
                .unwrap();
        let mut segment = Segment::new(Uuid::nil(), Uuid::nil(), 1, "Hello".to_string());
        segment.set_target("Bonjour".to_string());
        segment.match_info = Some(MatchInfo {
            match_type: MatchType::Exact,
            score: 100,
            tm_id: Uuid::nil(),
            tu_id: Uuid::nil(),
            from_client_tm: false,
            original_source: Some("Hello".to_string()),
        });
        segment
            .notes
            .push(SegmentNote::new("note".to_string(), NoteType::Context));
        segment
            .notes
            .push(SegmentNote::new("warning".to_string(), NoteType::Warning));
        let encoded = serde_json::to_value(segment).unwrap();
        assert_exact_keys(&encoded, &fixture);
        assert_exact_keys(&encoded["metadata"], &fixture["metadata"]);
        assert_exact_keys(&encoded["match_info"], &fixture["match_info"]);
        assert_eq!(encoded["match_info"]["match_percentage"], 100);
        assert_eq!(encoded["match_info"]["from_client_tm"], false);
        assert_eq!(encoded["match_info"]["original_source"], "Hello");
        assert_eq!(encoded["notes"].as_array().unwrap().len(), 2);
        for (actual, expected) in encoded["notes"]
            .as_array()
            .unwrap()
            .iter()
            .zip(fixture["notes"].as_array().unwrap())
        {
            assert_exact_keys(actual, expected);
        }
        assert!(encoded["modified_by"].is_null());
    }

    #[test]
    fn segment_wire_requires_consistent_target_presence() {
        let mut segment = Segment::new(Uuid::new_v4(), Uuid::new_v4(), 0, "source".into());
        segment.set_target("target".into());
        let fixture = serde_json::to_value(segment).unwrap();
        let valid: Segment = serde_json::from_value(fixture.clone()).unwrap();
        assert!(valid.target_present);

        let mut missing = fixture.clone();
        missing.as_object_mut().unwrap().remove("target_present");
        assert!(serde_json::from_value::<Segment>(missing).is_err());

        let mut invalid = fixture;
        invalid["target_present"] = serde_json::json!(false);
        assert!(serde_json::from_value::<Segment>(invalid).is_err());
    }

    fn assert_exact_keys(actual: &serde_json::Value, expected: &serde_json::Value) {
        let actual = actual.as_object().expect("serialized object");
        let expected = expected.as_object().expect("fixture object");
        assert_eq!(
            actual.keys().collect::<std::collections::BTreeSet<_>>(),
            expected.keys().collect::<std::collections::BTreeSet<_>>()
        );
    }
}
