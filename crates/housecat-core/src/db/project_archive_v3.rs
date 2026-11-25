//! Format-3 project archive codec (packet L14-05): manifest, typed row
//! codec, member path rules, the portable collision comparison, explicit
//! ceilings, and the bounded ZIP writer/reader.
//!
//! This module knows nothing about the database. It turns already-selected
//! rows into exact member bytes and back, and refuses anything the contract
//! (`docs/implementation/attack/archive-successor-contract-proposal.md`,
//! "Candidate successor manifest and row encoding", "Paths, asset snapshot
//! and publication") does not admit. Orchestration — what to select, how to
//! restore — lives in `services::archive`. The format-2 archive in
//! `project_backup.rs` is untouched by this module; the two only meet at
//! [`peek_format`].
//!
//! A format-3 archive written from schema 11 has one of two table
//! inventories: the 34 tables of [`TABLE_ORDER`], or those followed by the
//! four Byron kit tables ([`TABLE_ORDER_KITS`]). [`table_inventory`] says why
//! the kit tables are an extension of the inventory and not a new format
//! number. An archive written from schema 10 has the inventory it always had
//! (35 or 39 tables, with the retired speaker-link table) and the older card
//! codec; both live in the old-archive reader, `db::legacy_archive`, which
//! also converts such an archive's links into aliases on restore.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use icu_casemap::CaseMapper;
use icu_normalizer::ComposingNormalizer;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

use crate::db::archive_store::{
    sha256_hex, AssetKind, AssetRole, DocumentContext, DocumentEpoch, EvidenceReference,
    OwnerRow, ProjectWitness, ProvenanceClassification, RetentionAnchor, AssetKey,
    DraftContextKey,
};
use crate::db::project_backup::{no_replace_rename, sync_directory, sync_file};

#[cfg(test)]
#[path = "project_archive_v3_tests.rs"]
mod project_archive_v3_tests;

// ---------------------------------------------------------------------------
// Constants and limits
// ---------------------------------------------------------------------------

/// Root allocation (packet L14-05): the successor is archive format 3.
pub const ARCHIVE_FORMAT: u32 = 3;
pub const MANIFEST_MEMBER: &str = "manifest.json";
pub const ARCHIVE_KIND_PROJECT: &str = "project";
/// The source schemas whose row codec this build registers.
pub const SUPPORTED_SOURCE_SCHEMAS: [i64; 2] = [crate::db::legacy_archive::V10_SOURCE_SCHEMA, CURRENT_SOURCE_SCHEMA];
/// The source schema this build writes.
pub const CURRENT_SOURCE_SCHEMA: i64 = 11;
/// The installation lineage a destination must still carry (contract:
/// `operation_dispatch_meta` singleton with `installed_schema 9`).
pub const REQUIRED_INSTALLED_SCHEMA: i64 = 9;

/// Every ceiling of the bounded profile (contract "Paths, asset snapshot
/// and publication"). Each is enforced explicitly and named on failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveLimits {
    pub max_members: usize,
    pub max_table_rows: usize,
    pub max_total_rows: usize,
    pub max_manifest_bytes: u64,
    pub max_table_bytes: u64,
    pub max_asset_bytes: u64,
    pub max_total_expanded_bytes: u64,
    pub max_compression_ratio: u64,
}

pub const ARCHIVE_LIMITS: ArchiveLimits = ArchiveLimits {
    max_members: 4096,
    max_table_rows: 1_000_000,
    max_total_rows: 2_000_000,
    max_manifest_bytes: 4 * 1024 * 1024,
    max_table_bytes: 64 * 1024 * 1024,
    max_asset_bytes: 256 * 1024 * 1024,
    max_total_expanded_bytes: 512 * 1024 * 1024,
    max_compression_ratio: 200,
};

/// Longest single path component and longest whole path the archive admits.
const MAX_PATH_COMPONENT_BYTES: usize = 255;
const MAX_PATH_BYTES: usize = 4096;

