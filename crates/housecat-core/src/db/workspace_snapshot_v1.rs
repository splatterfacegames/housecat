//! Workspace snapshot codec, format 1 (packet L14-06, root allocation
//! `workspace_snapshot_v1`): the manifest and its descriptors, the member
//! rules, and the bounded ZIP writer/reader. A separate codec family member
//! from the project archive (format 3): same discipline — every member has
//! an exact length and digest, the manifest is validated before anything
//! is trusted, the reader accepts exactly the declared member set — but a
//! different manifest, because a workspace snapshot describes an
//! installation, not a project.
//!
//! Contract: `docs/implementation/attack/archive-successor-contract-proposal.md`,
//! "Required lossless workspace fallback". What to capture and how to
//! restore lives in `services::workspace_snapshot`; this module knows
//! nothing about the database beyond the descriptors it carries.

use std::collections::{BTreeSet, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

use crate::db::archive_store::{sha256_hex, AssetKind, AssetRole};
use crate::db::project_archive_v3::{parse_canonical_uuid, portable_collision_key, validate_portable_path};
use crate::db::project_backup::{no_replace_rename, sync_directory, sync_file};

/// Root allocation: workspace snapshot format 1.
pub const WORKSPACE_SNAPSHOT_FORMAT: u32 = 1;
pub const ARCHIVE_KIND_WORKSPACE: &str = "workspace";
pub const MANIFEST_MEMBER: &str = "manifest.json";
/// The SQLite snapshot member: the online backup API's complete output.
pub const DATABASE_MEMBER: &str = "database/housecat.sqlite";
pub const JOURNAL_MEMBER_PREFIX: &str = "journals/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotLimits {
    pub max_members: usize,
    pub max_manifest_bytes: u64,
    pub max_member_bytes: u64,
    pub max_total_member_bytes: u64,
    pub max_database_bytes: u64,
}

pub const SNAPSHOT_LIMITS: SnapshotLimits = SnapshotLimits {
    max_members: 60_000,
    max_manifest_bytes: 64 * 1024 * 1024,
    max_member_bytes: 1024 * 1024 * 1024,
    max_total_member_bytes: 8 * 1024 * 1024 * 1024,
    max_database_bytes: 64 * 1024 * 1024 * 1024,
};

#[derive(Debug, Error)]
pub enum WorkspaceSnapshotCodecError {
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("archive: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("invalid workspace snapshot: {0}")]
    Invalid(String),
    #[error("workspace snapshot exceeds the {limit} limit: {detail}")]
    Limit { limit: &'static str, detail: String },
    #[error("unsupported workspace snapshot format {0}: this reader serves format 1 only")]
    UnsupportedFormat(u32),
}

pub type CodecResult<T> = Result<T, WorkspaceSnapshotCodecError>;

fn invalid(message: impl Into<String>) -> WorkspaceSnapshotCodecError {
    WorkspaceSnapshotCodecError::Invalid(message.into())
}

fn limit(limit: &'static str, detail: impl Into<String>) -> WorkspaceSnapshotCodecError {
    WorkspaceSnapshotCodecError::Limit { limit, detail: detail.into() }
}

fn is_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_rfc3339_utc(value: &str) -> bool {
    value.ends_with('Z')
        && chrono::DateTime::parse_from_rfc3339(value)
            .map(|dt| dt.offset().local_minus_utc() == 0)
            .unwrap_or(false)
}

fn deserialize_canonical_uuid<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Uuid, D::Error> {
    let text = String::deserialize(deserializer)?;
    parse_canonical_uuid(&text).ok_or_else(|| serde::de::Error::custom(format!("{text:?} is not a canonical non-nil UUID")))
}

fn deserialize_canonical_uuid_opt<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Uuid>, D::Error> {
    let text: Option<String> = Option::deserialize(deserializer)?;
    text.map(|text| parse_canonical_uuid(&text).ok_or_else(|| serde::de::Error::custom(format!("{text:?} is not a canonical non-nil UUID"))))
        .transpose()
}

// ---------------------------------------------------------------------------
// Manifest
// ---------------------------------------------------------------------------

/// Whether the archive is the lossless workspace backup or the retained
/// diagnostic evidence of a snapshot that could not capture a required
/// asset. The latter is never restorable as a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Completeness {
    Lossless,
    IncompleteDiagnostic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatabaseDescriptor {
    pub member: String,
    pub bytes: u64,
    pub sha256: String,
    pub page_size: i64,
    pub page_count: i64,
}

/// Every table of the snapshot, unknown ones and FTS shadow tables
/// included, with its row count taken from the snapshot itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableDescriptor {
    pub name: String,
    pub rows: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetDescriptor {
    #[serde(deserialize_with = "deserialize_canonical_uuid")]
    pub owner_project_id: Uuid,
    pub owner_table: String,
    #[serde(deserialize_with = "deserialize_canonical_uuid")]
    pub owner_row_id: Uuid,
    pub kind: AssetKind,
    #[serde(deserialize_with = "deserialize_canonical_uuid")]
    pub generation: Uuid,
    pub role: AssetRole,
    pub storage_relative_path: String,
    /// The catalog path when the generation was promoted; a journal member
    /// under `journals/` when a pending restore had committed the catalog
    /// row but not yet promoted its staged bytes.
    pub member: String,
    pub bytes: u64,
    pub sha256: String,
    /// False for a generation captured from a pending restore's staging
    /// area: its bytes are quarantined with the journal on restore, never
    /// promoted into the catalog by the snapshot path.
    pub promoted: bool,
}

/// One `restore_journal` row as the snapshot found it: descriptors only,
/// the bytes are in the database member. `admission_pending` says whether
/// the durable admission record named it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalDescriptor {
    pub restore_id: String,
    pub state: String,
    pub project_id: String,
    pub destination: String,
    pub publish_path: Option<String>,
    pub publish_state: String,
    pub admission_pending: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// A restore marker under `.housecat-restores/`.
    Marker,
    /// Staged bytes under `.housecat-restores/<restore_id>/`.
    Staging,
    /// A restore owner sentinel.
    OwnerSentinel,
}

/// One owned journal/staging file captured byte for byte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileDescriptor {
    pub relative_path: String,
    pub member: String,
    pub bytes: u64,
    pub sha256: String,
    pub kind: FileKind,
}

