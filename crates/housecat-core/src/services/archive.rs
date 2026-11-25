//! Successor project archive (packet L14-05): format-3 backup with complete
//! history closure, strict restore under cross-process admission, and
//! crash recovery at every step.
//!
//! Binding contract: `docs/implementation/attack/archive-successor-contract-proposal.md`
//! — "Inclusion, references and storage records" (what a P archive holds),
//! "Discovering historical asset generations without guessing" and
//! "Ordinary historical source/avatar retention has a concrete proof codec"
//! (history closure), "Project history classification and V1 bytes"
//! (operation attribution), "Paths, asset snapshot and publication" (backup
//! algorithm and lease order), "Restore and destination provenance" and
//! "Cross-process admission and cascade-aware recovery" (restore, admission,
//! recovery). The codec itself is `db::project_archive_v3`; the storage
//! foundation consumed here is `db::archive_store` (B3a).
//!
//! Nothing here is wired into `backup_project` / `restore_project`; root
//! wires format 3 into those at the B6 gate.
//!
//! Byron kits (journey H-29). A project that holds an imported kit is
//! archived with the four `byron_*` tables as extra members, selected,
//! validated, planned, journaled and rolled back through the same code as
//! every other project-owned table. A project without kit rows is written
//! with the 34 base tables (`codec::table_inventory`). The kit
//! folder itself is never archived: Byron is its only writer and it is not
//! HouseCat's to redistribute. `byron_kits.kit_path` is carried as the record
//! of where the kit was read, and everything except `byron_kit::diff_kit`
//! works from the rows alone (see `docs/byron-integration.md`, "Backup and
//! restore").

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};
use fs2::FileExt;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::db::archive_store::{
    sha256_hex, ArchiveStoreError, AssetCatalogLease, AssetKey, AssetKind, AssetRole, AssetStore,
    AssetVersionRepository, DocumentContext, DocumentEpoch, DocxRetainedManifestVerifier,
    DraftBinding, DraftContextKey, EvidenceReference, OwnerRow, Phase, ProjectWitness, ProvenanceClassification,
    RetainedManifestVerifier, RetentionAnchor, RetentionReference, DOCX_PRESERVED_V1,
};
use crate::db::project_archive_v3::{
    self as codec, asset_member_path, encode_table_member, parse_canonical_uuid,
    peek_format, read_archive, restored_asset_path, table_codec, validate_portable_path,
    AssetInventory, DispatchLineage, Manifest, ProjectionReason, ReadArchive, Row, RowProjection,
    TableInventory, Value, ARCHIVE_FORMAT, ARCHIVE_KIND_PROJECT, ARCHIVE_LIMITS, CONTENT_TABLES,
    KIT_TABLES, TABLE_ORDER, TABLE_ORDER_KITS,
};
use crate::db::project_backup::{database_durability_barrier, sync_directory, sync_file, ProjectBackupError};
use crate::db::schema::{declared_schema, SCHEMA_VERSION};
use crate::db::{Database, DbError};

#[cfg(test)]
#[path = "archive_tests.rs"]
pub(crate) mod archive_tests;

#[cfg(test)]
#[path = "archive_drafts_tests.rs"]
mod archive_drafts_tests;

#[cfg(test)]
#[path = "archive_kits_tests.rs"]
mod archive_kits_tests;

#[cfg(test)]
#[path = "archive_sources_tests.rs"]
mod archive_sources_tests;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum ArchiveError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database connection: {0}")]
    Connection(#[from] DbError),
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("archive store: {0}")]
    Store(#[from] ArchiveStoreError),
    #[error("{0}")]
    Codec(#[from] codec::ArchiveV3Error),
    #[error("format-2 archive: {0}")]
    Format2(#[from] ProjectBackupError),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("project {0} was not found")]
    NotFound(Uuid),
    /// The workspace admission gate is held by another restore or recovery.
    #[error("admission gate is held by another restore; refused rather than interleaved")]
    AdmissionBusy,
    /// Durable pending state: recovery must run before ordinary work.
    #[error("admission is blocked: restore {restore_id} is pending recovery ({reason})")]
    AdmissionBlocked { restore_id: String, reason: String },
    #[error("archive_dependency_unavailable: {0}")]
    DependencyUnavailable(String),
    #[error("asset_snapshot_unavailable: {0}")]
    AssetSnapshotUnavailable(String),
    #[error("archive_history_asset_unavailable: {0}")]
    HistoryAssetUnavailable(String),
    #[error("archive_draft_context_unavailable: {0}")]
    DraftContextUnavailable(String),
    #[error("archive_scope_unknown: {0}")]
    ScopeUnknown(String),
    #[error("archive_scope_conflict: {0}")]
    ScopeConflict(String),
    #[error("archive lease: {0}")]
    Lease(String),
    #[error("invalid archive: {0}")]
    Invalid(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("collision: {0}")]
    Collision(String),
    #[error("restore_rollback_conflict: {0}")]
    RollbackConflict(String),
    #[error("injected fault: {0}")]
    Injected(&'static str),
}

pub type ArchiveResult<T> = Result<T, ArchiveError>;

fn invalid(message: impl Into<String>) -> ArchiveError {
    ArchiveError::Invalid(message.into())
}

fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

// ---------------------------------------------------------------------------
// Admission gate and record
// ---------------------------------------------------------------------------

const ADMISSION_LOCK_FILE: &str = ".housecat-admission.lock";
const RESTORE_ROOT_DIR: &str = ".housecat-restores";
const OWNER_SENTINEL: &str = ".housecat-restore-owner";

/// Successor journal states (`restore_journal.state`). Every one of them is
/// reached only while the admission record names the journal.
const STATE_COMMITTED: &str = "v3_committed";
const STATE_PROMOTED: &str = "v3_promoted";
const STATE_DURABLE: &str = "v3_durable";
const STATE_ROLLBACK_CONFLICT: &str = "v3_rollback_conflict";
/// L14-03's terminal state; a pre-gate journal in it is left alone.
const ROLLED_BACK_PARTIAL: &str = "rolled_back_partial";

/// The durable admission record (contract "Cross-process admission").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmissionRecord {
    pub workspace_id: Uuid,
    pub ready_epoch: Uuid,
    pub pending_restore_id: Option<String>,
}

pub fn admission_record(conn: &Connection) -> ArchiveResult<Option<AdmissionRecord>> {
    let rows: Vec<AdmissionRecord> = conn
        .prepare("SELECT workspace_id, ready_epoch, pending_restore_id FROM workspace_admission")?
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?))
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|(workspace, epoch, pending)| {
            Ok(AdmissionRecord {
                workspace_id: parse_canonical_uuid(&workspace).ok_or_else(|| invalid("admission workspace_id is not canonical"))?,
                ready_epoch: parse_canonical_uuid(&epoch).ok_or_else(|| invalid("admission ready_epoch is not canonical"))?,
                pending_restore_id: pending,
            })
        })
        .collect::<ArchiveResult<Vec<_>>>()?;
    match rows.len() {
        0 => Ok(None),
        1 => Ok(rows.into_iter().next()),
        _ => Err(invalid("workspace_admission has more than one row")),
    }
}

/// The crash-released OS lock keyed to the installation (its data
/// directory). Shared for ordinary work, exclusive for restore/recovery.
pub(crate) struct AdmissionGate {
    _file: File,
}

impl AdmissionGate {
    fn path(store: &AssetStore) -> PathBuf {
        store.data_dir().join(ADMISSION_LOCK_FILE)
    }

    fn open(store: &AssetStore) -> ArchiveResult<File> {
        std::fs::create_dir_all(store.data_dir())?;
        Ok(std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(Self::path(store))?)
    }

    fn shared(store: &AssetStore) -> ArchiveResult<Self> {
        let file = Self::open(store)?;
        file.try_lock_shared().map_err(|_| ArchiveError::AdmissionBusy)?;
        Ok(Self { _file: file })
    }

    pub(crate) fn exclusive(store: &AssetStore) -> ArchiveResult<Self> {
        let file = Self::open(store)?;
        file.try_lock_exclusive().map_err(|_| ArchiveError::AdmissionBusy)?;
        Ok(Self { _file: file })
    }
}

impl Drop for AdmissionGate {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self._file);
    }
}

/// A shared admission lease: ordinary work takes it before reading any
/// project, resource, ledger, draft or asset, and keeps it through its
/// complete use. It refuses while a restore is pending recovery.
pub struct SharedAdmission {
    _gate: AdmissionGate,
    pub record: Option<AdmissionRecord>,
}

fn blocked(record: &AdmissionRecord, conn: &Connection) -> ArchiveResult<()> {
    let Some(restore_id) = &record.pending_restore_id else {
        return Ok(());
    };
    let state: Option<String> = conn
        .query_row("SELECT state FROM restore_journal WHERE restore_id=?1", [restore_id], |r| r.get(0))
        .optional()?;
    let reason = match state.as_deref() {
        Some(STATE_ROLLBACK_CONFLICT) => "restore_rollback_conflict: explicit repair required".to_string(),
        Some(state) => format!("journal state {state}"),
        None => "admission names a journal that does not exist; fail closed".to_string(),
    };
    Err(ArchiveError::AdmissionBlocked { restore_id: restore_id.clone(), reason })
}

pub fn shared_admission(db: &Database, store: &AssetStore) -> ArchiveResult<SharedAdmission> {
    let gate = AdmissionGate::shared(store)?;
    let conn = db.get()?;
    let record = admission_record(&conn)?;
    if let Some(record) = &record {
        blocked(record, &conn)?;
    }
    Ok(SharedAdmission { _gate: gate, record })
}

// ---------------------------------------------------------------------------
// Physical row access for every archive table
// ---------------------------------------------------------------------------

/// Column list of the physical table behind an archive table, in codec
/// order, with the SQL expression that yields each codec column.
fn physical_columns(table: &str) -> Vec<(&'static str, String)> {
    let codec = table_codec(table).expect("registered table");
    codec
        .columns
        .iter()
        .map(|column| {
            let expression = match (table, column.name) {
                ("preserved_documents", "document_epoch") => {
                    "json_object('kind', document_epoch_kind, 'value', CASE WHEN document_epoch_kind = 'revision' THEN CAST(document_epoch_value AS INTEGER) ELSE document_epoch_value END)".to_string()
                }
                _ => format!("\"{}\"", column.name),
            };
            (column.name, expression)
        })
        .collect()
}

fn read_rows(conn: &Connection, table: &str, where_sql: &str, params: &[&dyn rusqlite::ToSql]) -> ArchiveResult<Vec<Row>> {
    let codec = table_codec(table).ok_or_else(|| invalid(format!("unknown table {table}")))?;
    let columns = physical_columns(table);
    let sql = format!(
        "SELECT {} FROM \"{table}\" WHERE {where_sql}",
        columns.iter().map(|(_, e)| e.as_str()).collect::<Vec<_>>().join(", ")
    );
    let mut statement = conn.prepare(&sql)?;
    let mut rows = statement.query(params_from_iter(params.iter()))?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let mut decoded = Row::new();
        for (index, column) in codec.columns.iter().enumerate() {
            let kind = column.kind;
            let value = Value::from_sql(kind, row.get_ref(index)?, &format!("{table}.{}", column.name))?;
            decoded.insert(column.name.to_string(), value);
        }
        out.push(decoded);
    }
    Ok(out)
}

fn key_values(table: &str, row: &Row) -> Vec<Value> {
    table_codec(table).expect("registered").key.iter().map(|k| row[*k].clone()).collect()
}

fn key_where(table: &str) -> String {
    table_codec(table)
        .expect("registered")
        .key
        .iter()
        .enumerate()
        .map(|(i, k)| format!("\"{k}\" = ?{}", i + 1))
        .collect::<Vec<_>>()
        .join(" AND ")
}

fn read_row_by_key(conn: &Connection, table: &str, key: &[Value]) -> ArchiveResult<Option<Row>> {
    let params: Vec<rusqlite::types::Value> = key.iter().map(Value::to_sql).collect();
    let refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
    let mut rows = read_rows(conn, table, &key_where(table), &refs)?;
    if rows.len() > 1 {
        return Err(invalid(format!("{table} has duplicate rows for key {key:?}")));
    }
    Ok(rows.pop())
}

fn key_display(key: &[Value]) -> String {
    key.iter()
        .map(|v| match v {
            Value::Text(t) => t.clone(),
            Value::Integer(i) => i.to_string(),
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>()
        .join(":")
}

fn text_of<'a>(row: &'a Row, column: &str) -> Option<&'a str> {
    row.get(column).and_then(Value::as_text)
}

fn require_text<'a>(row: &'a Row, table: &str, column: &str) -> ArchiveResult<&'a str> {
    text_of(row, column).ok_or_else(|| invalid(format!("{table}.{column} is not text")))
}

fn fingerprint(table: &str, row: &Row) -> ArchiveResult<String> {
    Ok(sha256_hex(&encode_table_member(table, std::slice::from_ref(row))?))
}

/// The storage text of a structured column: the archive carries it as a
/// JSON object, the physical relation as the text the foundation's typed
/// serializer produced. Re-serializing through that same type restores the
/// exact bytes (field order included) rather than a sorted-key rendering.
fn storage_text(table: &str, column: &str, value: &serde_json::Value) -> ArchiveResult<String> {
    fn typed<T: for<'de> Deserialize<'de> + Serialize>(value: &serde_json::Value) -> ArchiveResult<String> {
        let typed: T = serde_json::from_value(value.clone())?;
        Ok(serde_json::to_string(&typed)?)
    }
    match (table, column) {
        ("operation_project_provenance", "classification") => typed::<ProvenanceClassification>(value),
        ("operation_project_provenance", "document_context") => Ok(DocumentContext::from_json(&value.to_string())?.to_json()?),
        ("operation_project_provenance", "evidence_references") => typed::<Vec<EvidenceReference>>(value),
        ("asset_owner_events", "before_row" | "after_row") => typed::<OwnerRow>(value),
        ("asset_owner_events", "before_asset" | "after_asset") => typed::<AssetKey>(value),
        ("asset_owner_events", "project_witness") => typed::<ProjectWitness>(value),
        ("asset_owner_events", "retained_draft_keys") => typed::<Vec<DraftContextKey>>(value),
        ("asset_owner_events", "retention_references") => typed::<Vec<RetentionReference>>(value),
        ("asset_owner_events", "evidence") => typed::<Vec<EvidenceReference>>(value),
        ("draft_source_contexts", "binding") => Ok(DraftBinding::from_json(&value.to_string())?.to_json()?),
        _ => Err(invalid(format!("{table}.{column} has no registered structured codec"))),
    }
}

fn sql_value_for(table: &str, column: &str, value: &Value) -> ArchiveResult<rusqlite::types::Value> {
    Ok(match value {
        Value::Structured(json) => rusqlite::types::Value::Text(storage_text(table, column, json)?),
        other => other.to_sql(),
    })
}

/// Insert one row through the archive-to-physical mapping.
fn insert_row(conn: &Connection, table: &str, row: &Row) -> ArchiveResult<()> {
    let codec = table_codec(table).ok_or_else(|| invalid(format!("unknown table {table}")))?;
    let mut columns: Vec<String> = Vec::new();
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    for column in codec.columns {
        let value = row.get(column.name).cloned().unwrap_or(Value::Null);
        if table == "preserved_documents" && column.name == "document_epoch" {
            let epoch: DocumentEpoch = match &value {
                Value::Structured(v) => serde_json::from_value(v.clone())?,
                _ => return Err(invalid("preserved_documents.document_epoch must be an object")),
            };
            columns.push("document_epoch_kind".into());
            values.push(rusqlite::types::Value::Text(epoch.kind().into()));
            columns.push("document_epoch_value".into());
            values.push(rusqlite::types::Value::Text(epoch.storage_value()));
            continue;
        }
        columns.push(column.name.to_string());
        values.push(sql_value_for(table, column.name, &value)?);
    }
    let sql = format!(
        "INSERT INTO \"{table}\" ({}) VALUES ({})",
        columns.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(", "),
        (1..=columns.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(", ")
    );
    conn.execute(&sql, params_from_iter(values))?;
    Ok(())
}

/// Tables whose rows are shared resources that may reconcile against an
/// identical live row instead of colliding (inventory: shared-row exact
/// reconciliation). Project-owned tables always collide.
fn is_reconcilable(table: &str) -> bool {
    matches!(
        table,
        "clients"
            | "translation_memories"
            | "translation_units"
            | "glossaries"
            | "glossary_entries"
            | "voice_profiles"
            | "style_references"
            | "characters"
            | "character_phases"
            | "character_aliases"
            | "translation_prompts"
            | "character_cards"
            | "character_card_revisions"
            | "asset_versions"
            | "asset_owner_events"
            | "operation_project_provenance"
            | "operations"
            | "operation_changes"
            | "operation_dispatch_legacy"
    )
}

/// Dependency (insertion) order: parents before children. The kit tables
/// come last: a kit hangs off its project, a chunk binding off its segment
/// and its kit, records and notes off their kit. They are project-owned and
/// deliberately absent from [`is_reconcilable`], so a kit, binding, record
/// or note id that already exists at the destination is a collision.
const INSERT_ORDER: [&str; 37] = [
    "clients",
    "projects",
    "voice_profiles",
    "style_references",
    "characters",
    "character_phases",
    "translation_prompts",
    "project_files",
    "segments",
    "character_aliases",
    "project_characters",
    "character_phase_boundaries",
    "translation_memories",
    "translation_units",
    "project_tm_links",
    "glossaries",
    "glossary_entries",
    "project_glossary_links",
    "character_cards",
    "project_character_cards",
    "character_card_revisions",
    "rework_requests",
    "operations",
    "operation_changes",
    "segment_revisions",
    "edit_drafts",
    "operation_dispatches",
    "operation_dispatch_legacy",
    "preserved_documents",
    "asset_versions",
    "asset_owner_events",
    "operation_project_provenance",
    "draft_source_contexts",
    "byron_kits",
    "byron_segment_chunks",
    "byron_kit_records",
    "byron_notes",
];

// ---------------------------------------------------------------------------
// Backup: closure
// ---------------------------------------------------------------------------

struct SelectedAsset {
    inventory: AssetInventory,
    storage_relative_path: String,
}

struct Closure {
    tables: BTreeMap<&'static str, Vec<Row>>,
    assets: Vec<SelectedAsset>,
    projections: Vec<RowProjection>,
    /// Owner projects whose catalog the closure reads (P plus shared-card owners).
    catalog_owners: BTreeSet<Uuid>,
}

fn settings_object(project: &Row) -> ArchiveResult<serde_json::Map<String, serde_json::Value>> {
    let text = require_text(project, "projects", "settings")?;
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Object(map)) => Ok(map),
        _ => Err(invalid("projects.settings is not a JSON object")),
    }
}

fn settings_uuid_list(settings: &serde_json::Map<String, serde_json::Value>, key: &str) -> ArchiveResult<Vec<Uuid>> {
    match settings.get(key) {
        None | Some(serde_json::Value::Null) => Ok(vec![]),
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .and_then(|s| Uuid::parse_str(s).ok())
                    .ok_or_else(|| invalid(format!("projects.settings.{key} contains a non-UUID entry {item}")))
            })
            .collect(),
        Some(other) => Err(invalid(format!("projects.settings.{key} is not an array: {other}"))),
    }
}

fn json_uuid_list(text: Option<&str>, what: &str) -> ArchiveResult<Vec<Uuid>> {
    let Some(text) = text else {
        return Ok(vec![]);
    };
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .and_then(|s| Uuid::parse_str(s).ok())
                    .ok_or_else(|| invalid(format!("{what} contains a non-UUID entry {item}")))
            })
            .collect(),
        Ok(serde_json::Value::Null) => Ok(vec![]),
        _ => Err(invalid(format!("{what} is not a JSON array"))),
    }
}

fn ids_of<'a>(rows: &'a [Row], column: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    rows.iter().filter_map(move |r| text_of(r, column))
}

fn dedup_rows(table: &str, rows: Vec<Row>) -> Vec<Row> {
    let mut seen = HashSet::new();
    rows.into_iter()
        .filter(|row| seen.insert(key_display(&key_values(table, row))))
        .collect()
}

/// The witnesses of one operation/dispatch identity.
#[derive(Default)]
struct Witnesses {
    projects: BTreeSet<Uuid>,
    unscoped: bool,
    diagnostics: Vec<String>,
}

const V1_BATCH_KINDS: [&str; 3] = ["edit_segment_batch", "edit_segment_grid_batch", "undo_segment_batch"];
/// The registered `(kind, request_schema)` pairs whose canonical envelope
/// is a typed ownership witness: the four baseline kinds at schema 1, and
/// the same kinds at schema 2 now that their decoders and services have
/// landed (L02-06 single edit, L02 batch V2). Anything else has no
/// envelope witness and needs a dispatch row or a provenance decision.
const REGISTERED_ENVELOPE_SCHEMAS: [i64; 2] = [1, 2];

