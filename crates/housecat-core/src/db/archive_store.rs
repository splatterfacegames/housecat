//! Archive successor storage foundation (packet L14-04): the four retained
//! relations, the asset catalog lease, event append with witness validation,
//! content-addressed asset storage, and the retained-manifest verifier.
//!
//! Everything here is transaction-scoped. A repository borrows one
//! connection (a `Transaction` derefs to it) and every catalog mutation
//! additionally requires an [`AssetCatalogLease`], which can only be
//! acquired inside an open transaction. Producers live in
//! `services::assets`; this module holds the rules they cannot bypass.
//!
//! Binding contract: `docs/implementation/attack/archive-successor-contract-proposal.md`
//! (frozen 2026-09-09). Section references in comments point there.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};
use fs2::FileExt;
use rusqlite::{params, Connection, OptionalExtension};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

use crate::db::project_backup::{sync_directory, sync_file};
use crate::parser::docx::{
    verify_docx_target_coverage_v1, DocxArchiveLimits, DocxPreservedDocument,
    DocxSegmentTargetSnapshotV1, DocxTargetCodecLimitsV1, VerifiedDocxTargetCoverageV1,
};

#[cfg(test)]
#[path = "archive_store_tests.rs"]
pub(crate) mod archive_store_tests;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum ArchiveStoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Another holder has the catalog lease for this project.
    #[error("asset catalog lease for project {owner_project_id} is held by another producer")]
    LeaseHeld { owner_project_id: Uuid },
    /// The request violates a contract rule; nothing was written.
    #[error("archive store validation failed: {0}")]
    Validation(String),
    /// A project witness or captured row does not match the actual row.
    #[error("project witness mismatch: {0}")]
    WitnessMismatch(String),
    /// Bytes or digests disagree with what the catalog committed.
    #[error("archive store integrity error: {0}")]
    Integrity(String),
    /// The preserved-format engine refused the package.
    #[error("preserved document parser error: {0}")]
    Parser(String),
}

pub type ArchiveStoreResult<T> = Result<T, ArchiveStoreError>;

fn validation(message: impl Into<String>) -> ArchiveStoreError {
    ArchiveStoreError::Validation(message.into())
}

fn witness(message: impl Into<String>) -> ArchiveStoreError {
    ArchiveStoreError::WitnessMismatch(message.into())
}

fn integrity(message: impl Into<String>) -> ArchiveStoreError {
    ArchiveStoreError::Integrity(message.into())
}

// ---------------------------------------------------------------------------
// Codecs shared by the four relations
// ---------------------------------------------------------------------------

pub const DOCX_PRESERVED_V1: &str = "docx_preserved_v1";
/// Reserved by the contract; admitted only once its verifiers are frozen.
pub const SDLXLIFF12_PRESERVED_V1: &str = "sdlxliff12_preserved_v1";

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn is_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn require_digest(value: &str, what: &str) -> ArchiveStoreResult<()> {
    if is_digest(value) {
        Ok(())
    } else {
        Err(validation(format!("{what} is not a lowercase SHA-256 hex digest")))
    }
}

fn require_uuid(value: Uuid, what: &str) -> ArchiveStoreResult<()> {
    if value.is_nil() {
        Err(validation(format!("{what} must be a non-nil UUID")))
    } else {
        Ok(())
    }
}

fn parse_uuid(value: &str, what: &str) -> ArchiveStoreResult<Uuid> {
    let parsed = Uuid::parse_str(value)
        .map_err(|error| integrity(format!("{what} is not a UUID: {error}")))?;
    if value != parsed.to_string() {
        return Err(integrity(format!("{what} is not a canonical lowercase UUID")));
    }
    if parsed.is_nil() {
        return Err(integrity(format!("{what} is the nil UUID")));
    }
    Ok(parsed)
}

fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// The asset kinds the contract admits, and the owning table of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    ProjectFileSource,
    CharacterCardAvatar,
    PreservedDocumentOriginal,
}

impl AssetKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ProjectFileSource => "project_file_source",
            Self::CharacterCardAvatar => "character_card_avatar",
            Self::PreservedDocumentOriginal => "preserved_document_original",
        }
    }

    pub fn owner_table(self) -> &'static str {
        match self {
            Self::ProjectFileSource => "project_files",
            Self::CharacterCardAvatar => "character_cards",
            Self::PreservedDocumentOriginal => "preserved_documents",
        }
    }

    pub fn parse(value: &str) -> ArchiveStoreResult<Self> {
        match value {
            "project_file_source" => Ok(Self::ProjectFileSource),
            "character_card_avatar" => Ok(Self::CharacterCardAvatar),
            "preserved_document_original" => Ok(Self::PreservedDocumentOriginal),
            other => Err(integrity(format!("unknown asset kind {other:?}"))),
        }
    }
}

/// The two ordinary owner tables of the event chain (contract: `owner_table`
/// is exactly `project_files` or `character_cards`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OwnerTable {
    ProjectFiles,
    CharacterCards,
}

impl OwnerTable {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ProjectFiles => "project_files",
            Self::CharacterCards => "character_cards",
        }
    }

    pub fn asset_kind(self) -> AssetKind {
        match self {
            Self::ProjectFiles => AssetKind::ProjectFileSource,
            Self::CharacterCards => AssetKind::CharacterCardAvatar,
        }
    }

    pub fn parse(value: &str) -> ArchiveStoreResult<Self> {
        match value {
            "project_files" => Ok(Self::ProjectFiles),
            "character_cards" => Ok(Self::CharacterCards),
            other => Err(integrity(format!("unknown owner table {other:?}"))),
        }
    }
}

/// Immutable asset version identity: the logical triple plus generation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetKey {
    pub owner_table: String,
    pub owner_row_id: Uuid,
    pub kind: AssetKind,
    pub generation: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetRole {
    Current,
    Historical,
}

impl AssetRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Historical => "historical",
        }
    }

    fn parse(value: &str) -> ArchiveStoreResult<Self> {
        match value {
            "current" => Ok(Self::Current),
            "historical" => Ok(Self::Historical),
            other => Err(integrity(format!("unknown role {other:?}"))),
        }
    }
}

/// One `asset_versions` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetVersionRow {
    pub owner_project_id: Uuid,
    pub owner_table: String,
    pub owner_row_id: Uuid,
    pub kind: AssetKind,
    pub generation: Uuid,
    pub role: AssetRole,
    pub storage_relative_path: String,
    pub bytes: i64,
    pub sha256: String,
}

impl AssetVersionRow {
    pub fn key(&self) -> AssetKey {
        AssetKey {
            owner_table: self.owner_table.clone(),
            owner_row_id: self.owner_row_id,
            kind: self.kind,
            generation: self.generation,
        }
    }
}

/// Tagged document epoch (contract "Identity decisions"): exactly
/// `{"kind":"uuid","value":"<canonical UUID>"}` or
/// `{"kind":"revision","value":<nonnegative i64>}`. Unknown kinds, extra
/// fields, null values, floating revisions and cross-kind equality reject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentEpoch {
    Uuid(Uuid),
    Revision(i64),
}