#[derive(Debug, Error)]
pub enum ArchiveV3Error {
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("archive: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("invalid format-3 archive: {0}")]
    Invalid(String),
    /// A ceiling was exceeded. `limit` names it.
    #[error("archive exceeds the {limit} limit: {detail}")]
    Limit { limit: &'static str, detail: String },
    /// The manifest declares a format this reader does not serve.
    #[error("unsupported archive format {0}: this reader serves format 3 only")]
    UnsupportedFormat(u32),
}

pub type ArchiveV3Result<T> = Result<T, ArchiveV3Error>;

pub(crate) fn invalid(message: impl Into<String>) -> ArchiveV3Error {
    ArchiveV3Error::Invalid(message.into())
}

fn limit(limit: &'static str, detail: impl Into<String>) -> ArchiveV3Error {
    ArchiveV3Error::Limit { limit, detail: detail.into() }
}

// ---------------------------------------------------------------------------
// Row values
// ---------------------------------------------------------------------------

/// One SQL value as the archive carries it: INTEGER is an exact signed-64
/// JSON integer, REAL a finite number, TEXT a strict UTF-8 string, NULL
/// null, BLOB exactly `{"blob":"<lowercase even-length hex>"}`.
/// `Structured` is admitted only for the columns of the six logical
/// relations that the contract defines as typed JSON objects/arrays.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
    Structured(serde_json::Value),
}

impl Eq for Value {}

impl Value {
    fn to_json(&self) -> ArchiveV3Result<serde_json::Value> {
        Ok(match self {
            Value::Null => serde_json::Value::Null,
            Value::Integer(v) => serde_json::Value::from(*v),
            Value::Real(v) => serde_json::Number::from_f64(*v)
                .map(serde_json::Value::Number)
                .ok_or_else(|| invalid("REAL value is not finite"))?,
            Value::Text(v) => serde_json::Value::String(v.clone()),
            Value::Blob(v) => serde_json::json!({ "blob": hex::encode(v) }),
            Value::Structured(v) => v.clone(),
        })
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_integer(&self) -> Option<i64> {
        match self {
            Value::Integer(v) => Some(*v),
            _ => None,
        }
    }

    /// Convert to a rusqlite value; structured values are stored as their
    /// compact JSON text, which is how the storage relations hold them.
    pub fn to_sql(&self) -> rusqlite::types::Value {
        match self {
            Value::Null => rusqlite::types::Value::Null,
            Value::Integer(v) => rusqlite::types::Value::Integer(*v),
            Value::Real(v) => rusqlite::types::Value::Real(*v),
            Value::Text(v) => rusqlite::types::Value::Text(v.clone()),
            Value::Blob(v) => rusqlite::types::Value::Blob(v.clone()),
            Value::Structured(v) => rusqlite::types::Value::Text(v.to_string()),
        }
    }

    /// Read a value from a row cell with the column's registered kind.
    /// Invalid UTF-8 TEXT fails instead of passing through lossily.
    pub fn from_sql(kind: ColumnKind, cell: rusqlite::types::ValueRef<'_>, what: &str) -> ArchiveV3Result<Value> {
        use rusqlite::types::ValueRef;
        Ok(match (kind, cell) {
            (_, ValueRef::Null) => Value::Null,
            (ColumnKind::Integer, ValueRef::Integer(v)) => Value::Integer(v),
            (ColumnKind::Real, ValueRef::Real(v)) if v.is_finite() => Value::Real(v),
            (ColumnKind::Real, ValueRef::Integer(v)) => Value::Real(v as f64),
            (ColumnKind::Text, ValueRef::Text(v)) => Value::Text(
                String::from_utf8(v.to_vec()).map_err(|_| invalid(format!("{what} is not valid UTF-8")))?,
            ),
            (ColumnKind::Blob, ValueRef::Blob(v)) => Value::Blob(v.to_vec()),
            (ColumnKind::Structured, ValueRef::Text(v)) => {
                let text = std::str::from_utf8(v).map_err(|_| invalid(format!("{what} is not valid UTF-8")))?;
                Value::Structured(
                    serde_json::from_str(text).map_err(|e| invalid(format!("{what} is not JSON: {e}")))?,
                )
            }
            (kind, other) => {
                return Err(invalid(format!(
                    "{what} has storage class {} but the codec registers {kind:?}",
                    other.data_type()
                )))
            }
        })
    }
}

/// One archived row: every registered column, by name.
pub type Row = BTreeMap<String, Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnKind {
    Integer,
    Real,
    Text,
    Blob,
    Structured,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnSpec {
    pub name: &'static str,
    pub kind: ColumnKind,
    pub nullable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableCodec {
    pub name: &'static str,
    pub columns: &'static [ColumnSpec],
    /// Primary/composite key columns, in key order.
    pub key: &'static [&'static str],
}

pub(crate) const fn col(name: &'static str, kind: ColumnKind, nullable: bool) -> ColumnSpec {
    ColumnSpec { name, kind, nullable }
}
pub(crate) const fn text(name: &'static str) -> ColumnSpec {
    col(name, ColumnKind::Text, false)
}
pub(crate) const fn text_n(name: &'static str) -> ColumnSpec {
    col(name, ColumnKind::Text, true)
}
pub(crate) const fn int(name: &'static str) -> ColumnSpec {
    col(name, ColumnKind::Integer, false)
}
const fn int_n(name: &'static str) -> ColumnSpec {
    col(name, ColumnKind::Integer, true)
}
const fn structured(name: &'static str) -> ColumnSpec {
    col(name, ColumnKind::Structured, false)
}
const fn structured_n(name: &'static str) -> ColumnSpec {
    col(name, ColumnKind::Structured, true)
}

/// The 28 project-content tables in the contract's fixed inventory order.
pub const CONTENT_TABLES: [&str; 28] = [
    "translation_memories",
    "translation_units",
    "glossaries",
    "glossary_entries",
    "projects",
    "project_files",
    "segments",
    "clients",
    "voice_profiles",
    "character_cards",
    "project_character_cards",
    "character_card_revisions",
    "rework_requests",
    "style_references",
    "project_tm_links",
    "project_glossary_links",
    "characters",
    "character_phases",
    "character_aliases",
    "project_characters",
    "character_phase_boundaries",
    "translation_prompts",
    "segment_revisions",
    "operations",
    "operation_changes",
    "edit_drafts",
    "operation_dispatches",
    "operation_dispatch_legacy",
];

/// The six logical archive relations, after the content tables.
pub const LOGICAL_TABLES: [&str; 6] = [
    "preserved_documents",
    "asset_versions",
    "operation_project_provenance",
    "draft_source_contexts",
    "asset_owner_events",
    "asset_retention_references",
];

/// Every table member, in the fixed inventory order the manifest uses.
pub const TABLE_ORDER: [&str; 34] = [
    "translation_memories",
    "translation_units",
    "glossaries",
    "glossary_entries",
    "projects",
    "project_files",
    "segments",
    "clients",
    "voice_profiles",
    "character_cards",
    "project_character_cards",
    "character_card_revisions",
    "rework_requests",
    "style_references",
    "project_tm_links",
    "project_glossary_links",
    "characters",
    "character_phases",
    "character_aliases",
    "project_characters",
    "character_phase_boundaries",
    "translation_prompts",
    "segment_revisions",
    "operations",
    "operation_changes",
    "edit_drafts",
    "operation_dispatches",
    "operation_dispatch_legacy",
    "preserved_documents",
    "asset_versions",
    "operation_project_provenance",
    "draft_source_contexts",
    "asset_owner_events",
    "asset_retention_references",
];

/// The four Byron kit tables (`services::byron_kit`), parents before
/// children. Only the archive of a project that holds kit rows has members
/// for them.
pub const KIT_TABLES: [&str; 4] = ["byron_kits", "byron_segment_chunks", "byron_kit_records", "byron_notes"];

/// The inventory of an archive that carries kits: [`TABLE_ORDER`] unchanged,
/// then [`KIT_TABLES`].
pub const TABLE_ORDER_KITS: [&str; 38] = [
    "translation_memories",
    "translation_units",
    "glossaries",
    "glossary_entries",
    "projects",
    "project_files",
    "segments",
    "clients",
    "voice_profiles",
    "character_cards",
    "project_character_cards",
    "character_card_revisions",
    "rework_requests",
    "style_references",
    "project_tm_links",
    "project_glossary_links",
    "characters",
    "character_phases",
    "character_aliases",
    "project_characters",
    "character_phase_boundaries",
    "translation_prompts",
    "segment_revisions",
    "operations",
    "operation_changes",
    "edit_drafts",
    "operation_dispatches",
    "operation_dispatch_legacy",
    "preserved_documents",
    "asset_versions",
    "operation_project_provenance",
    "draft_source_contexts",
    "asset_owner_events",
    "asset_retention_references",
    "byron_kits",
    "byron_segment_chunks",
    "byron_kit_records",
    "byron_notes",
];

/// The fixed table inventory a manifest with `tables` entries must list, or
/// `None` when no inventory has that many. The arity stays pinned: exactly
/// 34 tables, or exactly 38 with the kit tables, in exactly this order, for
/// an archive of schema 11; schema 10's inventories are the old-archive
/// reader's ([`crate::db::legacy_archive::v10_table_inventory`]).
///
/// The kit tables extend the format-3 inventory instead of taking a new
/// format number because of what the builds that predate them do with each.
/// Their adapters send every archive whose format is not 3 to the format-2
/// reader, which reports it as "manifest is corrupt": a false alarm about a
/// good backup. A format-3 manifest with 39 tables reaches their format-3
/// reader, which refuses it for what it is ("manifest lists 39 tables, the
/// codec has 35") and restores nothing. A project without kit rows is still
/// written with the 35 tables, exactly as before, so those builds go on
/// reading it.
pub fn table_inventory(schema: i64, tables: usize) -> Option<&'static [&'static str]> {
    if schema == crate::db::legacy_archive::V10_SOURCE_SCHEMA {
        return crate::db::legacy_archive::v10_table_inventory(tables);
    }
    if tables == TABLE_ORDER.len() {
        Some(&TABLE_ORDER)
    } else if tables == TABLE_ORDER_KITS.len() {
        Some(&TABLE_ORDER_KITS)
    } else {
        None
    }
}

macro_rules! codec {
    ($name:literal, [$($key:literal),+], [$($column:expr),+ $(,)?]) => {
        TableCodec { name: $name, columns: &[$($column),+], key: &[$($key),+] }
    };
}

const CODECS: [TableCodec; 38] = [
    codec!("translation_memories", ["id"], [
        text("id"), text("name"), text_n("description"), text("tm_type"), text("source_lang"), text("target_lang"),
        text("created_at"), text("modified_at"), int("entry_count"), text_n("client_id"),
    ]),
    codec!("translation_units", ["id"], [
        text("id"), text("tm_id"), text("source_lang"), text("target_lang"), text("source"), text("target"),
        text("source_normalized"), int("source_hash"), text_n("context_prev"), text_n("context_next"),
        int_n("context_prev_hash"), text("created_at"), text("modified_at"), text_n("last_used_at"),
        int("usage_count"), text_n("created_by"), text_n("origin"), int_n("quality"), text_n("metadata"),
        text_n("voice_character_key"), text_n("voice_phase_key"),
    ]),
    codec!("glossaries", ["id"], [
        text("id"), text("name"), text_n("description"), text("source_lang"), text("target_lang"),
        text("created_at"), text("modified_at"), int("entry_count"), text_n("subject"), text_n("client_id"),
    ]),
    codec!("glossary_entries", ["id"], [
        text("id"), text("glossary_id"), text("source_term"), text("target_term"), text_n("pos"), text("status"),
        text_n("source_definition"), text_n("target_definition"), text_n("source_example"), text_n("target_example"),
        text_n("forbidden_terms"), text_n("source_synonyms"), text_n("target_synonyms"), text_n("subject"),
        text_n("notes"), int("case_sensitive"), int("exact_match"), text("created_at"), text("modified_at"),
    ]),
    codec!("projects", ["id"], [
        text("id"), text("name"), text("source_lang"), text("target_lang"), text("created_at"), text("modified_at"),
        text("path"), text("settings"), text("stats"), text_n("client_id"),
    ]),
    codec!("project_files", ["id"], [
        text("id"), text("project_id"), text("filename"), text("format"), text("relative_path"), text("imported_at"),
        text("modified_at"), text("stats"), text("metadata"),
    ]),
    codec!("segments", ["id"], [
        text("id"), text("file_id"), text("project_id"), int("idx"), text("source"), text("target"),
        int("target_present"), text("status"), int("locked"), int("staged"), text_n("match_info"), text_n("notes"),
        text_n("metadata"), text("created_at"), text("modified_at"), text_n("modified_by"), text_n("speaker_raw"),
        text_n("speaker_id"), text_n("speaker_source"), text_n("phase_id"), text_n("phase_source"), int("edit_revision"),
    ]),
    codec!("clients", ["id"], [
        text("id"), text("name"), text_n("email"), text_n("notes"), text("created_at"),
        col("rate_per_word", ColumnKind::Real, true), text_n("currency"),
    ]),
    codec!("voice_profiles", ["id"], [
        text("id"), text("name"), text_n("description"), text_n("tone_keywords"), int("formality"), text_n("audience"),
        text_n("style_guidelines"), text_n("examples"), text_n("preferred_terms"), text_n("avoided_terms"),
        text_n("grammatical_person"), text_n("voice_preference"), text("created_at"), text("modified_at"),
    ]),
    codec!("character_cards", ["id"], [
        text("id"), text("project_id"), text("name"), text("data"), text_n("avatar_path"), int("revision"),
        text("created_at"), text("modified_at"), text_n("character_id"), text_n("phase_id"),
    ]),
    codec!("project_character_cards", ["project_id", "character_card_id"], [
        text("project_id"), text("character_card_id"),
    ]),
    codec!("character_card_revisions", ["card_id", "revision"], [
        text("card_id"), int("revision"), text("data"), text_n("note"), text("created_at"),
    ]),
    codec!("rework_requests", ["id"], [
        text("id"), text("project_id"), text("segment_id"), text("card_id"), int("card_revision"), text("status"),
        text("assignee"), text_n("note"), text("created_at"), text_n("resolved_at"),
    ]),
    codec!("style_references", ["id"], [
        text("id"), text("name"), text_n("description"), text_n("project_ids"), text_n("tm_ids"), int("max_examples"),
        text("created_at"),
    ]),
    codec!("project_tm_links", ["project_id", "tm_id"], [
        text("project_id"), text("tm_id"), int("priority"), int("read_only"),
    ]),
    codec!("project_glossary_links", ["project_id", "glossary_id"], [
        text("project_id"), text("glossary_id"), int("priority"),
    ]),
    codec!("characters", ["id"], [
        text("id"), text("key"), text("name"), text_n("series"), text_n("description"), int("is_placeholder"),
        text_n("default_phase_id"), text_n("notes"), text("created_at"), text("updated_at"),
    ]),
    codec!("character_phases", ["id"], [
        text("id"), text("character_id"), text("key"), int("phase_index"), text("name"), text_n("description"),
        text_n("card_format"), text_n("card_json"), text_n("voice_spec"), text("example_segment_ids"),
        text_n("legacy_file_id"), text("created_at"), text("updated_at"),
    ]),
    codec!("character_aliases", ["id"], [
        text("id"), text("character_id"), text_n("project_id"), text("alias"), text("alias_normalized"), text("created_at"),
    ]),
    codec!("project_characters", ["project_id", "character_id"], [
        text("project_id"), text("character_id"), text_n("default_phase_id"),
    ]),
    codec!("character_phase_boundaries", ["id"], [
        text("id"), text("project_id"), text("file_id"), text("character_id"), text("phase_id"), int("from_idx"),
        text_n("from_segment_id"), text_n("note"), text("decided_by"), text("created_at"),
    ]),
    codec!("translation_prompts", ["id"], [
        text("id"), text("name"), int("version"), text_n("model_target"), text("system_prompt"), text("user_template"),
        text("character_card_ids"), text_n("parent_id"), int("is_deleted"), text("created_at"), text("updated_at"),
    ]),
    codec!("segment_revisions", ["id"], [
        text("id"), text("segment_id"), int("version"), text("target_text"), int("target_present"), text("source_type"),
        text_n("character_card_id"), text_n("prompt_id"), text_n("notes"), text("created_at"), text_n("created_by"),
        text_n("operation_id"), int_n("edit_revision"),
    ]),
    codec!("operations", ["id"], [
        text("id"), text("kind"), text("actor_id"), int("request_schema"), text("request_sha256"), text("request_json"),
        text("outcome_json"), text("created_at"), text("committed_at"),
    ]),
    codec!("operation_changes", ["operation_id", "ordinal"], [
        text("operation_id"), int("ordinal"), text("entity_kind"), text("entity_id"), int_n("before_revision"),
        int_n("after_revision"), text_n("before_json"), text_n("after_json"),
    ]),
    codec!("edit_drafts", ["client_id", "segment_id"], [
        text("client_id"), text("project_id"), text("segment_id"), int("base_revision"), int("generation"),
        text("latest_target"), int("latest_target_present"), text_n("pending_operation_id"), int_n("pending_generation"),
        text_n("pending_request_json"), text("state"), text_n("error_code"), text("updated_at"),
    ]),
    codec!("operation_dispatches", ["operation_id"], [
        text("operation_id"), text("project_id"), text("kind"), text("actor_id"), int("request_schema"),
        text("request_sha256"), text("request_json"), text("state"), text("created_at"), text_n("completed_at"),
        text_n("acknowledged_at"),
    ]),
    codec!("operation_dispatch_legacy", ["operation_id"], [text("operation_id")]),
    // Logical relations (contract "Inclusion, references and storage records").
    codec!("preserved_documents", ["record_id"], [
        text("record_id"), text("file_id"), text("project_id"), text("role"), text("format_profile"),
        structured("document_epoch"), text("original_generation"), text("artifact_relative_path"),
        int("original_bytes"), text("original_sha256"), text("unit_manifest_sha256"), text("source_binding_manifest"),
    ]),
    codec!("asset_versions", ["owner_table", "owner_row_id", "kind", "generation"], [
        text("owner_project_id"), text("owner_table"), text("owner_row_id"), text("kind"), text("generation"),
        text("role"), text("storage_relative_path"), int("bytes"), text("sha256"),
    ]),
    codec!("operation_project_provenance", ["decision_id"], [
        text("operation_id"), text("decision_id"), int("decision_sequence"), text_n("supersedes_decision_id"),
        structured("classification"), text("kind"), int("request_schema"), text("actor_id"), text("request_sha256"),
        structured("document_context"), text("evidence_origin"), structured("evidence_references"),
        text("decided_by"), text("decided_at"),
    ]),
    codec!("draft_source_contexts", ["client_id", "project_id", "segment_id", "generation"], [
        text("client_id"), text("project_id"), text("segment_id"), int("generation"), text("file_id"),
        int("base_revision"), text("latest_target"), int("latest_target_present"), structured("binding"),
        text("captured_at"),
    ]),
    codec!("asset_owner_events", ["event_id"], [
        text("event_id"), text("project_id"), text("owner_table"), text("owner_row_id"), int("sequence"),
        text_n("previous_event_id"), text("action"), structured_n("before_row"), structured_n("after_row"),
        structured_n("before_asset"), structured_n("after_asset"), structured("project_witness"),
        structured("retained_draft_keys"), text("recorded_at"), text("evidence_origin"), structured("evidence"),
    ]),
    codec!("asset_retention_references", ["reference_id"], [
        text("reference_id"), text("project_id"), structured("asset"), text("owner_event_id"), structured("anchor"),
    ]),
    // The Byron kit tables. Every column is carried as the text the
    // database holds. `scope_json` and `row_json` are Byron's own JSON, and
    // a fact's fingerprint is taken over the row as the kit delivered it, so
    // neither is re-serialized through a typed codec.
    codec!("byron_kits", ["id"], [
        text("id"), text("project_id"), text("kit_path"), text("label"), text("scope_json"), text("generator"),
        text("tree_sha256"), text_n("glossary_id"), text("imported_at"),
    ]),
    codec!("byron_segment_chunks", ["segment_id"], [
        text("segment_id"), text("kit_id"), text("chunk_id"), text("position"), text("scene_id"),
    ]),
    codec!("byron_kit_records", ["kit_id", "kind", "record_id"], [
        text("kit_id"), text("kind"), text("record_id"), text("row_json"), text_n("fingerprint"),
    ]),
    codec!("byron_notes", ["id"], [
        text("id"), text("project_id"), text("kit_id"), text("target_kind"), text("target_id"), text("note"),
        text_n("segment_id"), text_n("position"), text_n("excerpt"), text_n("fact_fingerprint"), text("created_at"),
    ]),
];

/// The codec of a table as this build writes it (schema 11).
pub fn table_codec(name: &str) -> Option<&'static TableCodec> {
    CODECS.iter().find(|codec| codec.name == name)
}

/// The codec of a table in an archive written from `schema`: schema 10's
/// differ in the card table and the retired speaker-link table.
pub fn table_codec_for(schema: i64, name: &str) -> Option<&'static TableCodec> {
    if schema == crate::db::legacy_archive::V10_SOURCE_SCHEMA {
        if let Some(codec) = crate::db::legacy_archive::v10_codec(name) {
            return Some(codec);
        }
    }
    table_codec(name)
}