fn header_matches(request: &serde_json::Map<String, serde_json::Value>, kind: &str, actor: &str, schema: i64) -> bool {
    request.get("kind").and_then(serde_json::Value::as_str) == Some(kind)
        && request.get("actor_id").and_then(serde_json::Value::as_str) == Some(actor)
        && request.get("request_schema").and_then(serde_json::Value::as_i64) == Some(schema)
}

/// Contract "Project history classification": registered typed witnesses
/// only — dispatch column, V1 batch canonical `project_id`, V1 single edit's
/// live segment, and validated provenance decisions.
fn history_witnesses(conn: &Connection) -> ArchiveResult<BTreeMap<Uuid, Witnesses>> {
    let mut witnesses: BTreeMap<Uuid, Witnesses> = BTreeMap::new();
    let mut statement = conn.prepare(
        "SELECT 'operation', id, kind, actor_id, request_schema, request_json, NULL FROM operations
         UNION ALL
         SELECT 'dispatch', operation_id, kind, actor_id, request_schema, request_json, project_id FROM operation_dispatches",
    )?;
    let records = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for (record_type, id, kind, actor, schema, request_json, column_project) in records {
        let Some(operation_id) = parse_canonical_uuid(&id) else {
            return Err(ArchiveError::ScopeUnknown(format!("{record_type} {id:?} has a non-canonical identity")));
        };
        let entry = witnesses.entry(operation_id).or_default();
        if let Some(project) = column_project {
            match parse_canonical_uuid(&project) {
                Some(project) => {
                    entry.projects.insert(project);
                }
                None => entry.diagnostics.push(format!("dispatch column project {project:?} is not canonical")),
            }
        }
        let request: Option<serde_json::Map<String, serde_json::Value>> =
            serde_json::from_str::<serde_json::Value>(&request_json).ok().and_then(|v| match v {
                serde_json::Value::Object(map) => Some(map),
                _ => None,
            });
        let Some(request) = request else {
            entry.diagnostics.push(format!("{record_type} request is not a JSON object"));
            continue;
        };
        if !header_matches(&request, &kind, &actor, schema) {
            entry.diagnostics.push(format!("{record_type} header disagrees with its columns"));
            continue;
        }
        let registered = REGISTERED_ENVELOPE_SCHEMAS.contains(&schema);
        if registered && V1_BATCH_KINDS.contains(&kind.as_str()) {
            match request.get("project_id").and_then(serde_json::Value::as_str).and_then(parse_canonical_uuid) {
                Some(project) => {
                    entry.projects.insert(project);
                }
                None => entry.diagnostics.push(format!("{record_type} V1 batch envelope has no canonical project_id")),
            }
        } else if registered && kind == "edit_segment" && record_type == "operation" {
            if let Some(segment) = request.get("segment_id").and_then(serde_json::Value::as_str) {
                let live: Option<String> = conn
                    .query_row("SELECT project_id FROM segments WHERE id=?1", [segment], |r| r.get(0))
                    .optional()?;
                if let Some(project) = live.as_deref().and_then(parse_canonical_uuid) {
                    entry.projects.insert(project);
                }
            } else {
                entry.diagnostics.push("V1 single edit has no segment_id".into());
            }
        }
    }
    // Provenance decisions: the latest decision of each trail classifies.
    let mut statement = conn.prepare(
        "SELECT p.operation_id, p.classification FROM operation_project_provenance p
         WHERE p.decision_sequence = (SELECT MAX(q.decision_sequence) FROM operation_project_provenance q WHERE q.operation_id = p.operation_id)",
    )?;
    let decisions = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    for (id, classification) in decisions {
        let Some(operation_id) = parse_canonical_uuid(&id) else {
            continue;
        };
        let entry = witnesses.entry(operation_id).or_default();
        match serde_json::from_str::<ProvenanceClassification>(&classification) {
            Ok(ProvenanceClassification::WorkspaceUnscoped) => entry.unscoped = true,
            Ok(other) => {
                if let Some(project) = other.project_id() {
                    entry.projects.insert(project);
                }
            }
            Err(error) => entry.diagnostics.push(format!("provenance classification is malformed: {error}")),
        }
    }
    Ok(witnesses)
}

/// Every operation identity positively attributed to `project`.
fn attributed_operations(conn: &Connection, project: Uuid) -> ArchiveResult<BTreeSet<Uuid>> {
    let mut selected = BTreeSet::new();
    for (operation_id, witnesses) in history_witnesses(conn)? {
        let names_p = witnesses.projects.contains(&project);
        if witnesses.unscoped {
            if names_p {
                return Err(ArchiveError::ScopeConflict(format!(
                    "operation {operation_id} is classified workspace_unscoped but a witness names {project}"
                )));
            }
            continue;
        }
        if witnesses.projects.is_empty() {
            return Err(ArchiveError::ScopeUnknown(format!(
                "operation {operation_id} has no registered project witness{}",
                if witnesses.diagnostics.is_empty() { String::new() } else { format!(" ({})", witnesses.diagnostics.join("; ")) }
            )));
        }
        if witnesses.projects.len() > 1 && names_p {
            return Err(ArchiveError::ScopeConflict(format!(
                "operation {operation_id} has conflicting project witnesses {:?}",
                witnesses.projects
            )));
        }
        if names_p {
            if !witnesses.diagnostics.is_empty() {
                return Err(ArchiveError::ScopeUnknown(format!(
                    "operation {operation_id}: {}",
                    witnesses.diagnostics.join("; ")
                )));
            }
            selected.insert(operation_id);
        }
    }
    Ok(selected)
}

fn in_list(ids: &BTreeSet<String>) -> String {
    if ids.is_empty() {
        return "('')".into();
    }
    format!("({})", ids.iter().map(|id| format!("'{}'", id.replace('\'', "''"))).collect::<Vec<_>>().join(","))
}

fn uuid_set(ids: &BTreeSet<Uuid>) -> BTreeSet<String> {
    ids.iter().map(Uuid::to_string).collect()
}

/// Validate the history rows selected for P against each other (inventory
/// "Additional required consistency checks", contract "SHA-256 ... precede
/// publication").
fn validate_history(
    operations: &[Row],
    changes: &[Row],
    dispatches: &[Row],
    legacy: &[Row],
    revisions: &[Row],
    provenance: &[Row],
) -> ArchiveResult<()> {
    let operation_ids: BTreeSet<&str> = ids_of(operations, "id").collect();
    let dispatch_ids: BTreeSet<&str> = ids_of(dispatches, "operation_id").collect();
    let legacy_ids: BTreeSet<&str> = ids_of(legacy, "operation_id").collect();
    for row in operations {
        let id = require_text(row, "operations", "id")?;
        let json = require_text(row, "operations", "request_json")?;
        if require_text(row, "operations", "request_sha256")? != sha256_hex(json.as_bytes()) {
            return Err(invalid(format!("operation {id} request_sha256 does not match its request bytes")));
        }
        let kind = require_text(row, "operations", "kind")?;
        if V1_BATCH_KINDS.contains(&kind) && dispatch_ids.contains(id) == legacy_ids.contains(id) {
            return Err(invalid(format!(
                "operation {id} must belong to exactly one of dispatch or legacy provenance"
            )));
        }
    }
    for id in &legacy_ids {
        if !operation_ids.contains(id) {
            return Err(invalid(format!("legacy marker {id} has no terminal operation")));
        }
        if dispatch_ids.contains(id) {
            return Err(invalid(format!("operation {id} cannot be both dispatched and pre-v9 legacy")));
        }
    }
    let operations_by_id: HashMap<&str, &Row> = operations.iter().filter_map(|r| text_of(r, "id").map(|id| (id, r))).collect();
    for row in dispatches {
        let id = require_text(row, "operation_dispatches", "operation_id")?;
        let json = require_text(row, "operation_dispatches", "request_json")?;
        if require_text(row, "operation_dispatches", "request_sha256")? != sha256_hex(json.as_bytes()) {
            return Err(invalid(format!("dispatch {id} request_sha256 does not match its request bytes")));
        }
        let state = require_text(row, "operation_dispatches", "state")?;
        let terminal = operations_by_id.get(id);
        match (state, terminal) {
            ("pending", None) => {
                if !matches!(row.get("completed_at"), Some(Value::Null)) || !matches!(row.get("acknowledged_at"), Some(Value::Null)) {
                    return Err(invalid(format!("pending dispatch {id} carries completion or acknowledgement")));
                }
            }
            ("pending", Some(_)) => return Err(invalid(format!("pending dispatch {id} has a terminal operation"))),
            ("completed", None) => return Err(invalid(format!("completed dispatch {id} has no terminal operation"))),
            ("completed", Some(terminal)) => {
                for column in ["kind", "actor_id", "request_schema", "request_sha256", "request_json"] {
                    if row.get(column) != terminal.get(column) {
                        return Err(invalid(format!("dispatch {id} {column} disagrees with its terminal operation")));
                    }
                }
                if matches!(row.get("completed_at"), Some(Value::Null)) {
                    return Err(invalid(format!("completed dispatch {id} has no completed_at")));
                }
            }
            (other, _) => return Err(invalid(format!("dispatch {id} has unknown state {other:?}"))),
        }
    }
    // Every ordinal of every selected terminal, contiguous from zero.
    let mut ordinals: BTreeMap<&str, Vec<i64>> = BTreeMap::new();
    for row in changes {
        let id = require_text(row, "operation_changes", "operation_id")?;
        if !operation_ids.contains(id) {
            return Err(invalid(format!("operation_changes names unselected operation {id}")));
        }
        ordinals.entry(id).or_default().push(row.get("ordinal").and_then(Value::as_integer).unwrap_or(-1));
    }
    for (id, mut list) in ordinals {
        list.sort_unstable();
        for (expected, actual) in list.iter().enumerate() {
            if *actual != expected as i64 {
                return Err(invalid(format!("operation {id} has a gapped or duplicate change ordinal")));
            }
        }
    }
    for row in revisions {
        if let Some(Value::Text(id)) = row.get("operation_id") {
            if !operation_ids.contains(id.as_str()) {
                return Err(invalid(format!(
                    "segment revision {} names operation {id}, which is not selected history",
                    text_of(row, "id").unwrap_or_default()
                )));
            }
        }
    }
    for row in provenance {
        let id = require_text(row, "operation_project_provenance", "operation_id")?;
        if let Some(terminal) = operations_by_id.get(id) {
            for column in ["kind", "actor_id", "request_schema", "request_sha256"] {
                if row.get(column) != terminal.get(column) {
                    return Err(invalid(format!("provenance for {id} {column} disagrees with its operation")));
                }
            }
        }
    }
    Ok(())
}

fn extension_of_filename(filename: &str) -> Option<&str> {
    let (_, ext) = filename.rsplit_once('.')?;
    if ext.is_empty() || ext.len() > 16 || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    Some(ext)
}

fn extension_of_path(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next()?;
    extension_of_filename(name).map(|e| e.to_ascii_lowercase())
}

// ---------------------------------------------------------------------------
// Draft source contexts (L14-06)
// ---------------------------------------------------------------------------

/// The contexts an archive of P carries, in deterministic key order, and
/// the plain source generations they bind.
struct ResolvedDraftContexts {
    rows: Vec<Row>,
    plain_generations: Vec<AssetKey>,
}

fn draft_key_display(key: &DraftContextKey) -> String {
    format!("draft (client_id={}, segment_id={}, generation={})", key.client_id, key.segment_id, key.generation)
}

fn draft_unavailable(key: &DraftContextKey, what: impl std::fmt::Display) -> ArchiveError {
    ArchiveError::DraftContextUnavailable(format!("{}: {what}", draft_key_display(key)))
}

fn draft_key_of(row: &Row, project: Uuid, generation_column: &str) -> ArchiveResult<Option<DraftContextKey>> {
    let Some(generation) = row.get(generation_column).and_then(Value::as_integer) else {
        return Ok(None);
    };
    Ok(Some(DraftContextKey {
        client_id: require_text(row, "edit_drafts", "client_id")?.to_string(),
        project_id: project,
        segment_id: parse_canonical_uuid(require_text(row, "edit_drafts", "segment_id")?).ok_or_else(|| invalid("edit_drafts.segment_id is not canonical"))?,
        generation,
    }))
}

/// The registered typed decoders of a pending draft request: the single
/// edit kind at schema 1 (`SegmentPatch`) and schema 2 (`SegmentPatchV2`).
/// Returns the request's draft key, segment, expected revision and, when
/// the patch sets the target, the target state it carries.
fn decode_pending_draft_request(json: &str) -> ArchiveResult<(crate::models::operation::DraftKey, Uuid, i64, Option<crate::models::operation_v2::TargetState>)> {
    use crate::models::operation::{DraftKey, FieldChange, SegmentPatch};
    use crate::models::operation_v2::{SegmentPatchV2, TargetChangeV2, TargetState};
    #[derive(Deserialize)]
    struct Envelope {
        request_schema: i64,
        kind: String,
        segment_id: Uuid,
        expected_revision: i64,
        patch: serde_json::Value,
        draft_key: Option<DraftKey>,
    }
    let envelope: Envelope = serde_json::from_str(json).map_err(|e| invalid(format!("pending draft request is not a registered envelope: {e}")))?;
    if envelope.kind != "edit_segment" {
        return Err(invalid(format!("pending draft request kind {:?} has no registered draft decoder", envelope.kind)));
    }
    let target = match envelope.request_schema {
        1 => {
            let patch: SegmentPatch = serde_json::from_value(envelope.patch).map_err(|e| invalid(format!("schema-1 patch: {e}")))?;
            match patch.target {
                FieldChange::Keep => None,
                FieldChange::Set(text) => Some(TargetState::from_legacy(text)),
            }
        }
        2 => {
            let patch: SegmentPatchV2 = serde_json::from_value(envelope.patch).map_err(|e| invalid(format!("schema-2 patch: {e}")))?;
            match patch.target {
                TargetChangeV2::Keep => None,
                TargetChangeV2::Set(text) => Some(TargetState::present(text)),
                TargetChangeV2::Unset => Some(TargetState::absent()),
            }
        }
        other => return Err(invalid(format!("pending draft request schema {other} has no registered decoder"))),
    };
    let key = envelope.draft_key.ok_or_else(|| invalid("pending draft request carries no draft_key"))?;
    Ok((key, envelope.segment_id, envelope.expected_revision, target))
}

/// Contract "Draft identity and generation are independent source
/// witnesses", extraction: union (a) the latest key of every live draft,
/// (b) each non-NULL pending key, (c) every key positively retained by the
/// selected owner events; resolve each exact key once; compare the live
/// draft to its context; check the pending key against the decoded pending
/// request; join every binding to the exact preserved record or catalog
/// generation; and, for a still-live segment's latest generation, check the
/// binding against the file's current source. Missing, cross-project,
/// wrong-generation or conflicting context fails by name. Nothing is ever
/// inferred from a current-file lookup.
fn resolve_draft_contexts<'a>(
    p: Uuid,
    drafts: &'a [Row],
    retained_keys: &[DraftContextKey],
    operations: &[Row],
    segments: &[Row],
    preserved: &[Row],
    find_context: &dyn Fn(&DraftContextKey) -> ArchiveResult<Option<Row>>,
    generation_exists: &dyn Fn(&AssetKey) -> ArchiveResult<bool>,
) -> ArchiveResult<ResolvedDraftContexts> {
    let pid = p.to_string();
    let segment_file: HashMap<&str, &str> = segments
        .iter()
        .filter_map(|s| Some((text_of(s, "id")?, text_of(s, "file_id")?)))
        .collect();
    let preserved_by_record: HashMap<&str, &Row> = preserved.iter().filter_map(|r| Some((text_of(r, "record_id")?, r))).collect();
    let current_epoch_of_file: HashMap<&str, &str> = preserved
        .iter()
        .filter(|r| text_of(r, "role") == Some("current"))
        .filter_map(|r| Some((text_of(r, "file_id")?, text_of(r, "record_id")?)))
        .collect();
    // (a) and (b), keyed so each exact key resolves once.
    struct Need<'a> {
        draft: Option<&'a Row>,
        latest: bool,
        pending: bool,
        /// Referenced only by a terminal operation's request: carried when
        /// retained, not required (the applied text lives in the operation
        /// bytes, which are retained exactly).
        optional: bool,
    }
    let mut needs: BTreeMap<(String, String, i64), (DraftContextKey, Need<'a>)> = BTreeMap::new();
    let mut note = |key: DraftContextKey, draft: Option<&'a Row>, latest: bool, pending: bool, optional: bool| {
        let entry = needs
            .entry((key.client_id.clone(), key.segment_id.to_string(), key.generation))
            .or_insert_with(|| (key, Need { draft: None, latest: false, pending: false, optional: true }));
        if draft.is_some() {
            entry.1.draft = draft;
        }
        entry.1.latest |= latest;
        entry.1.pending |= pending;
        entry.1.optional &= optional;
    };
    for draft in drafts {
        if text_of(draft, "project_id") != Some(pid.as_str()) {
            return Err(invalid("edit_drafts row outside the project"));
        }
        let latest = draft_key_of(draft, p, "generation")?.ok_or_else(|| invalid("edit_drafts.generation is not an integer"))?;
        note(latest, Some(draft), true, false, false);
        if let Some(pending) = draft_key_of(draft, p, "pending_generation")? {
            note(pending, Some(draft), false, true, false);
        }
    }
    for key in retained_keys {
        if key.project_id != p {
            return Err(draft_unavailable(key, "retained by a P owner event but keyed to another project"));
        }
        note(key.clone(), None, false, false, false);
    }
    // (c) continued: keys named by selected terminal single-edit operations.
    for operation in operations {
        if text_of(operation, "kind") != Some("edit_segment") {
            continue;
        }
        let json = require_text(operation, "operations", "request_json")?;
        if let Ok((draft_key, segment, _, _)) = decode_pending_draft_request(json) {
            note(DraftContextKey { client_id: draft_key.client_id, project_id: p, segment_id: segment, generation: draft_key.generation }, None, false, false, true);
        }
    }
    let mut rows = Vec::with_capacity(needs.len());
    let mut plain_generations = Vec::new();
    for (_, (key, need)) in needs {
        let Some(context) = find_context(&key)? else {
            if need.optional {
                continue;
            }
            return Err(draft_unavailable(&key, "no retained draft_source_contexts row (a pre-cutover draft needs verified adoption evidence; no legacy_unbound is implied)"));
        };
        if text_of(&context, "project_id") != Some(pid.as_str()) {
            return Err(draft_unavailable(&key, "context belongs to another project"));
        }
        if context.get("generation").and_then(Value::as_integer) != Some(key.generation) {
            return Err(draft_unavailable(&key, "context carries a different generation"));
        }
        let file_id = require_text(&context, "draft_source_contexts", "file_id")?.to_string();
        let file_uuid = parse_canonical_uuid(&file_id).ok_or_else(|| draft_unavailable(&key, "context file_id is not canonical"))?;
        let binding = match context.get("binding") {
            Some(Value::Structured(value)) => DraftBinding::from_json(&value.to_string()).map_err(|e| draft_unavailable(&key, format!("binding: {e}")))?,
            _ => return Err(draft_unavailable(&key, "binding is not a JSON object")),
        };
        binding.validate(Some((p, file_uuid, key.segment_id))).map_err(|e| draft_unavailable(&key, format!("binding: {e}")))?;
        let context_target = require_text(&context, "draft_source_contexts", "latest_target")?;
        let context_present = context.get("latest_target_present").and_then(Value::as_integer).unwrap_or(-1);
        let context_base = context.get("base_revision").and_then(Value::as_integer).unwrap_or(-1);
        // Live-draft witnesses.
        let live_file = segment_file.get(key.segment_id.to_string().as_str()).copied();
        if let Some(live_file) = live_file {
            if live_file != file_id {
                return Err(draft_unavailable(&key, format!("context binds file {file_id} but the segment belongs to file {live_file}")));
            }
        }
        if let (Some(draft), true) = (need.draft, need.latest) {
            let draft_target = require_text(draft, "edit_drafts", "latest_target")?;
            let draft_present = draft.get("latest_target_present").and_then(Value::as_integer).unwrap_or(-2);
            let draft_base = draft.get("base_revision").and_then(Value::as_integer).unwrap_or(-2);
            if draft_target != context_target || draft_present != context_present {
                return Err(draft_unavailable(&key, "the live draft's target bytes or presence differ from its retained context (a changed text or presence needs a new generation)"));
            }
            if draft_base != context_base {
                return Err(draft_unavailable(&key, format!("the live draft is based on revision {draft_base} but its context witnesses {context_base}")));
            }
            // Still-current binding consistency: the segment is live, so its
            // file's current source must be what the latest generation binds.
            if live_file.is_some() {
                match &binding {
                    DraftBinding::Preserved { reference } => {
                        let current = current_epoch_of_file.get(file_id.as_str()).copied();
                        if current != Some(reference.preserved_record_id.to_string().as_str()) {
                            return Err(draft_unavailable(&key, format!(
                                "context binds preserved epoch {} but the file's current source is {}; a conversion must record a rebased generation, never rebind this one",
                                reference.document_epoch.storage_value(),
                                current.map(|c| format!("preserved record {c}")).unwrap_or_else(|| "not a preserved epoch".into())
                            )));
                        }
                    }
                    DraftBinding::Plain { source } => {
                        if current_epoch_of_file.contains_key(file_id.as_str()) {
                            return Err(draft_unavailable(&key, "context binds a plain source generation but the file's current source is a preserved epoch"));
                        }
                        let current = generation_exists(&AssetKey { generation: source.generation, ..source.clone() })?;
                        if !current {
                            return Err(draft_unavailable(&key, format!("bound source generation {} is not in the catalog", source.generation)));
                        }
                    }
                    DraftBinding::LegacyUnbound { .. } => {}
                }
            }
        }
        if let (Some(draft), true) = (need.draft, need.pending) {
            let json = require_text(draft, "edit_drafts", "pending_request_json")?;
            let (draft_key, segment, expected_revision, target) = decode_pending_draft_request(json).map_err(|e| draft_unavailable(&key, format!("pending request: {e}")))?;
            if draft_key.client_id != key.client_id || draft_key.generation != key.generation || segment != key.segment_id {
                return Err(draft_unavailable(&key, "the pending request names a different draft key or segment"));
            }
            if expected_revision != context_base {
                return Err(draft_unavailable(&key, format!("the pending request expects revision {expected_revision} but the context witnesses {context_base}")));
            }
            if let Some(target) = target {
                if target.target() != context_target || i64::from(target.is_present()) != context_present {
                    return Err(draft_unavailable(&key, "the pending request's target witness differs from the retained context"));
                }
            }
        }
        // Join the binding to its exact retained source.
        match &binding {
            DraftBinding::Preserved { reference } => {
                let record = preserved_by_record
                    .get(reference.preserved_record_id.to_string().as_str())
                    .ok_or_else(|| draft_unavailable(&key, format!("preserved record {} is not retained by P", reference.preserved_record_id)))?;
                let epoch: DocumentEpoch = match record.get("document_epoch") {
                    Some(Value::Structured(v)) => serde_json::from_value(v.clone())?,
                    _ => return Err(invalid("preserved_documents.document_epoch")),
                };
                if text_of(record, "file_id") != Some(file_id.as_str())
                    || epoch != reference.document_epoch
                    || text_of(record, "original_generation") != Some(reference.original_generation.to_string().as_str())
                    || text_of(record, "original_sha256") != Some(reference.original_sha256.as_str())
                    || text_of(record, "unit_manifest_sha256") != Some(reference.unit_manifest_sha256.as_str())
                {
                    return Err(draft_unavailable(&key, "preserved reference disagrees with the retained record (file, epoch, generation or digests)"));
                }
            }
            DraftBinding::Plain { source } => {
                if !generation_exists(source)? {
                    return Err(draft_unavailable(&key, format!("bound source generation {} of file {} has no catalog version", source.generation, source.owner_row_id)));
                }
                plain_generations.push(source.clone());
            }
            DraftBinding::LegacyUnbound { .. } => {}
        }
        rows.push(context);
    }
    Ok(ResolvedDraftContexts { rows, plain_generations })
}

