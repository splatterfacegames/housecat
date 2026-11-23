//! Editable document variants: the shared representation frozen by
//! `docs/implementation/attack/l08-variants-contract.md`.
//!
//! A *unit* is a segment made addressable; a *variant* is one editable form
//! of it. A PO plural entry has one variant per `msgstr[N]`, an ordinary
//! segment has exactly one `Singular` variant. The point of the model is that
//! every form a translator can see has a persistent identity, a selector, a
//! revision, a receipt and a conflict rule — the four things a value hidden
//! in `SegmentMetadata.properties` does not have.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::operation::{ActorId, DraftKey, OperationId, RevisionToken};

/// How a variant is addressed *within* its unit.
///
/// Stored as its typed kind plus a JSON object, never as a concatenated
/// string: an ICU branch carries a free-text argument name and a JSON pointer
/// carries escaped tokens, so any delimiter one picked could occur inside a
/// component.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VariantSelector {
    /// The one form of an ordinary segment.
    Singular,
    /// GNU gettext `msgstr[index]`. The index is the identity; the position
    /// of the line in the file is not.
    PoPluralIndex { index: u32 },
    /// Reserved for an adapter that parses and validates ICU. Nothing in this
    /// slice produces one — a raw ICU message stays a single string target
    /// (contract §"Proposed shared representation", L03 owns the diagnostics).
    IcuBranch { argument: String, selector: String },
    /// RFC 6901 JSON Pointer. Reserved for the typed JSON adapter (contract
    /// step 5), which this slice does not implement.
    JsonPointer { pointer: String },
}

impl VariantSelector {
    /// The `selector_kind` column value.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Singular => "singular",
            Self::PoPluralIndex { .. } => "po_plural_index",
            Self::IcuBranch { .. } => "icu_branch",
            Self::JsonPointer { .. } => "json_pointer",
        }
    }

    /// True for the selector legacy single-string callers see as
    /// `Segment.target`: `Singular`, or plural form zero.
    pub fn is_legacy_projection(&self) -> bool {
        matches!(self, Self::Singular | Self::PoPluralIndex { index: 0 })
    }
}

/// The immutable external-structure witness for a unit. Used by import and
/// reconciliation to recognize the same entry across reimports; never a write
/// key, and never reduced to a concatenated string.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DocumentUnitKey {
    /// The typed gettext key.
    PoGettext {
        msgctxt: Option<String>,
        msgid: String,
        msgid_plural: Option<String>,
    },
    /// RFC 6901 pointer, for the future typed JSON adapter.
    JsonPointer { pointer: String },
    /// A format that has declared no typed identity yet.
    Opaque { value: String },
}

impl DocumentUnitKey {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::PoGettext { .. } => "po_gettext",
            Self::JsonPointer { .. } => "json_pointer",
            Self::Opaque { .. } => "opaque",
        }
    }
}

/// A variant's content. PO and JSON carry plain text with no inline-code
/// graph, so their adapters stay compatible with a plain-string view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariantContent {
    pub text: String,
    /// L06's inline-code graph, opaque here. No adapter in this slice accepts
    /// one, so a request that carries one is `invalid_content`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_codes: Option<serde_json::Value>,
}

impl VariantContent {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            inline_codes: None,
        }
    }
}

/// A unit as stored: the segment it *is*, its typed external identity, and
/// the epoch that guards its source and structure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentUnit {
    pub unit_id: Uuid,
    pub file_id: Uuid,
    pub format_identity: DocumentUnitKey,
    pub source_epoch: RevisionToken,
}

/// A variant as read back. `projects_segment_target` is true for the variant
/// whose text, presence and revision are stored in the `segments` row; for it
/// `content`/`revision` are read *through* that row, so there is exactly one
/// authority for the value and no mirror that can go stale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentVariant {
    pub variant_id: Uuid,
    pub unit_id: Uuid,
    pub selector: VariantSelector,
    pub display_order: u32,
    pub content: VariantContent,
    pub revision: RevisionToken,
    pub projects_segment_target: bool,
}

/// Contract §"Mutation and revision contract".
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditDocumentVariantRequest {
    pub operation_id: OperationId,
    pub actor_id: ActorId,
    pub file_id: Uuid,
    pub unit_id: Uuid,
    pub variant_id: Uuid,
    pub content: VariantContent,
    pub expected_variant_revision: RevisionToken,
    pub expected_source_epoch: RevisionToken,
    #[serde(default)]
    pub draft_key: Option<DraftKey>,
}

/// Contract §"Mutation and revision contract". The durable acknowledgement:
/// the only thing that may advance a queued successor's expected variant
/// revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditDocumentVariantReceipt {
    pub operation_id: OperationId,
    pub unit_id: Uuid,
    pub variant_id: Uuid,
    pub changed: bool,
    pub variant_revision: RevisionToken,
    pub source_epoch: RevisionToken,
    pub file_snapshot_revision: RevisionToken,
}

/// What a caller needs to list and select the forms of one unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentUnitVariants {
    pub unit: DocumentUnit,
    pub file_snapshot_revision: RevisionToken,
    pub variants: Vec<DocumentVariant>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selector_json_is_typed_not_concatenated() {
        let icu = VariantSelector::IcuBranch {
            argument: "count\":\"".into(),
            selector: "other".into(),
        };
        let encoded = serde_json::to_string(&icu).unwrap();
        // A delimiter inside a component survives, because the encoding
        // escapes it instead of pretending it cannot occur.
        assert_eq!(
            serde_json::from_str::<VariantSelector>(&encoded).unwrap(),
            icu
        );
        assert_ne!(
            encoded,
            serde_json::to_string(&VariantSelector::IcuBranch {
                argument: "count".into(),
                selector: "\":\"other".into(),
            })
            .unwrap()
        );
    }

    #[test]
    fn only_singular_and_plural_zero_project_onto_segment_target() {
        assert!(VariantSelector::Singular.is_legacy_projection());
        assert!(VariantSelector::PoPluralIndex { index: 0 }.is_legacy_projection());
        assert!(!VariantSelector::PoPluralIndex { index: 1 }.is_legacy_projection());
        assert!(!VariantSelector::JsonPointer {
            pointer: "/title".into()
        }
        .is_legacy_projection());
    }

    #[test]
    fn po_gettext_identity_distinguishes_delimiter_bearing_components() {
        let left = DocumentUnitKey::PoGettext {
            msgctxt: Some("a\u{1}b".into()),
            msgid: "c".into(),
            msgid_plural: None,
        };
        let right = DocumentUnitKey::PoGettext {
            msgctxt: Some("a".into()),
            msgid: "b\u{1}c".into(),
            msgid_plural: None,
        };
        assert_ne!(
            serde_json::to_string(&left).unwrap(),
            serde_json::to_string(&right).unwrap()
        );
    }
}