pub fn is_logical_table(name: &str) -> bool {
    LOGICAL_TABLES.contains(&name)
}

/// `(text column, presence column)` pairs the presence codec governs.
pub const PRESENCE_PAIRS: [(&str, &str, &str); 4] = [
    ("segments", "target", "target_present"),
    ("segment_revisions", "target_text", "target_present"),
    ("edit_drafts", "latest_target", "latest_target_present"),
    ("draft_source_contexts", "latest_target", "latest_target_present"),
];

fn is_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn parse_canonical_uuid(value: &str) -> Option<Uuid> {
    let parsed = Uuid::parse_str(value).ok()?;
    if parsed.is_nil() || parsed.to_string() != value {
        return None;
    }
    Some(parsed)
}

fn require_uuid_text(row: &Row, table: &str, column: &str) -> ArchiveV3Result<Uuid> {
    let text = row
        .get(column)
        .and_then(Value::as_text)
        .ok_or_else(|| invalid(format!("{table}.{column} must be a canonical UUID string")))?;
    parse_canonical_uuid(text).ok_or_else(|| invalid(format!("{table}.{column} {text:?} is not a canonical non-nil UUID")))
}

fn require_uuid_text_opt(row: &Row, table: &str, column: &str) -> ArchiveV3Result<()> {
    match row.get(column) {
        Some(Value::Null) => Ok(()),
        Some(Value::Text(text)) => parse_canonical_uuid(text)
            .map(|_| ())
            .ok_or_else(|| invalid(format!("{table}.{column} {text:?} is not a canonical non-nil UUID"))),
        _ => Err(invalid(format!("{table}.{column} must be a canonical UUID string or null"))),
    }
}

fn require_digest_text(row: &Row, table: &str, column: &str) -> ArchiveV3Result<()> {
    let text = row
        .get(column)
        .and_then(Value::as_text)
        .ok_or_else(|| invalid(format!("{table}.{column} must be a digest string")))?;
    if !is_digest(text) {
        return Err(invalid(format!("{table}.{column} is not a lowercase SHA-256 hex digest")));
    }
    Ok(())
}

fn require_nonempty_text(row: &Row, table: &str, column: &str) -> ArchiveV3Result<()> {
    match row.get(column).and_then(Value::as_text) {
        Some(text) if !text.is_empty() => Ok(()),
        _ => Err(invalid(format!("{table}.{column} must be a nonempty string"))),
    }
}

fn require_json_text(row: &Row, table: &str, column: &str) -> ArchiveV3Result<()> {
    let text = row
        .get(column)
        .and_then(Value::as_text)
        .ok_or_else(|| invalid(format!("{table}.{column} must be a string holding JSON")))?;
    serde_json::from_str::<serde_json::Value>(text)
        .map(|_| ())
        .map_err(|e| invalid(format!("{table}.{column} is not JSON: {e}")))
}

fn structured_of<'a>(row: &'a Row, table: &str, column: &str) -> ArchiveV3Result<&'a serde_json::Value> {
    match row.get(column) {
        Some(Value::Structured(value)) => Ok(value),
        _ => Err(invalid(format!("{table}.{column} must be a JSON object"))),
    }
}

fn typed<T: for<'de> Deserialize<'de>>(value: &serde_json::Value, what: &str) -> ArchiveV3Result<T> {
    serde_json::from_value(value.clone()).map_err(|e| invalid(format!("{what}: {e}")))
}