impl DocumentEpoch {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Uuid(_) => "uuid",
            Self::Revision(_) => "revision",
        }
    }

    /// The `document_epoch_value` column: the canonical UUID string or the
    /// decimal revision.
    pub fn storage_value(&self) -> String {
        match self {
            Self::Uuid(value) => value.to_string(),
            Self::Revision(value) => value.to_string(),
        }
    }

    pub fn from_storage(kind: &str, value: &str) -> ArchiveStoreResult<Self> {
        match kind {
            "uuid" => Ok(Self::Uuid(parse_uuid(value, "document epoch")?)),
            "revision" => {
                let revision: i64 = value
                    .parse()
                    .map_err(|_| integrity("document epoch revision is not an integer"))?;
                if revision < 0 {
                    return Err(integrity("document epoch revision is negative"));
                }
                Ok(Self::Revision(revision))
            }
            other => Err(integrity(format!("unknown document epoch kind {other:?}"))),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EpochWire {
    kind: String,
    value: serde_json::Value,
}

impl Serialize for DocumentEpoch {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = match self {
            Self::Uuid(value) => serde_json::Value::String(value.to_string()),
            Self::Revision(value) => serde_json::Value::from(*value),
        };
        EpochWire { kind: self.kind().to_string(), value }.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for DocumentEpoch {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = EpochWire::deserialize(deserializer)?;
        match (wire.kind.as_str(), &wire.value) {
            ("uuid", serde_json::Value::String(text)) => {
                parse_uuid(text, "document epoch").map(Self::Uuid).map_err(D::Error::custom)
            }
            ("revision", serde_json::Value::Number(number)) => match number.as_i64() {
                Some(value) if value >= 0 => Ok(Self::Revision(value)),
                _ => Err(D::Error::custom("revision epoch must be a nonnegative integer")),
            },
            (kind, _) => Err(D::Error::custom(format!(
                "document epoch kind {kind:?} does not admit this value"
            ))),
        }
    }
}

/// One `preserved_documents` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreservedDocumentRow {
    pub record_id: Uuid,
    pub file_id: Uuid,
    pub project_id: Uuid,
    pub role: AssetRole,
    pub format_profile: String,
    pub document_epoch: DocumentEpoch,
    pub original_generation: Uuid,
    pub artifact_relative_path: String,
    pub original_bytes: i64,
    pub original_sha256: String,
    pub unit_manifest_sha256: String,
    pub source_binding_manifest: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceOrigin {
    Service,
    VerifiedLegacyEvidence,
    OperatorAttestation,
}

impl EvidenceOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::VerifiedLegacyEvidence => "verified_legacy_evidence",
            Self::OperatorAttestation => "operator_attestation",
        }
    }

    fn parse(value: &str) -> ArchiveStoreResult<Self> {
        match value {
            "service" => Ok(Self::Service),
            "verified_legacy_evidence" => Ok(Self::VerifiedLegacyEvidence),
            "operator_attestation" => Ok(Self::OperatorAttestation),
            other => Err(integrity(format!("unknown evidence origin {other:?}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    PriorWorkspaceSnapshot,
    RetainedScopeRecord,
    OperatorReport,
}

/// Opaque evidence reference (contract: `evidence_id`, `artifact_sha256`,
/// `kind`; never an executable path).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceReference {
    pub evidence_id: Uuid,
    pub artifact_sha256: String,
    pub kind: EvidenceKind,
}

fn validate_evidence(
    origin: EvidenceOrigin,
    evidence: &[EvidenceReference],
) -> ArchiveStoreResult<()> {
    for reference in evidence {
        require_uuid(reference.evidence_id, "evidence_id")?;
        require_digest(&reference.artifact_sha256, "evidence artifact_sha256")?;
    }
    let mut ids: Vec<Uuid> = evidence.iter().map(|e| e.evidence_id).collect();
    ids.sort();
    ids.dedup();
    if ids.len() != evidence.len() {
        return Err(validation("duplicate evidence reference"));
    }
    if origin != EvidenceOrigin::Service && evidence.is_empty() {
        return Err(validation(format!(
            "{} requires at least one evidence reference",
            origin.as_str()
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Physical storage
// ---------------------------------------------------------------------------

/// A committed content-addressed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedAsset {
    /// Relative to the data directory: `assets/<owner_project_id>/<kind>/<sha256>`.
    pub relative_path: String,
    pub sha256: String,
    pub bytes: u64,
}

/// Fault injection for the crash invariant. Only tests can construct it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageFault {
    /// Return after the temp file is written and synced, before the rename.
    BeforeRename,
}

/// Content-addressed asset storage under `<data_dir>/assets`.
#[derive(Debug, Clone)]
pub struct AssetStore {
    data_dir: PathBuf,
}

const TEMP_MARKER: &str = ".tmp-";
const LEASE_FILE: &str = ".catalog-lease";

impl AssetStore {
    pub fn new(data_dir: &Path) -> Self {
        Self { data_dir: data_dir.to_path_buf() }
    }

    /// The store beside a file-backed database. An in-memory database has no
    /// directory; its catalog files live under a per-process temporary
    /// directory, which is all a lease file needs.
    pub fn for_database(db: &crate::db::Database) -> Self {
        let path = db.path();
        if path.as_os_str() == ":memory:" {
            let dir = std::env::temp_dir().join(format!("housecat-memory-assets-{}", std::process::id()));
            return Self::new(&dir);
        }
        let parent = path.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        Self::new(&parent)
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn root(&self) -> PathBuf {
        self.data_dir.join("assets")
    }

    pub fn relative_path(owner_project_id: Uuid, kind: AssetKind, sha256: &str) -> String {
        format!("assets/{owner_project_id}/{}/{sha256}", kind.as_str())
    }

    pub fn absolute_path(&self, relative_path: &str) -> ArchiveStoreResult<PathBuf> {
        let relative = Path::new(relative_path);
        let mut components = relative.components();
        let valid = relative_path.starts_with("assets/")
            && components.all(|component| matches!(component, std::path::Component::Normal(_)));
        if !valid {
            return Err(validation(format!("{relative_path:?} is not a catalog path")));
        }
        Ok(self.data_dir.join(relative))
    }

    /// Commit `bytes` under `<owner>/<kind>/<sha256>`: temp file, fsync,
    /// rename, directory sync. Identical bytes already committed at that path
    /// are verified and reused; different bytes there are an integrity error.
    pub fn stage(&self, owner_project_id: Uuid, kind: AssetKind, bytes: &[u8]) -> ArchiveStoreResult<StagedAsset> {
        self.stage_inner(owner_project_id, kind, bytes, None)
    }

    #[cfg(test)]
    pub(crate) fn stage_with_fault(
        &self,
        owner_project_id: Uuid,
        kind: AssetKind,
        bytes: &[u8],
        fault: StageFault,
    ) -> ArchiveStoreResult<StagedAsset> {
        self.stage_inner(owner_project_id, kind, bytes, Some(fault))
    }

    fn stage_inner(
        &self,
        owner_project_id: Uuid,
        kind: AssetKind,
        bytes: &[u8],
        fault: Option<StageFault>,
    ) -> ArchiveStoreResult<StagedAsset> {
        require_uuid(owner_project_id, "owner_project_id")?;
        let sha256 = sha256_hex(bytes);
        let relative_path = Self::relative_path(owner_project_id, kind, &sha256);
        let destination = self.absolute_path(&relative_path)?;
        let staged = StagedAsset { relative_path, sha256: sha256.clone(), bytes: bytes.len() as u64 };
        let parent = destination.parent().expect("catalog path has a parent");
        std::fs::create_dir_all(parent)?;

        if destination.exists() {
            let existing = std::fs::read(&destination)?;
            if existing != bytes {
                return Err(integrity(format!(
                    "{} already holds different bytes than the ones being committed",
                    staged.relative_path
                )));
            }
            return Ok(staged);
        }

        let temp = parent.join(format!("{sha256}{TEMP_MARKER}{}", Uuid::new_v4()));
        {
            let mut file = OpenOptions::new().write(true).create_new(true).open(&temp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        if fault == Some(StageFault::BeforeRename) {
            return Err(std::io::Error::other("injected crash before rename").into());
        }
        match std::fs::rename(&temp, &destination) {
            Ok(()) => {}
            Err(error) => {
                let _ = std::fs::remove_file(&temp);
                // Someone else committed the same content-addressed path meanwhile.
                if destination.exists() && std::fs::read(&destination)? == bytes {
                    sync_directory(parent)?;
                    return Ok(staged);
                }
                return Err(error.into());
            }
        }
        sync_file(&destination)?;
        sync_directory(parent)?;
        Ok(staged)
    }

    /// Read a committed generation and verify its length and digest. A
    /// mismatch is an integrity error; the bytes on disk are never touched.
    pub fn read_verified(&self, relative_path: &str, expected_sha256: &str, expected_bytes: u64) -> ArchiveStoreResult<Vec<u8>> {
        let bytes = std::fs::read(self.absolute_path(relative_path)?)?;
        if bytes.len() as u64 != expected_bytes {
            return Err(integrity(format!(
                "{relative_path} has {} bytes, catalog says {expected_bytes}",
                bytes.len()
            )));
        }
        let actual = sha256_hex(&bytes);
        if actual != expected_sha256 {
            return Err(integrity(format!(
                "{relative_path} hashes to {actual}, catalog says {expected_sha256}"
            )));
        }
        Ok(bytes)
    }

    /// Remove every temp file left by a crash between write and rename. A
    /// temp is never a version: nothing in the catalog can name it.
    pub fn sweep_orphaned_temps(&self) -> ArchiveStoreResult<Vec<PathBuf>> {
        let mut removed = Vec::new();
        let root = self.root();
        if !root.is_dir() {
            return Ok(removed);
        }
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir)? {
                let path = entry?.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.contains(TEMP_MARKER))
                {
                    std::fs::remove_file(&path)?;
                    removed.push(path);
                }
            }
        }
        Ok(removed)
    }

    /// Remove a committed path that no catalog row references, after a
    /// producer's transaction failed. Silent when the path is referenced.
    pub(crate) fn discard_unreferenced(&self, conn: &Connection, relative_path: &str) -> ArchiveStoreResult<()> {
        let referenced: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM asset_versions WHERE storage_relative_path = ?)",
            [relative_path],
            |row| row.get(0),
        )?;
        if !referenced {
            let path = self.absolute_path(relative_path)?;
            if path.exists() {
                std::fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    fn lease_path(&self, owner_project_id: Uuid) -> PathBuf {
        self.root().join(owner_project_id.to_string()).join(LEASE_FILE)
    }
}

// ---------------------------------------------------------------------------
// Lease
// ---------------------------------------------------------------------------

/// Exclusive catalog lease for one owner project (contract rule 1). It can
/// only be acquired inside an open transaction and is released on drop.
pub struct AssetCatalogLease<'a> {
    conn: &'a Connection,
    owner_project_id: Uuid,
    lock: File,
}

impl std::fmt::Debug for AssetCatalogLease<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AssetCatalogLease")
            .field("owner_project_id", &self.owner_project_id)
            .finish_non_exhaustive()
    }
}

impl<'a> AssetCatalogLease<'a> {
    pub fn acquire(conn: &'a Connection, store: &AssetStore, owner_project_id: Uuid) -> ArchiveStoreResult<Self> {
        require_uuid(owner_project_id, "owner_project_id")?;
        if conn.is_autocommit() {
            return Err(validation(
                "the asset catalog lease must be acquired inside the producer's transaction",
            ));
        }
        let path = store.lease_path(owner_project_id);
        std::fs::create_dir_all(path.parent().expect("lease path has a parent"))?;
        let lock = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path)?;
        if lock.try_lock_exclusive().is_err() {
            return Err(ArchiveStoreError::LeaseHeld { owner_project_id });
        }
        Ok(Self { conn, owner_project_id, lock })
    }

    pub fn connection(&self) -> &'a Connection {
        self.conn
    }

    pub fn owner_project_id(&self) -> Uuid {
        self.owner_project_id
    }
}

impl Drop for AssetCatalogLease<'_> {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.lock);
    }
}

// ---------------------------------------------------------------------------
// asset_versions
// ---------------------------------------------------------------------------

pub struct AssetVersionRepository<'a> {
    conn: &'a Connection,
}