/// An absolute path the database records. The snapshot names it; a restore
/// never resolves it to anything executable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathMapping {
    pub kind: String,
    pub table: String,
    pub row_key: Vec<serde_json::Value>,
    pub source_value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderDescriptor {
    pub id: String,
    pub provider: String,
    pub enabled: bool,
    pub credential_bytes_retained: bool,
}

/// A file under the data directory that is not a member, named with the
/// reason (contract: no silent global exclusions).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotCaptured {
    pub relative_path: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: u32,
    pub archive_kind: String,
    #[serde(deserialize_with = "deserialize_canonical_uuid")]
    pub snapshot_id: Uuid,
    /// The durable admission record's workspace identity when one exists;
    /// a workspace that never ran a successor restore has none, and the
    /// snapshot invents none.
    #[serde(default, deserialize_with = "deserialize_canonical_uuid_opt")]
    pub workspace_id: Option<Uuid>,
    pub created_at: String,
    pub source_schema: i64,
    pub source_database_path: String,
    pub completeness: Completeness,
    pub failure: Option<String>,
    pub database: DatabaseDescriptor,
    pub tables: Vec<TableDescriptor>,
    pub assets: Vec<AssetDescriptor>,
    pub journals: Vec<JournalDescriptor>,
    pub files: Vec<FileDescriptor>,
    pub path_mappings: Vec<PathMapping>,
    pub providers: Vec<ProviderDescriptor>,
    pub not_captured: Vec<NotCaptured>,
}