/// Domain validation beyond storage class: presence pairs, canonical
/// identities, digests, and the typed codecs of the logical relations.
fn validate_row_domain(codec: &TableCodec, row: &Row) -> ArchiveV3Result<()> {
    let table = codec.name;
    for (presence_table, text_column, presence_column) in PRESENCE_PAIRS {
        if presence_table != table {
            continue;
        }
        let present = row
            .get(presence_column)
            .and_then(Value::as_integer)
            .ok_or_else(|| invalid(format!("{table}.{presence_column} must be the integer 0 or 1")))?;
        let text = row
            .get(text_column)
            .and_then(Value::as_text)
            .ok_or_else(|| invalid(format!("{table}.{text_column} must be a string")))?;
        match present {
            0 if !text.is_empty() => {
                return Err(invalid(format!("{table}.{presence_column} is 0 but {text_column} is nonempty")))
            }
            0 | 1 => {}
            other => return Err(invalid(format!("{table}.{presence_column} is {other}, not 0 or 1"))),
        }
    }
    match table {
        "preserved_documents" => {
            for column in ["record_id", "file_id", "project_id", "original_generation"] {
                require_uuid_text(row, table, column)?;
            }
            for column in ["original_sha256", "unit_manifest_sha256"] {
                require_digest_text(row, table, column)?;
            }
            let role = row.get("role").and_then(Value::as_text).unwrap_or_default();
            if !matches!(role, "current" | "historical") {
                return Err(invalid(format!("{table}.role {role:?} is not current or historical")));
            }
            let epoch: DocumentEpoch = typed(structured_of(row, table, "document_epoch")?, "preserved_documents.document_epoch")?;
            let profile = row.get("format_profile").and_then(Value::as_text).unwrap_or_default();
            match profile {
                crate::db::archive_store::DOCX_PRESERVED_V1 => {
                    let generation = require_uuid_text(row, table, "original_generation")?;
                    match epoch {
                        DocumentEpoch::Uuid(epoch) if epoch == generation => {}
                        DocumentEpoch::Uuid(_) => {
                            return Err(invalid("docx_preserved_v1 requires original_generation == document_epoch"))
                        }
                        DocumentEpoch::Revision(_) => {
                            return Err(invalid("docx_preserved_v1 uses a UUID epoch; a revision epoch is never coerced"))
                        }
                    }
                }
                crate::db::archive_store::SDLXLIFF12_PRESERVED_V1 => {
                    return Err(invalid("sdlxliff12_preserved_v1 is reserved and not admitted"))
                }
                other => return Err(invalid(format!("unknown preserved format profile {other:?}"))),
            }
            let manifest = row.get("source_binding_manifest").and_then(Value::as_text).unwrap_or_default();
            if serde_json::from_str::<serde_json::Value>(manifest).is_err() {
                return Err(invalid("preserved_documents.source_binding_manifest is not JSON"));
            }
            let bytes = row.get("original_bytes").and_then(Value::as_integer).unwrap_or(-1);
            if bytes < 0 {
                return Err(invalid("preserved_documents.original_bytes is negative"));
            }
        }
        "asset_versions" => {
            for column in ["owner_project_id", "owner_row_id", "generation"] {
                require_uuid_text(row, table, column)?;
            }
            require_digest_text(row, table, "sha256")?;
            let kind = AssetKind::parse(row.get("kind").and_then(Value::as_text).unwrap_or_default())
                .map_err(|e| invalid(e.to_string()))?;
            let owner_table = row.get("owner_table").and_then(Value::as_text).unwrap_or_default();
            if kind.owner_table() != owner_table {
                return Err(invalid(format!("asset kind {} does not belong to {owner_table}", kind.as_str())));
            }
            let role = row.get("role").and_then(Value::as_text).unwrap_or_default();
            if !matches!(role, "current" | "historical") {
                return Err(invalid(format!("{table}.role {role:?} is not current or historical")));
            }
            if row.get("bytes").and_then(Value::as_integer).unwrap_or(-1) < 0 {
                return Err(invalid("asset_versions.bytes is negative"));
            }
            validate_portable_path(row.get("storage_relative_path").and_then(Value::as_text).unwrap_or_default())
                .map_err(|e| invalid(format!("asset_versions.storage_relative_path: {e}")))?;
        }
        "operation_project_provenance" => {
            for column in ["operation_id", "decision_id"] {
                require_uuid_text(row, table, column)?;
            }
            require_uuid_text_opt(row, table, "supersedes_decision_id")?;
            require_digest_text(row, table, "request_sha256")?;
            let sequence = row.get("decision_sequence").and_then(Value::as_integer).unwrap_or(-1);
            let supersedes = matches!(row.get("supersedes_decision_id"), Some(Value::Text(_)));
            if sequence < 0 || (sequence == 0) == supersedes {
                return Err(invalid("operation_project_provenance sequence/supersession disagree"));
            }
            let _: ProvenanceClassification = typed(structured_of(row, table, "classification")?, "classification")?;
            let context = structured_of(row, table, "document_context")?;
            DocumentContext::from_json(&context.to_string()).map_err(|e| invalid(format!("document_context: {e}")))?;
            let _: Vec<EvidenceReference> = typed(structured_of(row, table, "evidence_references")?, "evidence_references")?;
            let origin = row.get("evidence_origin").and_then(Value::as_text).unwrap_or_default();
            if !matches!(origin, "service" | "verified_legacy_evidence" | "operator_attestation") {
                return Err(invalid(format!("unknown evidence origin {origin:?}")));
            }
            if row.get("request_schema").and_then(Value::as_integer).unwrap_or(0) <= 0 {
                return Err(invalid("operation_project_provenance.request_schema must be positive"));
            }
        }
        "draft_source_contexts" => {
            for column in ["project_id", "segment_id", "file_id"] {
                require_uuid_text(row, table, column)?;
            }
            if row.get("generation").and_then(Value::as_integer).unwrap_or(-1) < 0
                || row.get("base_revision").and_then(Value::as_integer).unwrap_or(-1) < 0
            {
                return Err(invalid("draft_source_contexts generation/base_revision must be nonnegative"));
            }
            let binding = structured_of(row, table, "binding")?;
            let kind = binding.get("kind").and_then(serde_json::Value::as_str).unwrap_or_default();
            if !matches!(kind, "plain" | "preserved" | "legacy_unbound") {
                return Err(invalid(format!("draft_source_contexts.binding kind {kind:?} is unknown")));
            }
        }
        "asset_owner_events" => {
            for column in ["event_id", "project_id", "owner_row_id"] {
                require_uuid_text(row, table, column)?;
            }
            require_uuid_text_opt(row, table, "previous_event_id")?;
            let sequence = row.get("sequence").and_then(Value::as_integer).unwrap_or(-1);
            let has_previous = matches!(row.get("previous_event_id"), Some(Value::Text(_)));
            if sequence < 0 || (sequence == 0) == has_previous {
                return Err(invalid("asset_owner_events sequence/previous_event_id disagree"));
            }
            let owner_table = row.get("owner_table").and_then(Value::as_text).unwrap_or_default();
            if !matches!(owner_table, "project_files" | "character_cards") {
                return Err(invalid(format!("asset_owner_events.owner_table {owner_table:?} is unknown")));
            }
            let action = row.get("action").and_then(Value::as_text).unwrap_or_default();
            if !matches!(action, "adopt" | "attach" | "replace" | "remove_asset" | "delete" | "share" | "update" | "transfer") {
                return Err(invalid(format!("asset_owner_events.action {action:?} is unknown")));
            }
            for column in ["before_row", "after_row"] {
                if let Some(Value::Structured(value)) = row.get(column) {
                    let _: OwnerRow = typed(value, column)?;
                }
            }
            if matches!(row.get("before_row"), Some(Value::Null)) && matches!(row.get("after_row"), Some(Value::Null)) {
                return Err(invalid("asset_owner_events needs a before or an after row"));
            }
            for column in ["before_asset", "after_asset"] {
                if let Some(Value::Structured(value)) = row.get(column) {
                    let _: AssetKey = typed(value, column)?;
                }
            }
            let _: ProjectWitness = typed(structured_of(row, table, "project_witness")?, "project_witness")?;
            let _: Vec<DraftContextKey> = typed(structured_of(row, table, "retained_draft_keys")?, "retained_draft_keys")?;
            let _: Vec<EvidenceReference> = typed(structured_of(row, table, "evidence")?, "evidence")?;
            let origin = row.get("evidence_origin").and_then(Value::as_text).unwrap_or_default();
            if !matches!(origin, "service" | "verified_legacy_evidence" | "operator_attestation") {
                return Err(invalid(format!("unknown evidence origin {origin:?}")));
            }
        }
        "asset_retention_references" => {
            for column in ["reference_id", "project_id", "owner_event_id"] {
                require_uuid_text(row, table, column)?;
            }
            let _: AssetKey = typed(structured_of(row, table, "asset")?, "asset")?;
            let _: RetentionAnchor = typed(structured_of(row, table, "anchor")?, "anchor")?;
        }
        // Kit rows. The identities HouseCat mints are canonical UUIDs; the
        // ones Byron mints or keys by (chunk, scene, record and fact ids, and
        // the `hc-` note id a returns file is keyed by) are opaque nonempty
        // text, and the enumerations are the schema's CHECK constraints.
        "byron_kits" => {
            for column in ["id", "project_id"] {
                require_uuid_text(row, table, column)?;
            }
            require_uuid_text_opt(row, table, "glossary_id")?;
            require_digest_text(row, table, "tree_sha256")?;
            for column in ["kit_path", "label"] {
                require_nonempty_text(row, table, column)?;
            }
            require_json_text(row, table, "scope_json")?;
        }
        "byron_segment_chunks" => {
            for column in ["segment_id", "kit_id"] {
                require_uuid_text(row, table, column)?;
            }
            for column in ["chunk_id", "position", "scene_id"] {
                require_nonempty_text(row, table, column)?;
            }
        }
        "byron_kit_records" => {
            require_uuid_text(row, table, "kit_id")?;
            let kind = row.get("kind").and_then(Value::as_text).unwrap_or_default();
            if !matches!(kind, "entity" | "alias" | "fact") {
                return Err(invalid(format!("{table}.kind {kind:?} is not entity, alias or fact")));
            }
            require_nonempty_text(row, table, "record_id")?;
            require_json_text(row, table, "row_json")?;
        }
        "byron_notes" => {
            for column in ["project_id", "kit_id"] {
                require_uuid_text(row, table, column)?;
            }
            require_uuid_text_opt(row, table, "segment_id")?;
            let kind = row.get("target_kind").and_then(Value::as_text).unwrap_or_default();
            if !matches!(kind, "fact" | "chunk") {
                return Err(invalid(format!("{table}.target_kind {kind:?} is not fact or chunk")));
            }
            for column in ["id", "target_id", "note"] {
                require_nonempty_text(row, table, column)?;
            }
        }
        _ => {}
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Table member codec
// ---------------------------------------------------------------------------

fn key_of(codec: &TableCodec, row: &Row) -> Vec<Value> {
    codec.key.iter().map(|k| row.get(*k).cloned().unwrap_or(Value::Null)).collect()
}

fn compare_values(a: &Value, b: &Value) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (Value::Integer(x), Value::Integer(y)) => x.cmp(y),
        (Value::Text(x), Value::Text(y)) => x.cmp(y),
        (Value::Real(x), Value::Real(y)) => x.total_cmp(y),
        (Value::Null, Value::Null) => Ordering::Equal,
        (Value::Null, _) => Ordering::Less,
        (_, Value::Null) => Ordering::Greater,
        (Value::Integer(_), _) => Ordering::Less,
        (_, Value::Integer(_)) => Ordering::Greater,
        (Value::Text(_), _) => Ordering::Less,
        (_, Value::Text(_)) => Ordering::Greater,
        (x, y) => x.to_json().map(|v| v.to_string()).unwrap_or_default().cmp(&y.to_json().map(|v| v.to_string()).unwrap_or_default()),
    }
}

fn compare_keys(a: &[Value], b: &[Value]) -> std::cmp::Ordering {
    for (x, y) in a.iter().zip(b) {
        let ordering = compare_values(x, y);
        if ordering != std::cmp::Ordering::Equal {
            return ordering;
        }
    }
    a.len().cmp(&b.len())
}