impl<'a> AssetVersionRepository<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AssetVersionRow> {
        let convert = |error: ArchiveStoreError| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
        };
        Ok(AssetVersionRow {
            owner_project_id: parse_uuid(&row.get::<_, String>(0)?, "owner_project_id").map_err(convert)?,
            owner_table: row.get(1)?,
            owner_row_id: parse_uuid(&row.get::<_, String>(2)?, "owner_row_id").map_err(convert)?,
            kind: AssetKind::parse(&row.get::<_, String>(3)?).map_err(convert)?,
            generation: parse_uuid(&row.get::<_, String>(4)?, "generation").map_err(convert)?,
            role: AssetRole::parse(&row.get::<_, String>(5)?).map_err(convert)?,
            storage_relative_path: row.get(6)?,
            bytes: row.get(7)?,
            sha256: row.get(8)?,
        })
    }

    const COLUMNS: &'static str = "owner_project_id, owner_table, owner_row_id, kind, generation, role, storage_relative_path, bytes, sha256";

    pub fn find(&self, key: &AssetKey) -> ArchiveStoreResult<Option<AssetVersionRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {} FROM asset_versions WHERE owner_table = ? AND owner_row_id = ? AND kind = ? AND generation = ?",
                    Self::COLUMNS
                ),
                params![key.owner_table, key.owner_row_id.to_string(), key.kind.as_str(), key.generation.to_string()],
                Self::row,
            )
            .optional()?)
    }

    pub fn current(&self, owner_table: &str, owner_row_id: Uuid, kind: AssetKind) -> ArchiveStoreResult<Option<AssetVersionRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {} FROM asset_versions WHERE owner_table = ? AND owner_row_id = ? AND kind = ? AND role = 'current'",
                    Self::COLUMNS
                ),
                params![owner_table, owner_row_id.to_string(), kind.as_str()],
                Self::row,
            )
            .optional()?)
    }

    pub fn list_for_owner(&self, owner_table: &str, owner_row_id: Uuid) -> ArchiveStoreResult<Vec<AssetVersionRow>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT {} FROM asset_versions WHERE owner_table = ? AND owner_row_id = ? ORDER BY rowid",
            Self::COLUMNS
        ))?;
        let rows = statement
            .query_map(params![owner_table, owner_row_id.to_string()], Self::row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn insert(&self, lease: &AssetCatalogLease<'_>, version: &AssetVersionRow) -> ArchiveStoreResult<()> {
        require_uuid(version.owner_project_id, "owner_project_id")?;
        require_uuid(version.owner_row_id, "owner_row_id")?;
        require_uuid(version.generation, "generation")?;
        require_digest(&version.sha256, "sha256")?;
        if version.kind.owner_table() != version.owner_table {
            return Err(validation(format!(
                "asset kind {} does not belong to {}",
                version.kind.as_str(),
                version.owner_table
            )));
        }
        if version.bytes < 0 {
            return Err(validation("asset byte length is negative"));
        }
        if self.find(&version.key())?.is_some() {
            return Err(validation("asset generation already exists; generations are never reused"));
        }
        if version.role == AssetRole::Current
            && self.current(&version.owner_table, version.owner_row_id, version.kind)?.is_some()
        {
            return Err(validation("the logical asset already has a current generation"));
        }
        lease.connection().execute(
            &format!("INSERT INTO asset_versions ({}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)", Self::COLUMNS),
            params![
                version.owner_project_id.to_string(),
                version.owner_table,
                version.owner_row_id.to_string(),
                version.kind.as_str(),
                version.generation.to_string(),
                version.role.as_str(),
                version.storage_relative_path,
                version.bytes,
                version.sha256,
            ],
        )?;
        Ok(())
    }

    /// Demote a current generation to historical. Generations never become
    /// current again and are never deleted here.
    pub fn retire(&self, lease: &AssetCatalogLease<'_>, key: &AssetKey) -> ArchiveStoreResult<()> {
        let changed = lease.connection().execute(
            "UPDATE asset_versions SET role = 'historical'
             WHERE owner_table = ? AND owner_row_id = ? AND kind = ? AND generation = ? AND role = 'current'",
            params![key.owner_table, key.owner_row_id.to_string(), key.kind.as_str(), key.generation.to_string()],
        )?;
        if changed != 1 {
            return Err(validation("no current generation to retire"));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// asset_owner_events
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventAction {
    Adopt,
    Attach,
    Replace,
    RemoveAsset,
    Delete,
    Share,
    Update,
    Transfer,
}

impl EventAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Adopt => "adopt",
            Self::Attach => "attach",
            Self::Replace => "replace",
            Self::RemoveAsset => "remove_asset",
            Self::Delete => "delete",
            Self::Share => "share",
            Self::Update => "update",
            Self::Transfer => "transfer",
        }
    }

    fn parse(value: &str) -> ArchiveStoreResult<Self> {
        Ok(match value {
            "adopt" => Self::Adopt,
            "attach" => Self::Attach,
            "replace" => Self::Replace,
            "remove_asset" => Self::RemoveAsset,
            "delete" => Self::Delete,
            "share" => Self::Share,
            "update" => Self::Update,
            "transfer" => Self::Transfer,
            other => return Err(integrity(format!("unknown event action {other:?}"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedCardLink {
    pub project_id: Uuid,
    pub character_card_id: Uuid,
}

/// Contract `project_witness`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProjectWitness {
    Direct {
        project_id: Uuid,
    },
    SharedCard {
        project_id: Uuid,
        link: SharedCardLink,
        before_present: bool,
        after_present: bool,
    },
}

impl ProjectWitness {
    pub fn project_id(&self) -> Uuid {
        match self {
            Self::Direct { project_id } | Self::SharedCard { project_id, .. } => *project_id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Before,
    After,
}

/// Exact draft-context key (contract `draft_source_contexts` identity).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftContextKey {
    pub client_id: String,
    pub project_id: Uuid,
    pub segment_id: Uuid,
    pub generation: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RetentionAnchor {
    OwnerEvent { event_id: Uuid, phase: Phase },
    Draft { client_id: String, project_id: Uuid, segment_id: Uuid, generation: i64 },
}

/// Contract `asset_retention_references` row, carried inline by the event
/// that anchors it (see the packet return: the physical relation count was
/// fixed at four, so the logical relation is projected from this column).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetentionReference {
    pub reference_id: Uuid,
    pub project_id: Uuid,
    pub asset: AssetKey,
    pub owner_event_id: Uuid,
    pub anchor: RetentionAnchor,
}

/// A captured owner row: every column of `SELECT *`, typed exactly.
/// INTEGER is a JSON integer, REAL a number, TEXT a string (strict UTF-8),
/// NULL null, BLOB `{"blob":"<hex>"}`. Embedded JSON columns stay strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerRow(pub serde_json::Map<String, serde_json::Value>);

impl OwnerRow {
    pub fn project_id(&self) -> ArchiveStoreResult<Uuid> {
        let value = self
            .0
            .get("project_id")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| integrity("owner row has no project_id"))?;
        parse_uuid(value, "owner row project_id")
    }

    pub fn id(&self) -> ArchiveStoreResult<Uuid> {
        let value = self
            .0
            .get("id")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| integrity("owner row has no id"))?;
        parse_uuid(value, "owner row id")
    }
}

fn read_owner_row(conn: &Connection, table: OwnerTable, id: Uuid) -> ArchiveStoreResult<Option<OwnerRow>> {
    let mut statement = conn.prepare(&format!("SELECT * FROM {} WHERE id = ?", table.as_str()))?;
    let names: Vec<String> = statement.column_names().into_iter().map(String::from).collect();
    let mut rows = statement.query([id.to_string()])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let mut map = serde_json::Map::new();
    for (index, name) in names.iter().enumerate() {
        let value = match row.get_ref(index)? {
            rusqlite::types::ValueRef::Null => serde_json::Value::Null,
            rusqlite::types::ValueRef::Integer(v) => serde_json::Value::from(v),
            rusqlite::types::ValueRef::Real(v) => serde_json::Number::from_f64(v)
                .map(serde_json::Value::Number)
                .ok_or_else(|| integrity(format!("{}.{name} is not a finite number", table.as_str())))?,
            rusqlite::types::ValueRef::Text(v) => serde_json::Value::String(
                String::from_utf8(v.to_vec())
                    .map_err(|_| integrity(format!("{}.{name} is not valid UTF-8", table.as_str())))?,
            ),
            rusqlite::types::ValueRef::Blob(v) => serde_json::json!({ "blob": hex::encode(v) }),
        };
        map.insert(name.clone(), value);
    }
    if rows.next()?.is_some() {
        return Err(integrity(format!("{} has duplicate rows for {id}", table.as_str())));
    }
    Ok(Some(OwnerRow(map)))
}

/// An owner row as it actually was when captured in this transaction. Only
/// [`AssetOwnerEventRepository::capture_owner_row`] constructs one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedOwnerRow {
    table: OwnerTable,
    id: Uuid,
    row: Option<OwnerRow>,
}

impl CapturedOwnerRow {
    pub fn row(&self) -> Option<&OwnerRow> {
        self.row.as_ref()
    }

    pub fn exists(&self) -> bool {
        self.row.is_some()
    }
}

/// A `project_character_cards` membership as actually observed. Only
/// [`AssetOwnerEventRepository::capture_membership`] constructs one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapturedMembership {
    project_id: Uuid,
    card_id: Uuid,
    present: bool,
}

impl CapturedMembership {
    pub fn present(&self) -> bool {
        self.present
    }
}

/// One `asset_owner_events` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetOwnerEventRow {
    pub event_id: Uuid,
    pub project_id: Uuid,
    pub owner_table: OwnerTable,
    pub owner_row_id: Uuid,
    pub sequence: i64,
    pub previous_event_id: Option<Uuid>,
    pub action: EventAction,
    pub before_row: Option<OwnerRow>,
    pub after_row: Option<OwnerRow>,
    pub before_asset: Option<AssetKey>,
    pub after_asset: Option<AssetKey>,
    pub project_witness: ProjectWitness,
    pub retained_draft_keys: Vec<DraftContextKey>,
    pub retention_references: Vec<RetentionReference>,
    pub recorded_at: String,
    pub evidence_origin: EvidenceOrigin,
    pub evidence: Vec<EvidenceReference>,
}

/// What a producer hands to [`AssetOwnerEventRepository::append`]. The
/// sequence and predecessor are computed from the chain under the lease.
pub struct NewOwnerEvent {
    pub project_id: Uuid,
    pub owner_table: OwnerTable,
    pub owner_row_id: Uuid,
    pub action: EventAction,
    /// `None` means actual nonexistence before (adopt only).
    pub before: Option<CapturedOwnerRow>,
    /// `None` means actual nonexistence after (delete only).
    pub after: Option<CapturedOwnerRow>,
    pub before_asset: Option<AssetKey>,
    pub after_asset: Option<AssetKey>,
    pub witness: ProjectWitness,
    /// Required with a shared-card witness: the membership as captured
    /// before the producer's own change.
    pub membership_before: Option<CapturedMembership>,
    pub retained_draft_keys: Vec<DraftContextKey>,
    pub evidence_origin: EvidenceOrigin,
    pub evidence: Vec<EvidenceReference>,
}

pub struct AssetOwnerEventRepository<'a> {
    conn: &'a Connection,
}

impl<'a> AssetOwnerEventRepository<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    const COLUMNS: &'static str = "event_id, project_id, owner_table, owner_row_id, sequence, previous_event_id, action, before_row, after_row, before_asset, after_asset, project_witness, retained_draft_keys, retention_references, recorded_at, evidence_origin, evidence";

    fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AssetOwnerEventRow> {
        fn convert<E: std::error::Error + Send + Sync + 'static>(error: E) -> rusqlite::Error {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
        }
        fn json<T: for<'de> Deserialize<'de>>(text: Option<String>) -> rusqlite::Result<Option<T>> {
            text.map(|t| serde_json::from_str(&t).map_err(convert)).transpose()
        }
        Ok(AssetOwnerEventRow {
            event_id: parse_uuid(&row.get::<_, String>(0)?, "event_id").map_err(convert)?,
            project_id: parse_uuid(&row.get::<_, String>(1)?, "project_id").map_err(convert)?,
            owner_table: OwnerTable::parse(&row.get::<_, String>(2)?).map_err(convert)?,
            owner_row_id: parse_uuid(&row.get::<_, String>(3)?, "owner_row_id").map_err(convert)?,
            sequence: row.get(4)?,
            previous_event_id: row
                .get::<_, Option<String>>(5)?
                .map(|v| parse_uuid(&v, "previous_event_id"))
                .transpose()
                .map_err(convert)?,
            action: EventAction::parse(&row.get::<_, String>(6)?).map_err(convert)?,
            before_row: json(row.get(7)?)?,
            after_row: json(row.get(8)?)?,
            before_asset: json(row.get(9)?)?,
            after_asset: json(row.get(10)?)?,
            project_witness: serde_json::from_str(&row.get::<_, String>(11)?).map_err(convert)?,
            retained_draft_keys: serde_json::from_str(&row.get::<_, String>(12)?).map_err(convert)?,
            retention_references: serde_json::from_str(&row.get::<_, String>(13)?).map_err(convert)?,
            recorded_at: row.get(14)?,
            evidence_origin: EvidenceOrigin::parse(&row.get::<_, String>(15)?).map_err(convert)?,
            evidence: serde_json::from_str(&row.get::<_, String>(16)?).map_err(convert)?,
        })
    }

    pub fn find(&self, event_id: Uuid) -> ArchiveStoreResult<Option<AssetOwnerEventRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {} FROM asset_owner_events WHERE event_id = ?", Self::COLUMNS),
                [event_id.to_string()],
                Self::row,
            )
            .optional()?)
    }

    /// The latest event of one project/owner chain.
    pub fn latest(&self, project_id: Uuid, owner_table: OwnerTable, owner_row_id: Uuid) -> ArchiveStoreResult<Option<AssetOwnerEventRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {} FROM asset_owner_events WHERE project_id = ? AND owner_table = ? AND owner_row_id = ?
                     ORDER BY sequence DESC LIMIT 1",
                    Self::COLUMNS
                ),
                params![project_id.to_string(), owner_table.as_str(), owner_row_id.to_string()],
                Self::row,
            )
            .optional()?)
    }

    /// The whole chain in sequence order.
    pub fn chain(&self, project_id: Uuid, owner_table: OwnerTable, owner_row_id: Uuid) -> ArchiveStoreResult<Vec<AssetOwnerEventRow>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT {} FROM asset_owner_events WHERE project_id = ? AND owner_table = ? AND owner_row_id = ?
             ORDER BY sequence",
            Self::COLUMNS
        ))?;
        let rows = statement
            .query_map(params![project_id.to_string(), owner_table.as_str(), owner_row_id.to_string()], Self::row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Projects with a live link to `card_id`, in id order.
    pub fn linked_projects(&self, card_id: Uuid) -> ArchiveStoreResult<Vec<Uuid>> {
        let mut statement = self
            .conn
            .prepare("SELECT project_id FROM project_character_cards WHERE character_card_id = ? ORDER BY project_id")?;
        let rows = statement
            .query_map([card_id.to_string()], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        rows.iter().map(|id| parse_uuid(id, "linked project_id")).collect()
    }

    pub fn capture_owner_row(&self, table: OwnerTable, id: Uuid) -> ArchiveStoreResult<CapturedOwnerRow> {
        require_uuid(id, "owner_row_id")?;
        Ok(CapturedOwnerRow { table, id, row: read_owner_row(self.conn, table, id)? })
    }

    /// The owner row as the chain last recorded it: the `before` of an
    /// `update` that reconciles an edit made outside the producers.
    pub fn chain_state_of(&self, event: &AssetOwnerEventRow) -> ArchiveStoreResult<CapturedOwnerRow> {
        let Some(row) = &event.after_row else {
            return Err(validation("the chain's latest event records no after state"));
        };
        Ok(CapturedOwnerRow { table: event.owner_table, id: event.owner_row_id, row: Some(row.clone()) })
    }

    pub fn capture_membership(&self, project_id: Uuid, card_id: Uuid) -> ArchiveStoreResult<CapturedMembership> {
        let present: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM project_character_cards WHERE project_id = ? AND character_card_id = ?)",
            params![project_id.to_string(), card_id.to_string()],
            |row| row.get(0),
        )?;
        Ok(CapturedMembership { project_id, card_id, present })
    }

    /// Append one event to its chain. Every rule of the contract's
    /// "Ordinary historical source/avatar retention" section that can be
    /// checked from rows in this transaction is checked here; a failure
    /// writes nothing.
    pub fn append(&self, lease: &AssetCatalogLease<'_>, event: NewOwnerEvent) -> ArchiveStoreResult<AssetOwnerEventRow> {
        require_uuid(event.project_id, "project_id")?;
        require_uuid(event.owner_row_id, "owner_row_id")?;
        validate_evidence(event.evidence_origin, &event.evidence)?;
        let conn = lease.connection();
        let table = event.owner_table;

        // Captured rows must be captures of this owner.
        for (label, captured) in [("before", &event.before), ("after", &event.after)] {
            if let Some(captured) = captured {
                if captured.table != table || captured.id != event.owner_row_id {
                    return Err(witness(format!("{label} row was captured for a different owner")));
                }
            }
        }
        let before_row = event.before.as_ref().and_then(|c| c.row.clone());
        let after_row = event.after.as_ref().and_then(|c| c.row.clone());
        if event.before.as_ref().is_some_and(|c| c.row.is_none()) {
            return Err(witness("before row was captured as nonexistent; pass None for actual nonexistence"));
        }
        if event.after.as_ref().is_some_and(|c| c.row.is_none()) {
            return Err(witness("after row was captured as nonexistent; pass None for actual nonexistence"));
        }
        if before_row.is_none() && after_row.is_none() {
            return Err(validation("an event needs a before or an after row"));
        }
        // The after row must be the live row now; a deleted owner must be gone.
        let live = read_owner_row(conn, table, event.owner_row_id)?;
        match (&after_row, &live) {
            (Some(after), Some(live)) if after == live => {}
            (Some(_), Some(_)) => return Err(witness("captured after row no longer matches the live row")),
            (Some(_), None) => return Err(witness("captured after row names an owner that no longer exists")),
            (None, Some(_)) => return Err(witness("after row is nonexistent but the owner is live")),
            (None, None) => {}
        }
        for (label, row) in [("before", &before_row), ("after", &after_row)] {
            if let Some(row) = row {
                if row.id()? != event.owner_row_id {
                    return Err(witness(format!("{label} row id disagrees with the owner")));
                }
            }
        }
        // Asset keys must name this owner and exist in the catalog.
        let versions = AssetVersionRepository::new(conn);
        for (label, key) in [("before", &event.before_asset), ("after", &event.after_asset)] {
            if let Some(key) = key {
                if key.owner_table != table.as_str() || key.owner_row_id != event.owner_row_id || key.kind != table.asset_kind() {
                    return Err(validation(format!("{label} asset key names a different owner")));
                }
                if versions.find(key)?.is_none() {
                    return Err(validation(format!("{label} asset key names no catalog version")));
                }
            }
        }

        // Chain position.
        let latest = self.latest(event.project_id, table, event.owner_row_id)?;
        let (sequence, previous_event_id) = match &latest {
            Some(latest) => (latest.sequence + 1, Some(latest.event_id)),
            None => (0, None),
        };
        if let Some(latest) = &latest {
            if latest.action == EventAction::Delete {
                return Err(validation("the owner chain ended with a delete event"));
            }
        }

        // Action rules.
        let same_asset = event.before_asset == event.after_asset;
        match event.action {
            EventAction::Adopt => {
                if sequence != 0 {
                    return Err(validation("adopt may only open a chain"));
                }
                if before_row.is_some() || event.before_asset.is_some() {
                    return Err(validation("adopt records no predecessor state"));
                }
                if after_row.is_none() {
                    return Err(validation("adopt needs the live owner row"));
                }
            }
            EventAction::Attach => {
                if before_row.is_none() || after_row.is_none() || event.before_asset.is_some() || event.after_asset.is_none() {
                    return Err(validation("attach needs both owner rows, no before asset and an after asset"));
                }
            }
            EventAction::Replace => {
                if before_row.is_none() || after_row.is_none() || event.before_asset.is_none() || event.after_asset.is_none() || same_asset {
                    return Err(validation("replace needs both owner rows and two distinct generations"));
                }
            }
            EventAction::RemoveAsset => {
                if before_row.is_none() || after_row.is_none() || event.before_asset.is_none() || event.after_asset.is_some() {
                    return Err(validation("remove_asset needs both owner rows, a before asset and no after asset"));
                }
            }
            EventAction::Delete => {
                if before_row.is_none() || after_row.is_some() || event.after_asset.is_some() {
                    return Err(validation("delete needs the before row and nothing after"));
                }
            }
            EventAction::Share | EventAction::Update | EventAction::Transfer => {
                if before_row.is_none() || after_row.is_none() || !same_asset {
                    return Err(validation(format!(
                        "{} keeps the asset identity and needs both owner rows",
                        event.action.as_str()
                    )));
                }
            }
        }
        if let (Some(before), Some(after)) = (&before_row, &after_row) {
            let changed_project = before.project_id()? != after.project_id()?;
            if changed_project != (event.action == EventAction::Transfer) {
                return Err(validation("only transfer may change the owner's project_id"));
            }
            if event.action == EventAction::Share && before != after {
                return Err(validation("share records the membership change, not an owner edit"));
            }
        }

        // Witness rules.
        let witnessed_project = event.witness.project_id();
        if witnessed_project != event.project_id {
            return Err(witness("witness project differs from the event's project"));
        }
        match &event.witness {
            ProjectWitness::Direct { project_id } => {
                let expected = match (&after_row, &before_row) {
                    (Some(after), _) => after.project_id()?,
                    (None, Some(before)) => before.project_id()?,
                    (None, None) => unreachable!("checked above"),
                };
                if *project_id != expected {
                    return Err(witness(format!(
                        "direct witness names {project_id} but the owner row belongs to {expected}"
                    )));
                }
                if event.membership_before.is_some() {
                    return Err(witness("a direct witness carries no membership capture"));
                }
            }
            ProjectWitness::SharedCard { project_id, link, before_present, after_present } => {
                if table != OwnerTable::CharacterCards {
                    return Err(witness("a shared-card witness is invalid for project files"));
                }
                if link.project_id != *project_id || link.character_card_id != event.owner_row_id {
                    return Err(witness("shared-card link does not name this project and card"));
                }
                if !*before_present && !*after_present {
                    return Err(witness("a shared-card witness needs at least one present state"));
                }
                let Some(captured) = event.membership_before else {
                    return Err(witness("a shared-card witness requires the captured before membership"));
                };
                if captured.project_id != *project_id || captured.card_id != event.owner_row_id {
                    return Err(witness("membership was captured for a different project or card"));
                }
                if captured.present != *before_present {
                    return Err(witness(format!(
                        "witness claims before_present={before_present} but the captured membership says {}",
                        captured.present
                    )));
                }
                let live_present = self.capture_membership(*project_id, event.owner_row_id)?.present;
                if live_present != *after_present {
                    return Err(witness(format!(
                        "witness claims after_present={after_present} but the live membership says {live_present}"
                    )));
                }
                // The owning project witnesses directly, never as a share.
                if let Some(after) = &after_row {
                    if after.project_id()? == *project_id && event.action != EventAction::Delete {
                        return Err(witness("the owning project cannot carry a shared-card witness"));
                    }
                }
                match event.action {
                    EventAction::Share => {
                        if before_present == after_present {
                            return Err(validation("share needs a membership change"));
                        }
                        if *after_present {
                            // A grant after sequence 0 must follow a revocation.
                            if let Some(latest) = &latest {
                                let revoked = latest.action == EventAction::Share
                                    && matches!(latest.project_witness, ProjectWitness::SharedCard { after_present: false, .. });
                                if !revoked {
                                    return Err(validation(
                                        "a share grant may only follow the chain's revocation",
                                    ));
                                }
                            }
                        } else if sequence == 0 {
                            return Err(validation("a revocation cannot open a chain; adopt the pre-existing link first"));
                        }
                    }
                    EventAction::Transfer => {
                        return Err(witness("transfer requires a direct witness on the new owner"));
                    }
                    _ => {
                        if !*before_present {
                            return Err(witness("a non-share event on a shared chain needs the link present before"));
                        }
                    }
                }
            }
        }
        if event.action == EventAction::Transfer && !matches!(event.witness, ProjectWitness::Direct { .. }) {
            return Err(witness("transfer requires a direct witness"));
        }
        // A revoked chain accepts nothing but its re-grant.
        if let Some(latest) = &latest {
            let revoked = latest.action == EventAction::Share
                && matches!(latest.project_witness, ProjectWitness::SharedCard { after_present: false, .. });
            let regrant = event.action == EventAction::Share
                && matches!(event.witness, ProjectWitness::SharedCard { after_present: true, .. });
            if revoked && !regrant {
                return Err(validation("no state is captured for a revoked project until it is re-granted"));
            }
            // Consecutive states agree exactly, except across the revocation
            // gap, where the re-grant records the state as it is now.
            if !regrant {
                if latest.after_row != before_row {
                    return Err(validation("before row disagrees with the chain's latest after row"));
                }
                if latest.after_asset != event.before_asset {
                    return Err(validation("before asset disagrees with the chain's latest after asset"));
                }
            }
        }

        // Retention references: one per non-NULL asset phase.
        let event_id = Uuid::new_v4();
        let mut references = Vec::new();
        for (phase, key) in [(Phase::Before, &event.before_asset), (Phase::After, &event.after_asset)] {
            if let Some(key) = key {
                references.push(RetentionReference {
                    reference_id: Uuid::new_v4(),
                    project_id: event.project_id,
                    asset: key.clone(),
                    owner_event_id: event_id,
                    anchor: RetentionAnchor::OwnerEvent { event_id, phase },
                });
            }
        }
        let mut draft_keys = event.retained_draft_keys.clone();
        let before_dedup = draft_keys.len();
        draft_keys.sort_by(|a, b| {
            (&a.client_id, a.project_id, a.segment_id, a.generation)
                .cmp(&(&b.client_id, b.project_id, b.segment_id, b.generation))
        });
        draft_keys.dedup();
        if draft_keys.len() != before_dedup {
            return Err(validation("duplicate retained draft key"));
        }

        let row = AssetOwnerEventRow {
            event_id,
            project_id: event.project_id,
            owner_table: table,
            owner_row_id: event.owner_row_id,
            sequence,
            previous_event_id,
            action: event.action,
            before_row,
            after_row,
            before_asset: event.before_asset,
            after_asset: event.after_asset,
            project_witness: event.witness,
            retained_draft_keys: event.retained_draft_keys,
            retention_references: references,
            recorded_at: now_rfc3339(),
            evidence_origin: event.evidence_origin,
            evidence: event.evidence,
        };
        conn.execute(
            &format!(
                "INSERT INTO asset_owner_events ({}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                Self::COLUMNS
            ),
            params![
                row.event_id.to_string(),
                row.project_id.to_string(),
                row.owner_table.as_str(),
                row.owner_row_id.to_string(),
                row.sequence,
                row.previous_event_id.map(|id| id.to_string()),
                row.action.as_str(),
                row.before_row.as_ref().map(serde_json::to_string).transpose()?,
                row.after_row.as_ref().map(serde_json::to_string).transpose()?,
                row.before_asset.as_ref().map(serde_json::to_string).transpose()?,
                row.after_asset.as_ref().map(serde_json::to_string).transpose()?,
                serde_json::to_string(&row.project_witness)?,
                serde_json::to_string(&row.retained_draft_keys)?,
                serde_json::to_string(&row.retention_references)?,
                row.recorded_at,
                row.evidence_origin.as_str(),
                serde_json::to_string(&row.evidence)?,
            ],
        )?;
        Ok(row)
    }
}