/// Select the complete closure of project `p` inside the caller's read
/// snapshot (inventory table, reference closure and history extraction).
fn select_closure(conn: &Connection, p: Uuid) -> ArchiveResult<Closure> {
    let pid = p.to_string();
    let mut tables: BTreeMap<&'static str, Vec<Row>> = BTreeMap::new();
    let mut projects = read_rows(conn, "projects", "id = ?1", &[&pid])?;
    if projects.len() != 1 {
        return Err(ArchiveError::NotFound(p));
    }
    let project = projects.remove(0);
    let settings = settings_object(&project)?;

    // Files and segments.
    let files = read_rows(conn, "project_files", "project_id = ?1 ORDER BY id", &[&pid])?;
    let segments = read_rows(conn, "segments", "project_id = ?1 ORDER BY id", &[&pid])?;
    let file_ids: BTreeSet<&str> = ids_of(&files, "id").collect();
    for segment in &segments {
        let file = require_text(segment, "segments", "file_id")?;
        if !file_ids.contains(file) {
            return Err(invalid(format!("segment {} references file {file} outside project", text_of(segment, "id").unwrap_or_default())));
        }
    }

    // Style references: strictly decoded project arrays; mixed-project
    // references are a live foreign semantic dependency.
    let mut style_references = Vec::new();
    let mut tm_ids: BTreeSet<Uuid> = BTreeSet::new();
    for row in read_rows(conn, "style_references", "1 ORDER BY id", &[])? {
        let id = require_text(&row, "style_references", "id")?;
        let projects_listed = json_uuid_list(text_of(&row, "project_ids"), &format!("style_references {id} project_ids"))?;
        if !projects_listed.contains(&p) {
            continue;
        }
        if projects_listed.iter().any(|other| *other != p) {
            return Err(ArchiveError::DependencyUnavailable(format!(
                "style reference {id} spans other projects; no portable representation exists"
            )));
        }
        tm_ids.extend(json_uuid_list(text_of(&row, "tm_ids"), &format!("style_references {id} tm_ids"))?);
        style_references.push(row);
    }

    // Translation memories: links ∪ settings ∪ style dependencies; the
    // export policy forbids a master TM, and a missing configured one fails.
    let tm_links = read_rows(conn, "project_tm_links", "project_id = ?1 ORDER BY tm_id", &[&pid])?;
    for link in &tm_links {
        tm_ids.insert(Uuid::parse_str(require_text(link, "project_tm_links", "tm_id")?).map_err(|_| invalid("project_tm_links.tm_id is not a UUID"))?);
    }
    tm_ids.extend(settings_uuid_list(&settings, "tm_ids")?);
    let mut translation_memories = Vec::new();
    for tm in &tm_ids {
        let mut rows = read_rows(conn, "translation_memories", "id = ?1", &[&tm.to_string()])?;
        let Some(row) = rows.pop() else {
            return Err(ArchiveError::DependencyUnavailable(format!("translation memory {tm} is configured but does not exist")));
        };
        if text_of(&row, "tm_type") == Some("master") {
            return Err(ArchiveError::DependencyUnavailable(format!(
                "translation memory {tm} is a master TM; the backup policy forbids its redistribution"
            )));
        }
        translation_memories.push(row);
    }
    let tm_list = in_list(&uuid_set(&tm_ids));
    let translation_units = read_rows(conn, "translation_units", &format!("tm_id IN {tm_list} ORDER BY id"), &[])?;

    // Byron kits: every kit imported into P, with its chunk bindings, the
    // records it delivered and the translator's notes. Chunk bindings are
    // hard references (the schema cascades them from the segment and the
    // kit), so one that names a segment outside P is not archivable.
    let kits = read_kit_rows(conn, "byron_kits", "project_id = ?1 ORDER BY id", &[&pid])?;
    let kit_ids: BTreeSet<String> = ids_of(&kits, "id").map(String::from).collect();
    let kit_list = in_list(&kit_ids);
    let kit_chunks = read_kit_rows(conn, "byron_segment_chunks", &format!("kit_id IN {kit_list} ORDER BY segment_id"), &[])?;
    {
        let segment_ids: BTreeSet<&str> = ids_of(&segments, "id").collect();
        for chunk in &kit_chunks {
            let segment = require_text(chunk, "byron_segment_chunks", "segment_id")?;
            if !segment_ids.contains(segment) {
                return Err(invalid(format!("kit chunk binding names segment {segment} outside project")));
            }
        }
    }
    let kit_records = read_kit_rows(conn, "byron_kit_records", &format!("kit_id IN {kit_list} ORDER BY kit_id, kind, record_id"), &[])?;
    let kit_notes = read_kit_rows(conn, "byron_notes", &format!("(project_id = ?1 OR kit_id IN {kit_list}) ORDER BY id"), &[&pid])?;
    for note in &kit_notes {
        let id = require_text(note, "byron_notes", "id")?;
        if text_of(note, "project_id") != Some(pid.as_str()) || !kit_ids.contains(require_text(note, "byron_notes", "kit_id")?) {
            return Err(invalid(format!("translator note {id} names a project and a kit that do not belong together")));
        }
    }

    // Glossaries.
    let glossary_links = read_rows(conn, "project_glossary_links", "project_id = ?1 ORDER BY glossary_id", &[&pid])?;
    let mut glossary_ids: BTreeSet<Uuid> = BTreeSet::new();
    for link in &glossary_links {
        glossary_ids.insert(Uuid::parse_str(require_text(link, "project_glossary_links", "glossary_id")?).map_err(|_| invalid("project_glossary_links.glossary_id is not a UUID"))?);
    }
    glossary_ids.extend(settings_uuid_list(&settings, "glossary_ids")?);
    // A kit's glossary is the kit's TBX as imported, and `kit_snapshot`
    // reads it through `byron_kits.glossary_id`, so it joins the closure
    // even when the project has since unlinked it. The column is a soft
    // reference (the schema declares no foreign key): a glossary that was
    // deleted outright leaves the id naming nothing, and the kit row is
    // archived as it stands. `kit_soft_reference_conflict` keeps such an id
    // from binding to another database's glossary on restore.
    for kit in &kits {
        if let Some(Value::Text(glossary)) = kit.get("glossary_id") {
            let id = parse_canonical_uuid(glossary).ok_or_else(|| invalid("byron_kits.glossary_id is not a canonical UUID"))?;
            let live: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM glossaries WHERE id = ?1)", [glossary], |r| r.get(0))?;
            if live {
                glossary_ids.insert(id);
            }
        }
    }
    let mut glossaries = Vec::new();
    for glossary in &glossary_ids {
        let mut rows = read_rows(conn, "glossaries", "id = ?1", &[&glossary.to_string()])?;
        let Some(row) = rows.pop() else {
            return Err(ArchiveError::DependencyUnavailable(format!("glossary {glossary} is configured but does not exist")));
        };
        glossaries.push(row);
    }
    let glossary_list = in_list(&uuid_set(&glossary_ids));
    let glossary_entries = read_rows(conn, "glossary_entries", &format!("glossary_id IN {glossary_list} ORDER BY id"), &[])?;

    // Voice profiles embedded in settings, when a catalog row exists.
    let mut voice_profile_ids = BTreeSet::new();
    if let Some(profiles) = settings.get("voice_profiles") {
        let Some(profiles) = profiles.as_array() else {
            return Err(invalid("projects.settings.voice_profiles is not an array"));
        };
        for profile in profiles {
            if let Some(id) = profile.get("id").and_then(serde_json::Value::as_str) {
                voice_profile_ids.insert(id.to_string());
            }
        }
    }
    let voice_profiles = read_rows(conn, "voice_profiles", &format!("id IN {} ORDER BY id", in_list(&voice_profile_ids)), &[])?;

    // Cards: owned, linked, and referenced by P history; every referenced
    // foreign card needs a live P link.
    let links = read_rows(conn, "project_character_cards", "project_id = ?1 ORDER BY character_card_id", &[&pid])?;
    let linked: BTreeSet<String> = ids_of(&links, "character_card_id").map(String::from).collect();
    let rework = read_rows(conn, "rework_requests", "project_id = ?1 ORDER BY id", &[&pid])?;
    let segment_list = in_list(&ids_of(&segments, "id").map(String::from).collect());
    let revisions = read_rows(conn, "segment_revisions", &format!("segment_id IN {segment_list} ORDER BY id"), &[])?;
    for request in &rework {
        let segment = require_text(request, "rework_requests", "segment_id")?;
        if !segments.iter().any(|s| text_of(s, "id") == Some(segment)) {
            return Err(invalid(format!("rework request names segment {segment} outside project")));
        }
    }
    // Prompts referenced by revisions, with their complete parent closure.
    let mut prompt_ids: BTreeSet<String> = ids_of(&revisions, "prompt_id").map(String::from).collect();
    let mut prompts: Vec<Row> = Vec::new();
    let mut frontier: Vec<String> = prompt_ids.iter().cloned().collect();
    let mut visited: BTreeSet<String> = BTreeSet::new();
    while let Some(id) = frontier.pop() {
        if !visited.insert(id.clone()) {
            continue;
        }
        let mut rows = read_rows(conn, "translation_prompts", "id = ?1", &[&id])?;
        let Some(row) = rows.pop() else {
            return Err(ArchiveError::DependencyUnavailable(format!("prompt {id} referenced by history does not exist")));
        };
        if let Some(Value::Text(parent)) = row.get("parent_id") {
            frontier.push(parent.clone());
            prompt_ids.insert(parent.clone());
        }
        prompts.push(row);
    }
    let mut card_ids: BTreeSet<String> = BTreeSet::new();
    for row in read_rows(conn, "character_cards", "project_id = ?1", &[&pid])? {
        card_ids.insert(require_text(&row, "character_cards", "id")?.to_string());
    }
    card_ids.extend(linked.iter().cloned());
    let mut referenced: Vec<(String, String)> = Vec::new();
    for row in &rework {
        referenced.push((require_text(row, "rework_requests", "card_id")?.into(), "rework request".into()));
    }
    for row in &revisions {
        if let Some(Value::Text(card)) = row.get("character_card_id") {
            referenced.push((card.clone(), "segment revision".into()));
        }
    }
    for row in &prompts {
        for card in json_uuid_list(text_of(row, "character_card_ids"), "translation_prompts.character_card_ids")? {
            referenced.push((card.to_string(), "prompt dependency".into()));
        }
    }
    for (card, via) in referenced {
        if card_ids.contains(&card) {
            continue;
        }
        let owner: Option<String> = conn.query_row("SELECT project_id FROM character_cards WHERE id=?1", [&card], |r| r.get(0)).optional()?;
        match owner {
            Some(owner) if owner == pid => {
                card_ids.insert(card);
            }
            Some(_) => {
                return Err(ArchiveError::DependencyUnavailable(format!(
                    "character card {card} (named by a {via}) is owned by another project and has no live link to {p}"
                )))
            }
            None => return Err(ArchiveError::DependencyUnavailable(format!("character card {card} (named by a {via}) does not exist"))),
        }
    }
    let card_list = in_list(&card_ids);
    let cards = read_rows(conn, "character_cards", &format!("id IN {card_list} ORDER BY id"), &[])?;
    for card in &cards {
        let owner = require_text(card, "character_cards", "project_id")?;
        let id = require_text(card, "character_cards", "id")?;
        if owner != pid && !linked.contains(id) {
            return Err(ArchiveError::DependencyUnavailable(format!("character card {id} is foreign-owned without a live link")));
        }
    }
    let card_revisions = read_rows(conn, "character_card_revisions", &format!("card_id IN {card_list} ORDER BY card_id, revision"), &[])?;

    // Characters, phases, aliases, boundaries.
    let project_characters = read_rows(conn, "project_characters", "project_id = ?1 ORDER BY character_id", &[&pid])?;
    let boundaries = read_rows(conn, "character_phase_boundaries", "project_id = ?1 ORDER BY id", &[&pid])?;
    let mut character_ids: BTreeSet<String> = ids_of(&project_characters, "character_id").map(String::from).collect();
    character_ids.extend(ids_of(&boundaries, "character_id").map(String::from));
    for row in read_rows(conn, "character_aliases", "project_id = ?1", &[&pid])? {
        character_ids.insert(require_text(&row, "character_aliases", "character_id")?.into());
    }
    let mut phase_ids: BTreeSet<String> = ids_of(&boundaries, "phase_id").map(String::from).collect();
    // Schema 11: a card is the sheet of a character's phase; both travel
    // with it.
    for card in &cards {
        if let Some(Value::Text(character)) = card.get("character_id") {
            character_ids.insert(character.clone());
        }
        if let Some(Value::Text(phase)) = card.get("phase_id") {
            phase_ids.insert(phase.clone());
        }
    }
    for segment in &segments {
        if let Some(Value::Text(speaker)) = segment.get("speaker_id") {
            character_ids.insert(speaker.clone());
        }
        if let Some(Value::Text(phase)) = segment.get("phase_id") {
            phase_ids.insert(phase.clone());
        }
    }
    for unit in &translation_units {
        if let Some(Value::Text(key)) = unit.get("voice_character_key") {
            let id: Option<String> = conn.query_row("SELECT id FROM characters WHERE key=?1", [key], |r| r.get(0)).optional()?;
            if let Some(id) = id {
                character_ids.insert(id);
            }
        }
    }
    for phase in &phase_ids {
        let character: Option<String> = conn.query_row("SELECT character_id FROM character_phases WHERE id=?1", [phase], |r| r.get(0)).optional()?;
        match character {
            Some(character) => {
                character_ids.insert(character);
            }
            None => return Err(ArchiveError::DependencyUnavailable(format!("phase {phase} referenced by P does not exist"))),
        }
    }
    let character_list = in_list(&character_ids);
    let characters = read_rows(conn, "characters", &format!("id IN {character_list} ORDER BY id"), &[])?;
    if characters.len() != character_ids.len() {
        return Err(ArchiveError::DependencyUnavailable("a character referenced by P does not exist".into()));
    }
    let phases = read_rows(conn, "character_phases", &format!("character_id IN {character_list} ORDER BY id"), &[])?;
    let aliases = read_rows(
        conn,
        "character_aliases",
        &format!("(project_id = ?1 OR (project_id IS NULL AND character_id IN {character_list})) ORDER BY id"),
        &[&pid],
    )?;

    // Clients.
    let mut client_ids: BTreeSet<String> = BTreeSet::new();
    for row in std::iter::once(&project).chain(&translation_memories).chain(&glossaries) {
        if let Some(Value::Text(client)) = row.get("client_id") {
            client_ids.insert(client.clone());
        }
    }
    let clients = read_rows(conn, "clients", &format!("id IN {} ORDER BY id", in_list(&client_ids)), &[])?;
    if clients.len() != client_ids.len() {
        return Err(ArchiveError::DependencyUnavailable("a client referenced by P does not exist".into()));
    }

    // History.
    let selected = attributed_operations(conn, p)?;
    let selected_list = in_list(&uuid_set(&selected));
    let operations = read_rows(conn, "operations", &format!("id IN {selected_list} ORDER BY id"), &[])?;
    let changes = read_rows(conn, "operation_changes", &format!("operation_id IN {selected_list} ORDER BY operation_id, ordinal"), &[])?;
    let dispatches = read_rows(conn, "operation_dispatches", &format!("project_id = ?1 AND operation_id IN {selected_list} ORDER BY operation_id"), &[&pid])?;
    let legacy = read_rows(conn, "operation_dispatch_legacy", &format!("operation_id IN {selected_list} ORDER BY operation_id"), &[])?;
    let provenance = read_rows(conn, "operation_project_provenance", &format!("operation_id IN {selected_list} ORDER BY operation_id, decision_sequence"), &[])?;
    validate_history(&operations, &changes, &dispatches, &legacy, &revisions, &provenance)?;

    // Drafts: their retained source contexts are resolved once the owner
    // events are known (a retained history key is a positive reference).
    let drafts = read_rows(conn, "edit_drafts", "project_id = ?1 ORDER BY client_id, segment_id", &[&pid])?;

    // Assets and their proof.
    let mut assets: Vec<SelectedAsset> = Vec::new();
    let mut asset_versions: Vec<Row> = Vec::new();
    let mut catalog_owners: BTreeSet<Uuid> = BTreeSet::new();
    catalog_owners.insert(p);
    let versions = AssetVersionRepository::new(conn);
    let events = read_rows(conn, "asset_owner_events", "project_id = ?1 ORDER BY owner_table, owner_row_id, sequence", &[&pid])?;
    // Chain validation and the extension each generation was recorded under.
    let mut chains: BTreeMap<(String, String), Vec<&Row>> = BTreeMap::new();
    for event in &events {
        chains
            .entry((require_text(event, "asset_owner_events", "owner_table")?.into(), require_text(event, "asset_owner_events", "owner_row_id")?.into()))
            .or_default()
            .push(event);
    }
    let mut referenced_keys: HashMap<AssetKey, Option<String>> = HashMap::new();
    let mut latest_after: HashMap<(String, String), Option<AssetKey>> = HashMap::new();
    for ((owner_table, owner_id), chain) in &chains {
        let mut previous: Option<String> = None;
        for (index, event) in chain.iter().enumerate() {
            let sequence = event.get("sequence").and_then(Value::as_integer).unwrap_or(-1);
            let previous_id = text_of(event, "previous_event_id").map(String::from);
            if sequence != index as i64 || previous_id != previous {
                return Err(ArchiveError::HistoryAssetUnavailable(format!(
                    "owner chain {owner_table}/{owner_id} for {p} is gapped at sequence {sequence}; history is unattributable"
                )));
            }
            previous = Some(require_text(event, "asset_owner_events", "event_id")?.into());
            for (asset_column, row_column) in [("before_asset", "before_row"), ("after_asset", "after_row")] {
                if let Some(Value::Structured(value)) = event.get(asset_column) {
                    let key: AssetKey = serde_json::from_value(value.clone())?;
                    let extension = match event.get(row_column) {
                        Some(Value::Structured(row)) => match owner_table.as_str() {
                            "project_files" => row.get("filename").and_then(serde_json::Value::as_str).and_then(extension_of_filename).map(|e| e.to_string()),
                            _ => row.get("avatar_path").and_then(serde_json::Value::as_str).and_then(extension_of_path),
                        },
                        _ => None,
                    };
                    let entry = referenced_keys.entry(key).or_insert(None);
                    if entry.is_none() {
                        *entry = extension;
                    }
                }
            }
            if index + 1 == chain.len() {
                let after = match event.get("after_asset") {
                    Some(Value::Structured(value)) => Some(serde_json::from_value(value.clone())?),
                    _ => None,
                };
                latest_after.insert((owner_table.clone(), owner_id.clone()), after);
            }
        }
    }
    // Current generations of live owners, proved by the chain's latest event.
    let mut current_required: Vec<(OwnerKind, String, Option<String>)> = Vec::new();
    for file in &files {
        current_required.push((OwnerKind::File, require_text(file, "project_files", "id")?.into(), extension_of_filename(require_text(file, "project_files", "filename")?).map(String::from)));
    }
    for card in &cards {
        if let Some(Value::Text(path)) = card.get("avatar_path") {
            current_required.push((OwnerKind::Card, require_text(card, "character_cards", "id")?.into(), extension_of_path(path)));
        }
    }
    for (owner_kind, owner_id, extension) in &current_required {
        let (table, kind) = match owner_kind {
            OwnerKind::File => ("project_files", AssetKind::ProjectFileSource),
            OwnerKind::Card => ("character_cards", AssetKind::CharacterCardAvatar),
        };
        let owner_uuid = parse_canonical_uuid(owner_id).ok_or_else(|| invalid(format!("{table} id {owner_id:?} is not canonical")))?;
        let Some(current) = versions.current(table, owner_uuid, kind)? else {
            return Err(ArchiveError::AssetSnapshotUnavailable(match owner_kind {
                OwnerKind::File => format!(
                    "project file {owner_id} has no recorded source. {}",
                    missing_source_remedy(
                        files.iter().find(|file| text_of(file, "id") == Some(owner_id.as_str())).and_then(|file| text_of(file, "format")).unwrap_or_default()
                    )
                ),
                OwnerKind::Card => format!(
                    "{table} {owner_id} has no adopted current {} generation; adopt it before a complete backup",
                    kind.as_str()
                ),
            }));
        };
        let proved = latest_after.get(&(table.to_string(), owner_id.clone())).cloned().flatten();
        if proved.as_ref() != Some(&current.key()) {
            return Err(ArchiveError::HistoryAssetUnavailable(format!(
                "current generation {} of {table} {owner_id} has no retained P event anchoring it",
                current.generation
            )));
        }
        if let Some(extension) = extension {
            referenced_keys.insert(current.key(), Some(extension.clone()));
        }
    }
    // Every historical version of a P-owned owner must be referenced.
    for version in read_rows(conn, "asset_versions", "owner_project_id = ?1 AND owner_table IN ('project_files','character_cards') AND role = 'historical'", &[&pid])? {
        let key = AssetKey {
            owner_table: require_text(&version, "asset_versions", "owner_table")?.into(),
            owner_row_id: parse_canonical_uuid(require_text(&version, "asset_versions", "owner_row_id")?).ok_or_else(|| invalid("asset_versions.owner_row_id"))?,
            kind: AssetKind::parse(require_text(&version, "asset_versions", "kind")?)?,
            generation: parse_canonical_uuid(require_text(&version, "asset_versions", "generation")?).ok_or_else(|| invalid("asset_versions.generation"))?,
        };
        if !referenced_keys.contains_key(&key) {
            return Err(ArchiveError::HistoryAssetUnavailable(format!(
                "historical generation {} of {} {} has no retained P event reference",
                key.generation, key.owner_table, key.owner_row_id
            )));
        }
    }
    // Draft source contexts: the latest key of every live draft, each
    // non-NULL pending key, and every key positively retained by P's owner
    // events; each resolved exactly once and joined to its binding.
    let preserved = read_rows(conn, "preserved_documents", "project_id = ?1 ORDER BY record_id", &[&pid])?;
    let mut retained_keys: Vec<DraftContextKey> = Vec::new();
    for event in &events {
        if let Some(Value::Structured(keys)) = event.get("retained_draft_keys") {
            retained_keys.extend(serde_json::from_value::<Vec<DraftContextKey>>(keys.clone())?);
        }
    }
    let draft_contexts = resolve_draft_contexts(
        p,
        &drafts,
        &retained_keys,
        &operations,
        &segments,
        &preserved,
        &|key| {
            read_row_by_key(
                conn,
                "draft_source_contexts",
                &[Value::Text(key.client_id.clone()), Value::Text(key.project_id.to_string()), Value::Text(key.segment_id.to_string()), Value::Integer(key.generation)],
            )
        },
        &|key| Ok(versions.find(key)?.is_some()),
    )?;
    for key in &draft_contexts.plain_generations {
        // A draft-bound generation is retained by P's own owner events; a
        // key nothing anchors is not made archivable by the draft alone.
        if !referenced_keys.contains_key(key) {
            return Err(ArchiveError::DraftContextUnavailable(format!(
                "draft context binds generation {} of project_files {} which no retained P owner event anchors",
                key.generation, key.owner_row_id
            )));
        }
    }
    // Resolve every referenced generation to its catalog row and bytes.
    let store_path_of = |row: &Row| -> ArchiveResult<String> { Ok(require_text(row, "asset_versions", "storage_relative_path")?.into()) };
    for (key, extension) in &referenced_keys {
        let Some(version) = versions.find(key)? else {
            return Err(ArchiveError::HistoryAssetUnavailable(format!(
                "generation {} of {} {} is referenced by P history but has no catalog version",
                key.generation, key.owner_table, key.owner_row_id
            )));
        };
        let mut rows = read_rows(conn, "asset_versions", "owner_table = ?1 AND owner_row_id = ?2 AND kind = ?3 AND generation = ?4", &[&key.owner_table, &key.owner_row_id.to_string(), &key.kind.as_str(), &key.generation.to_string()])?;
        let row = rows.pop().ok_or_else(|| invalid("catalog row vanished"))?;
        let Some(extension) = extension else {
            return Err(ArchiveError::HistoryAssetUnavailable(format!(
                "generation {} of {} {} has no recorded owner row to derive its restored path from",
                key.generation, key.owner_table, key.owner_row_id
            )));
        };
        catalog_owners.insert(version.owner_project_id);
        let restored_path = restored_asset_path(&key.owner_table, key.owner_row_id, key.generation, extension)?;
        assets.push(SelectedAsset {
            inventory: AssetInventory {
                owner_table: key.owner_table.clone(),
                owner_row_id: key.owner_row_id,
                kind: key.kind,
                generation: key.generation,
                role: version.role,
                member: asset_member_path(&key.owner_table, key.owner_row_id, key.kind, key.generation, None)?,
                restored_path,
                bytes: version.bytes as u64,
                sha256: version.sha256.clone(),
            },
            storage_relative_path: store_path_of(&row)?,
        });
        asset_versions.push(row);
    }
    // Preserved originals.
    for record in &preserved {
        let record_id = parse_canonical_uuid(require_text(record, "preserved_documents", "record_id")?).ok_or_else(|| invalid("record_id"))?;
        let file_id = parse_canonical_uuid(require_text(record, "preserved_documents", "file_id")?).ok_or_else(|| invalid("file_id"))?;
        let generation = parse_canonical_uuid(require_text(record, "preserved_documents", "original_generation")?).ok_or_else(|| invalid("original_generation"))?;
        let epoch: DocumentEpoch = match record.get("document_epoch") {
            Some(Value::Structured(v)) => serde_json::from_value(v.clone())?,
            _ => return Err(invalid("preserved_documents.document_epoch")),
        };
        if text_of(record, "role") == Some("current") && !file_ids.contains(file_id.to_string().as_str()) {
            return Err(invalid(format!("current preserved epoch {record_id} has no live project file")));
        }
        let key = AssetKey { owner_table: "preserved_documents".into(), owner_row_id: record_id, kind: AssetKind::PreservedDocumentOriginal, generation };
        let Some(version) = versions.find(&key)? else {
            return Err(ArchiveError::HistoryAssetUnavailable(format!("preserved epoch {record_id} has no catalog version for generation {generation}")));
        };
        let mut rows = read_rows(conn, "asset_versions", "owner_table = 'preserved_documents' AND owner_row_id = ?1 AND generation = ?2", &[&record_id.to_string(), &generation.to_string()])?;
        let row = rows.pop().ok_or_else(|| invalid("catalog row vanished"))?;
        if version.sha256 != text_of(record, "original_sha256").unwrap_or_default() || version.bytes != record.get("original_bytes").and_then(Value::as_integer).unwrap_or(-1) {
            return Err(ArchiveError::HistoryAssetUnavailable(format!("preserved epoch {record_id} disagrees with its catalog version")));
        }
        catalog_owners.insert(version.owner_project_id);
        assets.push(SelectedAsset {
            inventory: AssetInventory {
                owner_table: "preserved_documents".into(),
                owner_row_id: record_id,
                kind: AssetKind::PreservedDocumentOriginal,
                generation,
                role: version.role,
                member: asset_member_path("preserved_documents", record_id, AssetKind::PreservedDocumentOriginal, generation, Some((file_id, &epoch.storage_value())))?,
                restored_path: require_text(record, "preserved_documents", "artifact_relative_path")?.into(),
                bytes: version.bytes as u64,
                sha256: version.sha256.clone(),
            },
            storage_relative_path: store_path_of(&row)?,
        });
        asset_versions.push(row);
    }
    assets.sort_by(|a, b| {
        (&a.inventory.owner_table, a.inventory.owner_row_id, a.inventory.generation)
            .cmp(&(&b.inventory.owner_table, b.inventory.owner_row_id, b.inventory.generation))
    });
    // Retention references are projected from the events' inline column.
    let mut retention_rows: Vec<Row> = Vec::new();
    for event in &events {
        let event_id = require_text(event, "asset_owner_events", "event_id")?;
        let inline: Vec<RetentionReference> = conn
            .query_row("SELECT retention_references FROM asset_owner_events WHERE event_id=?1", [event_id], |r| r.get::<_, String>(0))
            .map_err(ArchiveError::from)
            .and_then(|text| serde_json::from_str(&text).map_err(ArchiveError::from))?;
        for reference in inline {
            let mut row = Row::new();
            row.insert("reference_id".into(), Value::Text(reference.reference_id.to_string()));
            row.insert("project_id".into(), Value::Text(reference.project_id.to_string()));
            row.insert("asset".into(), Value::Structured(serde_json::to_value(&reference.asset)?));
            row.insert("owner_event_id".into(), Value::Text(reference.owner_event_id.to_string()));
            row.insert("anchor".into(), Value::Structured(serde_json::to_value(&reference.anchor)?));
            retention_rows.push(row);
        }
    }
    let events_archived: Vec<Row> = events
        .iter()
        .map(|event| {
            let mut row = event.clone();
            row.remove("retention_references");
            row
        })
        .collect();

    // Projections: portable root, source paths, avatar paths, shared owner.
    let mut projections = Vec::new();
    let mut project = project;
    let source_path = require_text(&project, "projects", "path")?.to_string();
    projections.push(RowProjection {
        table: "projects".into(),
        row_key: vec![serde_json::json!(pid)],
        field: "path".into(),
        reason: ProjectionReason::PortableProjectRoot,
        source_value: serde_json::json!(source_path),
        archive_value: serde_json::json!(""),
    });
    project.insert("path".into(), Value::Text(String::new()));
    let mut files = files;
    for file in &mut files {
        let id = require_text(file, "project_files", "id")?.to_string();
        let current = assets
            .iter()
            .find(|a| a.inventory.owner_table == "project_files" && a.inventory.owner_row_id.to_string() == id && a.inventory.role == AssetRole::Current)
            .ok_or_else(|| invalid(format!("file {id} lost its current asset")))?;
        let source_value = require_text(file, "project_files", "relative_path")?.to_string();
        if source_value != current.inventory.restored_path {
            projections.push(RowProjection {
                table: "project_files".into(),
                row_key: vec![serde_json::json!(id)],
                field: "relative_path".into(),
                reason: ProjectionReason::PortableSourcePath,
                source_value: serde_json::json!(source_value),
                archive_value: serde_json::json!(current.inventory.restored_path),
            });
            file.insert("relative_path".into(), Value::Text(current.inventory.restored_path.clone()));
        }
    }
    let mut cards = cards;
    for card in &mut cards {
        let id = require_text(card, "character_cards", "id")?.to_string();
        if let Some(Value::Text(path)) = card.get("avatar_path").cloned() {
            let current = assets
                .iter()
                .find(|a| a.inventory.owner_table == "character_cards" && a.inventory.owner_row_id.to_string() == id && a.inventory.role == AssetRole::Current)
                .ok_or_else(|| invalid(format!("card {id} lost its current avatar")))?;
            if path != current.inventory.restored_path {
                projections.push(RowProjection {
                    table: "character_cards".into(),
                    row_key: vec![serde_json::json!(id)],
                    field: "avatar_path".into(),
                    reason: ProjectionReason::PortableAvatarPath,
                    source_value: serde_json::json!(path),
                    archive_value: serde_json::json!(current.inventory.restored_path),
                });
                card.insert("avatar_path".into(), Value::Text(current.inventory.restored_path.clone()));
            }
        }
        let owner = require_text(card, "character_cards", "project_id")?.to_string();
        if owner != pid {
            projections.push(RowProjection {
                table: "character_cards".into(),
                row_key: vec![serde_json::json!(id)],
                field: "project_id".into(),
                reason: ProjectionReason::SharedCardOwner,
                source_value: serde_json::json!(owner),
                archive_value: serde_json::json!(pid),
            });
            card.insert("project_id".into(), Value::Text(pid.clone()));
        }
    }

    tables.insert("translation_memories", translation_memories);
    tables.insert("translation_units", translation_units);
    tables.insert("glossaries", glossaries);
    tables.insert("glossary_entries", glossary_entries);
    tables.insert("projects", vec![project]);
    tables.insert("project_files", files);
    tables.insert("segments", segments);
    tables.insert("clients", clients);
    tables.insert("voice_profiles", voice_profiles);
    tables.insert("character_cards", cards);
    tables.insert("project_character_cards", links);
    tables.insert("character_card_revisions", card_revisions);
    tables.insert("rework_requests", rework);
    tables.insert("style_references", style_references);
    tables.insert("project_tm_links", tm_links);
    tables.insert("project_glossary_links", glossary_links);
    tables.insert("characters", characters);
    tables.insert("character_phases", phases);
    tables.insert("character_aliases", aliases);
    tables.insert("project_characters", project_characters);
    tables.insert("character_phase_boundaries", boundaries);
    tables.insert("translation_prompts", dedup_rows("translation_prompts", prompts));
    tables.insert("segment_revisions", revisions);
    tables.insert("operations", operations);
    tables.insert("operation_changes", changes);
    tables.insert("edit_drafts", drafts);
    tables.insert("operation_dispatches", dispatches);
    tables.insert("operation_dispatch_legacy", legacy);
    tables.insert("preserved_documents", preserved);
    tables.insert("asset_versions", dedup_rows("asset_versions", asset_versions));
    tables.insert("operation_project_provenance", provenance);
    tables.insert("draft_source_contexts", draft_contexts.rows);
    tables.insert("asset_owner_events", events_archived);
    tables.insert("asset_retention_references", retention_rows);
    tables.insert("byron_kits", kits);
    tables.insert("byron_segment_chunks", kit_chunks);
    tables.insert("byron_kit_records", kit_records);
    tables.insert("byron_notes", kit_notes);
    Ok(Closure { tables, assets, projections, catalog_owners })
}