/// Check a row against its codec: exact column set, storage class and
/// nullability, then the domain rules.
fn validate_row(codec: &TableCodec, row: &Row) -> ArchiveV3Result<()> {
    let table = codec.name;
    if row.len() != codec.columns.len() {
        let registered: BTreeSet<&str> = codec.columns.iter().map(|c| c.name).collect();
        for name in row.keys() {
            if !registered.contains(name.as_str()) {
                return Err(invalid(format!("{table} row carries unregistered field {name:?}")));
            }
        }
    }
    for column in codec.columns {
        let value = row
            .get(column.name)
            .ok_or_else(|| invalid(format!("{table} row is missing field {:?}", column.name)))?;
        let ok = match (column.kind, value) {
            (_, Value::Null) => column.nullable,
            (ColumnKind::Integer, Value::Integer(_)) => true,
            (ColumnKind::Real, Value::Real(v)) => v.is_finite(),
            (ColumnKind::Text, Value::Text(_)) => true,
            (ColumnKind::Blob, Value::Blob(_)) => true,
            // Any registered column may legitimately hold a BLOB in a
            // dynamically typed SQLite column; the codec keeps it exact.
            (ColumnKind::Text, Value::Blob(_)) => true,
            (ColumnKind::Structured, Value::Structured(v)) => v.is_object() || v.is_array(),
            _ => false,
        };
        if !ok {
            return Err(invalid(format!(
                "{table}.{} does not admit {value:?} (registered {:?}, nullable {})",
                column.name, column.kind, column.nullable
            )));
        }
    }
    for name in row.keys() {
        if !codec.columns.iter().any(|c| c.name == name) {
            return Err(invalid(format!("{table} row carries unregistered field {name:?}")));
        }
    }
    validate_row_domain(codec, row)
}

/// Serialize rows to the exact member bytes: `{"name":TABLE,"rows":[...]}`
/// with rows in deterministic key order and every field in sorted order.
pub fn encode_table_member(table: &str, rows: &[Row]) -> ArchiveV3Result<Vec<u8>> {
    let codec = table_codec(table).ok_or_else(|| invalid(format!("unknown archive table {table:?}")))?;
    let mut ordered: Vec<&Row> = rows.iter().collect();
    for row in &ordered {
        validate_row(codec, row)?;
    }
    ordered.sort_by(|a, b| compare_keys(&key_of(codec, a), &key_of(codec, b)));
    let mut seen: Vec<Vec<Value>> = Vec::with_capacity(ordered.len());
    for row in &ordered {
        let key = key_of(codec, row);
        if seen.last().is_some_and(|last| compare_keys(last, &key) == std::cmp::Ordering::Equal) {
            return Err(invalid(format!("{table} has duplicate row key {key:?}")));
        }
        seen.push(key);
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"{\"name\":");
    serde_json::to_writer(&mut out, table).map_err(|e| invalid(e.to_string()))?;
    out.extend_from_slice(b",\"rows\":[");
    for (index, row) in ordered.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        let mut object = serde_json::Map::new();
        for (name, value) in row.iter() {
            object.insert(name.clone(), value.to_json()?);
        }
        serde_json::to_writer(&mut out, &serde_json::Value::Object(object)).map_err(|e| invalid(e.to_string()))?;
    }
    out.extend_from_slice(b"]}");
    Ok(out)
}

/// Strict JSON object decoding: duplicate keys are an error, which
/// `serde_json::Map` would otherwise resolve silently.
struct StrictObject(serde_json::Map<String, serde_json::Value>);

impl<'de> Deserialize<'de> for StrictObject {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = StrictObject;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON object with unique keys")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut out = serde_json::Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if out.contains_key(&key) {
                        return Err(serde::de::Error::custom(format!("duplicate field {key:?}")));
                    }
                    let value: serde_json::Value = map.next_value()?;
                    out.insert(key, value);
                }
                Ok(StrictObject(out))
            }
        }
        deserializer.deserialize_map(V)
    }
}

/// Convert one JSON field into a typed value for its registered column.
fn value_from_json(column: &ColumnSpec, value: serde_json::Value, table: &str) -> ArchiveV3Result<Value> {
    let what = || format!("{table}.{}", column.name);
    Ok(match (column.kind, value) {
        (_, serde_json::Value::Null) => Value::Null,
        (ColumnKind::Integer, serde_json::Value::Number(n)) => {
            // serde_json parses `1.0` and `1e0` as floats, so `is_i64` is
            // exactly "written as an integer and within i64".
            Value::Integer(n.as_i64().ok_or_else(|| invalid(format!("{} is not an exact signed-64 integer", what())))?)
        }
        (ColumnKind::Real, serde_json::Value::Number(n)) => {
            let v = n.as_f64().ok_or_else(|| invalid(format!("{} is not a number", what())))?;
            if !v.is_finite() {
                return Err(invalid(format!("{} is not finite", what())));
            }
            Value::Real(v)
        }
        (ColumnKind::Text, serde_json::Value::String(s)) => Value::Text(s),
        (ColumnKind::Text | ColumnKind::Blob, serde_json::Value::Object(map)) => {
            if map.len() != 1 {
                return Err(invalid(format!("{} blob wrapper must have exactly one field", what())));
            }
            let hex_text = map
                .get("blob")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| invalid(format!("{} blob wrapper must be {{\"blob\":hex}}", what())))?;
            if hex_text.len() % 2 != 0 || !hex_text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
                return Err(invalid(format!("{} blob hex must be lowercase and even-length", what())));
            }
            Value::Blob(hex::decode(hex_text).map_err(|e| invalid(format!("{}: {e}", what())))?)
        }
        (ColumnKind::Structured, v @ (serde_json::Value::Object(_) | serde_json::Value::Array(_))) => Value::Structured(v),
        (kind, other) => {
            return Err(invalid(format!("{} does not admit {other} (registered {kind:?})", what())))
        }
    })
}

/// Decode one table member strictly: exact envelope, the named table only,
/// row limit checked while streaming, every row validated.
pub fn decode_table_member(table: &str, bytes: &[u8], limits: &ArchiveLimits) -> ArchiveV3Result<Vec<Row>> {
    decode_table_member_for(CURRENT_SOURCE_SCHEMA, table, bytes, limits)
}

/// [`decode_table_member`] with the codec of an archive written from `schema`.
pub fn decode_table_member_for(schema: i64, table: &str, bytes: &[u8], limits: &ArchiveLimits) -> ArchiveV3Result<Vec<Row>> {
    let codec = table_codec_for(schema, table).ok_or_else(|| invalid(format!("unknown archive table {table:?}")))?;
    if bytes.len() as u64 > limits.max_table_bytes {
        return Err(limit("table bytes", format!("{table} member is {} bytes", bytes.len())));
    }
    struct Envelope {
        name: String,
        rows: Vec<Row>,
    }
    struct EnvelopeSeed<'a> {
        codec: &'static TableCodec,
        limits: &'a ArchiveLimits,
    }
    impl<'de> serde::de::DeserializeSeed<'de> for EnvelopeSeed<'_> {
        type Value = Envelope;
        fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
            struct V<'a> {
                codec: &'static TableCodec,
                limits: &'a ArchiveLimits,
            }
            impl<'de> serde::de::Visitor<'de> for V<'_> {
                type Value = Envelope;
                fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.write_str("a table member envelope")
                }
                fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                    let mut name = None;
                    let mut rows = None;
                    while let Some(key) = map.next_key::<String>()? {
                        match key.as_str() {
                            "name" => {
                                if name.is_some() {
                                    return Err(serde::de::Error::duplicate_field("name"));
                                }
                                name = Some(map.next_value::<String>()?);
                            }
                            "rows" => {
                                if rows.is_some() {
                                    return Err(serde::de::Error::duplicate_field("rows"));
                                }
                                rows = Some(map.next_value_seed(RowsSeed { codec: self.codec, limits: self.limits })?);
                            }
                            other => return Err(serde::de::Error::unknown_field(other, &["name", "rows"])),
                        }
                    }
                    Ok(Envelope {
                        name: name.ok_or_else(|| serde::de::Error::missing_field("name"))?,
                        rows: rows.ok_or_else(|| serde::de::Error::missing_field("rows"))?,
                    })
                }
            }
            deserializer.deserialize_map(V { codec: self.codec, limits: self.limits })
        }
    }
    struct RowsSeed<'a> {
        codec: &'static TableCodec,
        limits: &'a ArchiveLimits,
    }
    impl<'de> serde::de::DeserializeSeed<'de> for RowsSeed<'_> {
        type Value = Vec<Row>;
        fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
            struct V<'a> {
                codec: &'static TableCodec,
                limits: &'a ArchiveLimits,
            }
            impl<'de> serde::de::Visitor<'de> for V<'_> {
                type Value = Vec<Row>;
                fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.write_str("an array of rows")
                }
                fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                    let mut rows = Vec::new();
                    while let Some(object) = seq.next_element::<StrictObject>()? {
                        if rows.len() >= self.limits.max_table_rows {
                            return Err(serde::de::Error::custom(format!(
                                "table rows limit: {} exceeds {} rows",
                                self.codec.name, self.limits.max_table_rows
                            )));
                        }
                        let mut row = Row::new();
                        for (name, value) in object.0 {
                            let column = self
                                .codec
                                .columns
                                .iter()
                                .find(|c| c.name == name)
                                .ok_or_else(|| serde::de::Error::custom(format!("{} row carries unregistered field {name:?}", self.codec.name)))?;
                            let typed = value_from_json(column, value, self.codec.name).map_err(serde::de::Error::custom)?;
                            row.insert(name, typed);
                        }
                        validate_row(self.codec, &row).map_err(serde::de::Error::custom)?;
                        rows.push(row);
                    }
                    Ok(rows)
                }
            }
            deserializer.deserialize_seq(V { codec: self.codec, limits: self.limits })
        }
    }
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let envelope = serde::de::DeserializeSeed::deserialize(EnvelopeSeed { codec, limits }, &mut deserializer).map_err(|e| {
        let text = e.to_string();
        if text.contains("table rows limit") {
            limit("table rows", text)
        } else {
            invalid(format!("{table} member: {text}"))
        }
    })?;
    deserializer.end().map_err(|e| invalid(format!("{table} member has trailing input: {e}")))?;
    if envelope.name != table {
        return Err(invalid(format!("member names table {:?}, expected {table:?}", envelope.name)));
    }
    // Deterministic key order and uniqueness.
    let mut previous: Option<Vec<Value>> = None;
    for row in &envelope.rows {
        let key = key_of(codec, row);
        if let Some(previous) = &previous {
            match compare_keys(previous, &key) {
                std::cmp::Ordering::Less => {}
                std::cmp::Ordering::Equal => return Err(invalid(format!("{table} has duplicate row key {key:?}"))),
                std::cmp::Ordering::Greater => {
                    return Err(invalid(format!("{table} rows are not in deterministic key order at {key:?}")))
                }
            }
        }
        previous = Some(key);
    }
    Ok(envelope.rows)
}

// ---------------------------------------------------------------------------
// Path rules
// ---------------------------------------------------------------------------