// ---------------------------------------------------------------------------
// preserved_documents
// ---------------------------------------------------------------------------

pub struct PreservedDocumentRepository<'a> {
    conn: &'a Connection,
}

impl<'a> PreservedDocumentRepository<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    const COLUMNS: &'static str = "record_id, file_id, project_id, role, format_profile, document_epoch_kind, document_epoch_value, original_generation, artifact_relative_path, original_bytes, original_sha256, unit_manifest_sha256, source_binding_manifest";

    fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PreservedDocumentRow> {
        let convert = |error: ArchiveStoreError| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
        };
        Ok(PreservedDocumentRow {
            record_id: parse_uuid(&row.get::<_, String>(0)?, "record_id").map_err(convert)?,
            file_id: parse_uuid(&row.get::<_, String>(1)?, "file_id").map_err(convert)?,
            project_id: parse_uuid(&row.get::<_, String>(2)?, "project_id").map_err(convert)?,
            role: AssetRole::parse(&row.get::<_, String>(3)?).map_err(convert)?,
            format_profile: row.get(4)?,
            document_epoch: DocumentEpoch::from_storage(&row.get::<_, String>(5)?, &row.get::<_, String>(6)?)
                .map_err(convert)?,
            original_generation: parse_uuid(&row.get::<_, String>(7)?, "original_generation").map_err(convert)?,
            artifact_relative_path: row.get(8)?,
            original_bytes: row.get(9)?,
            original_sha256: row.get(10)?,
            unit_manifest_sha256: row.get(11)?,
            source_binding_manifest: row.get(12)?,
        })
    }

    pub fn find(&self, record_id: Uuid) -> ArchiveStoreResult<Option<PreservedDocumentRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {} FROM preserved_documents WHERE record_id = ?", Self::COLUMNS),
                [record_id.to_string()],
                Self::row,
            )
            .optional()?)
    }

    pub fn current_for_file(&self, file_id: Uuid) -> ArchiveStoreResult<Option<PreservedDocumentRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {} FROM preserved_documents WHERE file_id = ? AND role = 'current'", Self::COLUMNS),
                [file_id.to_string()],
                Self::row,
            )
            .optional()?)
    }

    pub fn find_epoch(&self, file_id: Uuid, epoch: &DocumentEpoch) -> ArchiveStoreResult<Option<PreservedDocumentRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {} FROM preserved_documents WHERE file_id = ? AND document_epoch_kind = ? AND document_epoch_value = ?",
                    Self::COLUMNS
                ),
                params![file_id.to_string(), epoch.kind(), epoch.storage_value()],
                Self::row,
            )
            .optional()?)
    }

    pub fn list_for_file(&self, file_id: Uuid) -> ArchiveStoreResult<Vec<PreservedDocumentRow>> {
        let mut statement = self
            .conn
            .prepare(&format!("SELECT {} FROM preserved_documents WHERE file_id = ? ORDER BY rowid", Self::COLUMNS))?;
        let rows = statement
            .query_map([file_id.to_string()], Self::row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Whether `project_id` positively owns `file_id` for retention: a live
    /// `project_files` row, or an already retained preserved record.
    pub fn project_owns_file(&self, project_id: Uuid, file_id: Uuid) -> ArchiveStoreResult<bool> {
        let live: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM project_files WHERE id = ? AND project_id = ?)",
            params![file_id.to_string(), project_id.to_string()],
            |row| row.get(0),
        )?;
        if live {
            return Ok(true);
        }
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM preserved_documents WHERE file_id = ? AND project_id = ?)",
            params![file_id.to_string(), project_id.to_string()],
            |row| row.get(0),
        )?)
    }

    /// Demote a file's current epoch to historical.
    ///
    /// The one writer of that transition. A file may hold at most one current
    /// epoch, so registering a replacement means the previous one has to be
    /// retired first; doing it by hand elsewhere is how two currents, or a
    /// silently overwritten manifest, get created.
    pub fn retire_current(
        &self,
        lease: &AssetCatalogLease<'_>,
        file_id: Uuid,
        project_id: Uuid,
    ) -> ArchiveStoreResult<Option<PreservedDocumentRow>> {
        require_uuid(file_id, "file_id")?;
        require_uuid(project_id, "project_id")?;
        if project_id != lease.owner_project_id() {
            return Err(validation("the lease is held for a different project"));
        }
        let Some(current) = self.current_for_file(file_id)? else {
            return Ok(None);
        };
        if current.project_id != project_id {
            return Err(validation("the current epoch belongs to another project"));
        }
        lease.connection().execute(
            "UPDATE preserved_documents SET role = 'historical' WHERE record_id = ?",
            [current.record_id.to_string()],
        )?;
        Ok(Some(PreservedDocumentRow { role: AssetRole::Historical, ..current }))
    }

    pub fn insert(&self, lease: &AssetCatalogLease<'_>, record: &PreservedDocumentRow) -> ArchiveStoreResult<()> {
        require_uuid(record.record_id, "record_id")?;
        require_uuid(record.file_id, "file_id")?;
        require_uuid(record.project_id, "project_id")?;
        require_uuid(record.original_generation, "original_generation")?;
        require_digest(&record.original_sha256, "original_sha256")?;
        require_digest(&record.unit_manifest_sha256, "unit_manifest_sha256")?;
        if record.project_id != lease.owner_project_id() {
            return Err(validation("the lease is held for a different project"));
        }
        if record.original_bytes < 0 {
            return Err(validation("original byte length is negative"));
        }
        if self.find_epoch(record.file_id, &record.document_epoch)?.is_some() {
            return Err(validation("this document epoch is already retained for the file"));
        }
        if record.role == AssetRole::Current && self.current_for_file(record.file_id)?.is_some() {
            return Err(validation("the file already has a current epoch"));
        }
        lease.connection().execute(
            &format!(
                "INSERT INTO preserved_documents ({}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                Self::COLUMNS
            ),
            params![
                record.record_id.to_string(),
                record.file_id.to_string(),
                record.project_id.to_string(),
                record.role.as_str(),
                record.format_profile,
                record.document_epoch.kind(),
                record.document_epoch.storage_value(),
                record.original_generation.to_string(),
                record.artifact_relative_path,
                record.original_bytes,
                record.original_sha256,
                record.unit_manifest_sha256,
                record.source_binding_manifest,
            ],
        )?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// operation_project_provenance
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProvenanceClassification {
    Project { project_id: Uuid },
    WorkspaceUnscoped,
    /// The operation belonged to `project_id`, which has since been deleted;
    /// recorded by `delete_project` before the cascade (contract M1, root
    /// ruling 2026-09-09). Its bytes are retained; its dispatch row is not.
    ProjectDeleted { project_id: Uuid },
}

impl ProvenanceClassification {
    pub fn project_id(&self) -> Option<Uuid> {
        match self {
            Self::Project { project_id } | Self::ProjectDeleted { project_id } => Some(*project_id),
            Self::WorkspaceUnscoped => None,
        }
    }
}

/// One reference of a preserved `document_context`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreservedReference {
    pub project_id: Uuid,
    pub file_id: Uuid,
    pub preserved_record_id: Uuid,
    pub document_epoch: DocumentEpoch,
    pub original_generation: Uuid,
    pub original_sha256: String,
    pub unit_manifest_sha256: String,
    pub phase: Phase,
    pub segment_ids: Vec<Uuid>,
}