pub fn validate_manifest(manifest: &Manifest) -> CodecResult<()> {
    if manifest.format != WORKSPACE_SNAPSHOT_FORMAT {
        return Err(WorkspaceSnapshotCodecError::UnsupportedFormat(manifest.format));
    }
    if manifest.archive_kind != ARCHIVE_KIND_WORKSPACE {
        return Err(invalid(format!("archive_kind {:?} is not {ARCHIVE_KIND_WORKSPACE:?}", manifest.archive_kind)));
    }
    if !is_rfc3339_utc(&manifest.created_at) {
        return Err(invalid("created_at is not an RFC3339 UTC timestamp"));
    }
    if manifest.source_schema <= 0 {
        return Err(invalid("source_schema must be positive"));
    }
    match (manifest.completeness, &manifest.failure) {
        (Completeness::Lossless, Some(_)) => return Err(invalid("a lossless snapshot carries no failure")),
        (Completeness::IncompleteDiagnostic, None) => return Err(invalid("incomplete diagnostic evidence must name its failure")),
        _ => {}
    }
    if manifest.database.member != DATABASE_MEMBER {
        return Err(invalid(format!("database member must be {DATABASE_MEMBER}")));
    }
    if !is_digest(&manifest.database.sha256) {
        return Err(invalid("database digest is not lowercase SHA-256 hex"));
    }
    if manifest.database.page_size <= 0 || manifest.database.page_count <= 0 {
        return Err(invalid("database page geometry must be positive"));
    }
    if manifest.database.bytes != (manifest.database.page_size as u64).saturating_mul(manifest.database.page_count as u64) {
        return Err(invalid("database bytes do not equal page_size * page_count"));
    }
    let mut table_names = HashSet::new();
    for table in &manifest.tables {
        if table.name.is_empty() || !table_names.insert(table.name.as_str()) {
            return Err(invalid(format!("table descriptor {:?} is empty or repeated", table.name)));
        }
    }
    let mut members: HashSet<String> = HashSet::new();
    members.insert(portable_collision_key(MANIFEST_MEMBER));
    members.insert(portable_collision_key(DATABASE_MEMBER));
    let mut identities = HashSet::new();
    for asset in &manifest.assets {
        if asset.kind.owner_table() != asset.owner_table {
            return Err(invalid(format!("asset kind {} does not belong to {}", asset.kind.as_str(), asset.owner_table)));
        }
        if !is_digest(&asset.sha256) {
            return Err(invalid(format!("asset {} digest is not lowercase SHA-256 hex", asset.member)));
        }
        validate_portable_path(&asset.storage_relative_path).map_err(|e| invalid(format!("asset storage path {:?}: {e}", asset.storage_relative_path)))?;
        if !asset.storage_relative_path.starts_with("assets/") {
            return Err(invalid(format!("asset storage path {:?} is outside the catalog", asset.storage_relative_path)));
        }
        if asset.promoted && asset.member != asset.storage_relative_path {
            return Err(invalid(format!("asset member {:?} is not its catalog path", asset.member)));
        }
        if !asset.promoted && !asset.member.starts_with(JOURNAL_MEMBER_PREFIX) {
            return Err(invalid(format!("unpromoted asset member {:?} is not a journal member", asset.member)));
        }
        if !identities.insert((asset.owner_table.clone(), asset.owner_row_id, asset.kind, asset.generation)) {
            return Err(invalid(format!("asset generation {} appears twice", asset.generation)));
        }
        // Distinct generations may share bytes and therefore a
        // content-addressed path: they are one member described twice,
        // which the reader cross-checks against both descriptors.
        if asset.promoted {
            members.insert(portable_collision_key(&asset.member));
        }
    }
    let mut file_members = HashSet::new();
    for file in &manifest.files {
        if !is_digest(&file.sha256) {
            return Err(invalid(format!("file {} digest is not lowercase SHA-256 hex", file.member)));
        }
        validate_portable_path(&file.relative_path).map_err(|e| invalid(format!("file path {:?}: {e}", file.relative_path)))?;
        if file.member != format!("{JOURNAL_MEMBER_PREFIX}{}", file.relative_path) {
            return Err(invalid(format!("file member {:?} is not its journal path", file.member)));
        }
        if !members.insert(portable_collision_key(&file.member)) {
            return Err(invalid(format!("member {:?} collides with another member", file.member)));
        }
        file_members.insert(file.member.as_str());
    }
    for asset in &manifest.assets {
        if !asset.promoted && !file_members.contains(asset.member.as_str()) {
            return Err(invalid(format!("unpromoted asset member {:?} is not a captured journal file", asset.member)));
        }
    }
    for journal in &manifest.journals {
        if journal.restore_id.is_empty() {
            return Err(invalid("journal descriptor has an empty restore_id"));
        }
    }
    for mapping in &manifest.path_mappings {
        if mapping.kind.is_empty() || mapping.table.is_empty() || mapping.row_key.is_empty() {
            return Err(invalid("path mapping is incomplete"));
        }
    }
    for entry in &manifest.not_captured {
        if entry.relative_path.is_empty() || entry.reason.is_empty() {
            return Err(invalid("not_captured entry needs a path and a reason"));
        }
    }
    Ok(())
}