const RESERVED_DEVICES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Every path the archive carries is canonical project-relative UTF-8 with
/// `/`, no traversal, empty components, control characters, ADS colon,
/// drive/UNC prefix, backslash, forbidden portable characters, trailing
/// dot/space or reserved device component.
pub fn validate_portable_path(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("path is empty".into());
    }
    if path.len() > MAX_PATH_BYTES {
        return Err(format!("path exceeds {MAX_PATH_BYTES} bytes"));
    }
    if path.starts_with('/') {
        return Err("path is absolute".into());
    }
    for component in path.split('/') {
        if component.is_empty() {
            return Err("path has an empty component".into());
        }
        if component == "." || component == ".." {
            return Err(format!("path has a traversal component {component:?}"));
        }
        if component.len() > MAX_PATH_COMPONENT_BYTES {
            return Err(format!("path component exceeds {MAX_PATH_COMPONENT_BYTES} bytes"));
        }
        for c in component.chars() {
            if c.is_control() {
                return Err("path contains a control character".into());
            }
            if c == ':' {
                return Err("path contains a colon (ADS or drive prefix)".into());
            }
            if c == '\\' {
                return Err("path contains a backslash".into());
            }
            if matches!(c, '<' | '>' | '"' | '|' | '?' | '*') {
                return Err(format!("path contains the forbidden portable character {c:?}"));
            }
        }
        if component.ends_with('.') || component.ends_with(' ') {
            return Err("path component ends with a dot or space".into());
        }
        let stem = component.split('.').next().unwrap_or(component);
        if RESERVED_DEVICES.iter().any(|device| stem.eq_ignore_ascii_case(device)) {
            return Err(format!("path component {component:?} is a reserved device name"));
        }
    }
    Ok(())
}

/// The Unicode data version behind [`portable_collision_key`]: ICU4X
/// `compiled_data` at the pinned crate version in `Cargo.toml`.
pub fn unicode_data_version() -> &'static str {
    "ICU4X 2.3.0 compiled data"
}