fn table_exists(conn: &Connection, table: &str) -> ArchiveResult<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [table],
        |r| r.get(0),
    )?)
}

/// [`read_rows`] for a kit table. The four tables are created by replaying
/// `SCHEMA_SQL` (`IF NOT EXISTS`, no schema version bump), so a connection
/// to a database no build with kit support has opened may not have them;
/// such a database holds no kit rows.
fn read_kit_rows(conn: &Connection, table: &str, where_sql: &str, params: &[&dyn rusqlite::ToSql]) -> ArchiveResult<Vec<Row>> {
    if !table_exists(conn, table)? {
        return Ok(Vec::new());
    }
    read_rows(conn, table, where_sql, params)
}

/// A project where a QA finding was ignored (`qa_overrides`, H-16) is
/// refused by name for the same reason as a Byron kit: this format's content
/// tables are pinned and do not carry the overrides, and archiving without
/// them would silently bring every ignored finding back.
fn refuse_qa_overrides(conn: &Connection, project_id: Uuid) -> ArchiveResult<()> {
    let has_table: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'qa_overrides')",
        [],
        |r| r.get(0),
    )?;
    if !has_table {
        return Ok(());
    }
    let overrides: i64 = conn.query_row(
        "SELECT COUNT(*) FROM qa_overrides WHERE project_id = ?1",
        [project_id.to_string()],
        |r| r.get(0),
    )?;
    if overrides == 0 {
        return Ok(());
    }
    Err(ArchiveError::DependencyUnavailable(format!(
        "this project has {overrides} ignored QA finding(s), and a project archive does not carry QA overrides yet. Use the whole-database backup to keep them"
    )))
}

/// Contract "Inclusion": an unknown live user table with unclassified
/// ownership blocks a complete project claim.
fn refuse_unknown_tables(conn: &Connection) -> ArchiveResult<()> {
    const WORKSPACE_TABLES: [&str; 13] = [
        "mt_configs",
        // Checkpoints (H-26) are restore points inside this workspace: a
        // project archive restores the project as it is, and the workspace
        // snapshot keeps every table, these included.
        "project_checkpoints",
        "app_settings",
        "schema_version",
        "schema_migration_reports",
        "restore_journal",
        "operation_dispatch_meta",
        "workspace_admission",
        "tu_fts",
        "tu_fts_data",
        "tu_fts_idx",
        "tu_fts_docsize",
        "tu_fts_config",
        // Burned lineage retained by the legacy card repair; classified as
        // workspace history, never project content.
        "character_cards_legacy",
    ];
    let known: HashSet<&str> = CONTENT_TABLES
        .into_iter()
        .chain(["preserved_documents", "asset_versions", "asset_owner_events", "operation_project_provenance", "draft_source_contexts"])
        // L08-04's editable variants. Classified deliberately as *derived*
        // project content rather than added to `CONTENT_TABLES`: extending
        // that list changes the archive manifest's fixed arity, which the
        // format's own codec pins, and the format is not this slice's to
        // change. Nothing is lost by leaving them out, because every form is
        // also mirrored in `segments.metadata.properties` (which the archive
        // does carry) and the shape-keyed adoption step rebuilds the unit and
        // variant rows from that mirror the first time a restored database is
        // opened. See `adopt_document_variants` in `db/migrations.rs`.
        .chain(["document_units", "document_variants", "document_file_snapshots"])
        .chain(WORKSPACE_TABLES)
        .chain(["project_character_cards_legacy"])
        // Byron kit data: project content, selected by `select_closure` and
        // carried as four extra members when the project holds any. Kept
        // out of `CONTENT_TABLES` because that list is the 35-table
        // inventory every archive without kits is still written with.
        .chain(KIT_TABLES)
        // QA overrides (H-16): refused by name in `refuse_qa_overrides`.
        .chain(["qa_overrides"])
        .collect();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for table in tables {
        if !known.contains(table.as_str()) {
            return Err(ArchiveError::DependencyUnavailable(format!(
                "live table {table} has unclassified ownership; a complete project archive cannot be claimed (the workspace path retains it)"
            )));
        }
    }
    Ok(())
}