/// Strict JSON object decoding: duplicate keys are an error.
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
                    out.insert(key, map.next_value()?);
                }
                Ok(StrictObject(out))
            }
        }
        deserializer.deserialize_map(V)
    }
}

fn parse_manifest(bytes: &[u8]) -> CodecResult<Manifest> {
    let object: StrictObject = serde_json::from_slice(bytes).map_err(|e| invalid(format!("manifest: {e}")))?;
    match object.0.get("format").and_then(serde_json::Value::as_u64) {
        Some(format) if format == u64::from(WORKSPACE_SNAPSHOT_FORMAT) => {}
        Some(format) => return Err(WorkspaceSnapshotCodecError::UnsupportedFormat(u32::try_from(format).unwrap_or(u32::MAX))),
        None => return Err(invalid("manifest has no integer format")),
    }
    if object.0.get("archive_kind").and_then(serde_json::Value::as_str) != Some(ARCHIVE_KIND_WORKSPACE) {
        return Err(invalid("manifest archive_kind is not a workspace snapshot"));
    }
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let manifest = Manifest::deserialize(&mut deserializer).map_err(|e| invalid(format!("manifest: {e}")))?;
    deserializer.end().map_err(|e| invalid(format!("manifest has trailing input: {e}")))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

// ---------------------------------------------------------------------------
// Writer
// ---------------------------------------------------------------------------

/// A streaming SHA-256 of a file, with its length.
pub fn digest_file(path: &Path) -> std::io::Result<(u64, String)> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 1 << 16];
    let mut length = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        length += read as u64;
        hasher.update(&buffer[..read]);
    }
    Ok((length, hex::encode(hasher.finalize())))
}

