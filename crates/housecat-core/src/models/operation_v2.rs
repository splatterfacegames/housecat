//! Schema-2 target-state operation DTOs.
//!
//! These types are deliberately additive. They describe the explicit target
//! presence contract without changing the schema-1 operation wire format.

use std::fmt;

use serde::{
    de::{DeserializeOwned, MapAccess, Visitor},
    Deserialize, Deserializer, Serialize,
};
use uuid::Uuid;

use super::{
    ActorId, BatchEditIntent, DraftKey, FieldChange, MatchInfo, NewNote, OperationId,
    RevisionToken, SegmentNote, SegmentSnapshot, SegmentStatus, VoiceAssignment,
};

/// A target's semantic state. The text remains the sole text authority; the
/// boolean distinguishes an absent target from an intentionally empty one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetState {
    target: String,
    target_present: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TargetStateError {
    #[error("an absent target must have empty text")]
    AbsentTargetMustBeEmpty,
    #[error("a present empty target cannot be represented by schema-1")]
    PresentEmptyCannotProjectToLegacy,
}

impl TargetState {
    pub fn try_new(target: String, target_present: bool) -> Result<Self, TargetStateError> {
        if !target_present && !target.is_empty() {
            return Err(TargetStateError::AbsentTargetMustBeEmpty);
        }
        Ok(Self {
            target,
            target_present,
        })
    }

    pub fn absent() -> Self {
        Self {
            target: String::new(),
            target_present: false,
        }
    }

    pub fn present(target: String) -> Self {
        Self {
            target,
            target_present: true,
        }
    }

    pub fn target(&self) -> &str {
        &self.target
    }

    pub fn is_present(&self) -> bool {
        self.target_present
    }

    /// Legacy rows cannot distinguish the two empty states.
    pub fn from_legacy(target: String) -> Self {
        if target.is_empty() {
            Self::absent()
        } else {
            Self::present(target)
        }
    }

    /// Schema-1 has no representation for an intentional empty target.
    pub fn try_into_legacy(self) -> Result<String, TargetStateError> {
        if self.target_present && self.target.is_empty() {
            return Err(TargetStateError::PresentEmptyCannotProjectToLegacy);
        }
        Ok(self.target)
    }
}

/// Explicit schema-2 target intent. `Set("")` is present-empty; `Unset` is
/// absent. This must never be used to reinterpret [`FieldChange`] in schema-1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum TargetChangeV2 {
    Keep,
    Set(String),
    Unset,
}

impl Default for TargetChangeV2 {
    fn default() -> Self {
        Self::Keep
    }
}

impl TargetChangeV2 {
    pub fn is_keep(&self) -> bool {
        matches!(self, Self::Keep)
    }

