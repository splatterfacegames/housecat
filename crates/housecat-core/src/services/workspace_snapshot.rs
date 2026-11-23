//! Lossless workspace snapshot (packet L14-06, contract "Required lossless
//! workspace fallback"): the whole installation — every database table
//! including unknown ones, settings and encrypted credentials as bytes, FTS
//! state, every owned asset generation, every owned journal/staging file —
//! captured coherently and restored into a fresh isolated workspace that
//! activates nothing.
//!
//! Snapshot: under the shared admission lease (or, for the recovery-owned
//! variant, the exclusive gate) and the catalog lease of every owner
//! project, the database is copied with the SQLite online backup API in one
//! step — never a file copy under WAL — and every catalog generation is read
//! against its precommitted length and digest. A required asset that cannot
//! be captured stably fails the snapshot; the verified database snapshot is
//! retained beside the intended destination as explicitly incomplete
//! diagnostic evidence and is never called a lossless backup.
//!
//! Restore: into a fresh directory only; database bytes and every asset are
//! validated before anything is placed; archived absolute paths, tokens and
//! journals cannot execute — unresolved journals are quarantined with their
//! bytes intact, and a database that still carries one is placed under the
//! quarantine rather than where an open would run recovery against another
//! installation's paths. No credential or provider is enabled, no operation
//! replayed: this module never opens the restored database read-write.
//! Project-only authority cannot request a snapshot: there is no
//! project-scoped entry point here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Serialize;
use thiserror::Error;
use uuid::Uuid;

use crate::db::archive_store::{
    sha256_hex, ArchiveStoreError, AssetCatalogLease, AssetKind, AssetRole, AssetStore,
};
use crate::db::project_archive_v3::parse_canonical_uuid;
use crate::db::project_backup::{sync_directory, sync_file};
use crate::db::workspace_snapshot_v1::{
    self as codec, digest_file, extract_database, read_snapshot, AssetDescriptor, Completeness,
    DatabaseDescriptor, FileDescriptor, FileKind, JournalDescriptor, Manifest, NotCaptured,
    PathMapping, ProviderDescriptor, TableDescriptor, ARCHIVE_KIND_WORKSPACE, DATABASE_MEMBER,
    JOURNAL_MEMBER_PREFIX, SNAPSHOT_LIMITS, WORKSPACE_SNAPSHOT_FORMAT,
};
use crate::db::{Database, DbError};
use crate::services::archive::{admission_record, shared_admission, AdmissionGate, ArchiveError};

#[cfg(test)]
#[path = "workspace_snapshot_tests.rs"]
mod workspace_snapshot_tests;

const RESTORE_ROOT_DIR: &str = ".housecat-restores";
const ADMISSION_LOCK_FILE: &str = ".housecat-admission.lock";
const CATALOG_LEASE_FILE: &str = ".catalog-lease";
const OWNER_SENTINEL: &str = ".housecat-restore-owner";
const QUARANTINE_DIR: &str = ".housecat-quarantine";
const SOURCE_COPY_DIR: &str = ".housecat-snapshot-source";
const PLAN_FILE: &str = ".housecat-workspace-restore.json";
const DATABASE_FILE: &str = "housecat.db";