/// Write the snapshot: manifest, the database file streamed from
/// `database_file` (its length and digest are checked against the
/// descriptor while streaming), then every other member from bytes. Every
/// ceiling is explicit. The temp file is fsynced, the published archive is
/// reopened through [`read_snapshot`] before the no-replace rename, and
/// the parent directory is synced.
pub fn write_snapshot(
    destination: &Path,
    manifest: &Manifest,
    database_file: &Path,
    members: &[(String, Vec<u8>)],
    limits: &SnapshotLimits,
) -> CodecResult<()> {
    validate_manifest(manifest)?;
    let manifest_bytes = serde_json::to_vec(manifest).map_err(|e| invalid(e.to_string()))?;
    if manifest_bytes.len() as u64 > limits.max_manifest_bytes {
        return Err(limit("manifest bytes", format!("{} bytes", manifest_bytes.len())));
    }
    if manifest.database.bytes > limits.max_database_bytes {
        return Err(limit("database bytes", format!("{} bytes", manifest.database.bytes)));
    }
    // Members: exactly the manifest's, each described once per name.
    let mut declared: BTreeSet<&str> = BTreeSet::new();
    let mut expected: Vec<(&str, u64, &str)> = Vec::new();
    for asset in manifest.assets.iter().filter(|a| a.promoted) {
        if declared.insert(asset.member.as_str()) {
            expected.push((asset.member.as_str(), asset.bytes, asset.sha256.as_str()));
        }
    }
    for file in &manifest.files {
        declared.insert(file.member.as_str());
        expected.push((file.member.as_str(), file.bytes, file.sha256.as_str()));
    }
    if members.len() != expected.len() {
        return Err(invalid(format!("{} members staged, the manifest declares {}", members.len(), expected.len())));
    }
    let member_count = 2 + members.len();
    if member_count > limits.max_members {
        return Err(limit("member count", format!("{member_count} members exceed {}", limits.max_members)));
    }
    let mut total = 0u64;
    for ((name, bytes), (expected_name, expected_bytes, expected_sha)) in members.iter().zip(&expected) {
        if name != expected_name {
            return Err(invalid(format!("staged member {name} does not match manifest entry {expected_name}")));
        }
        if bytes.len() as u64 > limits.max_member_bytes {
            return Err(limit("member bytes", format!("{name} is {} bytes", bytes.len())));
        }
        if bytes.len() as u64 != *expected_bytes || sha256_hex(bytes) != *expected_sha {
            return Err(invalid(format!("manifest entry for {name} does not describe its staged bytes")));
        }
        total = total.checked_add(bytes.len() as u64).ok_or_else(|| invalid("size overflow"))?;
        if total > limits.max_total_member_bytes {
            return Err(limit("total member bytes", format!("{total} bytes")));
        }
    }
    if destination.exists() {
        return Err(invalid("snapshot destination already exists"));
    }
    let parent = destination.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    let temp = parent.join(format!(
        ".{}.tmp-{}",
        destination.file_name().and_then(|n| n.to_str()).unwrap_or("workspace"),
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
        // The database, streamed and hashed as it goes.
        zip.start_file(DATABASE_MEMBER, options.large_file(true))?;
        let mut source = File::open(database_file)?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 1 << 20];
        let mut length = 0u64;
        loop {
            let read = source.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            length += read as u64;
            if length > manifest.database.bytes {
                return Err(invalid("database file is longer than its descriptor"));
            }
            hasher.update(&buffer[..read]);
            zip.write_all(&buffer[..read])?;
        }
        if length != manifest.database.bytes || hex::encode(hasher.finalize()) != manifest.database.sha256 {
            return Err(invalid("database file does not match its descriptor's length and digest"));
        }
        for (name, bytes) in members {
            zip.start_file(name.clone(), options)?;
            zip.write_all(bytes)?;
        }
        let file = zip.finish()?;
        file.sync_all()?;
    }
    let reopened = read_snapshot_with(&temp, limits)?;
    if reopened.manifest != *manifest {
        return Err(invalid("reopened snapshot manifest differs from the staged manifest"));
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

pub struct ReadSnapshot {
    pub manifest: Manifest,
    /// Every non-database member, verified against its descriptor(s).
    pub members: std::collections::BTreeMap<String, Vec<u8>>,
}

fn read_entry_bounded(zip: &mut ZipArchive<File>, name: &str, max: u64) -> CodecResult<Vec<u8>> {
    let mut entry = zip.by_name(name)?;
    if entry.is_dir() {
        return Err(invalid(format!("member {name:?} is a directory")));
    }
    let declared = entry.size();
    if declared > max {
        return Err(limit("member bytes", format!("{name} declares {declared} bytes, ceiling {max}")));
    }
    let mut bytes = Vec::with_capacity(usize::try_from(declared).map_err(|_| invalid("member too large"))?);
    let mut buffer = [0u8; 64 * 1024];
    let mut actual = 0u64;
    loop {
        let read = entry.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        actual += read as u64;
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

/// Stream the database member through `sink`, returning its length and
/// digest. `sink` is called with each chunk in order.
fn stream_database(zip: &mut ZipArchive<File>, limits: &SnapshotLimits, mut sink: impl FnMut(&[u8]) -> std::io::Result<()>) -> CodecResult<(u64, String)> {
    let mut entry = zip.by_name(DATABASE_MEMBER)?;
    if entry.size() > limits.max_database_bytes {
        return Err(limit("database bytes", format!("{} bytes", entry.size())));
    }
    let declared = entry.size();
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut length = 0u64;
    loop {
        let read = entry.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        length += read as u64;
        if length > declared {
            return Err(invalid("database member exceeds its declared size"));
        }
        hasher.update(&buffer[..read]);
        sink(&buffer[..read])?;
    }
    if length != declared {
        return Err(invalid("database member is shorter than its declared size"));
    }
    Ok((length, hex::encode(hasher.finalize())))
}

pub fn read_snapshot(path: &Path) -> CodecResult<ReadSnapshot> {
    read_snapshot_with(path, &SNAPSHOT_LIMITS)
}

/// Read and validate a snapshot completely: bounded manifest, exact member
/// set, the database member's length and digest (streamed, not held), and
/// every other member's bytes against every descriptor naming it.
pub fn read_snapshot_with(path: &Path, limits: &SnapshotLimits) -> CodecResult<ReadSnapshot> {
    let file = File::open(path)?;
    let mut zip = ZipArchive::new(file)?;
    if zip.len() > limits.max_members {
        return Err(limit("member count", format!("{} members exceed {}", zip.len(), limits.max_members)));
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
        return Err(invalid("snapshot has no manifest.json"));
    }
    let manifest_bytes = read_entry_bounded(&mut zip, MANIFEST_MEMBER, limits.max_manifest_bytes)?;
    let manifest = parse_manifest(&manifest_bytes)?;
    let mut declared: BTreeSet<String> = BTreeSet::new();
    declared.insert(MANIFEST_MEMBER.into());
    declared.insert(DATABASE_MEMBER.into());
    for asset in manifest.assets.iter().filter(|a| a.promoted) {
        declared.insert(asset.member.clone());
    }
    for file in &manifest.files {
        if !declared.insert(file.member.clone()) {
            return Err(invalid(format!("file member {:?} is declared twice", file.member)));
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
    let (length, digest) = stream_database(&mut zip, limits, |_| Ok(()))?;
    if length != manifest.database.bytes || digest != manifest.database.sha256 {
        return Err(invalid(format!(
            "database member has {length} bytes and digest {digest}; the manifest says {} and {}",
            manifest.database.bytes, manifest.database.sha256
        )));
    }
    let mut members = std::collections::BTreeMap::new();
    let mut total = 0u64;
    let mut check = |name: &str, bytes: u64, sha256: &str, members: &mut std::collections::BTreeMap<String, Vec<u8>>, zip: &mut ZipArchive<File>| -> CodecResult<()> {
        if let Some(existing) = members.get(name) {
            if existing.len() as u64 != bytes || sha256_hex(existing) != sha256 {
                return Err(invalid(format!("member {name} is described twice with different length or digest")));
            }
            return Ok(());
        }
        let read = read_entry_bounded(zip, name, limits.max_member_bytes)?;
        total = total.checked_add(read.len() as u64).ok_or_else(|| invalid("size overflow"))?;
        if total > limits.max_total_member_bytes {
            return Err(limit("total member bytes", format!("{total} bytes")));
        }
        if read.len() as u64 != bytes {
            return Err(invalid(format!("member {name} has {} bytes, the manifest says {bytes}", read.len())));
        }
        let actual = sha256_hex(&read);
        if actual != sha256 {
            return Err(invalid(format!("member {name} digest {actual} does not match the manifest's {sha256}")));
        }
        members.insert(name.to_string(), read);
        Ok(())
    };
    for asset in &manifest.assets {
        check(&asset.member, asset.bytes, &asset.sha256, &mut members, &mut zip)?;
    }
    for file in &manifest.files {
        check(&file.member, file.bytes, &file.sha256, &mut members, &mut zip)?;
    }
    Ok(ReadSnapshot { manifest, members })
}

/// Extract the database member to `target` (created new), verifying its
/// length and digest against `manifest` while streaming; the file is
/// fsynced. A mismatch removes the partial file and fails.
pub fn extract_database(path: &Path, manifest: &Manifest, target: &Path, limits: &SnapshotLimits) -> CodecResult<()> {
    let file = File::open(path)?;
    let mut zip = ZipArchive::new(file)?;
    let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(target)?;
    let result = stream_database(&mut zip, limits, |chunk| output.write_all(chunk));
    match result {
        Ok((length, digest)) if length == manifest.database.bytes && digest == manifest.database.sha256 => {
            output.sync_all()?;
            Ok(())
        }
        Ok(_) => {
            drop(output);
            let _ = std::fs::remove_file(target);
            Err(invalid("database member does not match the manifest while extracting"))
        }
        Err(error) => {
            drop(output);
            let _ = std::fs::remove_file(target);
            Err(error)
        }
    }
}

/// Read only the manifest's format and kind: the read-time dispatch a
/// caller uses before choosing a reader.
pub fn peek_kind(path: &Path) -> CodecResult<(u32, String)> {
    let file = File::open(path)?;
    let mut zip = ZipArchive::new(file)?;
    let bytes = read_entry_bounded(&mut zip, MANIFEST_MEMBER, SNAPSHOT_LIMITS.max_manifest_bytes)?;
    let object: StrictObject = serde_json::from_slice(&bytes).map_err(|e| invalid(format!("manifest: {e}")))?;
    let format = object.0.get("format").and_then(serde_json::Value::as_u64).ok_or_else(|| invalid("manifest has no integer format"))?;
    let kind = object.0.get("archive_kind").and_then(serde_json::Value::as_str).unwrap_or_default().to_string();
    Ok((u32::try_from(format).map_err(|_| invalid("manifest format is out of range"))?, kind))
}
