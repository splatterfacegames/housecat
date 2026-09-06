//! Durable edit-operation request and receipt types.

use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};
use uuid::Uuid;

use super::{AttributionSource, MatchInfo, NoteType, PhaseSource, SegmentNote, SegmentStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RevisionToken(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OperationId(pub Uuid);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ActorId(pub String);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ApplyOutcome<T> {
    Applied { operation_id: OperationId, value: T },
    Conflict { entity_ids: Vec<Uuid> },
    Rejected { code: String, message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldChange<T> {
    Keep,
    Set(T),
}

impl<T> Default for FieldChange<T> {
    fn default() -> Self {
        Self::Keep
    }
}

impl<T> FieldChange<T> {
    pub fn is_keep(&self) -> bool {
        matches!(self, Self::Keep)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SegmentPatch {
    #[serde(default)]
    pub target: FieldChange<String>,
    #[serde(default)]
    pub status: FieldChange<SegmentStatus>,
    #[serde(default, deserialize_with = "deserialize_strict_change")]
    pub notes: FieldChange<Vec<SegmentNote>>,
    #[serde(default)]
    pub locked: FieldChange<bool>,
    #[serde(default, deserialize_with = "deserialize_strict_change")]
    pub match_info: FieldChange<Option<MatchInfo>>,
    #[serde(default)]
    pub voice: FieldChange<VoiceAssignment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub append_note: Option<NewNote>,
}

impl SegmentPatch {
    pub fn is_empty(&self) -> bool {
        self.target.is_keep()
            && self.status.is_keep()
            && self.notes.is_keep()
            && self.locked.is_keep()
            && self.match_info.is_keep()
            && self.voice.is_keep()
            && self.append_note.is_none()
    }
}

/// Stable note-append intent. Identity, timestamp, and trusted author are
/// assigned inside the edit transaction after operation replay is checked.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewNote {
    pub content: String,
    pub note_type: NoteType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditSegmentRequest {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub segment_id: Uuid,
    pub expected_revision: RevisionToken,
    pub patch: SegmentPatch,
    pub draft_key: Option<DraftKey>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftKey {
    pub client_id: String,
    pub generation: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceAssignment {
    pub speaker_raw: Option<String>,
    pub speaker_id: Option<Uuid>,
    pub speaker_source: Option<AttributionSource>,
    pub phase_id: Option<Uuid>,
    pub phase_source: Option<PhaseSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SegmentSnapshot {
    pub segment_id: Uuid,
    pub revision: RevisionToken,
    pub target: String,
    pub status: SegmentStatus,
    pub notes: Vec<SegmentNote>,
    pub locked: bool,
    pub staged: bool,
    pub match_info: Option<MatchInfo>,
    pub voice: VoiceAssignment,
    pub modified_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditReceipt {
    pub changed: bool,
    pub segment: SegmentSnapshot,
}

fn deserialize_strict_change<'de, D, T>(deserializer: D) -> Result<FieldChange<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Serialize,
{
    let raw = serde_json::Value::deserialize(deserializer)?;
    let decoded: FieldChange<T> =
        serde_json::from_value(raw.clone()).map_err(serde::de::Error::custom)?;
    let normalized = serde_json::to_value(&decoded).map_err(serde::de::Error::custom)?;
    if raw != normalized {
        return Err(serde::de::Error::custom(
            "field change contains unsupported or non-canonical data",
        ));
    }
    Ok(decoded)
}