/// Contract `document_context`: exactly one of four variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentContext {
    Plain,
    LegacyUnbound,
    PreservedPending { references: Vec<PreservedReference> },
    Preserved { outcome_sha256: String, changes_sha256: String, references: Vec<PreservedReference> },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DocumentContextWire {
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    changes_sha256: Option<String>,
    references: Vec<PreservedReference>,
}

impl DocumentContext {
    fn validate(&self) -> ArchiveStoreResult<()> {
        let references = match self {
            Self::Plain | Self::LegacyUnbound => return Ok(()),
            Self::PreservedPending { references } => references,
            Self::Preserved { outcome_sha256, changes_sha256, references } => {
                require_digest(outcome_sha256, "outcome_sha256")?;
                require_digest(changes_sha256, "changes_sha256")?;
                references
            }
        };
        if references.is_empty() {
            return Err(validation("a preserved document context needs at least one reference"));
        }
        let mut seen = std::collections::HashSet::new();
        for reference in references {
            require_uuid(reference.project_id, "reference project_id")?;
            require_uuid(reference.file_id, "reference file_id")?;
            require_uuid(reference.preserved_record_id, "reference preserved_record_id")?;
            require_uuid(reference.original_generation, "reference original_generation")?;
            require_digest(&reference.original_sha256, "reference original_sha256")?;
            require_digest(&reference.unit_manifest_sha256, "reference unit_manifest_sha256")?;
            let mut segments = reference.segment_ids.clone();
            segments.sort();
            segments.dedup();
            if segments.len() != reference.segment_ids.len() {
                return Err(validation("duplicate segment id in a preserved reference"));
            }
            let tuple = (
                reference.project_id,
                reference.file_id,
                reference.preserved_record_id,
                reference.document_epoch.kind().to_string(),
                reference.document_epoch.storage_value(),
                reference.original_generation,
                reference.phase,
            );
            if !seen.insert(tuple) {
                return Err(validation("duplicate preserved reference"));
            }
        }
        Ok(())
    }