#[derive(Debug, Error)]
pub enum WorkspaceSnapshotError {
    #[error("{0}")]
    Archive(#[from] ArchiveError),
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database connection: {0}")]
    Connection(#[from] DbError),
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Codec(#[from] codec::WorkspaceSnapshotCodecError),
    #[error("archive store: {0}")]
    Store(#[from] ArchiveStoreError),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("workspace snapshot lease: {0}")]
    Lease(String),
    #[error("invalid workspace snapshot: {0}")]
    Invalid(String),
    /// A required asset could not be captured stably. The verified database
    /// snapshot is retained at `diagnostic` as incomplete diagnostic
    /// evidence; the intended destination was not written.
    #[error("workspace_snapshot_incomplete: {detail}; incomplete diagnostic evidence retained at {}", diagnostic.display())]
    IncompleteAsset { detail: String, diagnostic: PathBuf },
}

pub type WorkspaceSnapshotResult<T> = Result<T, WorkspaceSnapshotError>;

fn invalid(message: impl Into<String>) -> WorkspaceSnapshotError {
    WorkspaceSnapshotError::Invalid(message.into())
}

fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn relative_string(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// Open a database file without executing anything against it: read-only,
/// `immutable=1` (no WAL/shm side files, no locks), no recovery.
pub fn open_inert(path: &Path) -> rusqlite::Result<Connection> {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'%' | b'?' | b'#' | b' ' => encoded.push_str(&format!("%{byte:02X}")),
            _ => encoded.push(byte as char),
        }
    }
    let prefix = if encoded.starts_with('/') { "file://" } else { "file:///" };
    Connection::open_with_flags(
        format!("{prefix}{encoded}?immutable=1"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
}

// ---------------------------------------------------------------------------
// Snapshot
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotReceipt {
    pub snapshot_id: Uuid,
    pub manifest: Manifest,
    pub members: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Authority {
    /// Ordinary work: the shared admission lease, refused while blocked.
    Ordinary,
    /// The repair evidence path: the exclusive admission gate, taken while
    /// ordinary admission is blocked; captures pending state, clears none.
    RecoveryOwned,
}

/// The lossless workspace snapshot under ordinary admission.
pub fn snapshot_workspace(db: &Database, store: &AssetStore, destination: &Path) -> WorkspaceSnapshotResult<SnapshotReceipt> {
    snapshot_inner(db, store, destination, Authority::Ordinary)
}

/// The recovery-owned snapshot: runs under the exclusive admission and
/// catalog leases even when ordinary admission is blocked, capturing the
/// pending journal, database and every owned staged/promoted byte
/// coherently. It clears nothing and executes nothing.
pub fn snapshot_workspace_for_recovery(db: &Database, store: &AssetStore, destination: &Path) -> WorkspaceSnapshotResult<SnapshotReceipt> {
    snapshot_inner(db, store, destination, Authority::RecoveryOwned)
}

/// The admission lease held for the whole snapshot; only its lifetime matters.
#[allow(dead_code)]
enum Admission {
    Shared(crate::services::archive::SharedAdmission),
    Exclusive(AdmissionGate),
}

struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn snapshot_inner(db: &Database, store: &AssetStore, destination: &Path, authority: Authority) -> WorkspaceSnapshotResult<SnapshotReceipt> {
    if db.path().as_os_str() == ":memory:" {
        return Err(invalid("an in-memory database has no workspace to snapshot"));
    }
    if destination.exists() {
        return Err(invalid("snapshot destination already exists"));
    }
    let parent = destination.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    let data_dir = store.data_dir().to_path_buf();
    let database_path = db.path().clone();

    // Admission first, then the catalog lease of every owner project inside
    // a transaction (the foundation's rule), then the read snapshot.
    let _admission = match authority {
        Authority::Ordinary => Admission::Shared(shared_admission(db, store)?),
        Authority::RecoveryOwned => Admission::Exclusive(AdmissionGate::exclusive(store)?),
    };
    let mut lease_conn = db.get()?;
    let lease_tx = lease_conn.transaction()?;
    let owners: Vec<String> = lease_tx
        .prepare("SELECT DISTINCT owner_project_id FROM asset_versions ORDER BY owner_project_id")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut leases = Vec::new();
    for owner in &owners {
        let owner = parse_canonical_uuid(owner).ok_or_else(|| invalid(format!("asset_versions.owner_project_id {owner:?} is not canonical")))?;
        leases.push(AssetCatalogLease::acquire(&lease_tx, store, owner).map_err(|error| match error {
            ArchiveStoreError::LeaseHeld { .. } => WorkspaceSnapshotError::Lease(format!("asset catalog lease for {owner} is held by a producer; settle it and retry")),
            other => WorkspaceSnapshotError::Store(other),
        })?);
    }

    // The database: one online-backup step under one read transaction.
    let staging = Staging(parent.join(format!(
        ".{}.staging-{}",
        destination.file_name().and_then(|n| n.to_str()).unwrap_or("workspace"),
        Uuid::new_v4()
    )));
    std::fs::create_dir(&staging.0)?;
    let staged_db = staging.0.join("housecat.sqlite");
    {
        let source = db.get()?;
        let mut target = Connection::open(&staged_db)?;
        let backup = rusqlite::backup::Backup::new(&source, &mut target)?;
        // One step of every page: the whole database under one read
        // transaction, so a concurrent WAL writer can neither tear it nor
        // restart it. A busy source is retried, never partially accepted.
        let mut attempts = 0;
        loop {
            match backup.step(-1)? {
                rusqlite::backup::StepResult::Done => break,
                rusqlite::backup::StepResult::More => {}
                _ => {
                    attempts += 1;
                    if attempts > 50 {
                        return Err(invalid("the source database stayed busy; snapshot not taken"));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
        }
    }
    sync_file(&staged_db)?;
    let (database_bytes, database_sha256) = digest_file(&staged_db)?;

    // Descriptors, read from the snapshot itself so they describe exactly
    // the bytes that will be the member.
    let snapshot = open_inert(&staged_db)?;
    let integrity: String = snapshot.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if integrity != "ok" {
        return Err(invalid(format!("online backup output fails integrity_check: {integrity}")));
    }
    let page_size: i64 = snapshot.query_row("PRAGMA page_size", [], |r| r.get(0))?;
    let page_count: i64 = snapshot.query_row("PRAGMA page_count", [], |r| r.get(0))?;
    let source_schema: i64 = snapshot.query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get::<_, Option<i64>>(0))?.unwrap_or(0);
    let table_names: Vec<String> = snapshot
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut tables = Vec::with_capacity(table_names.len());
    for name in &table_names {
        let rows: i64 = snapshot.query_row(&format!("SELECT COUNT(*) FROM \"{}\"", name.replace('"', "\"\"")), [], |r| r.get(0))?;
        tables.push(TableDescriptor { name: name.clone(), rows: rows as u64 });
    }
    let admission = if table_names.iter().any(|t| t == "workspace_admission") { admission_record(&snapshot).map_err(WorkspaceSnapshotError::Archive)? } else { None };
    let workspace_id = admission.as_ref().map(|a| a.workspace_id);
    let pending_restore = admission.as_ref().and_then(|a| a.pending_restore_id.clone());
    let mut journals = Vec::new();
    if table_names.iter().any(|t| t == "restore_journal") {
        let mut statement = snapshot.prepare("SELECT restore_id, state, project_id, destination, publish_path, publish_state FROM restore_journal ORDER BY restore_id")?;
        for row in statement.query_map([], |r| {
            Ok(JournalDescriptor {
                restore_id: r.get(0)?,
                state: r.get(1)?,
                project_id: r.get(2)?,
                destination: r.get(3)?,
                publish_path: r.get(4)?,
                publish_state: r.get(5)?,
                admission_pending: false,
            })
        })? {
            let mut journal = row?;
            journal.admission_pending = pending_restore.as_deref() == Some(journal.restore_id.as_str());
            journals.push(journal);
        }
    }
    let mut path_mappings = Vec::new();
    let mut mapping = |kind: &str, table: &str, key: String, value: Option<String>| {
        if let Some(value) = value {
            path_mappings.push(PathMapping { kind: kind.into(), table: table.into(), row_key: vec![serde_json::json!(key)], source_value: value });
        }
    };
    for (kind, table, key, column) in [
        ("project_root", "projects", "id", "path"),
        ("avatar_path", "character_cards", "id", "avatar_path"),
        ("restore_journal_destination", "restore_journal", "restore_id", "destination"),
        ("restore_journal_publish_path", "restore_journal", "restore_id", "publish_path"),
    ] {
        if !table_names.iter().any(|t| t == table) {
            continue;
        }
        let mut statement = snapshot.prepare(&format!("SELECT \"{key}\", \"{column}\" FROM \"{table}\" ORDER BY \"{key}\""))?;
        for row in statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))? {
            let (row_key, value) = row?;
            mapping(kind, table, row_key, value.filter(|v| !v.is_empty()));
        }
    }
    let mut providers = Vec::new();
    if table_names.iter().any(|t| t == "mt_configs") {
        let mut statement = snapshot.prepare("SELECT id, provider, enabled, api_key_encrypted IS NOT NULL FROM mt_configs ORDER BY id")?;
        for row in statement.query_map([], |r| {
            Ok(ProviderDescriptor { id: r.get(0)?, provider: r.get(1)?, enabled: r.get::<_, i64>(2)? != 0, credential_bytes_retained: r.get::<_, bool>(3)? })
        })? {
            providers.push(row?);
        }
    }
    // Every catalog generation, from the snapshot's own catalog.
    struct CatalogRow {
        descriptor: AssetDescriptor,
    }
    let mut catalog = Vec::new();
    if table_names.iter().any(|t| t == "asset_versions") {
        let mut statement = snapshot.prepare(
            "SELECT owner_project_id, owner_table, owner_row_id, kind, generation, role, storage_relative_path, bytes, sha256 FROM asset_versions ORDER BY storage_relative_path, owner_table, owner_row_id, generation",
        )?;
        for row in statement.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, String>(8)?,
            ))
        })? {
            let (owner_project_id, owner_table, owner_row_id, kind, generation, role, path, bytes, sha256) = row?;
            let descriptor = AssetDescriptor {
                owner_project_id: parse_canonical_uuid(&owner_project_id).ok_or_else(|| invalid("asset_versions.owner_project_id"))?,
                owner_table,
                owner_row_id: parse_canonical_uuid(&owner_row_id).ok_or_else(|| invalid("asset_versions.owner_row_id"))?,
                kind: AssetKind::parse(&kind)?,
                generation: parse_canonical_uuid(&generation).ok_or_else(|| invalid("asset_versions.generation"))?,
                role: match role.as_str() {
                    "current" => AssetRole::Current,
                    "historical" => AssetRole::Historical,
                    other => return Err(invalid(format!("asset_versions.role {other:?}"))),
                },
                member: path.clone(),
                storage_relative_path: path,
                bytes: u64::try_from(bytes).map_err(|_| invalid("asset_versions.bytes is negative"))?,
                sha256,
                promoted: true,
            };
            catalog.push(CatalogRow { descriptor });
        }
    }
    drop(snapshot);

    // Owned journal/staging files first: a pending restore's catalog rows
    // may name generations whose bytes are still staged, not promoted.
    let mut members: Vec<(String, Vec<u8>)> = Vec::new();
    let mut files = Vec::new();
    let restores = data_dir.join(RESTORE_ROOT_DIR);
    if restores.is_dir() {
        for path in walk(&restores)? {
            let relative = relative_string(&data_dir, &path);
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            let kind = if name == OWNER_SENTINEL {
                FileKind::OwnerSentinel
            } else if path.parent() == Some(restores.as_path()) && name.ends_with(".json") {
                FileKind::Marker
            } else {
                FileKind::Staging
            };
            let bytes = std::fs::read(&path)?;
            let member = format!("{JOURNAL_MEMBER_PREFIX}{relative}");
            files.push(FileDescriptor { relative_path: relative, member: member.clone(), bytes: bytes.len() as u64, sha256: sha256_hex(&bytes), kind });
            members.push((member, bytes));
        }
    }
    // Asset bytes against their precommitted length and digest, while the
    // leases hold every producer off the catalog. A generation a pending
    // journal has committed but not yet promoted is captured from its
    // staged bytes (same length and digest) and marked unpromoted; anything
    // else that cannot be read stably fails the snapshot.
    let mut captured_paths: BTreeMap<String, ()> = BTreeMap::new();
    let mut assets = Vec::with_capacity(catalog.len());
    let mut failure: Option<String> = None;
    for row in &catalog {
        let descriptor = &row.descriptor;
        if captured_paths.contains_key(&descriptor.storage_relative_path) {
            assets.push(descriptor.clone());
            continue;
        }
        match store.read_verified(&descriptor.storage_relative_path, &descriptor.sha256, descriptor.bytes) {
            Ok(bytes) => {
                captured_paths.insert(descriptor.storage_relative_path.clone(), ());
                members.push((descriptor.member.clone(), bytes));
                assets.push(descriptor.clone());
            }
            Err(error) => {
                let staged = files
                    .iter()
                    .find(|f| f.kind == FileKind::Staging && f.sha256 == descriptor.sha256 && f.bytes == descriptor.bytes)
                    .filter(|_| !journals.is_empty());
                match staged {
                    Some(staged) => {
                        let mut unpromoted = descriptor.clone();
                        unpromoted.member = staged.member.clone();
                        unpromoted.promoted = false;
                        assets.push(unpromoted);
                    }
                    None => {
                        failure = Some(format!(
                            "generation {} of {} {} at {} cannot be captured stably: {error}",
                            descriptor.generation, descriptor.owner_table, descriptor.owner_row_id, descriptor.storage_relative_path
                        ));
                        break;
                    }
                }
            }
        }
    }
    // Nothing under the data directory is excluded silently.
    let mut not_captured = Vec::new();
    let database_name = database_path.file_name().and_then(|n| n.to_str()).unwrap_or(DATABASE_FILE).to_string();
    for path in walk(&data_dir)? {
        if path.starts_with(&staging.0) || path.starts_with(&restores) {
            continue;
        }
        let relative = relative_string(&data_dir, &path);
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if relative == database_name || relative.starts_with(&format!("{database_name}-")) {
            continue;
        }
        if captured_paths.contains_key(&relative) {
            continue;
        }
        let reason = if name == ADMISSION_LOCK_FILE || name == CATALOG_LEASE_FILE {
            "lock file: a lease, not content"
        } else if relative.starts_with("assets/") {
            if name.contains(".tmp-") {
                "orphaned temp file: never a catalog generation"
            } else {
                "not a catalog generation: no asset_versions row names it"
            }
        } else if failure.is_some() && catalog.iter().any(|c| c.descriptor.storage_relative_path == relative) {
            "capture stopped at the failed generation"
        } else {
            "outside the owned database, catalog and journal set"
        };
        not_captured.push(NotCaptured { relative_path: relative, reason: reason.into() });
    }
    let manifest = Manifest {
        format: WORKSPACE_SNAPSHOT_FORMAT,
        archive_kind: ARCHIVE_KIND_WORKSPACE.into(),
        snapshot_id: Uuid::new_v4(),
        workspace_id,
        created_at: now_rfc3339(),
        source_schema,
        source_database_path: database_path.to_string_lossy().into_owned(),
        completeness: if failure.is_some() { Completeness::IncompleteDiagnostic } else { Completeness::Lossless },
        failure: failure.clone(),
        database: DatabaseDescriptor { member: DATABASE_MEMBER.into(), bytes: database_bytes, sha256: database_sha256, page_size, page_count },
        tables,
        assets,
        journals,
        files,
        path_mappings,
        providers,
        not_captured,
    };
    let published = match &failure {
        None => destination.to_path_buf(),
        Some(_) => {
            let name = destination.file_name().and_then(|n| n.to_str()).unwrap_or("workspace");
            parent.join(format!("{name}.incomplete-diagnostic"))
        }
    };
    codec::write_snapshot(&published, &manifest, &staged_db, &members, &SNAPSHOT_LIMITS)?;
    drop(leases);
    drop(lease_tx);
    drop(lease_conn);
    if let Some(detail) = failure {
        return Err(WorkspaceSnapshotError::IncompleteAsset { detail, diagnostic: published });
    }
    let mut names = vec![codec::MANIFEST_MEMBER.to_string(), DATABASE_MEMBER.to_string()];
    names.extend(members.iter().map(|(n, _)| n.clone()));
    Ok(SnapshotReceipt { snapshot_id: manifest.snapshot_id, manifest, members: names })
}

/// Every regular file under `root`, sorted, symlinks not followed.
fn walk(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            let metadata = std::fs::symlink_metadata(&path)?;
            if metadata.is_dir() {
                stack.push(path);
            } else if metadata.is_file() {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

// ---------------------------------------------------------------------------
// Restore
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Activation {
    /// No unresolved journal: the database sits at its ordinary path. Even
    /// so, nothing here has opened it read-write; activation is the
    /// caller's explicit act.
    Ready,
    /// The snapshot carries an unresolved restore journal or pending
    /// admission. The database and journal bytes are quarantined until an
    /// explicit owned-path recovery step is valid.
    BlockedUnresolvedJournals,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceRestoreReceipt {
    pub database_path: PathBuf,
    pub activation: Activation,
    pub plan_path: PathBuf,
    pub quarantined: Vec<String>,
    pub source_copy: PathBuf,
}

#[derive(Serialize)]
struct MappingPlan<'a> {
    kind: &'a str,
    table: &'a str,
    row_key: &'a [serde_json::Value],
    source_value: &'a str,
    /// Never resolved by the restore: a destination-owned recovery step
    /// decides what, if anything, an archived absolute path maps to.
    destination_value: Option<String>,
}

#[derive(Serialize)]
struct QuarantinedJournal<'a> {
    restore_id: &'a str,
    state: &'a str,
    project_id: &'a str,
    destination: &'a str,
    publish_path: Option<&'a str>,
    admission_pending: bool,
    members: Vec<String>,
}

#[derive(Serialize)]
struct ProviderPlan<'a> {
    id: &'a str,
    provider: &'a str,
    enabled_in_snapshot: bool,
    credential_bytes_retained: bool,
    activated: bool,
}

#[derive(Serialize)]
struct RestorePlan<'a> {
    snapshot_id: Uuid,
    workspace_id: Option<Uuid>,
    source_snapshot_created_at: &'a str,
    source_database_path: &'a str,
    restored_at: String,
    activation: Activation,
    database_path: String,
    source_copy: String,
    path_mappings: Vec<MappingPlan<'a>>,
    quarantined_journals: Vec<QuarantinedJournal<'a>>,
    quarantined_files: Vec<String>,
    providers: Vec<ProviderPlan<'a>>,
    not_captured: &'a [NotCaptured],
}

fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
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

/// Restore a lossless workspace snapshot into `workspace_dir`, which must
/// not exist. Every byte is validated before it is placed; the immutable
/// source copy and the destination-owned mapping plan are written beside
/// the restored bytes. Nothing is activated, enabled or replayed.
pub fn restore_workspace_snapshot(archive: &Path, workspace_dir: &Path) -> WorkspaceSnapshotResult<WorkspaceRestoreReceipt> {
    let read = read_snapshot(archive)?;
    let manifest = &read.manifest;
    if manifest.completeness != Completeness::Lossless {
        return Err(invalid(format!(
            "this archive is incomplete diagnostic evidence ({}), not a lossless workspace backup; it cannot be restored as a workspace",
            manifest.failure.as_deref().unwrap_or("unnamed failure")
        )));
    }
    if workspace_dir.exists() {
        return Err(invalid("a workspace snapshot is restored into a fresh directory only; the destination exists"));
    }
    let parent = workspace_dir.parent().filter(|p| !p.as_os_str().is_empty()).ok_or_else(|| invalid("destination has no parent"))?;
    std::fs::create_dir_all(parent)?;
    std::fs::create_dir(workspace_dir)?;
    struct Guard(Option<PathBuf>);
    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(path) = self.0.take() {
                let _ = std::fs::remove_dir_all(path);
            }
        }
    }
    let mut guard = Guard(Some(workspace_dir.to_path_buf()));

    // Immutable source copy.
    let source_copy = workspace_dir.join(SOURCE_COPY_DIR).join(format!("{}.housecat-workspace", manifest.snapshot_id));
    write_new(&source_copy, &std::fs::read(archive)?)?;
    let (copied_len, copied_sha) = digest_file(&source_copy)?;
    let (source_len, source_sha) = digest_file(archive)?;
    if (copied_len, copied_sha) != (source_len, source_sha) {
        return Err(invalid("the source copy does not match the archive"));
    }

    let unresolved = !manifest.journals.is_empty() || !manifest.files.is_empty();
    let activation = if unresolved { Activation::BlockedUnresolvedJournals } else { Activation::Ready };
    let quarantine = workspace_dir.join(QUARANTINE_DIR);
    let database_path = match activation {
        Activation::Ready => workspace_dir.join(DATABASE_FILE),
        Activation::BlockedUnresolvedJournals => quarantine.join(DATABASE_FILE),
    };
    if let Some(parent) = database_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    extract_database(archive, manifest, &database_path, &SNAPSHOT_LIMITS)?;
    let (placed_len, placed_sha) = digest_file(&database_path)?;
    if placed_len != manifest.database.bytes || placed_sha != manifest.database.sha256 {
        return Err(invalid("placed database bytes do not match the manifest"));
    }
    // Validate the placed database inertly: integrity and the inventory.
    {
        let inert = open_inert(&database_path)?;
        let integrity: String = inert.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        if integrity != "ok" {
            return Err(invalid(format!("restored database fails integrity_check: {integrity}")));
        }
        for table in &manifest.tables {
            let rows: i64 = inert.query_row(&format!("SELECT COUNT(*) FROM \"{}\"", table.name.replace('"', "\"\"")), [], |r| r.get(0))?;
            if rows as u64 != table.rows {
                return Err(invalid(format!("table {} has {rows} rows, the manifest says {}", table.name, table.rows)));
            }
        }
        let catalog: i64 = if manifest.tables.iter().any(|t| t.name == "asset_versions") {
            inert.query_row("SELECT COUNT(*) FROM asset_versions", [], |r| r.get(0))?
        } else {
            0
        };
        if catalog as usize != manifest.assets.len() {
            return Err(invalid(format!("catalog has {catalog} generations, the manifest describes {}", manifest.assets.len())));
        }
        let pending: Option<String> = if manifest.tables.iter().any(|t| t.name == "workspace_admission") {
            inert.query_row("SELECT pending_restore_id FROM workspace_admission", [], |r| r.get(0)).optional()?.flatten()
        } else {
            None
        };
        if pending.is_some() && activation == Activation::Ready {
            return Err(invalid("the database names a pending restore the manifest does not describe"));
        }
    }
    // Promoted assets at their catalog paths, verified after placement. An
    // unpromoted generation stays with its quarantined journal: placing it
    // in the catalog would perform part of the pending restore.
    for asset in manifest.assets.iter().filter(|a| a.promoted) {
        let target = workspace_dir.join(&asset.storage_relative_path);
        let bytes = read.members.get(&asset.member).ok_or_else(|| invalid(format!("asset member {} missing", asset.member)))?;
        if target.exists() {
            let existing = std::fs::read(&target)?;
            if existing != *bytes {
                return Err(invalid(format!("{} already placed with different bytes", asset.storage_relative_path)));
            }
            continue;
        }
        write_new(&target, bytes)?;
        let (placed_len, placed_sha) = digest_file(&target)?;
        if placed_len != asset.bytes || placed_sha != asset.sha256 {
            return Err(invalid(format!("{} does not hash to its catalog digest after placement", asset.storage_relative_path)));
        }
    }
    // Journals: quarantined, bytes intact, never at an executable path.
    let mut quarantined = Vec::new();
    for file in &manifest.files {
        let target = quarantine.join("journals").join(&file.relative_path);
        let bytes = read.members.get(&file.member).ok_or_else(|| invalid(format!("file member {} missing", file.member)))?;
        write_new(&target, bytes)?;
        quarantined.push(relative_string(workspace_dir, &target));
    }
    // The destination-owned mapping/recovery plan.
    let plan_path = workspace_dir.join(PLAN_FILE);
    let plan = RestorePlan {
        snapshot_id: manifest.snapshot_id,
        workspace_id: manifest.workspace_id,
        source_snapshot_created_at: &manifest.created_at,
        source_database_path: &manifest.source_database_path,
        restored_at: now_rfc3339(),
        activation,
        database_path: relative_string(workspace_dir, &database_path),
        source_copy: relative_string(workspace_dir, &source_copy),
        path_mappings: manifest
            .path_mappings
            .iter()
            .map(|m| MappingPlan { kind: &m.kind, table: &m.table, row_key: &m.row_key, source_value: &m.source_value, destination_value: None })
            .collect(),
        quarantined_journals: manifest
            .journals
            .iter()
            .map(|j| QuarantinedJournal {
                restore_id: &j.restore_id,
                state: &j.state,
                project_id: &j.project_id,
                destination: &j.destination,
                publish_path: j.publish_path.as_deref(),
                admission_pending: j.admission_pending,
                members: manifest
                    .files
                    .iter()
                    .filter(|f| f.relative_path.starts_with(&format!("{RESTORE_ROOT_DIR}/{}", j.restore_id)))
                    .map(|f| f.relative_path.clone())
                    .collect(),
            })
            .collect(),
        quarantined_files: quarantined.clone(),
        providers: manifest
            .providers
            .iter()
            .map(|p| ProviderPlan { id: &p.id, provider: &p.provider, enabled_in_snapshot: p.enabled, credential_bytes_retained: p.credential_bytes_retained, activated: false })
            .collect(),
        not_captured: &manifest.not_captured,
    };
    write_new(&plan_path, &serde_json::to_vec_pretty(&plan)?)?;
    sync_tree(workspace_dir)?;
    sync_directory(parent)?;
    guard.0 = None;
    Ok(WorkspaceRestoreReceipt { database_path, activation, plan_path, quarantined, source_copy })
}