/// The `validate_dispatch_ledger_data`-equivalent and migration-10 presence
/// checks, run on the destination inside the insertion transaction so a
/// failure rolls the whole restore back (contract "Restore and destination
/// provenance": validated at the destination's actual installed schema).
fn validate_destination_ledger(conn: &Connection) -> ArchiveResult<()> {
    let contradictory: bool = conn.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM operation_dispatches d
            LEFT JOIN operations o ON o.id = d.operation_id
            LEFT JOIN projects p ON p.id = d.project_id
            WHERE p.id IS NULL
               OR d.request_schema <= 0
               OR (d.state = 'pending' AND (d.completed_at IS NOT NULL OR d.acknowledged_at IS NOT NULL OR o.id IS NOT NULL))
               OR (d.state = 'completed' AND (d.completed_at IS NULL OR o.id IS NULL
                    OR o.kind <> d.kind OR o.actor_id <> d.actor_id OR o.request_schema <> d.request_schema
                    OR o.request_sha256 <> d.request_sha256 OR o.request_json <> d.request_json))
               OR d.state NOT IN ('pending', 'completed'))",
        [],
        |r| r.get(0),
    )?;
    if contradictory {
        return Err(invalid("destination ledger: dispatch rows contradict terminal operation or timestamp provenance"));
    }
    let orphaned: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM operation_dispatch_legacy l LEFT JOIN operations o ON o.id = l.operation_id WHERE o.id IS NULL)",
        [],
        |r| r.get(0),
    )?;
    if orphaned {
        return Err(invalid("destination ledger: operation_dispatch_legacy names an unknown operation"));
    }
    let overlap: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM operation_dispatch_legacy l JOIN operation_dispatches d ON d.operation_id = l.operation_id)",
        [],
        |r| r.get(0),
    )?;
    if overlap {
        return Err(invalid("destination ledger: an operation is both dispatched and pre-v9 legacy"));
    }
    let unmarked: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM operations o WHERE o.kind IN ('edit_segment_batch', 'edit_segment_grid_batch', 'undo_segment_batch')
            AND NOT EXISTS (SELECT 1 FROM operation_dispatches d WHERE d.operation_id = o.id)
            AND NOT EXISTS (SELECT 1 FROM operation_dispatch_legacy l WHERE l.operation_id = o.id)
            AND NOT EXISTS (SELECT 1 FROM operation_project_provenance p WHERE p.operation_id = o.id))",
        [],
        |r| r.get(0),
    )?;
    if unmarked {
        return Err(invalid("destination ledger: a known batch operation has neither a dispatch row nor pre-v9 provenance nor a project provenance decision"));
    }
    for (table, text_column, presence_column) in [
        ("segments", "target", "target_present"),
        ("segment_revisions", "target_text", "target_present"),
        ("edit_drafts", "latest_target", "latest_target_present"),
    ] {
        let bad: bool = conn.query_row(
            &format!(
                "SELECT EXISTS(SELECT 1 FROM {table} WHERE typeof({text_column}) <> 'text' OR typeof({presence_column}) <> 'integer'
                 OR {presence_column} NOT IN (0,1) OR ({presence_column} = 0 AND {text_column} <> ''))"
            ),
            [],
            |r| r.get(0),
        )?;
        if bad {
            return Err(invalid(format!("destination {table} contains invalid target presence data")));
        }
    }
    Ok(())
}