    pub fn to_json(&self) -> ArchiveStoreResult<String> {
        let wire = match self {
            Self::Plain => DocumentContextWire { kind: "plain".into(), outcome_sha256: None, changes_sha256: None, references: vec![] },
            Self::LegacyUnbound => DocumentContextWire { kind: "legacy_unbound".into(), outcome_sha256: None, changes_sha256: None, references: vec![] },
            Self::PreservedPending { references } => DocumentContextWire {
                kind: "preserved_pending".into(),
                outcome_sha256: None,
                changes_sha256: None,
                references: references.clone(),
            },
            Self::Preserved { outcome_sha256, changes_sha256, references } => DocumentContextWire {
                kind: "preserved".into(),
                outcome_sha256: Some(outcome_sha256.clone()),
                changes_sha256: Some(changes_sha256.clone()),
                references: references.clone(),
            },
        };
        Ok(serde_json::to_string(&wire)?)
    }

    pub fn from_json(text: &str) -> ArchiveStoreResult<Self> {
        let wire: DocumentContextWire = serde_json::from_str(text)?;
        let context = match (wire.kind.as_str(), wire.outcome_sha256, wire.changes_sha256) {
            ("plain", None, None) if wire.references.is_empty() => Self::Plain,
            ("legacy_unbound", None, None) if wire.references.is_empty() => Self::LegacyUnbound,
            ("preserved_pending", None, None) => Self::PreservedPending { references: wire.references },
            ("preserved", Some(outcome_sha256), Some(changes_sha256)) => {
                Self::Preserved { outcome_sha256, changes_sha256, references: wire.references }
            }
            (kind, _, _) => return Err(integrity(format!("malformed document context of kind {kind:?}"))),
        };
        context.validate()?;
        Ok(context)
    }
}

/// One `operation_project_provenance` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvenanceDecisionRow {
    pub decision_id: Uuid,
    pub operation_id: Uuid,
    pub decision_sequence: i64,
    pub supersedes_decision_id: Option<Uuid>,
    pub classification: ProvenanceClassification,
    pub kind: String,
    pub request_schema: i64,
    pub actor_id: String,
    pub request_sha256: String,
    pub document_context: DocumentContext,
    pub evidence_origin: EvidenceOrigin,
    pub evidence_references: Vec<EvidenceReference>,
    pub decided_by: String,
    pub decided_at: String,
}

impl ProvenanceDecisionRow {
    pub fn document_context_json(&self) -> String {
        self.document_context.to_json().expect("a validated context serializes")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProvenanceDecision {
    pub operation_id: Uuid,
    pub classification: ProvenanceClassification,
    pub kind: String,
    pub request_schema: i64,
    pub actor_id: String,
    pub request_sha256: String,
    pub document_context: DocumentContext,
    pub evidence_origin: EvidenceOrigin,
    pub evidence_references: Vec<EvidenceReference>,
    pub decided_by: String,
}

pub struct OperationProvenanceRepository<'a> {
    conn: &'a Connection,
}

impl<'a> OperationProvenanceRepository<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    const COLUMNS: &'static str = "decision_id, operation_id, decision_sequence, supersedes_decision_id, classification, kind, request_schema, actor_id, request_sha256, document_context, evidence_origin, evidence_references, decided_by, decided_at";

    fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProvenanceDecisionRow> {
        fn convert<E: std::error::Error + Send + Sync + 'static>(error: E) -> rusqlite::Error {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
        }
        Ok(ProvenanceDecisionRow {
            decision_id: parse_uuid(&row.get::<_, String>(0)?, "decision_id").map_err(convert)?,
            operation_id: parse_uuid(&row.get::<_, String>(1)?, "operation_id").map_err(convert)?,
            decision_sequence: row.get(2)?,
            supersedes_decision_id: row
                .get::<_, Option<String>>(3)?
                .map(|v| parse_uuid(&v, "supersedes_decision_id"))
                .transpose()
                .map_err(convert)?,
            classification: serde_json::from_str(&row.get::<_, String>(4)?).map_err(convert)?,
            kind: row.get(5)?,
            request_schema: row.get(6)?,
            actor_id: row.get(7)?,
            request_sha256: row.get(8)?,
            document_context: DocumentContext::from_json(&row.get::<_, String>(9)?).map_err(convert)?,
            evidence_origin: EvidenceOrigin::parse(&row.get::<_, String>(10)?).map_err(convert)?,
            evidence_references: serde_json::from_str(&row.get::<_, String>(11)?).map_err(convert)?,
            decided_by: row.get(12)?,
            decided_at: row.get(13)?,
        })
    }

    pub fn latest(&self, operation_id: Uuid) -> ArchiveStoreResult<Option<ProvenanceDecisionRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {} FROM operation_project_provenance WHERE operation_id = ? ORDER BY decision_sequence DESC LIMIT 1",
                    Self::COLUMNS
                ),
                [operation_id.to_string()],
                Self::row,
            )
            .optional()?)
    }

    /// The complete decision trail in sequence order.
    pub fn trail(&self, operation_id: Uuid) -> ArchiveStoreResult<Vec<ProvenanceDecisionRow>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT {} FROM operation_project_provenance WHERE operation_id = ? ORDER BY decision_sequence",
            Self::COLUMNS
        ))?;
        let rows = statement
            .query_map([operation_id.to_string()], Self::row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Append a decision. Sequence and supersession come from the trail; the
    /// operation's identity fields must agree with every earlier decision and
    /// with the live `operations` row when one exists.
    pub fn append(&self, decision: NewProvenanceDecision) -> ArchiveStoreResult<ProvenanceDecisionRow> {
        if self.conn.is_autocommit() {
            return Err(validation("a provenance decision must be appended inside a transaction"));
        }
        require_uuid(decision.operation_id, "operation_id")?;
        require_digest(&decision.request_sha256, "request_sha256")?;
        if decision.kind.is_empty() || decision.actor_id.is_empty() || decision.decided_by.is_empty() {
            return Err(validation("kind, actor_id and decided_by are required"));
        }
        if decision.request_schema <= 0 {
            return Err(validation("request_schema must be positive"));
        }
        if let Some(project_id) = decision.classification.project_id() {
            require_uuid(project_id, "classification project_id")?;
        }
        decision.document_context.validate()?;
        validate_evidence(decision.evidence_origin, &decision.evidence_references)?;

        // The live operation row, when present, is the authority on identity.
        let live: Option<(String, String, i64, String)> = self
            .conn
            .query_row(
                "SELECT kind, actor_id, request_schema, request_sha256 FROM operations WHERE id = ?",
                [decision.operation_id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        if let Some((kind, actor, schema, sha)) = live {
            if kind != decision.kind || actor != decision.actor_id || schema != decision.request_schema || sha != decision.request_sha256 {
                return Err(validation("decision identity fields disagree with the operations row"));
            }
        }
        let latest = self.latest(decision.operation_id)?;
        let (sequence, supersedes) = match &latest {
            Some(latest) => {
                if latest.kind != decision.kind
                    || latest.actor_id != decision.actor_id
                    || latest.request_schema != decision.request_schema
                    || latest.request_sha256 != decision.request_sha256
                {
                    return Err(validation("decision identity fields disagree with the operation's trail"));
                }
                // Service-generated scope is immutable. The one transition a
                // service may record is a project's deletion, which keeps
                // the project identity and only marks it gone.
                let deletion_of_same_project = matches!(
                    (&latest.classification, &decision.classification),
                    (
                        ProvenanceClassification::Project { project_id: before },
                        ProvenanceClassification::ProjectDeleted { project_id: after },
                    ) if before == after
                );
                if latest.evidence_origin == EvidenceOrigin::Service
                    && latest.classification != decision.classification
                    && !deletion_of_same_project
                {
                    return Err(validation(
                        "service-generated scope is immutable; a contradicting witness requires explicit corruption repair",
                    ));
                }
                (latest.decision_sequence + 1, Some(latest.decision_id))
            }
            None => (0, None),
        };
        let row = ProvenanceDecisionRow {
            decision_id: Uuid::new_v4(),
            operation_id: decision.operation_id,
            decision_sequence: sequence,
            supersedes_decision_id: supersedes,
            classification: decision.classification,
            kind: decision.kind,
            request_schema: decision.request_schema,
            actor_id: decision.actor_id,
            request_sha256: decision.request_sha256,
            document_context: decision.document_context,
            evidence_origin: decision.evidence_origin,
            evidence_references: decision.evidence_references,
            decided_by: decision.decided_by,
            decided_at: now_rfc3339(),
        };
        self.conn.execute(
            &format!(
                "INSERT INTO operation_project_provenance ({}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                Self::COLUMNS
            ),
            params![
                row.decision_id.to_string(),
                row.operation_id.to_string(),
                row.decision_sequence,
                row.supersedes_decision_id.map(|id| id.to_string()),
                serde_json::to_string(&row.classification)?,
                row.kind,
                row.request_schema,
                row.actor_id,
                row.request_sha256,
                row.document_context.to_json()?,
                row.evidence_origin.as_str(),
                serde_json::to_string(&row.evidence_references)?,
                row.decided_by,
                row.decided_at,
            ],
        )?;
        Ok(row)
    }
}

// ---------------------------------------------------------------------------
// draft_source_contexts (L14-06)
// ---------------------------------------------------------------------------

/// Contract `binding`: exactly one of three kinds. `plain` names the file's
/// positively owned ordinary source generation; `preserved` names exactly
/// this project/file/epoch with `phase:"before"` and exactly `[segment_id]`;
/// `legacy_unbound` carries the verified adoption evidence, never empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DraftBinding {
    Plain { source: AssetKey },
    Preserved { reference: PreservedReference },
    LegacyUnbound { evidence: Vec<EvidenceReference> },
}

impl DraftBinding {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Plain { .. } => "plain",
            Self::Preserved { .. } => "preserved",
            Self::LegacyUnbound { .. } => "legacy_unbound",
        }
    }

    /// The exact storage text of the binding (the typed serializer's bytes).
    pub fn to_json(&self) -> ArchiveStoreResult<String> {
        Ok(serde_json::to_string(self)?)
    }

    pub fn from_json(text: &str) -> ArchiveStoreResult<Self> {
        let binding: Self = serde_json::from_str(text)?;
        binding.validate(None)?;
        Ok(binding)
    }

    /// Structural validation. With `expect`, the binding must also name
    /// exactly that project, file and segment.
    pub fn validate(&self, expect: Option<(Uuid, Uuid, Uuid)>) -> ArchiveStoreResult<()> {
        match self {
            Self::Plain { source } => {
                if source.kind != AssetKind::ProjectFileSource || source.owner_table != "project_files" {
                    return Err(validation("a plain draft binding must name a project_files source generation"));
                }
                require_uuid(source.owner_row_id, "plain binding owner_row_id")?;
                require_uuid(source.generation, "plain binding generation")?;
                if let Some((_, file_id, _)) = expect {
                    if source.owner_row_id != file_id {
                        return Err(validation("plain draft binding names a different file"));
                    }
                }
            }
            Self::Preserved { reference } => {
                require_uuid(reference.project_id, "preserved binding project_id")?;
                require_uuid(reference.file_id, "preserved binding file_id")?;
                require_uuid(reference.preserved_record_id, "preserved binding preserved_record_id")?;
                require_uuid(reference.original_generation, "preserved binding original_generation")?;
                require_digest(&reference.original_sha256, "preserved binding original_sha256")?;
                require_digest(&reference.unit_manifest_sha256, "preserved binding unit_manifest_sha256")?;
                if reference.phase != Phase::Before {
                    return Err(validation("a preserved draft binding uses phase \"before\""));
                }
                if let Some((project_id, file_id, segment_id)) = expect {
                    if reference.project_id != project_id || reference.file_id != file_id {
                        return Err(validation("preserved draft binding names a different project or file"));
                    }
                    if reference.segment_ids != [segment_id] {
                        return Err(validation("a preserved draft binding names exactly its own segment"));
                    }
                } else if reference.segment_ids.len() != 1 {
                    return Err(validation("a preserved draft binding names exactly one segment"));
                }
            }
            Self::LegacyUnbound { evidence } => {
                if evidence.is_empty() {
                    return Err(validation("legacy_unbound requires nonempty verified adoption evidence"));
                }
                validate_evidence(EvidenceOrigin::VerifiedLegacyEvidence, evidence)?;
            }
        }
        Ok(())
    }
}

/// One `draft_source_contexts` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftContextRow {
    pub key: DraftContextKey,
    pub file_id: Uuid,
    pub base_revision: i64,
    pub latest_target: String,
    pub latest_target_present: bool,
    pub binding: DraftBinding,
    /// RFC3339 UTC provenance timestamp; never binding evidence by itself.
    pub captured_at: String,
}

impl DraftContextRow {
    /// Everything but the provenance timestamp: what an exact replay repeats.
    fn witness(&self) -> (&DraftContextKey, Uuid, i64, &str, bool, &DraftBinding) {
        (&self.key, self.file_id, self.base_revision, &self.latest_target, self.latest_target_present, &self.binding)
    }
}

pub struct DraftContextRepository<'a> {
    conn: &'a Connection,
}