    pub fn apply(&self, state: &TargetState) -> TargetState {
        match self {
            Self::Keep => state.clone(),
            Self::Set(target) => TargetState::present(target.clone()),
            Self::Unset => TargetState::absent(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SegmentPatchV2 {
    #[serde(default)]
    pub target: TargetChangeV2,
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

impl SegmentPatchV2 {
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditSegmentRequestV2 {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub segment_id: Uuid,
    pub expected_revision: RevisionToken,
    pub patch: SegmentPatchV2,
    pub draft_key: Option<DraftKey>,
}

/// Schema-2 snapshot. `target_present` is required and independently checked;
/// it is never defaulted from the target string.
#[derive(Debug, Clone, Serialize)]
pub struct SegmentSnapshotV2 {
    pub segment_id: Uuid,
    pub revision: RevisionToken,
    pub target: String,
    pub target_present: bool,
    pub status: SegmentStatus,
    pub notes: Vec<SegmentNote>,
    pub locked: bool,
    pub staged: bool,
    pub match_info: Option<MatchInfo>,
    pub voice: VoiceAssignment,
    pub modified_by: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSegmentSnapshotV2 {
    segment_id: Uuid,
    revision: RevisionToken,
    target: String,
    target_present: bool,
    status: SegmentStatus,
    notes: Vec<SegmentNote>,
    locked: bool,
    staged: bool,
    match_info: Option<MatchInfo>,
    voice: VoiceAssignment,
    modified_by: Option<String>,
}

impl<'de> Deserialize<'de> for SegmentSnapshotV2 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawSegmentSnapshotV2::deserialize(deserializer)?;
        Self::try_new(
            raw.segment_id,
            raw.revision,
            raw.target,
            raw.target_present,
            raw.status,
            raw.notes,
            raw.locked,
            raw.staged,
            raw.match_info,
            raw.voice,
            raw.modified_by,
        )
        .map_err(serde::de::Error::custom)
    }
}

impl SegmentSnapshotV2 {
    #[allow(clippy::too_many_arguments)]
    pub fn try_new(
        segment_id: Uuid,
        revision: RevisionToken,
        target: String,
        target_present: bool,
        status: SegmentStatus,
        notes: Vec<SegmentNote>,
        locked: bool,
        staged: bool,
        match_info: Option<MatchInfo>,
        voice: VoiceAssignment,
        modified_by: Option<String>,
    ) -> Result<Self, TargetStateError> {
        TargetState::try_new(target.clone(), target_present)?;
        Ok(Self {
            segment_id,
            revision,
            target,
            target_present,
            status,
            notes,
            locked,
            staged,
            match_info,
            voice,
            modified_by,
        })
    }

    /// Re-check the cross-field invariant because public DTO fields can be
    /// mutated after construction by a caller assembling an operation.
    pub fn validate(&self) -> Result<(), TargetStateError> {
        TargetState::try_new(self.target.clone(), self.target_present).map(|_| ())
    }

    pub fn target_state(&self) -> Result<TargetState, TargetStateError> {
        TargetState::try_new(self.target.clone(), self.target_present)
    }

    pub fn lift_legacy(snapshot: SegmentSnapshot) -> Self {
        let state = TargetState::from_legacy(snapshot.target);
        Self {
            segment_id: snapshot.segment_id,
            revision: snapshot.revision,
            target: state.target().to_owned(),
            target_present: state.is_present(),
            status: snapshot.status,
            notes: snapshot.notes,
            locked: snapshot.locked,
            staged: snapshot.staged,
            match_info: snapshot.match_info,
            voice: snapshot.voice,
            modified_by: snapshot.modified_by,
        }
    }

    pub fn project_legacy(&self) -> Result<SegmentSnapshot, TargetStateError> {
        let target = self.target_state()?.try_into_legacy()?;
        Ok(SegmentSnapshot {
            segment_id: self.segment_id,
            revision: self.revision,
            target,
            status: self.status,
            notes: self.notes.clone(),
            locked: self.locked,
            staged: self.staged,
            match_info: self.match_info.clone(),
            voice: self.voice.clone(),
            modified_by: self.modified_by.clone(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditReceiptV2 {
    pub changed: bool,
    pub segment: SegmentSnapshotV2,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchSegmentPatchV2 {
    pub segment_id: Uuid,
    pub expected_revision: RevisionToken,
    pub patch: SegmentPatchV2,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchSegmentEditRequestV2 {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub intent: BatchEditIntent,
    pub project_id: Uuid,
    pub changes: Vec<BatchSegmentPatchV2>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SegmentChangeReceiptV2 {
    pub segment_id: Uuid,
    pub changed: bool,
    pub before: SegmentSnapshotV2,
    pub after: SegmentSnapshotV2,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchEditReceiptV2 {
    pub changes: Vec<SegmentChangeReceiptV2>,
}

/// JSON parsed as a tree which preserves map entries long enough to reject a
/// duplicate before converting to `serde_json::Value` (which would collapse
/// it). It is used only by schema-2 strict patch fields.
enum StrictJson {
    Null,
    Bool(bool),
    Number(serde_json::Number),
    String(String),
    Array(Vec<StrictJson>),
    Object(Vec<(String, StrictJson)>),
}

impl<'de> Deserialize<'de> for StrictJson {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct StrictJsonVisitor;

        impl<'de> Visitor<'de> for StrictJsonVisitor {
            type Value = StrictJson;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON value")
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(StrictJson::Null)
            }

            fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(StrictJson::Bool(value))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(StrictJson::Number(value.into()))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(StrictJson::Number(value.into()))
            }

            fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                serde_json::Number::from_f64(value)
                    .map(StrictJson::Number)
                    .ok_or_else(|| E::custom("non-finite JSON number"))
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(StrictJson::String(value.to_owned()))
            }

            fn visit_string<E>(self, value: String) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(StrictJson::String(value))
            }

            fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                let mut values = Vec::new();
                while let Some(value) = sequence.next_element()? {
                    values.push(value);
                }
                Ok(StrictJson::Array(values))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut entries = Vec::new();
                while let Some((key, value)) = map.next_entry()? {
                    entries.push((key, value));
                }
                Ok(StrictJson::Object(entries))
            }
        }

        deserializer.deserialize_any(StrictJsonVisitor)
    }
}

impl StrictJson {
    fn into_value(self) -> Result<serde_json::Value, String> {
        match self {
            Self::Null => Ok(serde_json::Value::Null),
            Self::Bool(value) => Ok(serde_json::Value::Bool(value)),
            Self::Number(value) => Ok(serde_json::Value::Number(value)),
            Self::String(value) => Ok(serde_json::Value::String(value)),
            Self::Array(values) => values
                .into_iter()
                .map(Self::into_value)
                .collect::<Result<Vec<_>, _>>()
                .map(serde_json::Value::Array),
            Self::Object(entries) => {
                let mut object = serde_json::Map::new();
                for (key, value) in entries {
                    if object.contains_key(&key) {
                        return Err(format!("duplicate JSON field: {key}"));
                    }
                    object.insert(key, value.into_value()?);
                }
                Ok(serde_json::Value::Object(object))
            }
        }
    }
}

fn deserialize_strict_change<'de, D, T>(deserializer: D) -> Result<FieldChange<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Serialize,
{
    let raw = StrictJson::deserialize(deserializer)?
        .into_value()
        .map_err(serde::de::Error::custom)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    const V1_SNAPSHOT: &str =
        include_str!("../../../../tests/fixtures/target-state/v1-rich-snapshot.json");
    const V1_PATCH: &str =
        include_str!("../../../../tests/fixtures/target-state/v1-rich-patch.json");
    const V1_EDIT: &str =
        include_str!("../../../../tests/fixtures/target-state/v1-edit-request.json");
    const V1_BATCH: &str =
        include_str!("../../../../tests/fixtures/target-state/v1-batch-receipt.json");
    const V2_PATCH: &str =
        include_str!("../../../../tests/fixtures/target-state/v2-rich-patch.json");
    const V2_RECEIPT: &str =
        include_str!("../../../../tests/fixtures/target-state/v2-batch-receipt.json");

    fn json<T: Serialize>(value: &T) -> serde_json::Value {
        serde_json::to_value(value).unwrap()
    }

    #[test]
    fn target_state_preserves_all_transitions_and_refuses_invalid_legacy_projection() {
        let absent = TargetState::absent();
        assert!(!absent.is_present());
        assert_eq!(TargetChangeV2::Keep.apply(&absent), absent);
        let empty = TargetChangeV2::Set(String::new()).apply(&absent);
        assert!(empty.is_present());
        assert_eq!(empty.target(), "");
        assert_eq!(
            empty.clone().try_into_legacy(),
            Err(TargetStateError::PresentEmptyCannotProjectToLegacy)
        );
        assert_eq!(TargetChangeV2::Unset.apply(&empty), TargetState::absent());
        assert!(matches!(
            TargetState::try_new("text".into(), false),
            Err(TargetStateError::AbsentTargetMustBeEmpty)
        ));
        assert!(!TargetState::from_legacy(String::new()).is_present());
        assert_eq!(
            TargetState::from_legacy("text".into())
                .try_into_legacy()
                .unwrap(),
            "text"
        );
    }

    #[test]
    fn schema_one_fixtures_stay_exact_and_reject_schema_two_fields() {
        let snapshot: SegmentSnapshot = serde_json::from_str(V1_SNAPSHOT).unwrap();
        let patch: super::FieldChange<String> = serde_json::from_str("{\"set\":\"x\"}").unwrap();
        let request: super::super::EditSegmentRequest = serde_json::from_str(V1_EDIT).unwrap();
        let receipt: super::super::BatchEditReceipt = serde_json::from_str(V1_BATCH).unwrap();
        assert_eq!(
            json(&snapshot),
            serde_json::from_str::<serde_json::Value>(V1_SNAPSHOT).unwrap()
        );
        assert_eq!(json(&request), serde_json::from_str::<serde_json::Value>(V1_EDIT).unwrap());
        assert_eq!(json(&receipt), serde_json::from_str::<serde_json::Value>(V1_BATCH).unwrap());
        assert_eq!(json(&patch), serde_json::json!({"set":"x"}));
        let patch_value: serde_json::Value = serde_json::from_str(V1_PATCH).unwrap();
        let rich_patch: super::super::SegmentPatch =
            serde_json::from_value(patch_value.clone()).unwrap();
        assert_eq!(json(&rich_patch), patch_value);
        assert!(
            serde_json::from_str::<super::super::SegmentPatch>("{\"target\":\"unset\"}").is_err()
        );
        assert!(serde_json::from_str::<SegmentSnapshot>("{\"segment_id\":\"00000000-0000-4000-8000-000000000001\",\"revision\":1,\"target\":\"\",\"target_present\":false,\"status\":\"draft\",\"notes\":[],\"locked\":false,\"staged\":false,\"match_info\":null,\"voice\":{\"speaker_raw\":null,\"speaker_id\":null,\"speaker_source\":null,\"phase_id\":null,\"phase_source\":null},\"modified_by\":null}").is_err());
    }

    #[test]
    fn schema_two_wire_and_snapshot_invariants_are_strict() {
        assert_eq!(json(&TargetChangeV2::Keep), serde_json::json!("keep"));
        assert_eq!(
            json(&TargetChangeV2::Set(String::new())),
            serde_json::json!({"set":""})
        );
        assert_eq!(json(&TargetChangeV2::Unset), serde_json::json!("unset"));
        assert!(serde_json::from_str::<TargetChangeV2>("{\"set\":\"x\",\"extra\":true}").is_err());
        assert!(serde_json::from_str::<TargetChangeV2>("{\"set\":\"x\",\"set\":\"y\"}").is_err());
        let receipt: BatchEditReceiptV2 = serde_json::from_str(V2_RECEIPT).unwrap();
        assert_eq!(
            json(&receipt),
            serde_json::from_str::<serde_json::Value>(V2_RECEIPT).unwrap()
        );
        let patch: SegmentPatchV2 = serde_json::from_str(V2_PATCH).unwrap();
        assert_eq!(json(&patch), serde_json::from_str::<serde_json::Value>(V2_PATCH).unwrap());
        assert!(
            serde_json::from_str::<SegmentPatchV2>("{\"notes\":{\"set\":[],\"extra\":true}}")
                .is_err()
        );
        assert!(serde_json::from_str::<SegmentPatchV2>(
            "{\"match_info\":{\"set\":{},\"extra\":true}}"
        )
        .is_err());
        assert!(
            serde_json::from_str::<SegmentPatchV2>("{\"notes\":{\"set\":[],\"set\":[]}}").is_err()
        );
        assert!(serde_json::from_str::<SegmentPatchV2>(
            "{\"notes\":{\"set\":[{\"id\":\"10000000-0000-4000-8000-000000000002\",\"id\":\"10000000-0000-4000-8000-000000000003\"}]}}"
        )
        .is_err());
        assert!(serde_json::from_str::<SegmentPatchV2>(
            "{\"match_info\":{\"set\":{\"match_type\":\"exact\",\"match_type\":\"fuzzy\"}}}"
        )
        .is_err());
        let original: serde_json::Value = serde_json::from_str(V2_RECEIPT).unwrap();
        let mut absent_nonempty_value = original.clone();
        let after = absent_nonempty_value["changes"][0]["after"]
            .as_object_mut()
            .unwrap();
        after.insert("target".to_owned(), serde_json::json!("nonempty"));
        after.insert("target_present".to_owned(), serde_json::json!(false));
        assert_ne!(absent_nonempty_value, original);
        let absent_nonempty = serde_json::to_string(&absent_nonempty_value).unwrap();
        assert!(serde_json::from_str::<BatchEditReceiptV2>(&absent_nonempty).is_err());
        let mut missing_value = original.clone();
        missing_value["changes"][0]["after"]
            .as_object_mut()
            .unwrap()
            .remove("target_present");
        assert_ne!(missing_value, original);
        let missing = serde_json::to_string(&missing_value).unwrap();
        assert!(serde_json::from_str::<BatchEditReceiptV2>(&missing).is_err());
        let null_presence =
            V2_RECEIPT.replace("\"target_present\": true", "\"target_present\": null");
        assert_ne!(null_presence, V2_RECEIPT);
        assert!(serde_json::from_str::<BatchEditReceiptV2>(&null_presence).is_err());
        let non_boolean_presence =
            V2_RECEIPT.replace("\"target_present\": true", "\"target_present\": \"yes\"");
        assert_ne!(non_boolean_presence, V2_RECEIPT);
        assert!(serde_json::from_str::<BatchEditReceiptV2>(&non_boolean_presence).is_err());
        let duplicate_presence = V2_RECEIPT.replace(
            "\"target_present\": true",
            "\"target_present\": true, \"target_present\": true",
        );
        assert_ne!(duplicate_presence, V2_RECEIPT);
        assert!(serde_json::from_str::<BatchEditReceiptV2>(&duplicate_presence).is_err());
    }

    #[test]
    fn legacy_snapshot_lift_and_projection_are_lossless_except_for_present_empty() {
        let legacy: SegmentSnapshot = serde_json::from_str(V1_SNAPSHOT).unwrap();
        let lifted = SegmentSnapshotV2::lift_legacy(legacy);
        assert_eq!(
            json(&lifted.project_legacy().unwrap()),
            serde_json::from_str::<serde_json::Value>(V1_SNAPSHOT).unwrap()
        );
        let present_empty: BatchEditReceiptV2 = serde_json::from_str(V2_RECEIPT).unwrap();
        let snapshot = &present_empty.changes[0].after;
        assert!(matches!(
            snapshot.project_legacy(),
            Err(TargetStateError::PresentEmptyCannotProjectToLegacy)
        ));

        let mut invalid = snapshot.clone();
        invalid.target = "must be present".to_owned();
        invalid.target_present = false;
        assert!(matches!(
            invalid.validate(),
            Err(TargetStateError::AbsentTargetMustBeEmpty)
        ));
        assert!(matches!(
            invalid.target_state(),
            Err(TargetStateError::AbsentTargetMustBeEmpty)
        ));
        assert!(matches!(
            invalid.project_legacy(),
            Err(TargetStateError::AbsentTargetMustBeEmpty)
        ));
    }
}