/// The portable collision comparison: NFC plus full Unicode case folding,
/// applied per component. Two names with equal keys collide. This rejects;
/// it never renames or normalises stored names.
pub fn portable_collision_key(path: &str) -> String {
    let normalizer = ComposingNormalizer::new_nfc();
    let mapper = CaseMapper::new();
    path.split('/')
        .map(|component| {
            let nfc = normalizer.normalize(component).to_string();
            let folded = mapper.fold_string(&nfc).into_owned();
            // Case folding can produce decomposed sequences; normalise again
            // so the comparison is stable in both orders.
            normalizer.normalize(&folded).to_string()
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Member path of an asset generation, recomputed from its typed identity.
/// Preserved originals take `(file_id, epoch storage value)`.
pub fn asset_member_path(
    owner_table: &str,
    owner_row_id: Uuid,
    kind: AssetKind,
    generation: Uuid,
    preserved: Option<(Uuid, &str)>,
) -> ArchiveV3Result<String> {
    if kind.owner_table() != owner_table {
        return Err(invalid(format!("asset kind {} does not belong to {owner_table}", kind.as_str())));
    }
    if owner_row_id.is_nil() || generation.is_nil() {
        return Err(invalid("asset identity uses the nil UUID"));
    }
    let path = match kind {
        AssetKind::ProjectFileSource => format!("assets/project-files/{owner_row_id}/{generation}/source"),
        AssetKind::CharacterCardAvatar => format!("assets/character-cards/{owner_row_id}/{generation}/avatar"),
        AssetKind::PreservedDocumentOriginal => {
            let (file_id, epoch) = preserved.ok_or_else(|| invalid("a preserved original needs its file and epoch"))?;
            if file_id.is_nil() {
                return Err(invalid("preserved original file_id is nil"));
            }
            format!("assets/preserved/docx/{file_id}/{epoch}.docx")
        }
    };
    validate_portable_path(&path).map_err(invalid)?;
    Ok(path)
}

fn validate_extension(extension: &str, allowed: Option<&[&str]>) -> ArchiveV3Result<()> {
    if extension.is_empty()
        || extension.len() > 16
        || !extension.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(invalid(format!("extension {extension:?} is not a known portable extension")));
    }
    if let Some(allowed) = allowed {
        if !allowed.iter().any(|a| a.eq_ignore_ascii_case(extension)) {
            return Err(invalid(format!("avatar extension {extension:?} is not validated")));
        }
    }
    Ok(())
}

pub const AVATAR_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

/// Restored path of a current source/avatar under the destination root:
/// `files/by-id/<id>/<generation>/source.<ext>` or
/// `avatars/by-id/<id>/<generation>/avatar.<ext>`.
pub fn restored_asset_path(owner_table: &str, owner_row_id: Uuid, generation: Uuid, extension: &str) -> ArchiveV3Result<String> {
    if owner_row_id.is_nil() || generation.is_nil() {
        return Err(invalid("asset identity uses the nil UUID"));
    }
    let path = match owner_table {
        "project_files" => {
            validate_extension(extension, None)?;
            format!("files/by-id/{owner_row_id}/{generation}/source.{extension}")
        }
        "character_cards" => {
            validate_extension(extension, Some(&AVATAR_EXTENSIONS))?;
            format!("avatars/by-id/{owner_row_id}/{generation}/avatar.{extension}")
        }
        other => return Err(invalid(format!("{other} has no restored asset path"))),
    };
    validate_portable_path(&path).map_err(invalid)?;
    Ok(path)
}

// ---------------------------------------------------------------------------
// Manifest
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchLineage {
    pub installed_schema: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableInventory {
    pub name: String,
    pub member: String,
    pub rows: u64,
    pub bytes: u64,
    pub sha256: String,
}

/// Deserialize a UUID only in its canonical lowercase hyphenated non-nil
/// form; `Uuid`'s own deserializer accepts several spellings.
fn deserialize_canonical_uuid<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Uuid, D::Error> {
    let text = String::deserialize(deserializer)?;
    parse_canonical_uuid(&text).ok_or_else(|| serde::de::Error::custom(format!("{text:?} is not a canonical non-nil UUID")))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetInventory {
    pub owner_table: String,
    #[serde(deserialize_with = "deserialize_canonical_uuid")]
    pub owner_row_id: Uuid,
    pub kind: AssetKind,
    #[serde(deserialize_with = "deserialize_canonical_uuid")]
    pub generation: Uuid,
    pub role: AssetRole,
    pub member: String,
    pub restored_path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectionReason {
    PortableProjectRoot,
    PortableSourcePath,
    PortableAvatarPath,
    SharedCardOwner,
    PortableCatalogPath,
}

impl ProjectionReason {
    /// The one `(table, field)` each reason may transform.
    pub fn target(self) -> (&'static str, &'static str) {
        match self {
            Self::PortableProjectRoot => ("projects", "path"),
            Self::PortableSourcePath => ("project_files", "relative_path"),
            Self::PortableAvatarPath => ("character_cards", "avatar_path"),
            Self::SharedCardOwner => ("character_cards", "project_id"),
            Self::PortableCatalogPath => ("asset_versions", "storage_relative_path"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowProjection {
    pub table: String,
    pub row_key: Vec<serde_json::Value>,
    pub field: String,
    pub reason: ProjectionReason,
    pub source_value: serde_json::Value,
    pub archive_value: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: u32,
    pub archive_kind: String,
    #[serde(deserialize_with = "deserialize_canonical_uuid")]
    pub project_id: Uuid,
    #[serde(deserialize_with = "deserialize_canonical_uuid")]
    pub snapshot_id: Uuid,
    pub created_at: String,
    pub source_database_schema: i64,
    pub dispatch_lineage: DispatchLineage,
    pub tables: Vec<TableInventory>,
    pub assets: Vec<AssetInventory>,
    pub projections: Vec<RowProjection>,
}

fn is_rfc3339_utc(value: &str) -> bool {
    value.ends_with('Z')
        && chrono::DateTime::parse_from_rfc3339(value)
            .map(|dt| dt.offset().local_minus_utc() == 0)
            .unwrap_or(false)
}

fn uuid_is_canonical_json(value: &serde_json::Value) -> bool {
    value.as_str().and_then(parse_canonical_uuid).is_some()
}

/// Validate a manifest's own fields. Cross-checks against member bytes are
/// done by [`read_archive`].
pub fn validate_manifest(manifest: &Manifest) -> ArchiveV3Result<()> {
    if manifest.format != ARCHIVE_FORMAT {
        return Err(ArchiveV3Error::UnsupportedFormat(manifest.format));
    }
    if manifest.archive_kind != ARCHIVE_KIND_PROJECT {
        return Err(invalid(format!("archive_kind {:?} is not {ARCHIVE_KIND_PROJECT:?}", manifest.archive_kind)));
    }
    if manifest.project_id.is_nil() || manifest.snapshot_id.is_nil() {
        return Err(invalid("project_id and snapshot_id must be non-nil"));
    }
    if !is_rfc3339_utc(&manifest.created_at) {
        return Err(invalid("created_at is not an RFC3339 UTC timestamp"));
    }
    if manifest.source_database_schema <= 0 {
        return Err(invalid("source_database_schema must be positive"));
    }
    if !SUPPORTED_SOURCE_SCHEMAS.contains(&manifest.source_database_schema) {
        return Err(invalid(format!(
            "source_database_schema {} has no registered row codec (supported: {:?})",
            manifest.source_database_schema, SUPPORTED_SOURCE_SCHEMAS
        )));
    }
    if manifest.dispatch_lineage.installed_schema != REQUIRED_INSTALLED_SCHEMA {
        return Err(invalid(format!(
            "dispatch_lineage.installed_schema {} is not {REQUIRED_INSTALLED_SCHEMA}",
            manifest.dispatch_lineage.installed_schema
        )));
    }
    // Two inventories per source schema and no other: the base tables, or
    // the base followed by the four kit tables.
    let Some(order) = table_inventory(manifest.source_database_schema, manifest.tables.len()) else {
        let (base, kits) = if manifest.source_database_schema == crate::db::legacy_archive::V10_SOURCE_SCHEMA {
            (crate::db::legacy_archive::V10_TABLE_ORDER.len(), crate::db::legacy_archive::V10_TABLE_ORDER_KITS.len())
        } else {
            (TABLE_ORDER.len(), TABLE_ORDER_KITS.len())
        };
        return Err(invalid(format!(
            "manifest lists {} tables, the codec has {base} (or {kits} with the Byron kit tables)",
            manifest.tables.len(),
        )));
    };
    for (inventory, expected) in manifest.tables.iter().zip(order.iter().copied()) {
        if inventory.name != expected {
            return Err(invalid(format!("table inventory names {:?} where {expected:?} is expected (fixed order)", inventory.name)));
        }
        if inventory.member != format!("{expected}.json") {
            return Err(invalid(format!("table {expected} member must be {expected}.json")));
        }
        if !is_digest(&inventory.sha256) {
            return Err(invalid(format!("table {expected} digest is not lowercase SHA-256 hex")));
        }
    }
    let mut asset_identities = HashSet::new();
    let mut asset_members = HashSet::new();
    let mut restored_paths = HashSet::new();
    for asset in &manifest.assets {
        if asset.kind.owner_table() != asset.owner_table {
            return Err(invalid(format!("asset kind {} does not belong to {}", asset.kind.as_str(), asset.owner_table)));
        }
        if asset.owner_row_id.is_nil() || asset.generation.is_nil() {
            return Err(invalid("asset identity uses the nil UUID"));
        }
        if !is_digest(&asset.sha256) {
            return Err(invalid(format!("asset {} digest is not lowercase SHA-256 hex", asset.member)));
        }
        validate_portable_path(&asset.member).map_err(|e| invalid(format!("asset member {:?}: {e}", asset.member)))?;
        validate_portable_path(&asset.restored_path).map_err(|e| invalid(format!("asset restored_path {:?}: {e}", asset.restored_path)))?;
        let expected_member = match asset.kind {
            AssetKind::PreservedDocumentOriginal => {
                // The preserved namespace is `assets/preserved/docx/<file>/<epoch>.docx`;
                // file and epoch come from the preserved_documents row and are
                // cross-checked by the restore, so here only the shape is fixed.
                let parts: Vec<&str> = asset.member.split('/').collect();
                if parts.len() != 5 || parts[0] != "assets" || parts[1] != "preserved" || parts[2] != "docx"
                    || parse_canonical_uuid(parts[3]).is_none() || !parts[4].ends_with(".docx")
                {
                    return Err(invalid(format!("preserved original member {:?} is outside its namespace", asset.member)));
                }
                asset.member.clone()
            }
            kind => asset_member_path(&asset.owner_table, asset.owner_row_id, kind, asset.generation, None)?,
        };
        if asset.member != expected_member {
            return Err(invalid(format!("asset member {:?} is not its identity path {expected_member:?}", asset.member)));
        }
        match asset.kind {
            AssetKind::PreservedDocumentOriginal => {
                if !asset.restored_path.starts_with(".housecat/preserved/docx/") {
                    return Err(invalid("preserved original restored_path is outside its namespace"));
                }
            }
            _ => {
                let prefix = match asset.owner_table.as_str() {
                    "project_files" => format!("files/by-id/{}/{}/source.", asset.owner_row_id, asset.generation),
                    _ => format!("avatars/by-id/{}/{}/avatar.", asset.owner_row_id, asset.generation),
                };
                let Some(extension) = asset.restored_path.strip_prefix(&prefix) else {
                    return Err(invalid(format!("asset restored_path {:?} is not generation-namespaced", asset.restored_path)));
                };
                restored_asset_path(&asset.owner_table, asset.owner_row_id, asset.generation, extension)?;
            }
        }
        if !asset_identities.insert((asset.owner_table.clone(), asset.owner_row_id, asset.kind, asset.generation)) {
            return Err(invalid(format!("asset generation {} appears twice", asset.generation)));
        }
        if !asset_members.insert(portable_collision_key(&asset.member)) {
            return Err(invalid(format!("asset member {:?} collides with another member", asset.member)));
        }
        if !restored_paths.insert(portable_collision_key(&asset.restored_path)) {
            return Err(invalid(format!("asset restored_path {:?} collides with another", asset.restored_path)));
        }
    }
    for projection in &manifest.projections {
        let (table, field) = projection.reason.target();
        if projection.table != table || projection.field != field {
            return Err(invalid(format!(
                "projection reason {:?} does not admit {}.{}",
                projection.reason, projection.table, projection.field
            )));
        }
        if projection.row_key.is_empty() || projection.row_key.iter().any(|k| !(k.is_string() || k.is_i64())) {
            return Err(invalid("projection row_key must be a nonempty array of key scalars"));
        }
        if matches!(projection.reason, ProjectionReason::PortableProjectRoot | ProjectionReason::PortableSourcePath | ProjectionReason::PortableAvatarPath | ProjectionReason::SharedCardOwner)
            && !uuid_is_canonical_json(&projection.row_key[0])
        {
            return Err(invalid("projection row_key must name a canonical UUID row"));
        }
        if projection.source_value == projection.archive_value {
            return Err(invalid("projection records no change"));
        }
    }
    Ok(())
}

fn parse_manifest(bytes: &[u8]) -> ArchiveV3Result<Manifest> {
    // Dispatch on the format before the typed envelope, so a foreign
    // generation is reported as such rather than as a field mismatch.
    let object: StrictObject = serde_json::from_slice(bytes).map_err(|e| invalid(format!("manifest: {e}")))?;
    match object.0.get("format").and_then(serde_json::Value::as_u64) {
        Some(format) if format == u64::from(ARCHIVE_FORMAT) => {}
        Some(format) => return Err(ArchiveV3Error::UnsupportedFormat(u32::try_from(format).unwrap_or(u32::MAX))),
        None => return Err(invalid("manifest has no integer format")),
    }
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let manifest = Manifest::deserialize(&mut deserializer).map_err(|e| invalid(format!("manifest: {e}")))?;
    deserializer.end().map_err(|e| invalid(format!("manifest has trailing input: {e}")))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

/// Read only the `format` field, bounded and duplicate-safe. This is the
/// read-time dispatch both archive generations share.
pub fn peek_format(path: &Path) -> ArchiveV3Result<u32> {
    let file = File::open(path)?;
    let mut zip = ZipArchive::new(file)?;
    let entry = zip.by_name(MANIFEST_MEMBER)?;
    if entry.size() > ARCHIVE_LIMITS.max_manifest_bytes {
        return Err(limit("manifest bytes", format!("{} bytes", entry.size())));
    }
    let mut bytes = Vec::new();
    entry.take(ARCHIVE_LIMITS.max_manifest_bytes + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > ARCHIVE_LIMITS.max_manifest_bytes {
        return Err(limit("manifest bytes", format!("{} bytes", bytes.len())));
    }
    let object: StrictObject = serde_json::from_slice(&bytes).map_err(|e| invalid(format!("manifest: {e}")))?;
    let format = object
        .0
        .get("format")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| invalid("manifest has no integer format"))?;
    u32::try_from(format).map_err(|_| invalid("manifest format is out of range"))
}

// ---------------------------------------------------------------------------
// Writer
// ---------------------------------------------------------------------------

fn check_ratio(name: &str, declared: u64, compressed: u64, limits: &ArchiveLimits) -> ArchiveV3Result<()> {
    if declared > 0 && (compressed == 0 || declared > compressed.saturating_mul(limits.max_compression_ratio)) {
        return Err(limit("compression ratio", format!("member {name} expands {declared} bytes from {compressed}")));
    }
    Ok(())
}

/// Write the archive from staged bytes only: manifest, tables, assets.
/// Every ceiling is checked before the temp file is created; the temp is
/// fsynced, published no-replace, and the parent synced. The published
/// archive is reopened through [`read_archive`] before this returns.
pub fn write_archive(
    destination: &Path,
    manifest: &Manifest,
    tables: &[(String, Vec<u8>)],
    assets: &[(String, Vec<u8>)],
    limits: &ArchiveLimits,
) -> ArchiveV3Result<()> {
    validate_manifest(manifest)?;
    let manifest_bytes = serde_json::to_vec(manifest).map_err(|e| invalid(e.to_string()))?;
    let member_count = 1 + tables.len() + assets.len();
    if member_count > limits.max_members {
        return Err(limit("member count", format!("{member_count} members exceed {}", limits.max_members)));
    }
    if manifest_bytes.len() as u64 > limits.max_manifest_bytes {
        return Err(limit("manifest bytes", format!("{} bytes", manifest_bytes.len())));
    }
    let mut total: u64 = manifest_bytes.len() as u64;
    let mut total_rows: u64 = 0;
    if tables.len() != manifest.tables.len() {
        return Err(invalid(format!("{} table members staged, {} required", tables.len(), manifest.tables.len())));
    }
    for ((name, bytes), inventory) in tables.iter().zip(&manifest.tables) {
        if *name != inventory.name {
            return Err(invalid(format!("staged table {name} does not match inventory entry {}", inventory.name)));
        }
        if bytes.len() as u64 > limits.max_table_bytes {
            return Err(limit("table bytes", format!("{name} member is {} bytes", bytes.len())));
        }
        if inventory.bytes != bytes.len() as u64 || inventory.sha256 != sha256_hex(bytes) {
            return Err(invalid(format!("inventory for {name} does not describe its staged bytes")));
        }
        if inventory.rows > limits.max_table_rows as u64 {
            return Err(limit("table rows", format!("{name} has {} rows", inventory.rows)));
        }
        total_rows = total_rows.checked_add(inventory.rows).ok_or_else(|| invalid("row count overflow"))?;
        if total_rows > limits.max_total_rows as u64 {
            return Err(limit("aggregate rows", format!("{total_rows} rows exceed {}", limits.max_total_rows)));
        }
        total = total.checked_add(bytes.len() as u64).ok_or_else(|| invalid("size overflow"))?;
        if total > limits.max_total_expanded_bytes {
            return Err(limit("total expanded bytes", format!("{total} bytes")));
        }
    }
    let mut names: HashSet<String> = HashSet::new();
    names.insert(portable_collision_key(MANIFEST_MEMBER));
    for (name, _) in tables {
        if !names.insert(portable_collision_key(&format!("{name}.json"))) {
            return Err(invalid(format!("member {name}.json collides")));
        }
    }
    if assets.len() != manifest.assets.len() {
        return Err(invalid("staged assets do not match the manifest"));
    }
    for ((name, bytes), inventory) in assets.iter().zip(&manifest.assets) {
        if *name != inventory.member {
            return Err(invalid(format!("staged asset {name} does not match inventory entry {}", inventory.member)));
        }
        if bytes.len() as u64 > limits.max_asset_bytes {
            return Err(limit("asset bytes", format!("{name} is {} bytes", bytes.len())));
        }
        if inventory.bytes != bytes.len() as u64 || inventory.sha256 != sha256_hex(bytes) {
            return Err(invalid(format!("inventory for {name} does not describe its staged bytes")));
        }
        if !names.insert(portable_collision_key(name)) {
            return Err(invalid(format!("member {name} collides")));
        }
        total = total.checked_add(bytes.len() as u64).ok_or_else(|| invalid("size overflow"))?;
        if total > limits.max_total_expanded_bytes {
            return Err(limit("total expanded bytes", format!("{total} bytes")));
        }
    }
    if destination.exists() {
        return Err(invalid("archive destination already exists"));
    }
    let parent = destination.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let temp = parent.join(format!(
        ".{}.tmp-{}",
        destination.file_name().and_then(|n| n.to_str()).unwrap_or("archive"),
        Uuid::new_v4()
    ));
    struct TempGuard(Option<std::path::PathBuf>);
    impl Drop for TempGuard {
        fn drop(&mut self) {
            if let Some(path) = self.0.take() {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    let mut guard = TempGuard(Some(temp.clone()));
    {
        let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(MANIFEST_MEMBER, options)?;
        zip.write_all(&manifest_bytes)?;
        for (name, bytes) in tables {
            zip.start_file(format!("{name}.json"), options)?;
            zip.write_all(bytes)?;
        }
        for (name, bytes) in assets {
            zip.start_file(name.clone(), options)?;
            zip.write_all(bytes)?;
        }
        let file = zip.finish()?;
        file.sync_all()?;
    }
    // Reopen through the complete validator before publication.
    let reopened = read_archive(&temp, limits)?;
    if reopened.manifest != *manifest {
        return Err(invalid("reopened archive manifest differs from the staged manifest"));
    }
    no_replace_rename(&temp, destination)?;
    guard.0 = None;
    sync_file(destination)?;
    sync_directory(parent)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Reader
// ---------------------------------------------------------------------------

pub struct ReadArchive {
    pub manifest: Manifest,
    pub tables: BTreeMap<String, Vec<Row>>,
    /// Declared assets with their bytes, in manifest order.
    pub assets: Vec<(AssetInventory, Vec<u8>)>,
}

fn read_entry_bounded(zip: &mut ZipArchive<File>, name: &str, max: u64, limits: &ArchiveLimits) -> ArchiveV3Result<Vec<u8>> {
    let mut entry = zip.by_name(name)?;
    if entry.is_dir() {
        return Err(invalid(format!("member {name:?} is a directory")));
    }
    let declared = entry.size();
    if declared > max {
        return Err(limit("member bytes", format!("{name} declares {declared} bytes, ceiling {max}")));
    }
    check_ratio(name, declared, entry.compressed_size(), limits)?;
    let mut bytes = Vec::with_capacity(usize::try_from(declared).map_err(|_| invalid("member too large"))?);
    let mut buffer = [0u8; 64 * 1024];
    let mut actual: u64 = 0;
    loop {
        let read = entry.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        actual = actual.checked_add(read as u64).ok_or_else(|| invalid("size overflow"))?;
        if actual > declared {
            return Err(invalid(format!("member {name:?} exceeds its declared size")));
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
    if actual != declared {
        return Err(invalid(format!("member {name:?} is shorter than its declared size")));
    }
    Ok(bytes)
}

/// Total entry count from the end-of-central-directory record. ZIP64 is
/// never needed by a bounded-profile archive and is not admitted.
fn central_directory_entry_count(file: &File) -> ArchiveV3Result<usize> {
    use std::io::{Seek, SeekFrom};
    let mut file = file.try_clone()?;
    let length = file.metadata()?.len();
    let tail = length.min(22 + 65_535);
    file.seek(SeekFrom::Start(length - tail))?;
    let mut bytes = vec![0u8; tail as usize];
    file.read_exact(&mut bytes)?;
    let signature = [0x50, 0x4b, 0x05, 0x06];
    let position = bytes
        .windows(4)
        .rposition(|window| window == signature)
        .ok_or_else(|| invalid("archive has no end-of-central-directory record"))?;
    let record = &bytes[position..];
    if record.len() < 22 {
        return Err(invalid("end-of-central-directory record is truncated"));
    }
    let entries = u16::from_le_bytes([record[10], record[11]]);
    let total = u16::from_le_bytes([record[8], record[9]]);
    if entries == 0xFFFF || total == 0xFFFF || entries != total {
        return Err(invalid("archive uses ZIP64 or a split central directory, which the bounded profile does not admit"));
    }
    Ok(entries as usize)
}

/// Read and validate a format-3 archive completely: bounded manifest,
/// exact entry set, every table decoded and cross-checked against its
/// inventory, every asset cross-checked against its inventory. Nothing is
/// trusted from the manifest that can be recomputed from identity.
pub fn read_archive(path: &Path, limits: &ArchiveLimits) -> ArchiveV3Result<ReadArchive> {
    let file = File::open(path)?;
    let declared_entries = central_directory_entry_count(&file)?;
    let mut zip = ZipArchive::new(file)?;
    if declared_entries != zip.len() {
        // The zip reader indexes entries by name, so a duplicate name is
        // only visible as a shortfall against the central directory count.
        return Err(invalid(format!(
            "central directory declares {declared_entries} entries but {} distinct names: duplicate member names",
            zip.len()
        )));
    }
    if zip.len() > limits.max_members {
        return Err(limit("member count", format!("{} members exceed {}", zip.len(), limits.max_members)));
    }
    // The format is checked before any member name is judged: an archive of
    // another format is refused as that, not as a format-3 archive with
    // names this format does not admit. Only the format is read here; a
    // manifest that cannot be read at all is reported by the full parse
    // below, after the name rules, as before.
    if zip.file_names().any(|name| name == MANIFEST_MEMBER) {
        if let Ok(bytes) = read_entry_bounded(&mut zip, MANIFEST_MEMBER, limits.max_manifest_bytes, limits) {
            if let Ok(object) = serde_json::from_slice::<StrictObject>(&bytes) {
                if let Some(format) = object.0.get("format").and_then(serde_json::Value::as_u64) {
                    if format != u64::from(ARCHIVE_FORMAT) {
                        return Err(ArchiveV3Error::UnsupportedFormat(u32::try_from(format).unwrap_or(u32::MAX)));
                    }
                }
            }
        }
    }
    let mut exact = HashSet::new();
    let mut folded = HashSet::new();
    let mut names = Vec::new();
    for name in zip.file_names() {
        if !exact.insert(name.to_string()) {
            return Err(invalid(format!("duplicate member {name:?}")));
        }
        if name.ends_with('/') {
            return Err(invalid(format!("member {name:?} is a directory")));
        }
        validate_portable_path(name).map_err(|e| invalid(format!("member {name:?}: {e}")))?;
        if !folded.insert(portable_collision_key(name)) {
            return Err(invalid(format!("member {name:?} collides with another member after NFC and case folding")));
        }
        names.push(name.to_string());
    }
    if !exact.contains(MANIFEST_MEMBER) {
        return Err(invalid("archive has no manifest.json"));
    }
    let mut total: u64 = 0;
    let manifest_bytes = read_entry_bounded(&mut zip, MANIFEST_MEMBER, limits.max_manifest_bytes, limits)?;
    total += manifest_bytes.len() as u64;
    let manifest = parse_manifest(&manifest_bytes)?;
    // Exact entry set.
    let mut declared: BTreeSet<String> = BTreeSet::new();
    declared.insert(MANIFEST_MEMBER.into());
    for table in &manifest.tables {
        declared.insert(table.member.clone());
    }
    for asset in &manifest.assets {
        if !declared.insert(asset.member.clone()) {
            return Err(invalid(format!("asset member {:?} is declared twice", asset.member)));
        }
    }
    for name in &names {
        if !declared.contains(name) {
            return Err(invalid(format!("undeclared member {name:?}")));
        }
    }
    for name in &declared {
        if !exact.contains(name) {
            return Err(invalid(format!("declared member {name:?} is missing")));
        }
    }
    // Tables.
    let mut tables = BTreeMap::new();
    let mut total_rows: u64 = 0;
    for inventory in &manifest.tables {
        let bytes = read_entry_bounded(&mut zip, &inventory.member, limits.max_table_bytes, limits)?;
        total = total.checked_add(bytes.len() as u64).ok_or_else(|| invalid("size overflow"))?;
        if total > limits.max_total_expanded_bytes {
            return Err(limit("total expanded bytes", format!("{total} bytes")));
        }
        if bytes.len() as u64 != inventory.bytes {
            return Err(invalid(format!("table {} has {} bytes, inventory says {}", inventory.name, bytes.len(), inventory.bytes)));
        }
        let digest = sha256_hex(&bytes);
        if digest != inventory.sha256 {
            return Err(invalid(format!("table {} digest {digest} does not match inventory sha256 {}", inventory.name, inventory.sha256)));
        }
        let rows = decode_table_member_for(manifest.source_database_schema, &inventory.name, &bytes, limits)?;
        if rows.len() as u64 != inventory.rows {
            return Err(invalid(format!("table {} has {} rows, inventory says {}", inventory.name, rows.len(), inventory.rows)));
        }
        total_rows += rows.len() as u64;
        if total_rows > limits.max_total_rows as u64 {
            return Err(limit("aggregate rows", format!("{total_rows} rows exceed {}", limits.max_total_rows)));
        }
        tables.insert(inventory.name.clone(), rows);
    }
    // Assets.
    let mut assets = Vec::with_capacity(manifest.assets.len());
    for inventory in &manifest.assets {
        let bytes = read_entry_bounded(&mut zip, &inventory.member, limits.max_asset_bytes, limits)?;
        total = total.checked_add(bytes.len() as u64).ok_or_else(|| invalid("size overflow"))?;
        if total > limits.max_total_expanded_bytes {
            return Err(limit("total expanded bytes", format!("{total} bytes")));
        }
        if bytes.len() as u64 != inventory.bytes {
            return Err(invalid(format!("asset {} has {} bytes, inventory says {}", inventory.member, bytes.len(), inventory.bytes)));
        }
        let digest = sha256_hex(&bytes);
        if digest != inventory.sha256 {
            return Err(invalid(format!("asset {} digest {digest} does not match inventory sha256 {}", inventory.member, inventory.sha256)));
        }
        assets.push((inventory.clone(), bytes));
    }
    // The projects member must carry exactly the manifest's project.
    let projects = tables.get("projects").map(Vec::as_slice).unwrap_or_default();
    if projects.len() != 1 || projects[0].get("id").and_then(Value::as_text) != Some(manifest.project_id.to_string().as_str()) {
        return Err(invalid("projects member does not carry exactly the manifest's project"));
    }
    Ok(ReadArchive { manifest, tables, assets })
}