/// Contract: restore inserts drafts and their contexts and applies none of
/// them. Inside the insertion transaction, every archived draft's segment
/// must still carry exactly the archived target, presence and revision,
/// and every archived context must be retained exactly once.
fn assert_drafts_unapplied(conn: &Connection, read: &ReadArchive) -> ArchiveResult<()> {
    let segments: HashMap<&str, &Row> = rows_of(read, "segments").iter().filter_map(|s| Some((text_of(s, "id")?, s))).collect();
    for draft in rows_of(read, "edit_drafts") {
        let segment_id = require_text(draft, "edit_drafts", "segment_id")?;
        let Some(archived) = segments.get(segment_id) else {
            continue;
        };
        let live: Option<(String, i64, i64)> = conn
            .query_row("SELECT target, target_present, edit_revision FROM segments WHERE id = ?1", [segment_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        let expected = (
            text_of(archived, "target").unwrap_or_default().to_string(),
            archived.get("target_present").and_then(Value::as_integer).unwrap_or(-1),
            archived.get("edit_revision").and_then(Value::as_integer).unwrap_or(-1),
        );
        if live.as_ref() != Some(&expected) {
            return Err(invalid(format!("segment {segment_id} changed during restore; a draft may have been applied")));
        }
    }
    for context in rows_of(read, "draft_source_contexts") {
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM draft_source_contexts WHERE client_id = ?1 AND project_id = ?2 AND segment_id = ?3 AND generation = ?4",
            params![
                require_text(context, "draft_source_contexts", "client_id")?,
                require_text(context, "draft_source_contexts", "project_id")?,
                require_text(context, "draft_source_contexts", "segment_id")?,
                context.get("generation").and_then(Value::as_integer).unwrap_or(-1)
            ],
            |r| r.get(0),
        )?;
        if count != 1 {
            return Err(invalid("a restored draft context is not retained exactly once"));
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum OwnerKind {
    File,
    Card,
}

/// What a user can do when a file's source cannot be recorded for a backup.
/// Importing the file again reconciles it and records its bytes, except for
/// a preserved Word document, whose reimport is refused: there the only
/// remedy is the original file back where the project expects it.
fn missing_source_remedy(format: &str) -> &'static str {
    if format == "docx" {
        "Put the original document back at that path, then run the backup again; a Word document cannot be imported over itself, so there is no other way to supply it"
    } else {
        "Put the file back at that path, or import it into the project again, then run the backup again"
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupReceipt {
    pub snapshot_id: Uuid,
    pub members: Vec<String>,
}

/// Contract "Backup algorithm": shared admission lease, catalog lease,
/// read snapshot; closure; verified copies against precommitted hashes;
/// staged members; reopen through the validator; publish no-replace.
pub fn backup_project_v3(db: &Database, store: &AssetStore, project_id: Uuid, destination: &Path) -> ArchiveResult<BackupReceipt> {
    if destination.exists() {
        return Err(invalid("archive destination already exists"));
    }
    let _admission = shared_admission(db, store)?;
    // Files imported before imports recorded their source have no chain.
    // They are adopted here, from the project's own copy on disk, before the
    // read snapshot opens: adoption is a producer write with its own
    // transaction and lease, and it is idempotent, so it is the one thing a
    // backup may write. It runs here and not when the database is opened
    // because only a backup needs it, and because it reads every file of
    // the project, which an open must not depend on. A file whose bytes
    // cannot be read is named, with what to do about it.
    let backfill = crate::services::assets::adopt_unrecorded_file_sources(db, store, project_id).map_err(|error| match error {
        ArchiveStoreError::LeaseHeld { .. } => ArchiveError::Lease(format!("asset catalog lease for {project_id} is held by a producer; settle it and retry")),
        other => ArchiveError::Store(other),
    })?;
    if let Some(missing) = backfill.unrecorded.first() {
        return Err(ArchiveError::AssetSnapshotUnavailable(format!(
            "the source of project file {:?} ({}) was never recorded and cannot be recorded now from {} ({}). {}",
            missing.filename,
            missing.file_id,
            missing.path.display(),
            missing.reason,
            missing_source_remedy(&missing.format)
        )));
    }
    let mut conn = db.get()?;
    // A deferred BEGIN takes its read snapshot at the first read, so the
    // catalog lease (acquired next, inside the transaction as the
    // foundation requires) precedes the snapshot as the contract orders.
    let tx = conn.transaction()?;
    let lease = AssetCatalogLease::acquire(&tx, store, project_id).map_err(|error| match error {
        ArchiveStoreError::LeaseHeld { .. } => ArchiveError::Lease(format!("asset catalog lease for {project_id} is held by a producer; settle it and retry")),
        other => ArchiveError::Store(other),
    })?;
    let installed: Option<i64> = tx.query_row("SELECT installed_schema FROM operation_dispatch_meta WHERE singleton = 1", [], |r| r.get(0)).optional()?;
    if installed != Some(codec::REQUIRED_INSTALLED_SCHEMA) {
        return Err(invalid("installation dispatch lineage is missing or not installed_schema 9"));
    }
    // Settle or refuse: a restore journal (of either generation) that still
    // names this project makes its state unattributable.
    let unresolved: Option<String> = tx
        .query_row(
            "SELECT restore_id FROM restore_journal WHERE project_id = ?1 AND state <> ?2 LIMIT 1",
            params![project_id.to_string(), ROLLED_BACK_PARTIAL],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(restore_id) = unresolved {
        return Err(ArchiveError::AdmissionBlocked { restore_id, reason: "an unresolved restore journal names this project".into() });
    }
    refuse_unknown_tables(&tx)?;
    refuse_qa_overrides(&tx, project_id)?;
    let closure = select_closure(&tx, project_id)?;
    let mut extra_leases = Vec::new();
    for owner in &closure.catalog_owners {
        if *owner != project_id {
            extra_leases.push(AssetCatalogLease::acquire(&tx, store, *owner).map_err(|error| match error {
                ArchiveStoreError::LeaseHeld { .. } => ArchiveError::Lease(format!("asset catalog lease for {owner} is held by a producer; settle it and retry")),
                other => ArchiveError::Store(other),
            })?);
        }
    }
    // Copy every referenced generation against its precommitted length and
    // hash while protected.
    let mut asset_members: Vec<(String, Vec<u8>)> = Vec::new();
    for asset in &closure.assets {
        let bytes = store
            .read_verified(&asset.storage_relative_path, &asset.inventory.sha256, asset.inventory.bytes)
            .map_err(|error| ArchiveError::HistoryAssetUnavailable(format!(
                "generation {} of {} {}: {error}",
                asset.inventory.generation, asset.inventory.owner_table, asset.inventory.owner_row_id
            )))?;
        asset_members.push((asset.inventory.member.clone(), bytes));
    }
    if asset_members.len() > ARCHIVE_LIMITS.max_members {
        return Err(codec::ArchiveV3Error::Limit { limit: "member count", detail: format!("{} assets", asset_members.len()) }.into());
    }
    // The inventory follows the content. A project with no kit rows is
    // written with the 35 tables, exactly as before kits were carried, so a
    // build that predates them still restores it. Any kit row adds all four
    // kit members, and such a build refuses the archive by its table count
    // instead of restoring the project without its kits.
    let carries_kits = KIT_TABLES.iter().any(|table| closure.tables.get(*table).is_some_and(|rows| !rows.is_empty()));
    let order: &[&str] = if carries_kits { &TABLE_ORDER_KITS } else { &TABLE_ORDER };
    // Serialize rows once to staged members.
    let mut table_members: Vec<(String, Vec<u8>)> = Vec::new();
    let mut inventories = Vec::new();
    for table in order.iter().copied() {
        let rows = closure.tables.get(table).map(Vec::as_slice).unwrap_or_default();
        if rows.len() > ARCHIVE_LIMITS.max_table_rows {
            return Err(codec::ArchiveV3Error::Limit { limit: "table rows", detail: format!("{table} has {} rows", rows.len()) }.into());
        }
        let bytes = encode_table_member(table, rows)?;
        inventories.push(TableInventory {
            name: table.into(),
            member: format!("{table}.json"),
            rows: rows.len() as u64,
            bytes: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
        });
        table_members.push((table.into(), bytes));
    }
    drop(extra_leases);
    drop(lease);
    drop(tx);
    drop(conn);
    let manifest = Manifest {
        format: ARCHIVE_FORMAT,
        archive_kind: ARCHIVE_KIND_PROJECT.into(),
        project_id,
        snapshot_id: Uuid::new_v4(),
        created_at: now_rfc3339(),
        source_database_schema: i64::from(SCHEMA_VERSION),
        dispatch_lineage: DispatchLineage { installed_schema: codec::REQUIRED_INSTALLED_SCHEMA },
        tables: inventories,
        assets: closure.assets.iter().map(|a| a.inventory.clone()).collect(),
        projections: closure.projections,
    };
    codec::write_archive(destination, &manifest, &table_members, &asset_members, &ARCHIVE_LIMITS)?;
    let mut members: Vec<String> = vec![codec::MANIFEST_MEMBER.into()];
    members.extend(table_members.iter().map(|(n, _)| format!("{n}.json")));
    members.extend(asset_members.iter().map(|(n, _)| n.clone()));
    Ok(BackupReceipt { snapshot_id: manifest.snapshot_id, members })
}

// ---------------------------------------------------------------------------
// Restore: dispatch and semantic validation
// ---------------------------------------------------------------------------

/// Read-time format dispatch: a format-2 archive takes the existing path,
/// a format-3 archive the successor. Anything else is unsupported.
pub fn restore_archive(db: &Database, store: &AssetStore, archive: &Path, destination_root: &Path) -> ArchiveResult<Uuid> {
    match peek_format(archive)? {
        2 => Ok(crate::db::project_backup::restore_project_to(db, archive, Some(destination_root))?),
        3 => restore_project_v3(db, store, archive, destination_root).map(|receipt| receipt.project_id),
        other => Err(ArchiveError::Unsupported(format!("archive format {other} has no registered reader"))),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreReceipt {
    pub project_id: Uuid,
    pub restore_id: String,
    /// For an archive written before schema 11: the character sheets its
    /// cards were given and the aliases its speaker links became (and the
    /// links that did not, conflicts included). `None` for a current archive.
    pub legacy_conversion: Option<crate::db::legacy_archive::LegacyConversion>,
}

/// Test-only crash points, each after a durable step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreFault {
    AfterCommit,
    AfterPromotion,
    AfterDurability,
}

#[cfg(test)]
thread_local! { static RESTORE_FAULT: std::cell::Cell<Option<RestoreFault>> = const { std::cell::Cell::new(None) }; }

#[cfg(test)]
pub(crate) fn set_restore_fault(fault: Option<RestoreFault>) {
    RESTORE_FAULT.with(|cell| cell.set(fault));
}

fn fault_point(point: RestoreFault) -> ArchiveResult<()> {
    #[cfg(test)]
    {
        if RESTORE_FAULT.with(|cell| cell.get()) == Some(point) {
            RESTORE_FAULT.with(|cell| cell.set(None));
            return Err(ArchiveError::Injected(match point {
                RestoreFault::AfterCommit => "after commit, before promotion",
                RestoreFault::AfterPromotion => "after promotion, before durability",
                RestoreFault::AfterDurability => "after durability, before activation",
            }));
        }
    }
    let _ = point;
    Ok(())
}

/// The registered triggers on archive tables: the three FTS derived
/// effects and the six presence constraints. Anything else is unknown.
const REGISTERED_TRIGGERS: [&str; 9] = [
    "tu_fts_insert",
    "tu_fts_delete",
    "tu_fts_update",
    "validate_segments_target_presence_insert",
    "validate_segments_target_presence_update",
    "validate_segment_revisions_target_presence_insert",
    "validate_segment_revisions_target_presence_update",
    "validate_edit_drafts_target_presence_insert",
    "validate_edit_drafts_target_presence_update",
];
const FTS_TRIGGERS: [&str; 3] = ["tu_fts_insert", "tu_fts_delete", "tu_fts_update"];

fn normalize_sql(sql: &str) -> String {
    let mut out = String::new();
    for line in sql.lines() {
        let line = match line.find("--") {
            Some(index) => &line[..index],
            None => line,
        };
        out.extend(line.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase));
    }
    while out.ends_with(';') {
        out.pop();
    }
    out.replacen("createtriggerifnotexists", "createtrigger", 1)
}

/// Contract B4 amendment: the three `tu_fts_*` triggers must match
/// `SCHEMA_SQL` exactly before the insertion transaction opens, and no
/// unknown trigger may sit on a registered table.
fn validate_destination_triggers(conn: &Connection) -> ArchiveResult<()> {
    let schema = declared_schema().map_err(invalid)?;
    for name in FTS_TRIGGERS {
        let declared = schema.trigger(name).ok_or_else(|| invalid(format!("SCHEMA_SQL declares no trigger {name}")))?;
        let actual: Option<String> = conn
            .query_row("SELECT sql FROM sqlite_master WHERE type='trigger' AND name=?1", [name], |r| r.get(0))
            .optional()?;
        match actual {
            Some(actual) if normalize_sql(&actual) == normalize_sql(&declared.sql) => {}
            _ => return Err(invalid(format!("destination trigger {name} is missing or does not match SCHEMA_SQL exactly"))),
        }
    }
    let registered: HashSet<&str> = REGISTERED_TRIGGERS.into_iter().collect();
    let tables: HashSet<&str> = CONTENT_TABLES
        .into_iter()
        .chain(["preserved_documents", "asset_versions", "asset_owner_events", "operation_project_provenance", "draft_source_contexts"])
        // The kit tables register no trigger, so any trigger on one is unknown.
        .chain(KIT_TABLES)
        .collect();
    let triggers: Vec<(String, String)> = conn
        .prepare("SELECT name, tbl_name FROM sqlite_master WHERE type='trigger'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (name, table) in triggers {
        if tables.contains(table.as_str()) && !registered.contains(name.as_str()) {
            return Err(invalid(format!("unknown trigger {name} on {table}; only registered derived effects and constraints are admitted")));
        }
    }
    Ok(())
}

fn validate_destination_lineage(conn: &Connection) -> ArchiveResult<()> {
    let markers: Vec<(i64, i64)> = conn
        .prepare("SELECT singleton, installed_schema FROM operation_dispatch_meta")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if markers != [(1, codec::REQUIRED_INSTALLED_SCHEMA)] {
        return Err(invalid("destination operation_dispatch_meta is not the installed_schema 9 singleton; repair it through the authorized path"));
    }
    Ok(())
}

fn rows_of<'a>(read: &'a ReadArchive, table: &str) -> &'a [Row] {
    read.tables.get(table).map(Vec::as_slice).unwrap_or_default()
}

/// Everything the codec cannot know: ownership, references, history
/// consistency, asset proof and the sharing proof.
fn validate_archive_semantics(read: &ReadArchive) -> ArchiveResult<()> {
    let p = read.manifest.project_id;
    let pid = p.to_string();
    let table = |name: &str| rows_of(read, name);
    for name in ["project_files", "segments", "project_tm_links", "project_glossary_links", "project_character_cards", "rework_requests", "project_characters", "character_phase_boundaries", "edit_drafts", "operation_dispatches", "byron_kits", "byron_notes"] {
        for row in table(name) {
            if text_of(row, "project_id") != Some(pid.as_str()) {
                return Err(invalid(format!("{name} row {} is outside the project", key_display(&key_values(name, row)))));
            }
        }
    }
    let file_ids: HashSet<&str> = ids_of(table("project_files"), "id").collect();
    let segment_ids: HashSet<&str> = ids_of(table("segments"), "id").collect();
    for row in table("segments") {
        if !file_ids.contains(require_text(row, "segments", "file_id")?) {
            return Err(invalid("segment references a file outside the archive"));
        }
    }
    for row in table("segment_revisions") {
        if !segment_ids.contains(require_text(row, "segment_revisions", "segment_id")?) {
            return Err(invalid("segment revision references a segment outside the archive"));
        }
    }
    for row in table("rework_requests") {
        if !segment_ids.contains(require_text(row, "rework_requests", "segment_id")?) {
            return Err(invalid("rework request references a segment outside the archive"));
        }
    }
    let tm_ids: HashSet<&str> = ids_of(table("translation_memories"), "id").collect();
    for row in table("translation_memories") {
        if text_of(row, "tm_type") == Some("master") {
            return Err(ArchiveError::DependencyUnavailable("archive contains a master TM".into()));
        }
    }
    for (name, column) in [("translation_units", "tm_id"), ("project_tm_links", "tm_id")] {
        for row in table(name) {
            if !tm_ids.contains(require_text(row, name, column)?) {
                return Err(invalid(format!("{name} references a TM outside the archive")));
            }
        }
    }
    let glossary_ids: HashSet<&str> = ids_of(table("glossaries"), "id").collect();
    for (name, column) in [("glossary_entries", "glossary_id"), ("project_glossary_links", "glossary_id")] {
        for row in table(name) {
            if !glossary_ids.contains(require_text(row, name, column)?) {
                return Err(invalid(format!("{name} references a glossary outside the archive")));
            }
        }
    }
    let client_ids: HashSet<&str> = ids_of(table("clients"), "id").collect();
    for name in ["projects", "translation_memories", "glossaries"] {
        for row in table(name) {
            if let Some(Value::Text(client)) = row.get("client_id") {
                if !client_ids.contains(client.as_str()) {
                    return Err(invalid(format!("{name} references client {client} outside the archive")));
                }
            }
        }
    }
    // Cards: every card is P-owned in the archive; a card whose source
    // owner was projected needs the sharing proof (a P link row).
    let card_ids: HashSet<&str> = ids_of(table("character_cards"), "id").collect();
    let linked: HashSet<&str> = ids_of(table("project_character_cards"), "character_card_id").collect();
    for row in table("character_cards") {
        if text_of(row, "project_id") != Some(pid.as_str()) {
            return Err(invalid("character card is not projected to the archived project"));
        }
    }
    for projection in &read.manifest.projections {
        if projection.reason == ProjectionReason::SharedCardOwner {
            let card = projection.row_key[0].as_str().unwrap_or_default();
            if !card_ids.contains(card) || !linked.contains(card) {
                return Err(invalid(format!(
                    "shared card {card} is projected to the project without the sharing proof (no project_character_cards row)"
                )));
            }
        }
    }
    for (name, column) in [("character_card_revisions", "card_id"), ("rework_requests", "card_id"), ("project_character_cards", "character_card_id")] {
        for row in table(name) {
            if !card_ids.contains(require_text(row, name, column)?) {
                return Err(invalid(format!("{name} references a card outside the archive")));
            }
        }
    }
    for row in table("segment_revisions") {
        if let Some(Value::Text(card)) = row.get("character_card_id") {
            if !card_ids.contains(card.as_str()) {
                return Err(invalid("segment revision references a card outside the archive"));
            }
        }
    }
    let character_ids: HashSet<&str> = ids_of(table("characters"), "id").collect();
    let phase_ids: HashSet<&str> = ids_of(table("character_phases"), "id").collect();
    for row in table("character_phases") {
        if !character_ids.contains(require_text(row, "character_phases", "character_id")?) {
            return Err(invalid("phase references a character outside the archive"));
        }
    }
    for (name, column) in [("character_aliases", "character_id"), ("project_characters", "character_id"), ("character_phase_boundaries", "character_id")] {
        for row in table(name) {
            if !character_ids.contains(require_text(row, name, column)?) {
                return Err(invalid(format!("{name} references a character outside the archive")));
            }
        }
    }
    for row in table("character_phase_boundaries") {
        if !phase_ids.contains(require_text(row, "character_phase_boundaries", "phase_id")?) || !file_ids.contains(require_text(row, "character_phase_boundaries", "file_id")?) {
            return Err(invalid("phase boundary references a phase or file outside the archive"));
        }
    }
    for row in table("character_cards") {
        let character = match row.get("character_id") {
            Some(Value::Text(character)) => {
                if !character_ids.contains(character.as_str()) {
                    return Err(invalid("character card names a character outside the archive"));
                }
                Some(character.as_str())
            }
            _ => None,
        };
        if let Some(Value::Text(phase)) = row.get("phase_id") {
            if !phase_ids.contains(phase.as_str()) {
                return Err(invalid("character card names a phase outside the archive"));
            }
            let owner = table("character_phases")
                .iter()
                .find(|p| text_of(p, "id") == Some(phase.as_str()))
                .and_then(|p| text_of(p, "character_id"));
            if character.is_none() || owner != character {
                return Err(invalid("character card names a phase of another character"));
            }
        }
    }
    for row in table("segments") {
        if let Some(Value::Text(speaker)) = row.get("speaker_id") {
            if !character_ids.contains(speaker.as_str()) {
                return Err(invalid("segment speaker is outside the archive"));
            }
        }
        if let Some(Value::Text(phase)) = row.get("phase_id") {
            if !phase_ids.contains(phase.as_str()) {
                return Err(invalid("segment phase is outside the archive"));
            }
        }
    }
    let prompt_ids: HashSet<&str> = ids_of(table("translation_prompts"), "id").collect();
    for row in table("translation_prompts") {
        if let Some(Value::Text(parent)) = row.get("parent_id") {
            if !prompt_ids.contains(parent.as_str()) {
                return Err(invalid("prompt parent is outside the archive"));
            }
        }
    }
    for row in table("segment_revisions") {
        if let Some(Value::Text(prompt)) = row.get("prompt_id") {
            if !prompt_ids.contains(prompt.as_str()) {
                return Err(invalid("segment revision prompt is outside the archive"));
            }
        }
    }
    // Byron kits (no rows unless the archive carries the kit tables). The
    // schema's foreign keys are closed inside the archive: a chunk binding
    // names an archived segment and an archived kit, a record and a note an
    // archived kit. A note on a fact names a fact the kit delivered, because
    // the returns export reads that fact's row back. Positions are the ones
    // Byron can order, since `list_kit_segments` sorts by them.
    // `byron_kits.glossary_id` and `byron_notes.segment_id` are soft in the
    // schema and may name nothing; `kit_soft_reference_conflict` checks them
    // against the destination.
    let kit_ids: HashSet<&str> = ids_of(table("byron_kits"), "id").collect();
    for row in table("byron_segment_chunks") {
        let segment = require_text(row, "byron_segment_chunks", "segment_id")?;
        if !segment_ids.contains(segment) {
            return Err(invalid(format!("kit chunk binding references segment {segment} outside the archive")));
        }
        if !kit_ids.contains(require_text(row, "byron_segment_chunks", "kit_id")?) {
            return Err(invalid(format!("kit chunk binding for segment {segment} references a kit outside the archive")));
        }
        let position = require_text(row, "byron_segment_chunks", "position")?;
        if !crate::services::byron_kit::is_story_position(position) {
            return Err(invalid(format!("kit chunk binding for segment {segment} has position {position:?}, which is not a story position")));
        }
    }
    let mut kit_facts: HashSet<(&str, &str)> = HashSet::new();
    for row in table("byron_kit_records") {
        let kit = require_text(row, "byron_kit_records", "kit_id")?;
        if !kit_ids.contains(kit) {
            return Err(invalid(format!("kit record {} references a kit outside the archive", key_display(&key_values("byron_kit_records", row)))));
        }
        if text_of(row, "kind") == Some("fact") {
            kit_facts.insert((kit, require_text(row, "byron_kit_records", "record_id")?));
        }
    }
    for row in table("byron_notes") {
        let id = require_text(row, "byron_notes", "id")?;
        let kit = require_text(row, "byron_notes", "kit_id")?;
        if !kit_ids.contains(kit) {
            return Err(invalid(format!("translator note {id} references a kit outside the archive")));
        }
        let target = require_text(row, "byron_notes", "target_id")?;
        if text_of(row, "target_kind") == Some("fact") && !kit_facts.contains(&(kit, target)) {
            return Err(invalid(format!("translator note {id} is about fact {target}, which its kit did not deliver")));
        }
        let length = require_text(row, "byron_notes", "note")?.len();
        if length > crate::services::byron_kit::MAX_NOTE_BYTES {
            return Err(invalid(format!("translator note {id} is {length} bytes, longer than a translator-returns file admits")));
        }
    }
    // History.
    validate_history(
        table("operations"),
        table("operation_changes"),
        table("operation_dispatches"),
        table("operation_dispatch_legacy"),
        table("segment_revisions"),
        table("operation_project_provenance"),
    )?;
    let operation_ids: HashSet<&str> = ids_of(table("operations"), "id").collect();
    let dispatch_ids: HashSet<&str> = ids_of(table("operation_dispatches"), "operation_id").collect();
    for row in table("operation_project_provenance") {
        let id = require_text(row, "operation_project_provenance", "operation_id")?;
        if !operation_ids.contains(id) && !dispatch_ids.contains(id) {
            return Err(invalid(format!("provenance names operation {id}, which is not archived history")));
        }
    }
    // Assets: catalog rows, members, chains, references.
    let versions: HashMap<(String, String, String, String), &Row> = table("asset_versions")
        .iter()
        .map(|row| {
            Ok((
                (
                    require_text(row, "asset_versions", "owner_table")?.into(),
                    require_text(row, "asset_versions", "owner_row_id")?.into(),
                    require_text(row, "asset_versions", "kind")?.into(),
                    require_text(row, "asset_versions", "generation")?.into(),
                ),
                row,
            ))
        })
        .collect::<ArchiveResult<_>>()?;
    let members: HashMap<(String, String, String, String), &AssetInventory> = read
        .manifest
        .assets
        .iter()
        .map(|a| ((a.owner_table.clone(), a.owner_row_id.to_string(), a.kind.as_str().to_string(), a.generation.to_string()), a))
        .collect();
    if versions.len() != table("asset_versions").len() {
        return Err(invalid("asset_versions has duplicate generations"));
    }
    for (key, version) in &versions {
        let Some(member) = members.get(key) else {
            return Err(ArchiveError::HistoryAssetUnavailable(format!("catalog version {} has no archived bytes", key.3)));
        };
        if member.sha256 != require_text(version, "asset_versions", "sha256")? || member.bytes as i64 != version.get("bytes").and_then(Value::as_integer).unwrap_or(-1) {
            return Err(invalid(format!("asset {} disagrees with its catalog row", member.member)));
        }
        if member.role.as_str() != require_text(version, "asset_versions", "role")? {
            return Err(invalid(format!("asset {} role disagrees with its catalog row", member.member)));
        }
    }
    for key in members.keys() {
        if !versions.contains_key(key) {
            return Err(invalid(format!("archived asset generation {} has no catalog row", key.3)));
        }
    }
    let mut current_of: HashMap<(String, String), String> = HashMap::new();
    for (key, version) in &versions {
        if text_of(version, "role") == Some("current") {
            if current_of.insert((key.0.clone(), key.1.clone()), key.3.clone()).is_some() {
                return Err(invalid(format!("{} {} has two current generations", key.0, key.1)));
            }
        }
    }
    // Events: chains, referenced keys, retention references.
    let mut chains: BTreeMap<(String, String), Vec<&Row>> = BTreeMap::new();
    for event in table("asset_owner_events") {
        if text_of(event, "project_id") != Some(pid.as_str()) {
            return Err(invalid("asset_owner_events carries another project's event"));
        }
        chains
            .entry((require_text(event, "asset_owner_events", "owner_table")?.into(), require_text(event, "asset_owner_events", "owner_row_id")?.into()))
            .or_default()
            .push(event);
    }
    let mut references_by_event: HashMap<&str, Vec<&Row>> = HashMap::new();
    let event_ids: HashSet<&str> = ids_of(table("asset_owner_events"), "event_id").collect();
    for reference in table("asset_retention_references") {
        let event = require_text(reference, "asset_retention_references", "owner_event_id")?;
        if !event_ids.contains(event) {
            return Err(invalid(format!("retention reference names event {event}, which is not archived")));
        }
        if text_of(reference, "project_id") != Some(pid.as_str()) {
            return Err(invalid("retention reference belongs to another project"));
        }
        references_by_event.entry(event).or_default().push(reference);
    }
    let mut referenced: HashSet<AssetKey> = HashSet::new();
    let mut latest_after: HashMap<(String, String), Option<AssetKey>> = HashMap::new();
    for ((owner_table, owner_id), chain) in &chains {
        let mut chain = chain.clone();
        chain.sort_by_key(|e| e.get("sequence").and_then(Value::as_integer).unwrap_or(-1));
        let mut previous: Option<&str> = None;
        for (index, event) in chain.iter().enumerate() {
            let sequence = event.get("sequence").and_then(Value::as_integer).unwrap_or(-1);
            if sequence != index as i64 || text_of(event, "previous_event_id") != previous {
                return Err(ArchiveError::HistoryAssetUnavailable(format!("owner chain {owner_table}/{owner_id} is gapped or forked")));
            }
            let event_id = require_text(event, "asset_owner_events", "event_id")?;
            previous = Some(event_id);
            let mut expected: Vec<(Phase, AssetKey)> = Vec::new();
            for (column, phase) in [("before_asset", Phase::Before), ("after_asset", Phase::After)] {
                if let Some(Value::Structured(value)) = event.get(column) {
                    let key: AssetKey = serde_json::from_value(value.clone())?;
                    if key.owner_table != *owner_table || key.owner_row_id.to_string() != *owner_id {
                        return Err(invalid(format!("event {event_id} names an asset of a different owner")));
                    }
                    referenced.insert(key.clone());
                    expected.push((phase, key));
                }
            }
            // Exactly one owner-event reference per non-null asset phase.
            let actual = references_by_event.get(event_id).cloned().unwrap_or_default();
            if actual.len() != expected.len() {
                return Err(ArchiveError::HistoryAssetUnavailable(format!(
                    "event {event_id} has {} retention references, {} asset phases",
                    actual.len(),
                    expected.len()
                )));
            }
            for (phase, key) in expected {
                let found = actual.iter().any(|reference| {
                    let asset: Option<AssetKey> = match reference.get("asset") {
                        Some(Value::Structured(v)) => serde_json::from_value(v.clone()).ok(),
                        _ => None,
                    };
                    let anchor: Option<RetentionAnchor> = match reference.get("anchor") {
                        Some(Value::Structured(v)) => serde_json::from_value(v.clone()).ok(),
                        _ => None,
                    };
                    asset.as_ref() == Some(&key)
                        && matches!(anchor, Some(RetentionAnchor::OwnerEvent { event_id: e, phase: ph }) if e.to_string() == event_id && ph == phase)
                });
                if !found {
                    return Err(ArchiveError::HistoryAssetUnavailable(format!(
                        "event {event_id} lacks its {phase:?} retention reference for generation {}",
                        key.generation
                    )));
                }
            }
            if index + 1 == chain.len() {
                let after = match event.get("after_asset") {
                    Some(Value::Structured(value)) => Some(serde_json::from_value(value.clone())?),
                    _ => None,
                };
                latest_after.insert((owner_table.clone(), owner_id.clone()), after);
            }
        }
    }
    // Draft source contexts: every archived draft's latest and pending keys
    // and every event-retained key resolve to exactly one archived context;
    // the archive carries no context nothing references.
    let mut retained_keys: Vec<DraftContextKey> = Vec::new();
    for event in table("asset_owner_events") {
        if let Some(Value::Structured(keys)) = event.get("retained_draft_keys") {
            retained_keys.extend(serde_json::from_value::<Vec<DraftContextKey>>(keys.clone())?);
        }
    }
    let contexts_by_key: HashMap<(String, String, i64), &Row> = table("draft_source_contexts")
        .iter()
        .map(|row| {
            Ok((
                (
                    require_text(row, "draft_source_contexts", "client_id")?.to_string(),
                    require_text(row, "draft_source_contexts", "segment_id")?.to_string(),
                    row.get("generation").and_then(Value::as_integer).unwrap_or(-1),
                ),
                row,
            ))
        })
        .collect::<ArchiveResult<_>>()?;
    let resolved = resolve_draft_contexts(
        p,
        table("edit_drafts"),
        &retained_keys,
        table("operations"),
        table("segments"),
        table("preserved_documents"),
        &|key| Ok(contexts_by_key.get(&(key.client_id.clone(), key.segment_id.to_string(), key.generation)).map(|r| (*r).clone())),
        &|key| Ok(versions.contains_key(&(key.owner_table.clone(), key.owner_row_id.to_string(), key.kind.as_str().into(), key.generation.to_string()))),
    )?;
    if resolved.rows.len() != table("draft_source_contexts").len() {
        return Err(ArchiveError::DraftContextUnavailable(format!(
            "archive carries {} draft contexts but only {} are referenced by a draft or retained history",
            table("draft_source_contexts").len(),
            resolved.rows.len()
        )));
    }
    for key in &resolved.plain_generations {
        if !referenced.contains(key) {
            return Err(ArchiveError::DraftContextUnavailable(format!(
                "draft context binds generation {} of project_files {} which no archived owner event anchors",
                key.generation, key.owner_row_id
            )));
        }
    }
    for key in &referenced {
        if !versions.contains_key(&(key.owner_table.clone(), key.owner_row_id.to_string(), key.kind.as_str().into(), key.generation.to_string())) {
            return Err(ArchiveError::HistoryAssetUnavailable(format!(
                "generation {} of {} {} is referenced by history but not archived",
                key.generation, key.owner_table, key.owner_row_id
            )));
        }
    }
    for (key, version) in &versions {
        if key.0 == "preserved_documents" {
            continue;
        }
        let asset_key = AssetKey {
            owner_table: key.0.clone(),
            owner_row_id: parse_canonical_uuid(&key.1).ok_or_else(|| invalid("owner_row_id"))?,
            kind: AssetKind::parse(&key.2)?,
            generation: parse_canonical_uuid(&key.3).ok_or_else(|| invalid("generation"))?,
        };
        if !referenced.contains(&asset_key) {
            return Err(ArchiveError::HistoryAssetUnavailable(format!(
                "archived generation {} of {} {} has no owner-event reference (a role flag alone is not proof)",
                key.3, key.0, key.1
            )));
        }
        let _ = version;
    }
    // Live owners: current generation proved by the chain's latest event.
    for file in table("project_files") {
        let id = require_text(file, "project_files", "id")?;
        let Some(current) = current_of.get(&("project_files".to_string(), id.to_string())) else {
            return Err(ArchiveError::AssetSnapshotUnavailable(format!("project file {id} has no current source generation")));
        };
        let proved = latest_after.get(&("project_files".to_string(), id.to_string())).cloned().flatten();
        if proved.map(|k| k.generation.to_string()).as_deref() != Some(current.as_str()) {
            return Err(ArchiveError::HistoryAssetUnavailable(format!("project file {id} current generation is not anchored by its chain")));
        }
        let member = members.get(&("project_files".into(), id.into(), AssetKind::ProjectFileSource.as_str().into(), current.clone())).ok_or_else(|| invalid("current source member missing"))?;
        if text_of(file, "relative_path") != Some(member.restored_path.as_str()) {
            return Err(invalid(format!("project file {id} relative_path is not its current generation's portable path")));
        }
    }
    for card in table("character_cards") {
        let id = require_text(card, "character_cards", "id")?;
        if let Some(Value::Text(path)) = card.get("avatar_path") {
            let Some(current) = current_of.get(&("character_cards".to_string(), id.to_string())) else {
                return Err(ArchiveError::AssetSnapshotUnavailable(format!("character card {id} has no current avatar generation")));
            };
            let proved = latest_after.get(&("character_cards".to_string(), id.to_string())).cloned().flatten();
            if proved.map(|k| k.generation.to_string()).as_deref() != Some(current.as_str()) {
                return Err(ArchiveError::HistoryAssetUnavailable(format!("character card {id} current avatar is not anchored by its chain")));
            }
            let member = members.get(&("character_cards".into(), id.into(), AssetKind::CharacterCardAvatar.as_str().into(), current.clone())).ok_or_else(|| invalid("current avatar member missing"))?;
            if path != &member.restored_path {
                return Err(invalid(format!("character card {id} avatar_path is not its current generation's portable path")));
            }
        }
    }
    // Preserved documents: catalog version, bytes, retained manifest.
    let verifier = DocxRetainedManifestVerifier;
    for record in table("preserved_documents") {
        let record_id = require_text(record, "preserved_documents", "record_id")?;
        let generation = require_text(record, "preserved_documents", "original_generation")?;
        if text_of(record, "project_id") != Some(pid.as_str()) {
            return Err(invalid("preserved document belongs to another project"));
        }
        let file_id = require_text(record, "preserved_documents", "file_id")?;
        if text_of(record, "role") == Some("current") && !file_ids.contains(file_id) {
            return Err(invalid(format!("current preserved epoch {record_id} has no archived project file")));
        }
        let key = ("preserved_documents".to_string(), record_id.to_string(), AssetKind::PreservedDocumentOriginal.as_str().to_string(), generation.to_string());
        let Some(member) = members.get(&key) else {
            return Err(ArchiveError::HistoryAssetUnavailable(format!("preserved epoch {record_id} has no archived original")));
        };
        if member.sha256 != require_text(record, "preserved_documents", "original_sha256")? {
            return Err(invalid(format!("preserved epoch {record_id} original digest disagrees with its archived bytes")));
        }
        let epoch: DocumentEpoch = match record.get("document_epoch") {
            Some(Value::Structured(v)) => serde_json::from_value(v.clone())?,
            _ => return Err(invalid("document_epoch")),
        };
        let expected_member = asset_member_path("preserved_documents", parse_canonical_uuid(record_id).unwrap(), AssetKind::PreservedDocumentOriginal, parse_canonical_uuid(generation).unwrap(), Some((parse_canonical_uuid(file_id).ok_or_else(|| invalid("file_id"))?, &epoch.storage_value())))?;
        if member.member != expected_member {
            return Err(invalid(format!("preserved original member {} is not its identity path {expected_member}", member.member)));
        }
        if text_of(record, "format_profile") != Some(DOCX_PRESERVED_V1) {
            return Err(ArchiveError::Unsupported("only docx_preserved_v1 has a registered verifier".into()));
        }
        let (_, bytes) = read.assets.iter().find(|(a, _)| a.member == member.member).ok_or_else(|| invalid("preserved bytes missing"))?;
        let verified = verifier.verify_retained_manifest(bytes, &epoch, require_text(record, "preserved_documents", "source_binding_manifest")?)?;
        if verified.unit_manifest_sha256 != require_text(record, "preserved_documents", "unit_manifest_sha256")? {
            return Err(invalid(format!("preserved epoch {record_id} unit manifest digest disagrees with its retained manifest")));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Restore: journal, collisions, insertion, promotion, activation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct JournalEntry {
    table: String,
    key: Vec<serde_json::Value>,
    fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct JournalAsset {
    owner_project_id: Uuid,
    kind: AssetKind,
    sha256: String,
    bytes: u64,
    /// Path of the staged copy, relative to the staging directory.
    staged: String,
    /// Path under the destination root for a current source/avatar.
    restored: Option<String>,
    catalog_path: String,
}

/// The successor journal, stored in `restore_journal.row_ids`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SuccessorJournal {
    format: u32,
    project_id: Uuid,
    /// Inserted rows in insertion order (deleted in reverse on rollback).
    owned: Vec<JournalEntry>,
    /// Rows reconciled against identical live rows: never owned.
    reconciled: Vec<(String, Vec<serde_json::Value>)>,
    assets: Vec<JournalAsset>,
    root: String,
}

fn key_json(key: &[Value]) -> Vec<serde_json::Value> {
    key.iter()
        .map(|v| match v {
            Value::Text(t) => serde_json::json!(t),
            Value::Integer(i) => serde_json::json!(i),
            other => serde_json::json!(format!("{other:?}")),
        })
        .collect()
}

fn key_from_json(key: &[serde_json::Value]) -> Vec<Value> {
    key.iter()
        .map(|v| match v {
            serde_json::Value::String(s) => Value::Text(s.clone()),
            serde_json::Value::Number(n) => Value::Integer(n.as_i64().unwrap_or_default()),
            other => Value::Text(other.to_string()),
        })
        .collect()
}

/// Alternate keys the inventory lists, checked besides primary keys.
fn alternate_key_collision(conn: &Connection, table: &str, row: &Row) -> ArchiveResult<Option<String>> {
    let check = |sql: &str, params: Vec<rusqlite::types::Value>, what: String| -> ArchiveResult<Option<String>> {
        let hit: Option<String> = conn.query_row(sql, params_from_iter(params), |r| r.get(0)).optional()?;
        Ok(hit.map(|existing| format!("{what} is held by {existing}")))
    };
    let text = |c: &str| rusqlite::types::Value::Text(text_of(row, c).unwrap_or_default().to_string());
    let int = |c: &str| rusqlite::types::Value::Integer(row.get(c).and_then(Value::as_integer).unwrap_or_default());
    match table {
        "characters" => check(
            "SELECT id FROM characters WHERE key=?1 AND id<>?2",
            vec![text("key"), text("id")],
            format!("characters key {:?}", text_of(row, "key").unwrap_or_default()),
        ),
        "character_phases" => check(
            "SELECT id FROM character_phases WHERE character_id=?1 AND key=?2 AND id<>?3",
            vec![text("character_id"), text("key"), text("id")],
            format!("character_phases key {:?}", text_of(row, "key").unwrap_or_default()),
        ),
        "character_aliases" => check(
            "SELECT id FROM character_aliases WHERE IFNULL(project_id,'')=IFNULL(?1,'') AND alias_normalized=?2 AND id<>?3",
            vec![row.get("project_id").map(Value::to_sql).unwrap_or(rusqlite::types::Value::Null), text("alias_normalized"), text("id")],
            format!("character_aliases normalized {:?}", text_of(row, "alias_normalized").unwrap_or_default()),
        ),
        "character_phase_boundaries" => check(
            "SELECT id FROM character_phase_boundaries WHERE file_id=?1 AND character_id=?2 AND from_idx=?3 AND id<>?4",
            vec![text("file_id"), text("character_id"), int("from_idx"), text("id")],
            "character_phase_boundaries (file, character, from_idx)".into(),
        ),
        "rework_requests" if matches!(text_of(row, "status"), Some("pending" | "in_progress")) => check(
            "SELECT id FROM rework_requests WHERE segment_id=?1 AND card_id=?2 AND status IN ('pending','in_progress') AND id<>?3",
            vec![text("segment_id"), text("card_id"), text("id")],
            "rework_requests open request".into(),
        ),
        "segment_revisions" => check(
            "SELECT id FROM segment_revisions WHERE segment_id=?1 AND version=?2 AND id<>?3",
            vec![text("segment_id"), int("version"), text("id")],
            "segment_revisions (segment_id, version)".into(),
        ),
        "asset_owner_events" => match row.get("previous_event_id") {
            Some(Value::Text(previous)) => check(
                "SELECT event_id FROM asset_owner_events WHERE previous_event_id=?1 AND event_id<>?2",
                vec![rusqlite::types::Value::Text(previous.clone()), text("event_id")],
                "asset_owner_events previous_event_id".into(),
            ),
            _ => Ok(None),
        },
        "preserved_documents" => {
            let epoch: DocumentEpoch = match row.get("document_epoch") {
                Some(Value::Structured(v)) => serde_json::from_value(v.clone())?,
                _ => return Ok(None),
            };
            check(
                "SELECT record_id FROM preserved_documents WHERE file_id=?1 AND document_epoch_kind=?2 AND document_epoch_value=?3 AND record_id<>?4",
                vec![text("file_id"), rusqlite::types::Value::Text(epoch.kind().into()), rusqlite::types::Value::Text(epoch.storage_value()), text("record_id")],
                "preserved_documents (file, epoch)".into(),
            )
        }
        _ => Ok(None),
    }
}

/// The two kit references the schema leaves soft: `byron_kits.glossary_id`
/// and `byron_notes.segment_id` carry no foreign key, so in a live database
/// either may name a row that has since been deleted (the glossary dropped,
/// the scene's file set aside), and the archive carries the kit and the note
/// as they stand. Restored, such an id must go on naming nothing: if the
/// destination holds a glossary or a segment with that id which the archive
/// does not carry, inserting the row would bind this project's kit or note
/// to another project's data. That is a collision, found by the same plan
/// that finds the others and rechecked under the write transaction.
fn kit_soft_reference_conflict(conn: &Connection, read: &ReadArchive) -> ArchiveResult<Option<String>> {
    let live = |table: &str, id: &str| -> ArchiveResult<bool> {
        Ok(conn.query_row(&format!("SELECT EXISTS(SELECT 1 FROM \"{table}\" WHERE id = ?1)"), [id], |r| r.get(0))?)
    };
    let glossaries: HashSet<&str> = ids_of(rows_of(read, "glossaries"), "id").collect();
    for kit in rows_of(read, "byron_kits") {
        if let Some(Value::Text(glossary)) = kit.get("glossary_id") {
            if !glossaries.contains(glossary.as_str()) && live("glossaries", glossary)? {
                return Ok(Some(format!(
                    "byron_kits {} names glossary {glossary}, which the archive does not carry and this database holds",
                    text_of(kit, "id").unwrap_or_default()
                )));
            }
        }
    }
    let segments: HashSet<&str> = ids_of(rows_of(read, "segments"), "id").collect();
    for note in rows_of(read, "byron_notes") {
        if let Some(Value::Text(segment)) = note.get("segment_id") {
            if !segments.contains(segment.as_str()) && live("segments", segment)? {
                return Ok(Some(format!(
                    "byron_notes {} names segment {segment}, which the archive does not carry and this database holds",
                    text_of(note, "id").unwrap_or_default()
                )));
            }
        }
    }
    Ok(None)
}

/// An archive that carries kits needs the four kit tables at the destination. Any
/// database this build has opened has them; one it has not is told so here,
/// before anything is staged, rather than by a missing-table error.
fn validate_destination_kit_tables(conn: &Connection, read: &ReadArchive) -> ArchiveResult<()> {
    if !read.tables.contains_key(KIT_TABLES[0]) {
        return Ok(());
    }
    for table in KIT_TABLES {
        if !table_exists(conn, table)? {
            return Err(invalid(format!(
                "destination database has no {table} table; open it with this build once before restoring an archive that carries Byron kits"
            )));
        }
    }
    Ok(())
}

/// Which archived rows collide, reconcile, or insert.
struct Plan {
    /// (table, key) of rows reconciled against identical live rows.
    reconciled: HashSet<(String, String)>,
}

fn plan_collisions(conn: &Connection, read: &ReadArchive) -> ArchiveResult<Plan> {
    let mut reconciled = HashSet::new();
    for table in INSERT_ORDER {
        for row in rows_of(read, table) {
            let key = key_values(table, row);
            let display = key_display(&key);
            if let Some(existing) = read_row_by_key(conn, table, &key)? {
                if !is_reconcilable(table) {
                    return Err(ArchiveError::Collision(format!("{table} {display} already exists")));
                }
                // Exact row agreement; the archive value is compared after
                // the same projections a restore applies.
                let mut comparable = existing.clone();
                if table == "asset_versions" {
                    comparable.insert("storage_relative_path".into(), row.get("storage_relative_path").cloned().unwrap_or(Value::Null));
                }
                if table == "character_cards" {
                    for column in ["project_id", "avatar_path"] {
                        comparable.insert(column.into(), row.get(column).cloned().unwrap_or(Value::Null));
                    }
                }
                if comparable != *row {
                    return Err(ArchiveError::Collision(format!("{table} {display} exists with a different payload; shared rows reconcile only on exact agreement")));
                }
                reconciled.insert((table.to_string(), display));
                continue;
            }
            if let Some(conflict) = alternate_key_collision(conn, table, row)? {
                return Err(ArchiveError::Collision(format!("{table} {display}: alternate key {conflict}")));
            }
        }
    }
    if let Some(conflict) = kit_soft_reference_conflict(conn, read)? {
        return Err(ArchiveError::Collision(conflict));
    }
    Ok(Plan { reconciled })
}

struct StagingGuard {
    path: PathBuf,
    keep: bool,
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        if !self.keep {
            if self.path.is_dir() {
                let _ = std::fs::remove_dir_all(&self.path);
            } else {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }
}

fn restore_root_dir(db: &Database) -> PathBuf {
    db.path().parent().unwrap_or_else(|| Path::new(".")).join(RESTORE_ROOT_DIR)
}

#[derive(Debug, Serialize, Deserialize)]
struct Marker {
    restore_id: String,
    token: String,
    destination: Option<String>,
    publish_path: Option<String>,
}

fn write_marker(root: &Path, restore_id: &str, token: &str, destination: &Path) -> ArchiveResult<PathBuf> {
    let marker = root.join(format!("{restore_id}.json"));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&marker)?;
    serde_json::to_writer(&mut file, &Marker {
        restore_id: restore_id.into(),
        token: token.into(),
        destination: Some(destination.to_string_lossy().into_owned()),
        publish_path: None,
    })?;
    file.sync_all()?;
    sync_directory(root)?;
    Ok(marker)
}

fn sync_tree(path: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        for entry in std::fs::read_dir(path)? {
            sync_tree(&entry?.path())?;
        }
        sync_directory(path)
    } else {
        sync_file(path)
    }
}

/// Contract "Restore and destination provenance" and "Cross-process
/// admission": exclusive admission, catalog leases, one IMMEDIATE
/// insertion transaction that also records the journal and pending
/// admission, then promotion, durability, verification and activation.
/// Whether this archive declares the successor format.
///
/// Adapters dispatch on the archive's own manifest rather than on a caller's
/// claim: a format-3 archive reaches the successor reader, every older one the
/// reader it was written for. A file that is not a readable archive at all is
/// reported as such rather than guessed at.
///
/// Every format from 3 up counts as the successor's, including numbers this
/// build cannot read. The successor reader is the one that refuses an
/// archive from a newer build by its format number; handed to the format-2
/// reader instead, the same archive is reported as a corrupt manifest.
pub fn is_successor_archive(archive: &Path) -> ArchiveResult<bool> {
    let file = std::fs::File::open(archive)
        .map_err(|error| ArchiveError::Invalid(format!("cannot open the archive: {error}")))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|error| ArchiveError::Invalid(format!("not a readable archive: {error}")))?;
    let mut entry = match zip.by_name("manifest.json") {
        Ok(entry) => entry,
        Err(_) => return Ok(false),
    };
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut bytes)
        .map_err(|error| ArchiveError::Invalid(format!("cannot read the manifest: {error}")))?;
    #[derive(serde::Deserialize)]
    struct DeclaredFormat {
        format: u32,
    }
    let declared: DeclaredFormat = serde_json::from_slice(&bytes)
        .map_err(|_| ArchiveError::Invalid("manifest is corrupt".into()))?;
    Ok(declared.format >= ARCHIVE_FORMAT)
}

/// Where a restored project's files go when the caller names the database's
/// own directory as the destination, or `None` when the caller named a root
/// of its own.
///
/// That directory can never be a project root: it holds the database, the
/// asset store and the restore staging, and a restore requires a root that
/// does not exist yet. Every adapter (desktop, CLI, MCP) passes it, meaning
/// "beside the database", and before this rule each of them was refused with
/// "restore destination must not exist". The project gets a directory of its
/// own under `projects/`, named by its id.
///
/// The root is absolute whatever the database path was given as, because it
/// is stored in `projects.path` and in the journal and must mean the same
/// place from any working directory.
///
/// A directory already at that name is never an error and never touched. If
/// the project is still in the database, the collision plan says so, which
/// is the real cause. If it is not (the project was deleted; its folder
/// stays, as a deleted project's folder always does), the restore takes the
/// next free name, `<id>-2`, `<id>-3`, ... Nothing is deleted to make room:
/// once a restore is activated its folder is the user's, with whatever they
/// have since saved in it, and nothing on disk proves otherwise.
fn derived_restore_root(db: &Database, destination_root: &Path, project_id: Uuid) -> ArchiveResult<Option<PathBuf>> {
    let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    };
    let Some(data_dir) = db.path().parent().filter(|data_dir| same(data_dir, destination_root)) else {
        return Ok(None);
    };
    // An empty parent is the current directory (`--db name.sqlite3`).
    let data_dir = if data_dir.as_os_str().is_empty() { Path::new(".") } else { data_dir };
    let projects = std::path::absolute(data_dir)?.join("projects");
    let first = projects.join(project_id.to_string());
    if !first.exists() {
        return Ok(Some(first));
    }
    for n in 2..=9999 {
        let candidate = projects.join(format!("{project_id}-{n}"));
        if !candidate.exists() {
            return Ok(Some(candidate));
        }
    }
    Err(invalid(format!("no free restore directory for {project_id} under {}", projects.display())))
}

pub fn restore_project_v3(db: &Database, store: &AssetStore, archive: &Path, destination_root: &Path) -> ArchiveResult<RestoreReceipt> {
    let mut read = read_archive(archive, &ARCHIVE_LIMITS)?;
    // An archive written before schema 11 is converted in memory first, with
    // the v11 migration's own functions, so everything below (semantics,
    // collisions, insertion, the journal, rollback) sees schema-11 rows.
    let legacy_conversion = {
        let conn = db.get()?;
        crate::db::legacy_archive::upgrade_v10_archive(&mut read, &LiveDestination(&conn))?
    };
    validate_archive_semantics(&read)?;
    let p = read.manifest.project_id;
    let destination_root = &match derived_restore_root(db, destination_root, p)? {
        Some(derived) => derived,
        None => destination_root.to_path_buf(),
    };
    if destination_root.exists() {
        return Err(invalid("restore destination must not exist"));
    }
    let parent = destination_root.parent().ok_or_else(|| invalid("destination has no parent"))?;
    std::fs::create_dir_all(parent)?;
    validate_portable_path(destination_root.file_name().and_then(|n| n.to_str()).unwrap_or_default())
        .map_err(|e| invalid(format!("destination name: {e}")))?;

    // Admission: exclusive gate, then the durable state.
    let gate = AdmissionGate::exclusive(store)?;
    let conn = db.get()?;
    if let Some(record) = admission_record(&conn)? {
        blocked(&record, &conn)?;
    } else {
        let pre_gate: Vec<String> = conn
            .prepare("SELECT restore_id FROM restore_journal WHERE state <> ?1")?
            .query_map([ROLLED_BACK_PARTIAL], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        if !pre_gate.is_empty() {
            return Err(ArchiveError::AdmissionBlocked {
                restore_id: pre_gate[0].clone(),
                reason: "a pre-gate restore journal is unresolved; the admission record is not created over it".into(),
            });
        }
    }
    validate_destination_lineage(&conn)?;
    validate_destination_triggers(&conn)?;
    validate_destination_kit_tables(&conn, &read)?;
    let plan = plan_collisions(&conn, &read)?;

    // Staging: every asset's bytes under an owned directory, verified.
    let restore_id = Uuid::new_v4().to_string();
    let token = Uuid::new_v4().to_string();
    let restores = restore_root_dir(db);
    std::fs::create_dir_all(&restores)?;
    let marker = write_marker(&restores, &restore_id, &token, destination_root)?;
    let mut marker_guard = StagingGuard { path: marker.clone(), keep: false };
    let staging = restores.join(&restore_id);
    std::fs::create_dir(&staging)?;
    let mut staging_guard = StagingGuard { path: staging.clone(), keep: false };
    std::fs::write(staging.join(OWNER_SENTINEL), &token)?;
    let mut journal_assets = Vec::new();
    for (inventory, bytes) in &read.assets {
        let target = staging.join(&inventory.member);
        std::fs::create_dir_all(target.parent().unwrap())?;
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&target)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        let version = rows_of(&read, "asset_versions")
            .iter()
            .find(|v| text_of(v, "owner_table") == Some(inventory.owner_table.as_str()) && text_of(v, "owner_row_id") == Some(inventory.owner_row_id.to_string().as_str()) && text_of(v, "generation") == Some(inventory.generation.to_string().as_str()))
            .ok_or_else(|| invalid("asset without catalog row"))?;
        let owner_project_id = parse_canonical_uuid(require_text(version, "asset_versions", "owner_project_id")?).ok_or_else(|| invalid("owner_project_id"))?;
        let restored = (inventory.role == AssetRole::Current && inventory.kind != AssetKind::PreservedDocumentOriginal).then(|| inventory.restored_path.clone());
        journal_assets.push(JournalAsset {
            owner_project_id,
            kind: inventory.kind,
            sha256: inventory.sha256.clone(),
            bytes: inventory.bytes,
            staged: inventory.member.clone(),
            restored,
            catalog_path: AssetStore::relative_path(owner_project_id, inventory.kind, &inventory.sha256),
        });
    }
    sync_tree(&staging)?;
    sync_directory(&restores)?;

    // Insertion transaction.
    let owners: BTreeSet<Uuid> = std::iter::once(p).chain(journal_assets.iter().map(|a| a.owner_project_id)).collect();
    let journal = {
        // A raw IMMEDIATE transaction rather than rusqlite's wrapper: the
        // catalog leases borrow the connection and must be held across the
        // commit and through promotion (contract: keep both exclusive
        // leases after DB commit).
        let tx = RawTransaction::begin(&conn)?;
        let mut leases = Vec::new();
        for owner in &owners {
            leases.push(AssetCatalogLease::acquire(&conn, store, *owner).map_err(|error| match error {
                ArchiveStoreError::LeaseHeld { .. } => ArchiveError::Lease(format!("asset catalog lease for {owner} is held")),
                other => ArchiveError::Store(other),
            })?);
        }
        // Recheck identities under the write transaction.
        let recheck = plan_collisions(&conn, &read)?;
        if recheck.reconciled != plan.reconciled {
            return Err(ArchiveError::Collision("resources changed between preflight and the write transaction".into()));
        }
        if let Some(record) = admission_record(&conn)? {
            blocked(&record, &conn)?;
        }
        conn.execute_batch("PRAGMA defer_foreign_keys = ON;")?;
        let mut owned = Vec::new();
        let mut reconciled_list = Vec::new();
        let root_text = destination_root.to_string_lossy().into_owned();
        for table in INSERT_ORDER {
            for row in rows_of(&read, table) {
                let key = key_values(table, row);
                let display = key_display(&key);
                if plan.reconciled.contains(&(table.to_string(), display)) {
                    reconciled_list.push((table.to_string(), key_json(&key)));
                    continue;
                }
                let mut row = row.clone();
                // Destination-root projection (restore plan, not archive).
                match table {
                    "projects" => {
                        row.insert("path".into(), Value::Text(root_text.clone()));
                    }
                    "character_cards" => {
                        if let Some(Value::Text(relative)) = row.get("avatar_path").cloned() {
                            row.insert("avatar_path".into(), Value::Text(destination_root.join(relative).to_string_lossy().into_owned()));
                        }
                    }
                    "asset_versions" => {
                        let owner = parse_canonical_uuid(require_text(&row, table, "owner_project_id")?).ok_or_else(|| invalid("owner_project_id"))?;
                        let kind = AssetKind::parse(require_text(&row, table, "kind")?)?;
                        let sha = require_text(&row, table, "sha256")?.to_string();
                        row.insert("storage_relative_path".into(), Value::Text(AssetStore::relative_path(owner, kind, &sha)));
                    }
                    "asset_owner_events" => {
                        let event_id = require_text(&row, table, "event_id")?;
                        let references: Vec<RetentionReference> = rows_of(&read, "asset_retention_references")
                            .iter()
                            .filter(|r| text_of(r, "owner_event_id") == Some(event_id))
                            .map(|r| {
                                Ok(RetentionReference {
                                    reference_id: parse_canonical_uuid(require_text(r, "asset_retention_references", "reference_id")?).ok_or_else(|| invalid("reference_id"))?,
                                    project_id: parse_canonical_uuid(require_text(r, "asset_retention_references", "project_id")?).ok_or_else(|| invalid("project_id"))?,
                                    asset: match r.get("asset") { Some(Value::Structured(v)) => serde_json::from_value(v.clone())?, _ => return Err(invalid("asset")) },
                                    owner_event_id: parse_canonical_uuid(require_text(r, "asset_retention_references", "owner_event_id")?).ok_or_else(|| invalid("owner_event_id"))?,
                                    anchor: match r.get("anchor") { Some(Value::Structured(v)) => serde_json::from_value(v.clone())?, _ => return Err(invalid("anchor")) },
                                })
                            })
                            .collect::<ArchiveResult<Vec<_>>>()?;
                        // The producer appended the before reference, then
                        // the after reference; keep that order exact.
                        let mut references = references;
                        references.sort_by_key(|r| match r.anchor {
                            RetentionAnchor::OwnerEvent { phase: Phase::Before, .. } => 0,
                            RetentionAnchor::OwnerEvent { phase: Phase::After, .. } => 1,
                            RetentionAnchor::Draft { .. } => 2,
                        });
                        row.insert("retention_references".into(), Value::Structured(serde_json::to_value(&references)?));
                    }
                    _ => {}
                }
                insert_row_physical(&conn, table, &row)?;
                let stored = read_row_by_key(&conn, table, &key)?.ok_or_else(|| invalid(format!("{table} row vanished after insert")))?;
                owned.push(JournalEntry { table: table.into(), key: key_json(&key), fingerprint: fingerprint(table, &stored)? });
            }
        }
        validate_destination_ledger(&conn)?;
        assert_drafts_unapplied(&conn, &read)?;
        let journal = SuccessorJournal {
            format: ARCHIVE_FORMAT,
            project_id: p,
            owned,
            reconciled: reconciled_list,
            assets: journal_assets,
            root: root_text.clone(),
        };
        conn.execute(
            "INSERT INTO restore_journal (restore_id, token, project_id, destination, row_ids, state, publish_path, publish_state) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 'not_started')",
            params![restore_id, token, p.to_string(), root_text, serde_json::to_string(&journal)?, STATE_COMMITTED],
        )?;
        match admission_record(&conn)? {
            Some(_) => {
                conn.execute("UPDATE workspace_admission SET pending_restore_id = ?1 WHERE singleton = 1", [&restore_id])?;
            }
            None => {
                conn.execute(
                    "INSERT INTO workspace_admission (singleton, workspace_id, ready_epoch, pending_restore_id) VALUES (1, ?1, ?2, ?3)",
                    params![Uuid::new_v4().to_string(), Uuid::new_v4().to_string(), restore_id],
                )?;
            }
        }
        tx.commit()?;
        database_durability_barrier(&conn)?;
        staging_guard.keep = true;
        marker_guard.keep = true;
        fault_point(RestoreFault::AfterCommit)?;
        // Leases stay held through promotion, durability and activation.
        publish_after_commit(db, store, &conn, &restore_id, &token, &journal, &staging, &marker, STATE_COMMITTED)?;
        drop(leases);
        journal
    };
    drop(gate);
    Ok(RestoreReceipt { project_id: journal.project_id, restore_id, legacy_conversion })
}

/// The destination as the old-archive reader asks it.
struct LiveDestination<'c>(&'c Connection);

impl crate::db::legacy_archive::Destination for LiveDestination<'_> {
    fn live_card_sheet(&self, card_id: &str) -> codec::ArchiveV3Result<Option<crate::db::legacy_archive::LiveSheet>> {
        let to_v3 = |e: ArchiveError| codec::invalid(e.to_string());
        let found: Option<(Option<String>, Option<String>)> = self
            .0
            .query_row("SELECT character_id, phase_id FROM character_cards WHERE id = ?1", [card_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(|e| codec::invalid(e.to_string()))?;
        let Some((Some(character_id), phase_id)) = found else {
            return Ok(None);
        };
        let Some(character_row) = read_row_by_key(self.0, "characters", &[Value::Text(character_id.clone())]).map_err(to_v3)? else {
            return Ok(None);
        };
        let phase_row = match &phase_id {
            Some(phase) => read_row_by_key(self.0, "character_phases", &[Value::Text(phase.clone())]).map_err(to_v3)?,
            None => None,
        };
        Ok(Some(crate::db::legacy_archive::LiveSheet { character_id, phase_id: phase_row.as_ref().and(phase_id), character_row, phase_row }))
    }

    fn global_alias(&self, alias_normalized: &str) -> codec::ArchiveV3Result<Option<String>> {
        self.0
            .query_row(
                "SELECT character_id FROM character_aliases WHERE alias_normalized = ?1 AND project_id IS NULL",
                [alias_normalized],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| codec::invalid(e.to_string()))
    }
}

/// `BEGIN IMMEDIATE` … `COMMIT` on a borrowed connection; rolls back on
/// drop unless committed.
struct RawTransaction<'c> {
    conn: &'c Connection,
    done: bool,
}

impl<'c> RawTransaction<'c> {
    fn begin(conn: &'c Connection) -> ArchiveResult<Self> {
        conn.execute_batch("BEGIN IMMEDIATE;")?;
        Ok(Self { conn, done: false })
    }

    fn commit(mut self) -> ArchiveResult<()> {
        self.conn.execute_batch("COMMIT;")?;
        self.done = true;
        Ok(())
    }
}

impl Drop for RawTransaction<'_> {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.conn.execute_batch("ROLLBACK;");
        }
    }
}