impl<'a> DraftContextRepository<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    const COLUMNS: &'static str = "client_id, project_id, segment_id, generation, file_id, base_revision, latest_target, latest_target_present, binding, captured_at";

    fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<DraftContextRow> {
        fn convert<E: std::error::Error + Send + Sync + 'static>(error: E) -> rusqlite::Error {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
        }
        let present: i64 = row.get(7)?;
        if present != 0 && present != 1 {
            return Err(convert(integrity("latest_target_present is not 0 or 1")));
        }
        Ok(DraftContextRow {
            key: DraftContextKey {
                client_id: row.get(0)?,
                project_id: parse_uuid(&row.get::<_, String>(1)?, "project_id").map_err(convert)?,
                segment_id: parse_uuid(&row.get::<_, String>(2)?, "segment_id").map_err(convert)?,
                generation: row.get(3)?,
            },
            file_id: parse_uuid(&row.get::<_, String>(4)?, "file_id").map_err(convert)?,
            base_revision: row.get(5)?,
            latest_target: row.get(6)?,
            latest_target_present: present == 1,
            binding: DraftBinding::from_json(&row.get::<_, String>(8)?).map_err(convert)?,
            captured_at: row.get(9)?,
        })
    }

    pub fn find(&self, key: &DraftContextKey) -> ArchiveStoreResult<Option<DraftContextRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {} FROM draft_source_contexts WHERE client_id = ? AND project_id = ? AND segment_id = ? AND generation = ?",
                    Self::COLUMNS
                ),
                params![key.client_id, key.project_id.to_string(), key.segment_id.to_string(), key.generation],
                Self::row,
            )
            .optional()?)
    }

    /// Every retained context of one client/project/segment, by generation.
    pub fn list_for_draft(&self, client_id: &str, project_id: Uuid, segment_id: Uuid) -> ArchiveStoreResult<Vec<DraftContextRow>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT {} FROM draft_source_contexts WHERE client_id = ? AND project_id = ? AND segment_id = ? ORDER BY generation",
            Self::COLUMNS
        ))?;
        let rows = statement
            .query_map(params![client_id, project_id.to_string(), segment_id.to_string()], Self::row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Every retained context bound to one file of one project.
    pub fn list_for_file(&self, project_id: Uuid, file_id: Uuid) -> ArchiveStoreResult<Vec<DraftContextRow>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT {} FROM draft_source_contexts WHERE project_id = ? AND file_id = ? ORDER BY client_id, segment_id, generation",
            Self::COLUMNS
        ))?;
        let rows = statement
            .query_map(params![project_id.to_string(), file_id.to_string()], Self::row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Insert one immutable context. Atomicity is the caller's transaction
    /// (the draft persistence or acknowledgement). An equal key is accepted only as an
    /// exact replay (the retained row is returned untouched); a differing
    /// payload under an equal key, or a generation not greater than every
    /// retained one for the draft, is refused and nothing is written.
    pub fn insert(&self, row: &DraftContextRow) -> ArchiveStoreResult<DraftContextRow> {
        if row.key.client_id.is_empty() {
            return Err(validation("client_id is empty"));
        }
        require_uuid(row.key.project_id, "project_id")?;
        require_uuid(row.key.segment_id, "segment_id")?;
        require_uuid(row.file_id, "file_id")?;
        if row.key.generation < 0 || row.base_revision < 0 {
            return Err(validation("generation and base_revision are nonnegative"));
        }
        if !row.latest_target_present && !row.latest_target.is_empty() {
            return Err(validation("an absent draft target has empty text"));
        }
        row.binding.validate(Some((row.key.project_id, row.file_id, row.key.segment_id)))?;
        if let Some(existing) = self.find(&row.key)? {
            if existing.witness() == row.witness() {
                return Ok(existing);
            }
            return Err(validation(format!(
                "draft source context (client_id={}, segment_id={}, generation={}) already exists with a different context; contexts are immutable",
                row.key.client_id, row.key.segment_id, row.key.generation
            )));
        }
        let latest: Option<i64> = self.conn.query_row(
            "SELECT MAX(generation) FROM draft_source_contexts WHERE client_id = ? AND project_id = ? AND segment_id = ?",
            params![row.key.client_id, row.key.project_id.to_string(), row.key.segment_id.to_string()],
            |r| r.get(0),
        )?;
        if let Some(latest) = latest {
            if row.key.generation <= latest {
                return Err(validation(format!(
                    "draft source context generation {} would recycle a retained key: generation {latest} is retained for (client_id={}, segment_id={}) and a new context must use a greater generation",
                    row.key.generation, row.key.client_id, row.key.segment_id
                )));
            }
        }
        self.conn.execute(
            &format!("INSERT INTO draft_source_contexts ({}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)", Self::COLUMNS),
            params![
                row.key.client_id,
                row.key.project_id.to_string(),
                row.key.segment_id.to_string(),
                row.key.generation,
                row.file_id.to_string(),
                row.base_revision,
                row.latest_target,
                i64::from(row.latest_target_present),
                row.binding.to_json()?,
                row.captured_at,
            ],
        )?;
        Ok(row.clone())
    }
}

// ---------------------------------------------------------------------------
// Retained-manifest verifier
// ---------------------------------------------------------------------------

/// What a verifier attests about a retained manifest and its package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRetainedManifest {
    pub package_sha256: String,
    pub unit_manifest_sha256: String,
    pub unit_count: usize,
}

/// The per-profile verifier a historical epoch needs: it checks the
/// profile's identities, order and digests against the retained manifest
/// and the original package, without today's segment selection.
pub trait RetainedManifestVerifier {
    fn format_profile(&self) -> &'static str;

    fn verify_retained_manifest(
        &self,
        original: &[u8],
        epoch: &DocumentEpoch,
        manifest_json: &str,
    ) -> ArchiveStoreResult<VerifiedRetainedManifest>;
}

/// `docx_preserved_v1` source manifest: profile, epoch, package digest and
/// the ordered structural unit bindings. No target text, ever.
///
/// Field order is alphabetical on purpose: the canonical serialization is
/// compact JSON with sorted keys, which is what `unit_manifest_sha256`
/// digests, and any independent producer of the same keys in sorted order
/// arrives at the same bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocxSourceManifestV1 {
    pub document_epoch: Uuid,
    pub package_sha256: String,
    pub profile: String,
    pub units: Vec<DocxSourceUnitV1>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocxSourceUnitV1 {
    pub index: usize,
    pub paragraph_path: String,
    pub part_uri: String,
    pub source_graph_sha256: String,
}

/// The DOCX implementation. Source identities come from the accepted
/// preserved engine (`DocxPreservedDocument::paragraph_manifests_v1` and
/// `source_graph_sha256_v1`); current-target verification delegates to
/// `verify_docx_target_coverage_v1`.
#[derive(Debug, Clone, Copy, Default)]
pub struct DocxRetainedManifestVerifier;

impl DocxRetainedManifestVerifier {
    fn parse_package(original: &[u8]) -> ArchiveStoreResult<DocxPreservedDocument> {
        DocxPreservedDocument::parse(original, DocxArchiveLimits::default())
            .map_err(|error| ArchiveStoreError::Parser(error.to_string()))
    }

    fn units_of(document: &DocxPreservedDocument) -> ArchiveStoreResult<Vec<DocxSourceUnitV1>> {
        document
            .paragraph_manifests_v1()
            .iter()
            .enumerate()
            .map(|(index, manifest)| {
                Ok(DocxSourceUnitV1 {
                    index,
                    paragraph_path: manifest.paragraph_path.clone(),
                    part_uri: manifest.part_uri.clone(),
                    source_graph_sha256: document
                        .source_graph_sha256_v1(manifest)
                        .map_err(|error| ArchiveStoreError::Parser(error.to_string()))?,
                })
            })
            .collect()
    }

    /// Derive the manifest an import would retain for `original` at `epoch`.
    pub fn derive_manifest(original: &[u8], epoch: Uuid) -> ArchiveStoreResult<String> {
        require_uuid(epoch, "document epoch")?;
        let document = Self::parse_package(original)?;
        let manifest = DocxSourceManifestV1 {
            document_epoch: epoch,
            package_sha256: document.package_sha256().to_string(),
            profile: DOCX_PRESERVED_V1.into(),
            units: Self::units_of(&document)?,
        };
        Ok(serde_json::to_string(&manifest)?)
    }

    /// Verify every current bound target of the epoch against the immutable
    /// package through the accepted engine.
    pub fn verify_current_target_coverage_v1(
        &self,
        original: &[u8],
        epoch: &DocumentEpoch,
        snapshots: &[DocxSegmentTargetSnapshotV1],
    ) -> ArchiveStoreResult<VerifiedDocxTargetCoverageV1> {
        let DocumentEpoch::Uuid(epoch) = epoch else {
            return Err(validation("docx_preserved_v1 uses a UUID epoch"));
        };
        let document = Self::parse_package(original)?;
        let skeletons = document
            .target_skeletons_v1()
            .map_err(|error| ArchiveStoreError::Parser(error.to_string()))?;
        verify_docx_target_coverage_v1(&document, &skeletons, *epoch, snapshots, DocxTargetCodecLimitsV1::default())
            .map_err(|error| integrity(error.to_string()))
    }
}

impl RetainedManifestVerifier for DocxRetainedManifestVerifier {
    fn format_profile(&self) -> &'static str {
        DOCX_PRESERVED_V1
    }

    fn verify_retained_manifest(
        &self,
        original: &[u8],
        epoch: &DocumentEpoch,
        manifest_json: &str,
    ) -> ArchiveStoreResult<VerifiedRetainedManifest> {
        let DocumentEpoch::Uuid(epoch) = epoch else {
            return Err(validation("docx_preserved_v1 uses a UUID epoch; a revision epoch is never coerced"));
        };
        require_uuid(*epoch, "document epoch")?;
        let manifest: DocxSourceManifestV1 = serde_json::from_str(manifest_json)
            .map_err(|error| validation(format!("retained manifest is malformed: {error}")))?;
        if manifest.profile != DOCX_PRESERVED_V1 {
            return Err(validation(format!(
                "retained manifest profile {:?} is not {DOCX_PRESERVED_V1}",
                manifest.profile
            )));
        }
        if manifest.document_epoch != *epoch {
            return Err(validation("retained manifest names a different document epoch"));
        }
        require_digest(&manifest.package_sha256, "manifest package_sha256")?;
        let document = Self::parse_package(original)?;
        if document.package_sha256() != manifest.package_sha256 {
            return Err(integrity(format!(
                "package hashes to {} but the manifest says {}",
                document.package_sha256(),
                manifest.package_sha256
            )));
        }
        let expected = Self::units_of(&document)?;
        if expected.len() != manifest.units.len() {
            return Err(integrity(format!(
                "manifest lists {} units, the package has {}",
                manifest.units.len(),
                expected.len()
            )));
        }
        for (position, (actual, retained)) in expected.iter().zip(&manifest.units).enumerate() {
            if actual != retained {
                return Err(integrity(format!(
                    "unit {position} disagrees with the package: retained {retained:?}, actual {actual:?}"
                )));
            }
        }
        Ok(VerifiedRetainedManifest {
            package_sha256: manifest.package_sha256,
            unit_manifest_sha256: sha256_hex(manifest_json.as_bytes()),
            unit_count: expected.len(),
        })
    }
}

/// Lookup helper used by producers: every profile the store knows, and the
/// explicit refusal for the reserved one.
pub fn require_admitted_profile(format_profile: &str) -> ArchiveStoreResult<()> {
    match format_profile {
        DOCX_PRESERVED_V1 => Ok(()),
        SDLXLIFF12_PRESERVED_V1 => Err(validation(format!(
            "{SDLXLIFF12_PRESERVED_V1} is reserved: its source and target verifiers are not frozen"
        ))),
        other => Err(validation(format!("unknown preserved format profile {other:?}"))),
    }
}