fn insert_row_physical(conn: &Connection, table: &str, row: &Row) -> ArchiveResult<()> {
    if table == "asset_owner_events" {
        // The physical relation carries the inline references column the
        // archive codec omits; write it through a widened column list.
        let codec = table_codec(table).unwrap();
        let mut columns: Vec<String> = codec.columns.iter().map(|c| c.name.to_string()).collect();
        columns.push("retention_references".into());
        let values: Vec<rusqlite::types::Value> = columns
            .iter()
            .map(|c| sql_value_for(table, c, &row.get(c).cloned().unwrap_or(Value::Null)))
            .collect::<ArchiveResult<_>>()?;
        let sql = format!(
            "INSERT INTO asset_owner_events ({}) VALUES ({})",
            columns.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(", "),
            (1..=columns.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(", ")
        );
        conn.execute(&sql, params_from_iter(values))?;
        return Ok(());
    }
    insert_row(conn, table, row)
}

/// Everything after the insertion commit: promotion, durability,
/// verification, activation. Idempotent, so recovery resumes it from
/// whichever state the journal recorded.
#[allow(clippy::too_many_arguments)]
fn publish_after_commit(
    db: &Database,
    store: &AssetStore,
    conn: &Connection,
    restore_id: &str,
    token: &str,
    journal: &SuccessorJournal,
    staging: &Path,
    marker: &Path,
    state: &str,
) -> ArchiveResult<()> {
    let root = PathBuf::from(&journal.root);
    if state == STATE_COMMITTED {
        promote(store, journal, staging, &root, token)?;
        conn.execute("UPDATE restore_journal SET state = ?2 WHERE restore_id = ?1", params![restore_id, STATE_PROMOTED])?;
        database_durability_barrier(conn)?;
    }
    fault_point(RestoreFault::AfterPromotion)?;
    if matches!(state, STATE_COMMITTED | STATE_PROMOTED) {
        sync_tree(&root)?;
        sync_directory(root.parent().unwrap_or_else(|| Path::new(".")))?;
        conn.execute("UPDATE restore_journal SET state = ?2 WHERE restore_id = ?1", params![restore_id, STATE_DURABLE])?;
        database_durability_barrier(conn)?;
    }
    fault_point(RestoreFault::AfterDurability)?;
    verify_published(store, conn, journal, &root)?;
    // Activation: one durable transaction.
    let tx = RawTransaction::begin(conn)?;
    let changed = conn.execute("DELETE FROM restore_journal WHERE restore_id = ?1", [restore_id])?;
    if changed != 1 {
        return Err(invalid("restore journal vanished before activation"));
    }
    conn.execute(
        "UPDATE workspace_admission SET pending_restore_id = NULL, ready_epoch = ?1 WHERE singleton = 1 AND pending_restore_id = ?2",
        params![Uuid::new_v4().to_string(), restore_id],
    )?;
    tx.commit()?;
    database_durability_barrier(conn)?;
    let _ = std::fs::remove_file(root.join(OWNER_SENTINEL));
    let _ = std::fs::remove_dir_all(staging);
    let _ = std::fs::remove_file(marker);
    let _ = sync_directory(&restore_root_dir(db));
    let _ = sync_directory(&root);
    Ok(())
}

/// Promote staged bytes into the content-addressed catalog and the
/// destination root, no-replace, verifying anything already there.
fn promote(store: &AssetStore, journal: &SuccessorJournal, staging: &Path, root: &Path, token: &str) -> ArchiveResult<()> {
    if !root.exists() {
        std::fs::create_dir_all(root)?;
        std::fs::write(root.join(OWNER_SENTINEL), token)?;
    } else if std::fs::read_to_string(root.join(OWNER_SENTINEL)).ok().as_deref() != Some(token) {
        return Err(invalid("destination root exists and is not owned by this restore"));
    }
    for asset in &journal.assets {
        let bytes = std::fs::read(staging.join(&asset.staged))?;
        if sha256_hex(&bytes) != asset.sha256 || bytes.len() as u64 != asset.bytes {
            return Err(invalid(format!("staged bytes for {} no longer match the archive", asset.staged)));
        }
        let staged = store.stage(asset.owner_project_id, asset.kind, &bytes)?;
        if staged.relative_path != asset.catalog_path {
            return Err(invalid("catalog path disagrees with the recorded generation path"));
        }
        if let Some(restored) = &asset.restored {
            let target = root.join(restored);
            std::fs::create_dir_all(target.parent().unwrap())?;
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&target) {
                Ok(mut file) => {
                    file.write_all(&bytes)?;
                    file.sync_all()?;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    if std::fs::read(&target)? != bytes {
                        return Err(invalid(format!("{} exists with different bytes", target.display())));
                    }
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(())
}

/// Reopened verification: every owned row matches its fingerprint, every
/// asset is at its catalog path with its digest, FTS integrity holds.
fn verify_published(store: &AssetStore, conn: &Connection, journal: &SuccessorJournal, root: &Path) -> ArchiveResult<()> {
    for entry in &journal.owned {
        let row = read_row_by_key(conn, &entry.table, &key_from_json(&entry.key))?
            .ok_or_else(|| invalid(format!("{} {} is missing after publication", entry.table, key_display(&key_from_json(&entry.key)))))?;
        if fingerprint(&entry.table, &row)? != entry.fingerprint {
            return Err(invalid(format!("{} {} changed after publication", entry.table, key_display(&key_from_json(&entry.key)))));
        }
    }
    for asset in &journal.assets {
        store.read_verified(&asset.catalog_path, &asset.sha256, asset.bytes)?;
        if let Some(restored) = &asset.restored {
            let bytes = std::fs::read(root.join(restored))?;
            if sha256_hex(&bytes) != asset.sha256 {
                return Err(invalid(format!("{restored} does not hash to its archived digest")));
            }
        }
    }
    conn.execute("INSERT INTO tu_fts(tu_fts) VALUES ('integrity-check')", [])
        .map_err(|e| invalid(format!("tu_fts integrity-check failed after publication: {e}")))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Recovery
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryOutcome {
    Idle,
    Completed { restore_id: String },
    RolledBack { restore_id: String },
    Conflict { restore_id: String, reason: String },
}

/// True when the restore journal row is governed by the admission record
/// (contract B2 decision: successor retain-all recovery), false for a
/// pre-gate journal (L14-03's survivor-preserving path).
pub(crate) fn journal_is_under_admission(conn: &Connection, restore_id: &str) -> ArchiveResult<bool> {
    Ok(admission_record(conn)?.and_then(|r| r.pending_restore_id).as_deref() == Some(restore_id))
}

/// Entry for `project_backup::recover_pending_restore`'s admission hook.
pub(crate) fn recover_journal_under_admission(db: &Database, restore_id: &str) -> ArchiveResult<RecoveryOutcome> {
    let store = AssetStore::for_database(db);
    let outcome = recover_admission(db, &store)?;
    match &outcome {
        RecoveryOutcome::Idle => Err(invalid(format!("admission recovery found nothing pending for {restore_id}"))),
        _ => Ok(outcome),
    }
}

/// Exactly one recovery owner under the exclusive gate: validate the
/// journal and staged/promoted bytes, complete publication or roll back
/// the complete inserted graph, then publish a fresh ready epoch.
pub fn recover_admission(db: &Database, store: &AssetStore) -> ArchiveResult<RecoveryOutcome> {
    let _gate = AdmissionGate::exclusive(store)?;
    let mut conn = db.get()?;
    let Some(record) = admission_record(&conn)? else {
        return Ok(RecoveryOutcome::Idle);
    };
    let Some(restore_id) = record.pending_restore_id.clone() else {
        return Ok(RecoveryOutcome::Idle);
    };
    let row: Option<(String, String, String)> = conn
        .query_row("SELECT token, row_ids, state FROM restore_journal WHERE restore_id = ?1", [&restore_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?;
    let Some((token, row_ids, state)) = row else {
        return Err(invalid(format!("admission names restore {restore_id} but no journal row exists; failing closed")));
    };
    let journal: SuccessorJournal = serde_json::from_str(&row_ids).map_err(|e| invalid(format!("successor journal is malformed: {e}")))?;
    if journal.format != ARCHIVE_FORMAT {
        return Err(invalid("journal was not written by the successor"));
    }
    if state == STATE_ROLLBACK_CONFLICT {
        return Ok(RecoveryOutcome::Conflict { restore_id, reason: "restore_rollback_conflict recorded; explicit repair required".into() });
    }
    let restores = restore_root_dir(db);
    let staging = restores.join(&restore_id);
    let marker = restores.join(format!("{restore_id}.json"));
    let root = PathBuf::from(&journal.root);
    let staging_ok = std::fs::read_to_string(staging.join(OWNER_SENTINEL)).ok().as_deref() == Some(token.as_str())
        && journal.assets.iter().all(|a| {
            std::fs::read(staging.join(&a.staged)).map(|b| sha256_hex(&b) == a.sha256).unwrap_or(false)
        });
    let rows_ok = journal.owned.iter().all(|entry| {
        read_row_by_key(&conn, &entry.table, &key_from_json(&entry.key))
            .ok()
            .flatten()
            .and_then(|row| fingerprint(&entry.table, &row).ok())
            .as_deref()
            == Some(entry.fingerprint.as_str())
    });
    if staging_ok && rows_ok {
        publish_after_commit(db, store, &conn, &restore_id, &token, &journal, &staging, &marker, &state)?;
        return Ok(RecoveryOutcome::Completed { restore_id });
    }
    match rollback(&mut conn, store, &restore_id, &token, &journal, &root) {
        Ok(()) => {
            let _ = std::fs::remove_dir_all(&staging);
            let _ = std::fs::remove_file(&marker);
            Ok(RecoveryOutcome::RolledBack { restore_id })
        }
        Err(ArchiveError::RollbackConflict(reason)) => {
            conn.execute("UPDATE restore_journal SET state = ?2 WHERE restore_id = ?1", params![restore_id, STATE_ROLLBACK_CONFLICT])?;
            database_durability_barrier(&conn)?;
            Ok(RecoveryOutcome::Conflict { restore_id, reason })
        }
        Err(other) => Err(other),
    }
}

/// One FK edge from a child table to a parent table.
struct ForeignKey {
    child: String,
    from: Vec<String>,
    to: Vec<String>,
}

fn foreign_keys_into(conn: &Connection) -> ArchiveResult<HashMap<String, Vec<ForeignKey>>> {
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'tu_fts%'")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut into: HashMap<String, Vec<ForeignKey>> = HashMap::new();
    for child in &tables {
        let keys: Vec<(i64, String, String, Option<String>)> = conn
            .prepare(&format!("PRAGMA foreign_key_list(\"{child}\")"))?
            .query_map([], |r| Ok((r.get(0)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<Result<_, _>>()?;
        let mut grouped: BTreeMap<i64, (String, Vec<String>, Vec<String>)> = BTreeMap::new();
        for (id, parent, from, to) in keys {
            let to = match to {
                Some(to) => to,
                None => {
                    let pk: Vec<String> = conn
                        .prepare(&format!("PRAGMA table_info(\"{parent}\")"))?
                        .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, i64>(5)?)))?
                        .filter_map(|r| r.ok().filter(|(_, pk)| *pk > 0).map(|(n, _)| n))
                        .collect();
                    pk.into_iter().next().unwrap_or_else(|| "id".into())
                }
            };
            let entry = grouped.entry(id).or_insert_with(|| (parent.clone(), Vec::new(), Vec::new()));
            entry.1.push(from);
            entry.2.push(to);
        }
        for (_, (parent, from, to)) in grouped {
            into.entry(parent).or_default().push(ForeignKey { child: child.clone(), from, to });
        }
    }
    Ok(into)
}

/// Contract: rollback is graph ownership. Every planned delete's transitive
/// dependents must be journal-owned and unchanged; anything else is a
/// `restore_rollback_conflict` that deletes nothing. Registered FTS trigger
/// writes are derived effects, never conflicts.
fn rollback(conn: &mut Connection, store: &AssetStore, restore_id: &str, token: &str, journal: &SuccessorJournal, root: &Path) -> ArchiveResult<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    validate_destination_triggers(&tx).map_err(|e| ArchiveError::RollbackConflict(e.to_string()))?;
    let owned: HashSet<(String, String)> = journal
        .owned
        .iter()
        .map(|e| (e.table.clone(), key_display(&key_from_json(&e.key))))
        .collect();
    let edges = foreign_keys_into(&tx)?;
    let mut to_delete: Vec<(String, Vec<Value>)> = Vec::new();
    for entry in journal.owned.iter().rev() {
        let key = key_from_json(&entry.key);
        let Some(row) = read_row_by_key(&tx, &entry.table, &key)? else {
            // Already absent: nothing to delete, nothing to conflict.
            continue;
        };
        if fingerprint(&entry.table, &row)? != entry.fingerprint {
            return Err(ArchiveError::RollbackConflict(format!(
                "{} {} changed after the restore inserted it",
                entry.table,
                key_display(&key)
            )));
        }
        // Every dependent through any FK (CASCADE, SET NULL, RESTRICT) must
        // itself be journal-owned.
        for edge in edges.get(&entry.table).map(Vec::as_slice).unwrap_or_default() {
            let Some(child_codec) = table_codec(&edge.child) else {
                // A child outside the archive tables cannot be owned.
                let predicate: Vec<String> = edge.from.iter().enumerate().map(|(i, c)| format!("\"{c}\" = ?{}", i + 1)).collect();
                let values: Vec<rusqlite::types::Value> = edge.to.iter().map(|c| row.get(c).map(Value::to_sql).unwrap_or(rusqlite::types::Value::Null)).collect();
                let count: i64 = tx.query_row(&format!("SELECT COUNT(*) FROM \"{}\" WHERE {}", edge.child, predicate.join(" AND ")), params_from_iter(values), |r| r.get(0))?;
                if count > 0 {
                    return Err(ArchiveError::RollbackConflict(format!("{} rows depend on {} {}", edge.child, entry.table, key_display(&key))));
                }
                continue;
            };
            let predicate: Vec<String> = edge.from.iter().enumerate().map(|(i, c)| format!("\"{c}\" = ?{}", i + 1)).collect();
            let values: Vec<rusqlite::types::Value> = edge.to.iter().map(|c| row.get(c).map(Value::to_sql).unwrap_or(rusqlite::types::Value::Null)).collect();
            let refs: Vec<&dyn rusqlite::ToSql> = values.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
            let children = read_rows(&tx, child_codec.name, &predicate.join(" AND "), &refs)?;
            for child in children {
                let child_key = key_display(&key_values(child_codec.name, &child));
                if !owned.contains(&(child_codec.name.to_string(), child_key.clone())) {
                    return Err(ArchiveError::RollbackConflict(format!(
                        "{} {} depends on {} {} and is not restore-owned",
                        child_codec.name,
                        child_key,
                        entry.table,
                        key_display(&key)
                    )));
                }
            }
        }
        to_delete.push((entry.table.clone(), key));
    }
    // Delete children first (reverse insertion order), explicitly.
    for (table, key) in &to_delete {
        let params: Vec<rusqlite::types::Value> = key.iter().map(Value::to_sql).collect();
        let deleted = tx.execute(&format!("DELETE FROM \"{table}\" WHERE {}", key_where(table)), params_from_iter(params))?;
        if deleted != 1 {
            return Err(ArchiveError::RollbackConflict(format!("{table} {} could not be deleted exactly once", key_display(key))));
        }
    }
    tx.execute("INSERT INTO tu_fts(tu_fts) VALUES ('integrity-check')", [])
        .map_err(|e| invalid(format!("tu_fts integrity-check failed after rollback: {e}")))?;
    tx.execute("DELETE FROM restore_journal WHERE restore_id = ?1", [restore_id])?;
    tx.execute(
        "UPDATE workspace_admission SET pending_restore_id = NULL, ready_epoch = ?1 WHERE singleton = 1 AND pending_restore_id = ?2",
        params![Uuid::new_v4().to_string(), restore_id],
    )?;
    tx.commit()?;
    database_durability_barrier(conn)?;
    // Owned files: catalog generations no row references any more, and the
    // destination root when this restore owns it.
    for asset in &journal.assets {
        let _ = store.discard_unreferenced(conn, &asset.catalog_path);
    }
    if std::fs::read_to_string(root.join(OWNER_SENTINEL)).ok().as_deref() == Some(token) {
        std::fs::remove_dir_all(root)?;
        let _ = sync_directory(root.parent().unwrap_or_else(|| Path::new(".")));
    }
    Ok(())
}
