//! Self-contained project backup and restore archives.

#![allow(clippy::type_complexity)]

use fs2::FileExt;
use rusqlite::{params, params_from_iter, types::Value as SqlValue, Connection, OptionalExtension};
use serde::{
    de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor},
    Deserialize, Serialize,
};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use thiserror::Error;
use uuid::Uuid;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

use super::{Database, DbError};

// Archive limits are intentionally conservative.  They bound both metadata
// parsing and decompression before any archive-controlled size is used for an
// allocation or filesystem write.
const MAX_ARCHIVE_MEMBERS: usize = 4096;
const MAX_TABLE_ROWS: usize = 1_000_000;
// Permit one large segment table plus its related rows, while preventing a
// collection spread across many archive members from growing without bound.
const MAX_TOTAL_TABLE_ROWS: usize = MAX_TABLE_ROWS * 2;
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
const MAX_TABLE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ASSET_BYTES: u64 = 256 * 1024 * 1024;
const MAX_TOTAL_EXPANDED_BYTES: u64 = 512 * 1024 * 1024;
const MAX_COMPRESSION_RATIO: u64 = 200;

#[derive(Clone, Copy)]
struct ArchiveLimits {
    max_members: usize,
    max_manifest_bytes: u64,
    max_table_bytes: u64,
    max_asset_bytes: u64,
    max_total_expanded_bytes: u64,
}

const ARCHIVE_LIMITS: ArchiveLimits = ArchiveLimits {
    max_members: MAX_ARCHIVE_MEMBERS,
    max_manifest_bytes: MAX_MANIFEST_BYTES,
    max_table_bytes: MAX_TABLE_BYTES,
    max_asset_bytes: MAX_ASSET_BYTES,
    max_total_expanded_bytes: MAX_TOTAL_EXPANDED_BYTES,
};

/// Terminal `restore_journal.state`: rollback completed but left rows in
/// place because work the restore does not own still depended on them. The
/// journal's `row_ids` then lists exactly those rows. Recovery never acts on
/// this state again.
const ROLLED_BACK_PARTIAL: &str = "rolled_back_partial";

const TABLES: &[(&str, &str)] = &[
    (
        "clients",
        "id IN (SELECT client_id FROM projects WHERE id = ?1 UNION SELECT client_id FROM translation_memories WHERE tm_type <> 'master' AND id IN (SELECT tm_id FROM project_tm_links WHERE project_id = ?1) UNION SELECT client_id FROM glossaries WHERE id IN (SELECT glossary_id FROM project_glossary_links WHERE project_id = ?1))",
    ),
    ("projects", "id = ?1"),
    ("project_files", "project_id = ?1"),
    ("segments", "project_id = ?1"),
    (
        "translation_memories",
        "id IN (SELECT tm_id FROM project_tm_links WHERE project_id = ?1) AND tm_type <> 'master'",
    ),
    (
        "translation_units",
        "tm_id IN (SELECT tm_id FROM project_tm_links WHERE project_id = ?1 AND tm_id IN (SELECT id FROM translation_memories WHERE tm_type <> 'master'))",
    ),
    (
        "project_tm_links",
        "project_id = ?1 AND tm_id IN (SELECT id FROM translation_memories WHERE tm_type <> 'master')",
    ),
    (
        "glossaries",
        "id IN (SELECT glossary_id FROM project_glossary_links WHERE project_id = ?1)",
    ),
    (
        "glossary_entries",
        "glossary_id IN (SELECT glossary_id FROM project_glossary_links WHERE project_id = ?1)",
    ),
    ("project_glossary_links", "project_id = ?1"),
    (
        "character_cards",
        "project_id = ?1 OR id IN (SELECT character_card_id FROM project_character_cards WHERE project_id = ?1)",
    ),
    ("project_character_cards", "project_id = ?1"),
    (
        "character_card_revisions",
        "card_id IN (SELECT id FROM character_cards WHERE project_id = ?1 OR id IN (SELECT character_card_id FROM project_character_cards WHERE project_id = ?1))",
    ),
    // Retired at schema 11 (speaker tags resolve through character aliases).
    // Format 2's member set is fixed, so the member is still written, empty,
    // and an old archive's rows are converted by the old-archive reader.
    crate::db::legacy_archive::FORMAT2_RETIRED_TABLE,
    ("rework_requests", "project_id = ?1"),
];

#[derive(Debug, Error)]
pub enum ProjectBackupError {
    #[error("database: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("database connection: {0}")]
    Connection(#[from] DbError),
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("archive: {0}")]
    Archive(#[from] zip::result::ZipError),
    #[error("serialization: {0}")]
    Json(#[from] serde_json::Error),
    #[error("project {0} was not found")]
    NotFound(Uuid),
    #[error("invalid backup archive: {0}")]
    Invalid(String),
}

pub type ProjectBackupResult<T> = Result<T, ProjectBackupError>;

struct RestoreCleanup {
    temp: Option<PathBuf>,
    destination: Option<PathBuf>,
    marker: Option<PathBuf>,
    marker_lock: Option<File>,
    committed: bool,
    owner_token: Option<String>,
    reservation: Option<PathBuf>,
    destination_lock: Option<PathBuf>,
    reservation_handle: Option<OwnedLock>,
    destination_lock_handle: Option<OwnedLock>,
    restore_id: Option<String>,
    publish_path: Option<PathBuf>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PendingRestore {
    restore_id: String,
    token: String,
    #[serde(default)]
    destination: Option<String>,
    #[serde(default)]
    publish_path: Option<String>,
}

struct TempFileGuard(Option<PathBuf>);

impl TempFileGuard {
    fn new() -> Self {
        Self(None)
    }

    fn arm(&mut self, path: &Path) {
        self.0 = Some(path.to_path_buf());
    }

    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl Drop for RestoreCleanup {
    fn drop(&mut self) {
        self.marker_lock.take();
        if let Some(lock) = self.reservation_handle.take() {
            lock.release();
        }
        if let Some(lock) = self.destination_lock_handle.take() {
            lock.release();
        }
        if self.committed {
            return;
        }
        if let Some(path) = self.temp.take() {
            let token = self.owner_token.as_deref().unwrap_or_default();
            let _ = remove_owned_directory(&path, token);
        }
        if let Some(path) = self.destination.take() {
            let token = self.owner_token.as_deref().unwrap_or_default();
            let _ = remove_owned_directory(&path, token);
        }
        if let Some(path) = self.marker.take() {
            let _ = std::fs::remove_file(path);
        }
        if let Some(path) = self.reservation.take() {
            remove_owned_reservation(&path, self.owner_token.as_deref().unwrap_or_default());
        }
        if let Some(path) = self.destination_lock.take() {
            remove_owned_reservation(&path, self.owner_token.as_deref().unwrap_or_default());
        }
    }
}

#[derive(Debug, Serialize)]
struct ArchiveTable {
    name: String,
    rows: Vec<BTreeMap<String, serde_json::Value>>,
}

// Do not derive this implementation: serde's default sequence visitor asks
// for a complete Vec and only then gives restore admission a chance to inspect
// it.  An archive is attacker-controlled, so the row limit must be checked as
// each sequence element is decoded.
impl<'de> Deserialize<'de> for ArchiveTable {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserialize_archive_table_with_limit(
            deserializer,
            MAX_TABLE_ROWS,
            "table exceeds the row limit",
        )
    }
}

struct ArchiveTableVisitor {
    max_rows: usize,
    row_limit_message: &'static str,
}

impl<'de> Visitor<'de> for ArchiveTableVisitor {
    type Value = ArchiveTable;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("an archive table object")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut name = None;
        let mut rows = None;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "name" => {
                    if name.is_some() {
                        return Err(de::Error::duplicate_field("name"));
                    }
                    name = Some(map.next_value::<String>()?);
                }
                "rows" => {
                    if rows.is_some() {
                        return Err(de::Error::duplicate_field("rows"));
                    }
                    rows = Some(map.next_value_seed(LimitedRowsSeed {
                        max_rows: self.max_rows,
                        row_limit_message: self.row_limit_message,
                    })?);
                }
                _ => {
                    let _: IgnoredAny = map.next_value()?;
                }
            }
        }
        let name = name.ok_or_else(|| de::Error::missing_field("name"))?;
        let rows = rows.ok_or_else(|| de::Error::missing_field("rows"))?;
        Ok(ArchiveTable { name, rows })
    }
}

fn deserialize_archive_table_with_limit<'de, D>(
    deserializer: D,
    max_rows: usize,
    row_limit_message: &'static str,
) -> Result<ArchiveTable, D::Error>
where
    D: serde::Deserializer<'de>,
{
    deserializer.deserialize_map(ArchiveTableVisitor {
        max_rows,
        row_limit_message,
    })
}

struct LimitedRowsSeed {
    max_rows: usize,
    row_limit_message: &'static str,
}

impl<'de> DeserializeSeed<'de> for LimitedRowsSeed {
    type Value = Vec<BTreeMap<String, serde_json::Value>>;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct LimitedRowsVisitor {
            max_rows: usize,
            row_limit_message: &'static str,
        }

        impl<'de> Visitor<'de> for LimitedRowsVisitor {
            type Value = Vec<BTreeMap<String, serde_json::Value>>;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("an archive table row array")
            }

            fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut rows = Vec::new();
                let mut index = 0usize;
                while let Some(row) = sequence.next_element_seed(LimitedRowSeed {
                    index,
                    max_rows: self.max_rows,
                    row_limit_message: self.row_limit_message,
                })? {
                    rows.push(row);
                    index += 1;
                }
                Ok(rows)
            }
        }

        deserializer.deserialize_seq(LimitedRowsVisitor {
            max_rows: self.max_rows,
            row_limit_message: self.row_limit_message,
        })
    }
}

struct LimitedRowSeed {
    index: usize,
    max_rows: usize,
    row_limit_message: &'static str,
}

impl<'de> DeserializeSeed<'de> for LimitedRowSeed {
    type Value = BTreeMap<String, serde_json::Value>;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        if self.index >= self.max_rows {
            return Err(de::Error::custom(format!(
                "{} of {}",
                self.row_limit_message, self.max_rows
            )));
        }
        BTreeMap::deserialize(deserializer)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ManifestAsset {
    table: String,
    row_id: String,
    member: String,
    restored_path: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct ArchiveManifest {
    format: u32,
    project_id: String,
    assets: Vec<ManifestAsset>,
}

/// Write the selected project and all project-owned/link-owned data to a zip archive.
pub fn backup_project(
    db: &Database,
    project_id: Uuid,
    destination: &Path,
) -> ProjectBackupResult<()> {
    let mut conn = db.get()?;
    let read_tx = conn.transaction()?;
    let id = project_id.to_string();
    let mut tables = Vec::new();
    let mut total_rows = 0usize;
    for (name, predicate) in TABLES {
        let rows = if crate::db::legacy_archive::is_format2_retired_table(name) {
            Vec::new()
        } else {
            dump_rows(&read_tx, name, predicate, &id)?
        };
        total_rows = total_rows
            .checked_add(rows.len())
            .ok_or_else(|| ProjectBackupError::Invalid("archive row count overflow".into()))?;
        if total_rows > MAX_TOTAL_TABLE_ROWS {
            return Err(ProjectBackupError::Invalid(
                "archive exceeds the aggregate row limit".into(),
            ));
        }
        tables.push(ArchiveTable {
            name: (*name).into(),
            rows,
        });
    }
    augment_tables_from_project_settings(&read_tx, &id, &mut tables)?;
    if tables
        .iter()
        .find(|table| table.name == "projects")
        .map(|table| table.rows.is_empty())
        .unwrap_or(true)
    {
        return Err(ProjectBackupError::NotFound(project_id));
    }
    let mut assets: Vec<(PathBuf, ManifestAsset)> = Vec::new();
    if let Some(project) = read_json_row(&id, &read_tx, "projects")? {
        if let Some(root) = project.get("path").and_then(|v| v.as_str()) {
            let mut used = HashSet::new();
            for (source, row_id, relative, prefix, table) in asset_paths(&read_tx, &id, root)? {
                let restored = if prefix == "files" {
                    relative.to_string_lossy().replace('\\', "/")
                } else {
                    format!("avatars/{}", relative.to_string_lossy().replace('\\', "/"))
                };
                let mut restored_path = restored.clone();
                if !used.insert(restored_path.clone()) {
                    restored_path = format!(
                        "{}-{}",
                        restored,
                        &blake3::hash(row_id.as_bytes()).to_hex()[..12]
                    );
                    if !used.insert(restored_path.clone()) {
                        return Err(ProjectBackupError::Invalid(
                            "duplicate asset identity".into(),
                        ));
                    }
                }
                let member = if prefix == "files" {
                    format!("assets/files/{restored_path}")
                } else {
                    format!("assets/{restored_path}")
                };
                assets.push((
                    source,
                    ManifestAsset {
                        table: table.into(),
                        row_id,
                        member,
                        restored_path,
                    },
                ));
            }
        }
    }
    // Duplicate source relative paths are made unique deterministically and
    // the archived DB rows are rewritten to the exact restored paths.
    if let Some(table) = tables.iter_mut().find(|t| t.name == "project_files") {
        for row in &mut table.rows {
            if let Some(id) = row.get("id").and_then(|v| v.as_str()) {
                if let Some(asset) = assets
                    .iter()
                    .find(|(_, a)| a.table == "project_files" && a.row_id == id)
                {
                    row.insert("relative_path".into(), asset.1.restored_path.clone().into());
                }
            }
        }
    }
    validate_archive_destination(db, destination)?;
    let temp = destination.with_extension(format!("tmp-{}", Uuid::new_v4()));
    let asset_handles = assets
        .iter()
        .map(|(source, _)| File::open(source))
        .collect::<std::io::Result<Vec<_>>>()?;
    let mut temp_guard = write_backup_archive_with_authenticated_assets(
        &temp,
        &id,
        &tables,
        &assets,
        &asset_handles,
        ARCHIVE_LIMITS,
    )?;
    read_tx.commit()?;
    sync_parent(&temp)?;
    publish_backup_no_replace(&temp, destination)?;
    // The guard is intentionally retained until this point.  It is harmless
    // after a successful no-replace rename and cleans up copy-fallback temps.
    temp_guard.disarm();
    Ok(())
}

#[cfg(test)]
fn write_backup_archive_with_limits(
    destination: &Path,
    project_id: &str,
    tables: &[ArchiveTable],
    assets: &[(PathBuf, ManifestAsset)],
    limits: ArchiveLimits,
) -> ProjectBackupResult<TempFileGuard> {
    write_backup_archive_with_authenticated_assets(
        destination,
        project_id,
        tables,
        assets,
        &[],
        limits,
    )
}

fn write_backup_archive_with_authenticated_assets(
    destination: &Path,
    project_id: &str,
    tables: &[ArchiveTable],
    assets: &[(PathBuf, ManifestAsset)],
    asset_handles: &[File],
    limits: ArchiveLimits,
) -> ProjectBackupResult<TempFileGuard> {
    let member_count = 1usize
        .checked_add(tables.len())
        .and_then(|count| count.checked_add(assets.len()))
        .ok_or_else(|| ProjectBackupError::Invalid("archive member count overflow".into()))?;
    if member_count > limits.max_members {
        return Err(ProjectBackupError::Invalid(
            "backup archive contains too many members".into(),
        ));
    }

    let manifest = ArchiveManifest {
        format: 2,
        project_id: project_id.to_owned(),
        assets: assets
            .iter()
            .map(|(_, asset)| ManifestAsset {
                table: asset.table.clone(),
                row_id: asset.row_id.clone(),
                member: asset.member.clone(),
                restored_path: asset.restored_path.clone(),
            })
            .collect(),
    };
    let mut expanded_total = 0u64;
    let manifest_bytes = serialize_json_with_budget(
        &manifest,
        limits.max_manifest_bytes,
        true,
        &mut expanded_total,
        limits.max_total_expanded_bytes,
        "backup exceeds the total expanded size limit",
    )?;

    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let mut temp_guard = TempFileGuard::new();
    temp_guard.arm(destination);
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("manifest.json", options)?;
    zip.write_all(&manifest_bytes)?;
    for table in tables {
        let encoded = serialize_json_with_budget(
            table,
            limits.max_table_bytes,
            false,
            &mut expanded_total,
            limits.max_total_expanded_bytes,
            "backup exceeds the total expanded size limit",
        )
        .map_err(|error| match error {
            ProjectBackupError::Invalid(message)
                if message == "serialized archive entry exceeds the size limit" =>
            {
                ProjectBackupError::Invalid(format!(
                    "backup table {} exceeds the size limit",
                    table.name
                ))
            }
            other => other,
        })?;
        zip.start_file(format!("{}.json", table.name), options)?;
        zip.write_all(&encoded)?;
    }
    for (index, (source, asset)) in assets.iter().enumerate() {
        let size = if let Some(handle) = asset_handles.get(index) {
            handle.metadata()?.len()
        } else {
            std::fs::metadata(source)?.len()
        };
        if size == 0 {
            return Err(ProjectBackupError::Invalid(format!(
                "required asset is empty: {}",
                source.display()
            )));
        }
        if size > limits.max_asset_bytes {
            return Err(ProjectBackupError::Invalid(format!(
                "asset exceeds the size limit: {}",
                source.display()
            )));
        }
        add_expanded_bytes(
            &mut expanded_total,
            size,
            limits.max_total_expanded_bytes,
            "backup assets exceed the total expanded size limit",
        )?;
        zip.start_file(&asset.member, options)?;
        let mut input = if let Some(handle) = asset_handles.get(index) {
            handle.try_clone()?
        } else {
            File::open(source)?
        };
        copy_limited(&mut input, &mut zip, limits.max_asset_bytes, size)?;
    }
    let archive = zip.finish()?;
    archive.sync_all()?;
    Ok(temp_guard)
}

fn serialize_json_with_budget<T: Serialize>(
    value: &T,
    max_bytes: u64,
    pretty: bool,
    expanded_total: &mut u64,
    max_total: u64,
    total_error: &str,
) -> ProjectBackupResult<Vec<u8>> {
    let remaining = max_total
        .checked_sub(*expanded_total)
        .ok_or_else(|| ProjectBackupError::Invalid(total_error.into()))?;
    let effective_max = max_bytes.min(remaining);
    let encoded = serialize_json_limited(value, effective_max, pretty).map_err(|error| {
        if remaining < max_bytes
            && matches!(
                &error,
                ProjectBackupError::Invalid(message)
                    if message == "serialized archive entry exceeds the size limit"
            )
        {
            ProjectBackupError::Invalid(total_error.into())
        } else {
            error
        }
    })?;
    add_expanded_bytes(
        expanded_total,
        encoded.len() as u64,
        max_total,
        total_error,
    )?;
    Ok(encoded)
}

fn add_expanded_bytes(
    expanded_total: &mut u64,
    bytes: u64,
    max_total: u64,
    error_message: &str,
) -> ProjectBackupResult<()> {
    let next = expanded_total
        .checked_add(bytes)
        .ok_or_else(|| ProjectBackupError::Invalid("archive expanded size overflow".into()))?;
    if next > max_total {
        return Err(ProjectBackupError::Invalid(error_message.into()));
    }
    *expanded_total = next;
    Ok(())
}

fn read_json_row(
    id: &str,
    conn: &Connection,
    table: &str,
) -> ProjectBackupResult<Option<BTreeMap<String, serde_json::Value>>> {
    Ok(dump_rows(conn, table, "id = ?1", id)?.into_iter().next())
}

fn asset_paths(
    conn: &Connection,
    id: &str,
    root: &str,
) -> ProjectBackupResult<Vec<(PathBuf, String, PathBuf, &'static str, &'static str)>> {
    let mut paths = Vec::new();
    let root_path = Path::new(root);
    let canonical_root = root_path.canonicalize().map_err(|_| {
        ProjectBackupError::Invalid("project asset root is unavailable".into())
    })?;
    for row in dump_rows(conn, "project_files", "project_id = ?1", id)? {
        let row_id = row
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ProjectBackupError::Invalid("project file has invalid id".into()))?;
        let raw = row
            .get("relative_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                ProjectBackupError::Invalid("project file has missing or non-string path".into())
            })?;
        let path = safe_relative(raw)
            .ok_or_else(|| ProjectBackupError::Invalid("project file has unsafe path".into()))?;
        let source = root_path.join(&path);
        if !source.is_file() {
            return Err(ProjectBackupError::Invalid(format!(
                "project asset is missing: {}",
                source.display()
            )));
        }
        let canonical_source = source.canonicalize().map_err(|_| {
            ProjectBackupError::Invalid("project asset is unavailable".into())
        })?;
        if !canonical_source.starts_with(&canonical_root) {
            return Err(ProjectBackupError::Invalid(
                "project asset resolves outside project root".into(),
            ));
        }
        paths.push((canonical_source, row_id.to_owned(), path, "files", "project_files"));
    }
    for row in dump_rows(conn, "character_cards", "project_id = ?1 OR id IN (SELECT character_card_id FROM project_character_cards WHERE project_id = ?1)", id)? {
        let row_id = row
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ProjectBackupError::Invalid("character card has invalid id".into()))?;
        if let Some(raw) = row.get("avatar_path").filter(|v| !v.is_null()) {
            let value = raw
                .as_str()
                .ok_or_else(|| ProjectBackupError::Invalid("avatar path is not a string".into()))?;
            let path = PathBuf::from(value);
            if !path.is_file() {
                return Err(ProjectBackupError::Invalid(format!(
                    "avatar asset is missing: {}",
                    path.display()
                )));
            }
            let canonical_path = path.canonicalize().map_err(|_| {
                ProjectBackupError::Invalid("avatar asset is unavailable".into())
            })?;
            let relative = path
                .strip_prefix(root_path)
                .ok()
                .and_then(|value| safe_relative(value.to_string_lossy().as_ref()))
                .or_else(|| {
                    path.file_name()
                        .and_then(|value| safe_relative(value.to_string_lossy().as_ref()))
                })
                .ok_or_else(|| {
                    ProjectBackupError::Invalid(format!("unsafe avatar path: {}", path.display()))
                })?;
            paths.push((
                canonical_path,
                row_id.to_owned(),
                relative,
                "avatars",
                "character_cards",
            ));
        }
    }
    Ok(paths)
}

fn safe_relative(value: &str) -> Option<PathBuf> {
    // A colon in any component can name an NTFS alternate data stream.  Keep
    // archive asset paths portable and reject it on every host, before a
    // restore has a chance to materialize the path on Windows.
    if value.contains(':') {
        return None;
    }
    let path = PathBuf::from(value);
    if path.is_absolute()
        || path.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        None
    } else {
        Some(path)
    }
}

/// Restore a project archive in one transaction. ID collisions are rejected to
/// avoid replacing rows or cascading into another project/shared TM.
pub fn restore_project(db: &Database, archive: &Path) -> ProjectBackupResult<Uuid> {
    restore_project_to(db, archive, None)
}

/// Restore an archive, rewriting the project path and extracting portable assets
/// under `portable_path` rather than retaining the source machine's absolute path.
pub fn restore_project_to(
    db: &Database,
    archive: &Path,
    portable_path: Option<&Path>,
) -> ProjectBackupResult<Uuid> {
    if portable_path.is_some() && db.path() != Path::new(":memory:") {
        recover_pending_restores(db)?;
    }
    validate_archive_source(db, archive)?;
    let file = File::open(archive)?;
    let mut zip = ZipArchive::new(file)?;
    let limits = ARCHIVE_LIMITS;
    if zip.len() > limits.max_members {
        return Err(ProjectBackupError::Invalid(
            "archive contains too many members".into(),
        ));
    }
    let mut member_names = HashSet::new();
    for name in zip.file_names() {
        if !member_names.insert(name.to_string()) {
            return Err(ProjectBackupError::Invalid(format!(
                "archive contains duplicate member: {name}"
            )));
        }
    }
    let mut expanded_total = 0u64;
    let manifest_bytes = read_zip_entry_limited(
        &mut zip,
        "manifest.json",
        limits.max_manifest_bytes,
        &mut expanded_total,
        limits,
    )?;
    // L14-05 seam (i): read-time format dispatch. A format-3 archive, and
    // every later format, belongs to the successor reader
    // (`services::archive`); this reader never guesses at it.
    #[derive(Deserialize)]
    struct ManifestFormat {
        format: u32,
    }
    let declared_format: ManifestFormat = serde_json::from_slice(&manifest_bytes)
        .map_err(|_| ProjectBackupError::Invalid("manifest is corrupt".into()))?;
    if declared_format.format >= crate::db::project_archive_v3::ARCHIVE_FORMAT {
        return Err(ProjectBackupError::Invalid(format!(
            "format {} project archive: this reader serves format 2 only; restore it through the successor reader",
            declared_format.format
        )));
    }
    let archive_manifest: ArchiveManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|_| ProjectBackupError::Invalid("manifest is corrupt".into()))?;
    let member_count = 1usize
        .checked_add(TABLES.len())
        .and_then(|count| count.checked_add(archive_manifest.assets.len()))
        .ok_or_else(|| ProjectBackupError::Invalid("archive member count overflow".into()))?;
    if member_count > limits.max_members {
        return Err(ProjectBackupError::Invalid(
            "archive contains too many members".into(),
        ));
    }
    if zip.len() != member_count {
        return Err(ProjectBackupError::Invalid(
            "archive contains an unexpected member count".into(),
        ));
    }
    if archive_manifest.format != 2 {
        return Err(ProjectBackupError::Invalid(
            "unsupported manifest format".into(),
        ));
    }
    let project_id: Uuid = archive_manifest
        .project_id
        .parse()
        .map_err(|_| ProjectBackupError::Invalid("manifest has invalid project_id".into()))?;
    let mut declared_asset_total = 0u64;
    for asset in &archive_manifest.assets {
        let Some(relative_member) = asset.member.strip_prefix("assets/") else {
            return Err(ProjectBackupError::Invalid(format!(
                "missing or unsafe asset member: {}",
                asset.member
            )));
        };
        if (asset.table != "project_files" && asset.table != "character_cards")
            || asset.row_id.is_empty()
            || safe_relative(relative_member)
                .is_none_or(|path| path.as_os_str().is_empty())
            || safe_relative(&asset.restored_path)
                .is_none_or(|path| path.as_os_str().is_empty())
        {
            return Err(ProjectBackupError::Invalid(format!(
                "missing or unsafe asset member: {}",
                asset.member
            )));
        }
        let entry = zip.by_name(&asset.member)?;
        check_zip_entry_limits(
            &asset.member,
            entry.size(),
            entry.compressed_size(),
            limits.max_asset_bytes,
        )?;
        let declared = entry.size();
        declared_asset_total = declared_asset_total
            .checked_add(declared)
            .ok_or_else(|| ProjectBackupError::Invalid("archive expanded size overflow".into()))?;
        if expanded_total
            .checked_add(declared_asset_total)
            .is_none_or(|total| total > limits.max_total_expanded_bytes)
        {
            return Err(ProjectBackupError::Invalid(
                "archive exceeds the total expanded size limit".into(),
            ));
        }
    }
    let mut conn = db.get()?;
    // Reject ID collisions before creating any durable restore state.
    let collision: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM projects WHERE id=?1)",
        [project_id.to_string()],
        |row| row.get(0),
    )?;
    if collision {
        return Err(ProjectBackupError::Invalid("project ID collision".into()));
    }
    let mut decoded = Vec::new();
    let mut remaining_rows = MAX_TOTAL_TABLE_ROWS;
    for (name, _) in TABLES {
        let member = format!("{name}.json");
        let table = read_zip_table_limited(
            &mut zip,
            &member,
            limits.max_table_bytes,
            &mut expanded_total,
            limits,
            &mut remaining_rows,
        )?;
        decoded.push(((*name).to_string(), table));
    }
    if expanded_total
        .checked_add(declared_asset_total)
        .is_none_or(|total| total > limits.max_total_expanded_bytes)
    {
        return Err(ProjectBackupError::Invalid(
            "archive exceeds the total expanded size limit".into(),
        ));
    }
    validate_archive_ownership(&decoded, project_id)?;
    reject_master_translation_memories(&decoded)?;
    validate_manifest_assets(&archive_manifest.assets, &decoded, &mut zip)?;
    let mut row_ids = Vec::<JournalRow>::new();
    let mut cleanup = if let Some(destination) = portable_path {
        if destination.exists() {
            return Err(ProjectBackupError::Invalid(
                "restore destination must not exist".into(),
            ));
        }
        let restore_id = Uuid::new_v4();
        let token = Uuid::new_v4().to_string();
        let root = db
            .path()
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(".housecat-restores");
        std::fs::create_dir_all(&root)?;
        let publish_path = destination
            .parent()
            .ok_or_else(|| std::io::Error::other("destination has no parent"))?
            .join(format!(".housecat-restore-publish-{restore_id}"));
        let marker = root.join(format!("{restore_id}.json"));
        // Publish the authenticated marker before creating staging or taking
        // locks.  Startup recovery can now distinguish an active pre-journal
        // restore from abandoned work if the process dies during extraction.
        let pending = PendingRestore {
            restore_id: restore_id.to_string(),
            token: token.clone(),
            destination: Some(destination.to_string_lossy().to_string()),
            publish_path: Some(publish_path.to_string_lossy().to_string()),
        };
        let mut guard = RestoreCleanup {
            temp: None,
            destination: None,
            marker: Some(marker.clone()),
            marker_lock: None,
            committed: false,
            owner_token: Some(token.clone()),
            reservation: None,
            destination_lock: None,
            reservation_handle: None,
            destination_lock_handle: None,
            restore_id: Some(restore_id.to_string()),
            publish_path: Some(publish_path.clone()),
        };
        let mut marker_file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&marker)?;
        serde_json::to_writer(&mut marker_file, &pending)?;
        marker_file.lock_exclusive()?;
        marker_file.sync_all()?;
        guard.marker_lock = Some(marker_file);
        sync_parent(&marker)?;
        let temp = root.join(restore_id.to_string());
        std::fs::create_dir(&temp)?;
        guard.temp = Some(temp.clone());
        let owner_path = temp.join(".housecat-restore-owner");
        let mut owner_file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&owner_path)?;
        owner_file.write_all(token.as_bytes())?;
        owner_file.sync_all()?;
        drop(owner_file);
        let mut extracted_total = expanded_total;
        let result: ProjectBackupResult<()> = (|| {
            for declared in &archive_manifest.assets {
                let mut entry = zip.by_name(&declared.member)?;
                let relative = declared.member.strip_prefix("assets/").ok_or_else(|| {
                    ProjectBackupError::Invalid("unsafe asset path".into())
                })?;
                check_zip_entry_limits(
                    &declared.member,
                    entry.size(),
                    entry.compressed_size(),
                    limits.max_asset_bytes,
                )?;
                let declared_size = entry.size();
                let mut parts = relative.splitn(2, '/');
                let Some(kind) = parts.next() else {
                    continue;
                };
                let Some(asset) = parts.next().and_then(safe_relative) else {
                    return Err(ProjectBackupError::Invalid("unsafe asset path".into()));
                };
                if kind != "files" && kind != "avatars" {
                    return Err(ProjectBackupError::Invalid("unknown asset type".into()));
                }
                let remaining_total = limits
                    .max_total_expanded_bytes
                    .checked_sub(extracted_total)
                    .ok_or_else(|| {
                        ProjectBackupError::Invalid(
                            "archive exceeds the total expanded size limit".into(),
                        )
                    })?;
                if declared_size > remaining_total {
                    return Err(ProjectBackupError::Invalid(
                        "archive exceeds the total expanded size limit".into(),
                    ));
                }
                let next_extracted_total = extracted_total
                    .checked_add(declared_size)
                    .ok_or_else(|| ProjectBackupError::Invalid("archive expanded size overflow".into()))?;
                let target = if kind == "files" {
                    temp.join(&asset)
                } else {
                    temp.join(kind).join(asset)
                };
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut output = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(target)?;
                let copied = copy_limited(
                    &mut entry,
                    &mut output,
                    limits.max_asset_bytes.min(remaining_total),
                    declared_size,
                )?;
                debug_assert_eq!(copied, declared_size);
                output.sync_all()?;
                durability_checkpoint(DurabilityPoint::ExtractedFile)?;
                extracted_total = next_extracted_total;
            }
            sync_tree(&temp)?;
            durability_checkpoint(DurabilityPoint::ExtractedDirectory)?;
            sync_parent(&temp)?;
            Ok(())
        })();
        result?;
        // Acquire the destination reservation before inserting the journal so
        // every failure is covered by RestoreCleanup and cannot leave stale
        // recovery state behind.
        let reservation = reservation_path(db, destination, &restore_id.to_string())?;
        let reservation_handle = acquire_owned_lock_handle(&reservation, &token)?;
        guard.reservation = Some(reservation);
        guard.reservation_handle = Some(reservation_handle);
        let destination_lock = destination_lock_path(db, destination)?;
        let destination_lock_handle = acquire_owned_lock_handle(&destination_lock, &token)?;
        guard.destination_lock = Some(destination_lock);
        guard.destination_lock_handle = Some(destination_lock_handle);
        guard
    } else {
        RestoreCleanup {
            temp: None,
            destination: None,
            marker: None,
            marker_lock: None,
            committed: false,
            owner_token: None,
            reservation: None,
            destination_lock: None,
            reservation_handle: None,
            destination_lock_handle: None,
            restore_id: None,
            publish_path: None,
        }
    };
    // L14-06: format-2 presence lift on schema 10. The row-decode check
    // below demands every destination column; a schema-9 archive's
    // segments lack target_present, so the three populations are settled
    // here first (B1 rule) and a mixed table is rejected as a whole.
    for (name, table) in &mut decoded {
        if name == "segments" {
            lift_format2_segment_presence(&mut table.rows)?;
        }
    }
    // Schema 11: every card gains its character columns and the retired
    // speaker-link member becomes project aliases, with the v11 migration's
    // own conversion (`legacy_archive::upgrade_format2`). The rows it makes
    // are inserted and journaled like every archived row.
    {
        let retired = decoded
            .iter()
            .position(|(name, _)| crate::db::legacy_archive::is_format2_retired_table(name));
        let links = retired.map(|index| decoded.remove(index).1.rows).unwrap_or_default();
        let cards_at = decoded
            .iter()
            .position(|(name, _)| name == "character_cards")
            .ok_or_else(|| ProjectBackupError::Invalid("missing table character_cards".into()))?;
        let additions = crate::db::legacy_archive::upgrade_format2(
            &project_id.to_string(),
            &mut decoded[cards_at].1.rows,
            &links,
            &Format2Live(&conn),
        )
        .map_err(ProjectBackupError::Invalid)?;
        let [characters, phases] = crate::db::legacy_archive::FORMAT2_SHEET_TABLES;
        decoded.insert(cards_at, (phases.into(), ArchiveTable { name: phases.into(), rows: additions.phases }));
        decoded.insert(cards_at, (characters.into(), ArchiveTable { name: characters.into(), rows: additions.characters }));
        let [project_characters, aliases] = crate::db::legacy_archive::FORMAT2_ALIAS_TABLES;
        decoded.push((
            project_characters.into(),
            ArchiveTable { name: project_characters.into(), rows: additions.project_characters },
        ));
        decoded.push((aliases.into(), ArchiveTable { name: aliases.into(), rows: additions.aliases }));
    }
    let read_conn = &conn;
    let mut reconciled = HashSet::<(String, String)>::new();
    for (name, table) in &decoded {
        let checks_ids = matches!(
            name.as_str(),
            "projects"
                | "project_files"
                | "segments"
                | "translation_memories"
                | "translation_units"
                | "glossaries"
                | "glossary_entries"
                | "character_cards"
                | "clients"
        );
        let required_columns = table_columns(read_conn, name)?;
        for row in &table.rows {
            if required_columns.iter().any(|column| !row.contains_key(column)) {
                return Err(ProjectBackupError::Invalid(format!(
                    "{name} row is missing required columns"
                )));
            }
            let Some(key) = archive_row_key(name, row)? else {
                if checks_ids {
                    return Err(ProjectBackupError::Invalid(format!("{name} row is missing id")));
                }
                continue;
            };
            if let Some(existing) = existing_row_matches(read_conn, name, row, &key)? {
                if is_reconcilable_table(name) {
                    if !existing {
                        return Err(ProjectBackupError::Invalid(format!(
                            "conflicting shared resource in {name} for {key}"
                        )));
                    }
                    reconciled.insert((name.clone(), key));
                } else {
                    return Err(ProjectBackupError::Invalid(format!(
                        "collision in {name} for {key}"
                    )));
                }
            }
        }
    }
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    // Revalidate every identity under the write transaction. A resource can
    // be adopted or changed between the read-only preflight and this point;
    // never insert over that race or reconcile a payload no longer identical.
    for (name, table) in &decoded {
        for row in &table.rows {
            let Some(key) = archive_row_key(name, row)? else {
                continue;
            };
            if let Some(existing) = existing_row_matches(&tx, name, row, &key)? {
                if !is_reconcilable_table(name) || !existing {
                    return Err(ProjectBackupError::Invalid(format!(
                        "conflicting resource in {name} for {key}"
                    )));
                }
                reconciled.insert((name.clone(), key));
            }
        }
    }
    // Parents first, then children; foreign keys remain enabled throughout.
    for (name, mut table) in decoded {
        let converted = crate::db::legacy_archive::FORMAT2_SHEET_TABLES
            .iter()
            .chain(&crate::db::legacy_archive::FORMAT2_ALIAS_TABLES)
            .any(|allowed| *allowed == name);
        if table.name != name || !(converted || TABLES.iter().any(|(allowed, _)| *allowed == name)) {
            return Err(ProjectBackupError::Invalid(format!(
                "unsupported archive table: {}",
                table.name
            )));
        }
        if name == "projects" {
            if let Some(path) = portable_path {
                if let Some(row) = table.rows.first_mut() {
                    row.insert("path".into(), path.to_string_lossy().into_owned().into());
                }
            }
        }
        if name == "character_cards" {
            // Archives may contain a card canonically owned by another
            // project but linked to this project. On restore the archived
            // project is self-contained, so make it the canonical owner while
            // retaining every archived live relation below.
            for row in &mut table.rows {
                row.insert("project_id".into(), project_id.to_string().into());
            }
            if let Some(path) = portable_path {
                for row in &mut table.rows {
                    if row.get("avatar_path").is_some_and(|v| !v.is_null()) {
                        let row_id = row.get("id").and_then(|v| v.as_str()).ok_or_else(|| {
                            ProjectBackupError::Invalid("character card has invalid id".into())
                        })?;
                        let asset = archive_manifest
                            .assets
                            .iter()
                            .find(|a| a.table == "character_cards" && a.row_id == row_id)
                            .ok_or_else(|| {
                                ProjectBackupError::Invalid(
                                    "manifest missing character card avatar".into(),
                                )
                            })?;
                        row.insert(
                            "avatar_path".into(),
                            path.join(&asset.restored_path)
                                .to_string_lossy()
                                .into_owned()
                                .into(),
                        );
                    }
                }
            }
        }
        for row in table.rows {
            let key = archive_row_key(&name, &row)?;
            if key
                .as_ref()
                .is_some_and(|key| reconciled.contains(&(name.clone(), key.clone())))
            {
                continue;
            }
            let columns: Vec<_> = row.keys().map(String::as_str).collect();
            let allowed_columns = table_columns(&tx, &name)?;
            if columns
                .iter()
                .any(|column| !allowed_columns.iter().any(|allowed| allowed == column))
            {
                return Err(ProjectBackupError::Invalid(format!(
                    "unsupported column in {name}"
                )));
            }
            let placeholders = (1..=columns.len())
                .map(|i| format!("?{i}"))
                .collect::<Vec<_>>()
                .join(",");
            let sql = format!(
                "INSERT INTO {} ({}) VALUES ({})",
                name,
                columns
                    .iter()
                    .map(|column| quote_identifier(column))
                    .collect::<Result<Vec<_>, _>>()?
                    .join(","),
                placeholders
            );
            let values = columns
                .iter()
                .map(|c| {
                    row.get(*c).ok_or_else(|| {
                        ProjectBackupError::Invalid(format!(
                            "missing value for column {c} in {name}"
                        ))
                    })
                    .and_then(json_to_sql)
                })
                .collect::<Result<Vec<_>, _>>()?;
            tx.execute(&sql, params_from_iter(values))?;
            // Sheet characters and phases made by the old-archive conversion
            // are not journaled (see `legacy_archive::Format2Additions`).
            let unjournaled = crate::db::legacy_archive::FORMAT2_SHEET_TABLES.contains(&name.as_str());
            if let Some(key) = key.filter(|_| !unjournaled) {
                row_ids.push(JournalRow {
                    table: name.clone(),
                    key,
                    row: Some(row.clone()),
                });
            }
        }
    }
    // The journal is part of the same transaction as every restored row.  Any
    // FK, schema, or non-project identity collision rolls back both data and
    // the recovery record together.
    if let Some(id) = cleanup.restore_id.as_deref() {
        let token = cleanup.owner_token.as_deref().unwrap_or_default();
        let destination = portable_path
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        tx.execute(
            "INSERT INTO restore_journal (restore_id,token,project_id,destination,row_ids,publish_path) VALUES (?1,?2,?3,?4,?5,?6)",
            params![id, token, project_id.to_string(), destination, serde_json::to_string(&row_ids)?, cleanup.publish_path.as_ref().map(|path| path.to_string_lossy().to_string())],
        )?;
    }
    if let Err(error) = tx.commit() {
        return Err(ProjectBackupError::Database(error));
    }
    // The pool uses WAL+NORMAL for interactive work.  A restore is an
    // operation-scoped durability boundary: force the committed rows and
    // journal record through a FULL checkpoint before any recovery metadata
    // can be retired. If the barrier fails, retain every marker/staging path
    // so startup recovery can retry it.
    if let Err(error) = database_durability_barrier(&conn) {
        cleanup.committed = true;
        return Err(ProjectBackupError::Database(error));
    }
    cleanup.committed = true;
    let restore_id = cleanup
        .restore_id
        .clone();
    if let Some(id) = &restore_id {
        conn.execute(
            "UPDATE restore_journal SET state='publishing' WHERE restore_id=?1",
            [id],
        )?;
        database_durability_barrier(&conn)?;
    }
    if let (Some(temp), Some(destination)) = (cleanup.temp.take(), portable_path) {
        let reservation = cleanup
            .reservation
            .take()
            .ok_or_else(|| std::io::Error::other("missing restore reservation"))?;
        let publish_path = cleanup.publish_path.clone();
        if let Some(id) = &restore_id {
            conn.execute(
                "UPDATE restore_journal SET publish_state='copying' WHERE restore_id=?1",
                [id],
            )?;
            database_durability_barrier(&conn)?;
        }
        if let Err(error) = publish_staged(&temp, destination, publish_path.as_deref()) {
            if let Some(id) = &restore_id {
                let owner = cleanup
                    .owner_token
                    .as_deref()
                    .is_some_and(|token| destination_owned_by(destination, token));
                // A failure after no-replace promotion can leave an owned
                // destination even though its final directory/parent sync did
                // not complete. Keep it in publishing state so recovery can
                // roll it back. Only rewrite to the sibling staging path when
                // promotion never created the destination.
                let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                if owner {
                    tx.execute(
                        "UPDATE restore_journal SET state='publishing' WHERE restore_id=?1",
                        [id],
                    )?;
                    tx.execute(
                        "UPDATE projects SET path=?1 WHERE id=(SELECT project_id FROM restore_journal WHERE restore_id=?2)",
                        params![destination.to_string_lossy().to_string(), id],
                    )?;
                } else {
                    tx.execute(
                        "UPDATE restore_journal SET state='conflict' WHERE restore_id=?1",
                        [id],
                    )?;
                    tx.execute(
                        "UPDATE projects SET path=?1 WHERE id=(SELECT project_id FROM restore_journal WHERE restore_id=?2)",
                        params![temp.to_string_lossy().to_string(), id],
                    )?;
                }
                tx.commit()?;
                database_durability_barrier(&conn)?;
            }
            return Err(ProjectBackupError::Io(error));
        }
        cleanup.destination = Some(destination.to_path_buf());
        cleanup.reservation = Some(reservation);
    }
    let mut published_retired = false;
    if let (Some(id), Some(destination), Some(marker), Some(token), Some(reservation)) = (
        restore_id.as_deref(),
        cleanup.destination.as_deref(),
        cleanup.marker.as_deref(),
        cleanup.owner_token.as_deref(),
        cleanup.reservation.as_deref(),
    ) {
        match mark_restore_published(&mut conn, id) {
            Ok(1) => {
                if retire_published_restore(
                    &mut conn,
                    id,
                    marker,
                    destination,
                    token,
                    reservation,
                ) {
                    cleanup.marker = None;
                    cleanup.reservation = None;
                    published_retired = true;
                }
            }
            Ok(_) => {
                return Err(ProjectBackupError::Invalid(
                    "restore publication state transition affected no journal row".into(),
                ));
            }
            Err(error) => return Err(error),
        }
    }
    if published_retired || cleanup.destination.is_none() {
        if let Some(lock) = cleanup.destination_lock_handle.take() {
            lock.release();
        }
        cleanup.destination_lock.take();
    }
    Ok(project_id)
}

/// Finish or roll back a post-commit restore interrupted during publication.
pub fn recover_pending_restore(db: &Database, marker: &Path) -> ProjectBackupResult<()> {
    let pending: PendingRestore = serde_json::from_slice(&std::fs::read(marker)?)
        .map_err(|_| ProjectBackupError::Invalid("corrupt pending restore marker".into()))?;
    let root = marker
        .parent()
        .ok_or_else(|| ProjectBackupError::Invalid("marker has no parent".into()))?
        .canonicalize()?;
    let mut conn = db.get()?;
    let journal: Option<(String, String, String, String, String, Option<String>)> = conn
        .query_row(
            "SELECT token,project_id,destination,row_ids,state,publish_path FROM restore_journal WHERE restore_id=?1",
            [&pending.restore_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()?;
    // L14-05 seam (ii): a journal governed by the admission record is the
    // successor's (retain-all recovery); one without stays on this path
    // (contract B2 decision — never both for one journal).
    if crate::services::archive::journal_is_under_admission(&conn, &pending.restore_id)
        .map_err(|error| ProjectBackupError::Invalid(error.to_string()))?
    {
        drop(conn);
        return crate::services::archive::recover_journal_under_admission(db, &pending.restore_id)
            .map(|_| ())
            .map_err(|error| ProjectBackupError::Invalid(error.to_string()));
    }
    let Some((token, project_id, destination_text, row_json, state, journal_publish_path)) =
        journal
    else {
        // The marker itself is the admission lock until the SQL journal is
        // durable. A concurrent recovery pass must not mistake the tiny
        // pre-journal window for abandoned work.
        let marker_file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(marker)?;
        if marker_file.try_lock_exclusive().is_err() {
            return Ok(());
        }
        // A marker can briefly precede its journal during restore admission.
        // If either authenticated reservation still contains an owner (or is
        // actively locked), another restore owns the staging and this recovery
        // pass must leave all three artifacts discoverable.
        let active = pending.destination.as_deref().is_some_and(|destination| {
            let destination = PathBuf::from(destination);
            reservation_path(db, &destination, &pending.restore_id)
                .map(|path| recovery_artifact_is_active(&path))
                .unwrap_or(false)
                || destination_lock_path(db, &destination)
                    .map(|path| recovery_artifact_is_active(&path))
                    .unwrap_or(false)
        });
        if active || root.join(&pending.restore_id).exists() {
            return Ok(());
        }
        let _ = fs2::FileExt::unlock(&marker_file);
        let _ = std::fs::remove_dir_all(root.join(&pending.restore_id));
        // A crash can leave the marker before the journal insert.  Only remove
        // a reservation when its contents prove it belongs to this marker.
        if let Some(destination) = pending.destination.as_deref() {
            let destination = PathBuf::from(destination);
            if let Ok(reservation) = reservation_path(db, &destination, &pending.restore_id) {
                remove_owned_reservation(&reservation, &pending.token);
            }
            if let Ok(lock) = destination_lock_path(db, &destination) {
                remove_owned_reservation(&lock, &pending.token);
            }
        }
        let _ = std::fs::remove_file(marker);
        return Ok(());
    };
    if token != pending.token {
        return Err(ProjectBackupError::Invalid(
            "pending restore token mismatch".into(),
        ));
    }
    if state == ROLLED_BACK_PARTIAL {
        // Terminal record: rollback finished but left rows behind because
        // work the restore does not own still depended on them. The journal
        // keeps their identities for an operator; nothing here may be
        // re-deleted or re-cleaned on a later pass.
        log::warn!("restore rollback retained rows with external dependents");
        return Ok(());
    }
    let destination = PathBuf::from(destination_text);
    let publish_path = journal_publish_path
        .or_else(|| pending.publish_path.clone())
        .map(PathBuf::from);
    if let (Some(marked), Some(recorded)) = (&pending.publish_path, &publish_path) {
        if marked != &recorded.to_string_lossy() {
            return Err(ProjectBackupError::Invalid(
                "pending restore publish path mismatch".into(),
            ));
        }
    }
    if let Some(marked_destination) = pending.destination.as_deref() {
        if marked_destination != destination.to_string_lossy() {
            return Err(ProjectBackupError::Invalid(
                "pending restore destination mismatch".into(),
            ));
        }
    }
    let staging = root.join(&pending.restore_id);
    let reservation = reservation_path(db, &destination, &pending.restore_id)?;
    // Recovery participates in the same lifetime lock as an active restore.
    // Keep both OS handles alive until every journal/filesystem transition is
    // complete; pathname tokens alone cannot serialize two processes.
    let _reservation_lock = acquire_owned_lock_handle(&reservation, &token)?;
    let destination_lock = destination_lock_path(db, &destination)?;
    let _destination_lock = acquire_owned_lock_handle(&destination_lock, &token)?;
    // Cross-device publication builds an unjournaled sibling until its owner
    // sentinel is present, then atomically renames it to publish_path. Remove
    // only the deterministic work path for this authenticated restore.
    if let Some(path) = &publish_path {
        let incomplete = path.with_extension(format!(
            "incomplete-{}",
            blake3::hash(token.trim().as_bytes()).to_hex()
        ));
        if incomplete.exists() {
            let owned = std::fs::read_to_string(incomplete.join(".housecat-restore-owner"))
                .ok()
                .is_some_and(|value| value.trim() == token);
            if owned || !incomplete.join(".housecat-restore-owner").exists() {
                let _ = std::fs::remove_dir_all(incomplete);
            }
        }
    }
    // The destination may be user-selected outside the controlled staging root;
    // it is only ever removed after the journal proves this restore owns it.
    let exists: bool = db.get()?.query_row(
        "SELECT EXISTS(SELECT 1 FROM projects WHERE id=?1)",
        [&project_id],
        |r| r.get(0),
    )?;
    if state == "published" {
        if !exists || !destination.exists() {
            // The committed state is authoritative. Keep the record for a
            // later operator/recovery pass rather than deleting rows or
            // claiming that missing user-selected files were restored.
            log::warn!("committed restore retirement deferred");
            return Ok(());
        }
        if retire_published_restore(
            &mut conn,
            &pending.restore_id,
            marker,
            &destination,
            &token,
            &reservation,
        ) {
            if let Ok(lock) = destination_lock_path(db, &destination) {
                remove_owned_reservation(&lock, &token);
            }
        }
        return Ok(());
    }
    if state == "publishing" && exists && destination_owned_by(&destination, &token) {
        // A no-replace promotion has already created the final destination.
        // The staging path may be gone (normal publication) or may remain
        // because the process stopped before optional staging cleanup. The
        // authenticated final directory is complete; never enter the
        // publishing rollback branch for it.
        finalize_promoted_destination(
            &destination,
            &staging,
            publish_path.as_deref(),
            &token,
        )?;
        match mark_restore_published(&mut conn, &pending.restore_id) {
            Ok(1) => {
                if retire_published_restore(
                    &mut conn,
                    &pending.restore_id,
                    marker,
                    &destination,
                    &token,
                    &reservation,
                ) {
                    if let Ok(lock) = destination_lock_path(db, &destination) {
                        remove_owned_reservation(&lock, &token);
                    }
                }
            }
            Ok(_) => {
                return Err(ProjectBackupError::Invalid(
                    "restore publication state transition affected no journal row".into(),
                ));
            }
            Err(error) => return Err(error),
        }
        return Ok(());
    }
    if !exists && state != "rolling_back" {
        if staging.exists() && staging.join(".housecat-restore-owner").exists() {
            remove_owned_directory(&staging, &token)?;
        }
        remove_owned_reservation(&reservation, &token);
        if let Ok(lock) = destination_lock_path(db, &destination) {
            remove_owned_reservation(&lock, &token);
        }
        conn.execute(
            "DELETE FROM restore_journal WHERE restore_id=?1",
            [&pending.restore_id],
        )?;
        database_durability_barrier(&conn)?;
        let _ = std::fs::remove_file(marker);
        return Ok(());
    }
    if destination.exists() || state == "rolling_back" {
        if state == "conflict" {
            return Err(ProjectBackupError::Invalid(
                "pending restore destination conflict; remove competitor before retry".into(),
            ));
        }
        if state == "publishing"
            && !staging.exists()
            && !destination.join(".housecat-restore-owner").exists()
        {
            // Do not retire a record merely because the ownership sentinel is
            // absent: this could be a competitor, or a crash between a
            // rename and its durable metadata barrier. The published state is
            // the only state in which sentinel retirement is optional.
            return Err(ProjectBackupError::Invalid(
                "pending destination ownership is missing".into(),
            ));
        }
        let owner = destination.join(".housecat-restore-owner");
        if std::fs::read_to_string(&owner).ok().as_deref() != Some(token.as_str()) {
            return Err(ProjectBackupError::Invalid(
                "pending destination is not owned by restore".into(),
            ));
        }
        let ids = journal_rows_from_json(&row_json)?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let changed = tx.execute(
            "UPDATE restore_journal SET state='rolling_back' WHERE restore_id=?1 AND state=?2",
            params![pending.restore_id, state],
        )?;
        if changed != 1 {
            return Err(ProjectBackupError::Invalid(
                "restore journal state changed during recovery".into(),
            ));
        }
        // Children were journaled after their parents, so the reverse walk
        // reaches each parent only after its restore-owned children are gone.
        // Whatever still references the parent at that point belongs to the
        // translator; the schema would cascade it away with the parent, so
        // the parent stays. The cascade set comes from the live schema and is
        // loaded inside the transaction: either every row is checked against
        // it or nothing commits.
        let cascade = CascadeIndex::load(&tx)?;
        let mut retained: Vec<&JournalRow> = Vec::new();
        for row in ids.iter().rev() {
            match journal_row_disposition(&tx, row, &project_id, &cascade)? {
                JournalRowDisposition::Remove => {}
                JournalRowDisposition::Retain => {
                    retained.push(row);
                    continue;
                }
                JournalRowDisposition::Absent => continue,
            }
            let table = &row.table;
            let id = &row.key;
            if table == "character_card_revisions" {
                let (card_id, revision) = id.split_once(':').ok_or_else(|| {
                    ProjectBackupError::Invalid("invalid revision journal identity".into())
                })?;
                let revision: i64 = revision.parse().map_err(|_| {
                    ProjectBackupError::Invalid("invalid revision journal identity".into())
                })?;
                tx.execute(
                    "DELETE FROM character_card_revisions WHERE card_id=?1 AND revision=?2",
                    params![card_id, revision],
                )?;
            } else {
                tx.execute(
                    &format!("DELETE FROM {} WHERE id=?1", quote_identifier(table)?),
                    [id],
                )?;
            }
        }
        retained.reverse();
        let partial = !retained.is_empty();
        if partial {
            // Record what was left behind, in journal order, in the same
            // transaction as the deletions so the record and the rows agree.
            tx.execute(
                "UPDATE restore_journal SET state=?2, row_ids=?3 WHERE restore_id=?1",
                params![
                    pending.restore_id,
                    ROLLED_BACK_PARTIAL,
                    serde_json::to_string(&retained)?
                ],
            )?;
        }
        tx.commit()?;
        database_durability_barrier(&conn)?;
        if destination.exists() {
            // Only rows of the restored project place assets under the
            // destination. If that project survived, keep every asset a
            // surviving row still references and remove only the rest.
            let surviving = if partial {
                surviving_destination_assets(&conn, &project_id, &destination)?
            } else {
                Vec::new()
            };
            if surviving.is_empty() {
                remove_owned_directory(&destination, &token)?;
            } else {
                remove_owned_members(&destination, &token, &surviving)?;
            }
        }
        if staging.exists() && staging.join(".housecat-restore-owner").exists() {
            remove_owned_directory(&staging, &token)?;
        }
        std::fs::remove_file(marker)?;
        sync_parent(marker)?;
        remove_owned_reservation(&reservation, &token);
        if let Ok(lock) = destination_lock_path(db, &destination) {
            remove_owned_reservation(&lock, &token);
        }
        if partial {
            log::warn!("restore rollback retained rows with external dependents");
        } else {
            conn.execute(
                "DELETE FROM restore_journal WHERE restore_id=?1",
                [&pending.restore_id],
            )?;
        }
        return Ok(());
    }
    if !staging.exists() {
        return Err(ProjectBackupError::Invalid(
            "pending restore staging is missing".into(),
        ));
    }
    if state == "conflict" {
        conn.execute(
            "UPDATE projects SET path=?1 WHERE id=?2",
            params![destination.to_string_lossy().to_string(), project_id],
        )?;
    }
    publish_staged(&staging, &destination, publish_path.as_deref())?;
    match mark_restore_published(&mut conn, &pending.restore_id) {
        Ok(1) => {
            if retire_published_restore(
                &mut conn,
                &pending.restore_id,
                marker,
                &destination,
                &token,
                &reservation,
            ) {
                if let Ok(lock) = destination_lock_path(db, &destination) {
                    remove_owned_reservation(&lock, &token);
                }
            }
        }
        Ok(_) => {
            return Err(ProjectBackupError::Invalid(
                "restore publication state transition affected no journal row".into(),
            ));
        }
        Err(error) => return Err(error),
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn sync_directory(path: &Path) -> std::io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(windows)]
pub(crate) fn sync_directory(path: &Path) -> std::io::Result<()> {
    use std::{ffi::c_void, os::windows::ffi::OsStrExt};

    extern "system" {
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share_mode: u32,
            security_attributes: *mut c_void,
            creation_disposition: u32,
            flags_and_attributes: u32,
            template_file: *mut c_void,
        ) -> *mut c_void;
        fn FlushFileBuffers(handle: *mut c_void) -> i32;
    }

    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const FILE_SHARE_DELETE: u32 = 0x0000_0004;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let invalid_handle = -1isize as *mut c_void;
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if handle == invalid_handle {
        return Err(std::io::Error::last_os_error());
    }
    let flush_error = if unsafe { FlushFileBuffers(handle) } == 0 {
        Some(std::io::Error::last_os_error())
    } else {
        None
    };
    let close_error = if unsafe { CloseHandle(handle) } == 0 {
        Some(std::io::Error::last_os_error())
    } else {
        None
    };
    if let Some(error) = flush_error {
        return Err(error);
    }
    if let Some(error) = close_error {
        return Err(error);
    }
    Ok(())
}

#[cfg(all(not(unix), not(windows)))]
pub(crate) fn sync_directory(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

fn sync_tree(path: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        for entry in std::fs::read_dir(path)? {
            sync_tree(&entry?.path())?;
        }
        sync_directory(path)?;
    } else {
        sync_file(path)?;
    }
    Ok(())
}

pub(crate) fn sync_file(path: &Path) -> std::io::Result<()> {
    // FlushFileBuffers on Windows rejects a read-only handle. Restore files
    // are created by us and therefore opened read/write for a portable sync;
    // Unix accepts the same handle mode for regular files.
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?
        .sync_all()
}

fn retire_owner_sentinel(destination: &Path, token: &str) -> std::io::Result<()> {
    durability_checkpoint(DurabilityPoint::OwnerSentinel)?;
    let owner = destination.join(".housecat-restore-owner");
    match std::fs::read_to_string(&owner) {
        Ok(contents) if contents.trim() == token => std::fs::remove_file(owner),
        Ok(_) => Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "restore owner changed",
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn destination_owned_by(destination: &Path, token: &str) -> bool {
    std::fs::read_to_string(destination.join(".housecat-restore-owner"))
        .ok()
        .is_some_and(|contents| contents.trim() == token)
}

fn mark_restore_published(conn: &mut Connection, restore_id: &str) -> ProjectBackupResult<usize> {
    let changed = conn.execute(
        "UPDATE restore_journal SET state='published', publish_state='published' WHERE restore_id=?1",
        [restore_id],
    )?;
    database_durability_barrier(conn)?;
    Ok(changed)
}

fn reject_master_translation_memories(
    decoded: &[(String, ArchiveTable)],
) -> ProjectBackupResult<()> {
    if decoded.iter().filter(|(name, _)| name == "translation_memories").any(|(_, table)| {
        table.rows.iter().any(|row| row.get("tm_type").and_then(|value| value.as_str()) == Some("master"))
    }) {
        return Err(ProjectBackupError::Invalid(
            "archive contains proprietary Master TM".into(),
        ));
    }
    Ok(())
}

/// Remove an authenticated restore directory without ever recursively
/// deleting a pathname that may have been replaced. First atomically rename
/// the currently named directory to a private tombstone, then authenticate
/// the moved directory's identity and owner before deleting the tombstone.
fn remove_owned_directory(path: &Path, token: &str) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "restore cleanup target is not a directory",
        ));
    }
    if std::fs::read_to_string(path.join(".housecat-restore-owner"))
        .ok()
        .is_none_or(|contents| contents.trim() != token)
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "restore cleanup target ownership changed",
        ));
    }
    let identity = path_identity(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("restore cleanup target has no parent"))?;
    let tombstone = parent.join(format!(".housecat-restore-rollback-{}", Uuid::new_v4()));
    std::fs::rename(path, &tombstone)?;
    let moved_identity = path_identity(&tombstone)?;
    let moved_owner = std::fs::read_to_string(tombstone.join(".housecat-restore-owner"))
        .ok()
        .is_some_and(|contents| contents.trim() == token);
    if moved_identity != identity || !moved_owner {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "restore cleanup target identity changed",
        ));
    }
    std::fs::remove_dir_all(&tombstone)?;
    sync_parent(&tombstone)
}

/// Assets under the destination that rows of the restored project still
/// reference after rollback: file assets by `relative_path` and card avatars
/// by `avatar_path`. Rows are read from the database, not the journal, so a
/// file or card the translator added meanwhile keeps its asset too. Missing
/// files are simply not listed.
fn surviving_destination_assets(
    conn: &Connection,
    project_id: &str,
    destination: &Path,
) -> ProjectBackupResult<Vec<PathBuf>> {
    let mut assets = Vec::new();
    for row in dump_rows(conn, "project_files", "project_id = ?1", project_id)? {
        let Some(raw) = row.get("relative_path").and_then(|value| value.as_str()) else {
            continue;
        };
        if let Some(relative) = safe_relative(raw) {
            assets.push(destination.join(relative));
        }
    }
    for row in dump_rows(
        conn,
        "character_cards",
        "project_id = ?1 OR id IN (SELECT character_card_id FROM project_character_cards WHERE project_id = ?1)",
        project_id,
    )? {
        if let Some(path) = row.get("avatar_path").and_then(|value| value.as_str()) {
            assets.push(PathBuf::from(path));
        }
    }
    Ok(assets)
}

/// Remove the restore-owned contents of an authenticated destination while
/// leaving every file in `retained` (and the directories that hold them) in
/// place. Ownership is proven exactly as in `remove_owned_directory`; the
/// directory itself is removed only when nothing remains. Symbolic links are
/// never followed and never deleted.
fn remove_owned_members(path: &Path, token: &str, retained: &[PathBuf]) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "restore cleanup target is not a directory",
        ));
    }
    let owner = path.join(".housecat-restore-owner");
    if std::fs::read_to_string(&owner)
        .ok()
        .is_none_or(|contents| contents.trim() != token)
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "restore cleanup target ownership changed",
        ));
    }
    let retained: HashSet<PathBuf> = retained
        .iter()
        .filter_map(|asset| asset.canonicalize().ok())
        .collect();
    let owner_identity = owner.canonicalize()?;
    fn prune(dir: &Path, retained: &HashSet<PathBuf>, owner: &Path) -> std::io::Result<bool> {
        let mut empty = true;
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let child = entry.path();
            let kind = std::fs::symlink_metadata(&child)?.file_type();
            if kind.is_symlink() {
                empty = false;
                continue;
            }
            if kind.is_dir() {
                if prune(&child, retained, owner)? {
                    std::fs::remove_dir(&child)?;
                } else {
                    empty = false;
                }
                continue;
            }
            let canonical = child.canonicalize()?;
            if canonical == owner {
                continue;
            }
            if retained.contains(&canonical) {
                empty = false;
                continue;
            }
            std::fs::remove_file(&child)?;
        }
        Ok(empty)
    }
    let empty = prune(path, &retained, &owner_identity)?;
    std::fs::remove_file(&owner)?;
    if empty {
        std::fs::remove_dir(path)?;
    } else {
        sync_directory(path)?;
    }
    sync_parent(path)
}

fn path_identity(path: &Path) -> std::io::Result<FileIdentity> {
    let metadata = std::fs::symlink_metadata(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        return Ok(FileIdentity {
            device: metadata.dev(),
            inode: metadata.ino(),
        });
    }
    #[cfg(not(unix))]
    {
        Ok(FileIdentity {
            created: metadata.created().ok(),
        })
    }
}

/// Project settings are the runtime source of truth for selected TMs and
/// glossaries. Older databases may not have maintained the relation tables,
/// so include those resources directly and normalize proprietary Master TMs
/// out of the archived project settings.
fn augment_tables_from_project_settings(
    conn: &Connection,
    project_id: &str,
    tables: &mut [ArchiveTable],
) -> ProjectBackupResult<()> {
    let Some(project_table_index) = tables.iter().position(|table| table.name == "projects") else {
        return Ok(());
    };
    let Some(project_row_index) = tables[project_table_index].rows.iter().position(|row| {
        row.get("id").and_then(|value| value.as_str()) == Some(project_id)
    }) else {
        return Ok(());
    };
    let (mut settings, project_client_id) = {
        let project_row = &tables[project_table_index].rows[project_row_index];
        let settings = project_row
        .get("settings")
        .and_then(|value| value.as_str())
        .and_then(|value| serde_json::from_str::<serde_json::Value>(value).ok())
        .filter(|value| value.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
        let client_id = project_row
            .get("client_id")
            .and_then(|value| value.as_str())
            .map(str::to_owned);
        (settings, client_id)
    };

    let configured_tm_ids = settings
        .get("tm_ids")
        .and_then(|value| value.as_array())
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut retained_tm_ids = Vec::new();
    for tm_id in configured_tm_ids {
        let Some(tm_rows) = dump_rows(conn, "translation_memories", "id = ?1", &tm_id)?
            .first()
            .cloned()
        else {
            continue;
        };
        if tm_rows.get("tm_type").and_then(|value| value.as_str()) == Some("master") {
            continue;
        }
        retained_tm_ids.push(tm_id.clone());
        append_archive_row(tables, "translation_memories", tm_rows);
        for row in dump_rows(conn, "translation_units", "tm_id = ?1", &tm_id)? {
            append_archive_row(tables, "translation_units", row);
        }
    }
    if let Some(object) = settings.as_object_mut() {
        object.insert("tm_ids".into(), serde_json::json!(retained_tm_ids));
    }
    let selected_tms: HashSet<_> = settings
        .get("tm_ids")
        .and_then(|value| value.as_array())
        .into_iter()
        .flatten()
        .filter_map(|value| value.as_str())
        .collect();
    if let Some(table) = tables
        .iter_mut()
        .find(|table| table.name == "translation_memories")
    {
        table.rows.retain(|row| {
            row.get("id")
                .and_then(|value| value.as_str())
                .is_some_and(|id| selected_tms.contains(id))
        });
    }
    if let Some(table) = tables
        .iter_mut()
        .find(|table| table.name == "translation_units")
    {
        table.rows.retain(|row| {
            row.get("tm_id")
                .and_then(|value| value.as_str())
                .is_some_and(|id| selected_tms.contains(id))
        });
    }
    if let Some(table) = tables.iter_mut().find(|table| table.name == "project_tm_links") {
        table.rows.retain(|row| {
            row.get("tm_id")
                .and_then(|value| value.as_str())
                .is_some_and(|id| selected_tms.contains(id))
        });
    }

    let configured_glossary_ids = settings
        .get("glossary_ids")
        .and_then(|value| value.as_array())
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut retained_glossary_ids = Vec::new();
    for glossary_id in configured_glossary_ids {
        let Some(glossary) = dump_rows(conn, "glossaries", "id = ?1", &glossary_id)?
            .first()
            .cloned()
        else {
            continue;
        };
        retained_glossary_ids.push(glossary_id.clone());
        append_archive_row(tables, "glossaries", glossary);
        for row in dump_rows(conn, "glossary_entries", "glossary_id = ?1", &glossary_id)? {
            append_archive_row(tables, "glossary_entries", row);
        }
    }
    if let Some(object) = settings.as_object_mut() {
        object.insert("glossary_ids".into(), serde_json::json!(retained_glossary_ids));
    }
    let selected_glossaries: HashSet<_> = settings
        .get("glossary_ids")
        .and_then(|value| value.as_array())
        .into_iter()
        .flatten()
        .filter_map(|value| value.as_str())
        .collect();
    if let Some(table) = tables.iter_mut().find(|table| table.name == "glossaries") {
        table.rows.retain(|row| {
            row.get("id")
                .and_then(|value| value.as_str())
                .is_some_and(|id| selected_glossaries.contains(id))
        });
    }
    if let Some(table) = tables
        .iter_mut()
        .find(|table| table.name == "glossary_entries")
    {
        table.rows.retain(|row| {
            row.get("glossary_id")
                .and_then(|value| value.as_str())
                .is_some_and(|id| selected_glossaries.contains(id))
        });
    }
    if let Some(table) = tables
        .iter_mut()
        .find(|table| table.name == "project_glossary_links")
    {
        table.rows.retain(|row| {
            row.get("glossary_id")
                .and_then(|value| value.as_str())
                .is_some_and(|id| selected_glossaries.contains(id))
        });
    }
    tables[project_table_index].rows[project_row_index]
        .insert("settings".into(), settings.to_string().into());

    // Clients are reachable through settings-selected resources even when the
    // legacy link tables are absent.
    let mut client_ids = HashSet::new();
    if let Some(client_id) = project_client_id.as_ref() {
        client_ids.insert(client_id.to_owned());
    }
    for table_name in ["translation_memories", "glossaries"] {
        if let Some(table) = tables.iter().find(|table| table.name == table_name) {
            for row in &table.rows {
                if let Some(client_id) = row.get("client_id").and_then(|value| value.as_str()) {
                    client_ids.insert(client_id.to_owned());
                }
            }
        }
    }
    if let Some(table) = tables.iter_mut().find(|table| table.name == "clients") {
        table.rows.retain(|row| {
            row.get("id")
                .and_then(|value| value.as_str())
                .is_some_and(|id| client_ids.contains(id))
        });
    }
    for client_id in client_ids {
        if let Some(client) = dump_rows(conn, "clients", "id = ?1", &client_id)?.first().cloned() {
            append_archive_row(tables, "clients", client);
        }
    }
    Ok(())
}

fn append_archive_row(
    tables: &mut [ArchiveTable],
    table_name: &str,
    row: BTreeMap<String, serde_json::Value>,
) {
    if let Some(table) = tables.iter_mut().find(|table| table.name == table_name) {
        let key = archive_row_key(table_name, &row).ok().flatten();
        if key.is_none()
            || !table.rows.iter().any(|existing| {
                archive_row_key(table_name, existing).ok().flatten() == key
            })
        {
            table.rows.push(row);
        }
    }
}

fn recovery_artifact_is_active(path: &Path) -> bool {
    let Ok(mut file) = std::fs::OpenOptions::new().read(true).write(true).open(path) else {
        return false;
    };
    if file.try_lock_exclusive().is_err() {
        return true;
    }
    let mut contents = String::new();
    let nonempty = file.read_to_string(&mut contents).map(|_| !contents.is_empty()).unwrap_or(true);
    let _ = fs2::FileExt::unlock(&file);
    nonempty
}

pub(crate) fn database_durability_barrier(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("PRAGMA synchronous=FULL;")?;
    let (busy, _log_frames, _checkpointed_frames): (i64, i64, i64) = conn.query_row(
        "PRAGMA wal_checkpoint(FULL)",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    conn.execute_batch("PRAGMA synchronous=NORMAL;")?;
    if busy != 0 {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            Some("WAL checkpoint remained busy".into()),
        ));
    }
    Ok(())
}

fn finalize_promoted_destination(
    destination: &Path,
    staging: &Path,
    publish_path: Option<&Path>,
    token: &str,
) -> ProjectBackupResult<()> {
    // Re-sync the authenticated final tree before changing any recovery
    // metadata. A sibling or incomplete workspace never reaches this path:
    // only the no-replace destination with our owner token qualifies.
    sync_tree(destination)?;
    durability_checkpoint(DurabilityPoint::PublishedDirectory)?;
    sync_parent(destination)?;
    durability_checkpoint(DurabilityPoint::DestinationParent)?;

    // These are optional leftovers after a completed promotion. Keep the
    // committed destination authoritative even if their cleanup is deferred.
    if staging.exists() {
        if std::fs::remove_dir_all(staging).is_ok() {
            let _ = sync_parent(staging);
        } else {
            log::warn!("restore staging cleanup deferred");
        }
    }
    if let Some(path) = publish_path {
        let owned = std::fs::read_to_string(path.join(".housecat-restore-owner"))
            .ok()
            .is_some_and(|contents| contents.trim() == token);
        if owned {
            if std::fs::remove_dir_all(path).is_ok() {
                let _ = sync_parent(path);
            } else {
                log::warn!("restore publish sibling cleanup deferred");
            }
        }
    }
    Ok(())
}

// Once publication is durable, all remaining operations are retirement of
// recovery metadata.  Cleanup must be retryable and must never make the
// already-committed restore look like a failed call. Returning false leaves
// the journal (and, where possible, marker) in place for the next recovery
// pass. Log messages intentionally contain no path, token, or user data.
fn retire_published_restore(
    conn: &mut Connection,
    restore_id: &str,
    marker: &Path,
    destination: &Path,
    token: &str,
    reservation: &Path,
) -> bool {
    if retire_owner_sentinel(destination, token).is_err() {
        log::warn!("restore owner cleanup deferred");
        return false;
    }
    if sync_directory(destination).is_err() || sync_parent(destination).is_err() {
        log::warn!("restore owner durability deferred");
        return false;
    }
    match std::fs::remove_file(marker) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {
            log::warn!("restore marker cleanup deferred");
            return false;
        }
    }
    if sync_parent(marker).is_err() {
        log::warn!("restore marker durability deferred");
        return false;
    }
    if conn
        .execute("DELETE FROM restore_journal WHERE restore_id=?1", [restore_id])
        .is_err()
    {
        log::warn!("restore journal cleanup deferred");
        return false;
    }
    if database_durability_barrier(conn).is_err() {
        log::warn!("restore journal retirement durability deferred");
        return false;
    }
    remove_owned_reservation(reservation, token);
    true
}

fn copy_tree(source: &Path, destination: &Path) -> std::io::Result<()> {
    if source.is_dir() {
        std::fs::create_dir_all(destination)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            copy_tree(&entry.path(), &destination.join(entry.file_name()))?;
        }
        sync_directory(destination)?;
        durability_checkpoint(DurabilityPoint::CopiedDirectory)?;
    } else {
        std::fs::copy(source, destination)?;
        sync_file(destination)?;
        durability_checkpoint(DurabilityPoint::CopiedFile)?;
        publish_failure_checkpoint(PublishFailure::OutputSyncAfterCopy)?;
    }
    Ok(())
}

fn cross_device_error_code() -> i32 {
    if cfg!(windows) { 17 } else { 18 }
}

fn is_cross_device(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(cross_device_error_code())
}

fn publish_staged(
    staging: &Path,
    destination: &Path,
    persisted_publish_path: Option<&Path>,
) -> std::io::Result<()> {
    publish_checkpoint(0)?;
    let initial_rename = if force_cross_device() {
        Err(std::io::Error::from_raw_os_error(cross_device_error_code()))
    } else {
        no_replace_rename(staging, destination)
    };
    match initial_rename {
        Ok(()) => {
            sync_directory(destination)?;
            durability_checkpoint(DurabilityPoint::PublishedDirectory)?;
            // Keep the legacy fault point so tests can model a crash after
            // the directory itself is durable but before its parent entry is.
            publish_failure_checkpoint(PublishFailure::ParentSyncAfterRename)?;
            sync_parent(destination)?;
            durability_checkpoint(DurabilityPoint::DestinationParent)?;
            publish_checkpoint(6)?;
            if let Some(path) = persisted_publish_path {
                if let Ok(owner) =
                    std::fs::read_to_string(destination.join(".housecat-restore-owner"))
                {
                    if std::fs::read_to_string(path.join(".housecat-restore-owner"))
                        .ok()
                        .as_deref()
                        == Some(owner.trim())
                    {
                        if std::fs::remove_dir_all(path).is_ok() {
                            let _ = sync_parent(path);
                        } else {
                            log::warn!("restore publish sibling cleanup deferred");
                        }
                    }
                }
            }
            Ok(())
        }
        Err(error) if is_cross_device(&error) => {
            // Build the cross-device copy in a uniquely named sibling.  The
            // final destination is never created until this directory already
            // contains the ownership sentinel, then no-replace promotion makes
            // the final step race-safe.
            let parent = destination.parent().ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "destination has no parent",
                )
            })?;
            let temp = persisted_publish_path
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    parent.join(format!(".housecat-restore-publish-{}", Uuid::new_v4()))
                });
            let expected = std::fs::read_to_string(staging.join(".housecat-restore-owner"))?;
            let incomplete = temp.with_extension(format!(
                "incomplete-{}",
                blake3::hash(expected.trim().as_bytes()).to_hex()
            ));
            if temp.exists() {
                if std::fs::read_to_string(temp.join(".housecat-restore-owner"))
                    .ok()
                    .as_deref()
                    != Some(expected.trim())
                {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::AlreadyExists,
                        "publish sibling is not owned by restore",
                    ));
                }
                // Resume a sibling that was authenticated before the crash.
                for entry in std::fs::read_dir(staging)? {
                    let entry = entry?;
                    if entry.file_name() != ".housecat-restore-owner" {
                        copy_tree(&entry.path(), &temp.join(entry.file_name()))?;
                    }
                }
                sync_directory(&temp)?;
                durability_checkpoint(DurabilityPoint::CopiedDirectory)?;
                sync_parent(&temp)?;
            }
            if !temp.exists() {
                if incomplete.exists() {
                    match std::fs::read_to_string(incomplete.join(".housecat-restore-owner")) {
                        Ok(owner) if owner.trim() == expected.trim() => {}
                        Ok(_) => {
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::AlreadyExists,
                                "publish work is not owned by restore",
                            ))
                        }
                        Err(_) => {
                            std::fs::remove_dir_all(&incomplete)?;
                            std::fs::create_dir(&incomplete)?;
                        }
                    }
                } else {
                    std::fs::create_dir(&incomplete)?;
                }
                if incomplete.exists()
                    && !temp.exists()
                    && incomplete.join(".housecat-restore-owner").exists()
                {
                    // The work directory is authenticated before it becomes
                    // the journaled sibling.
                    no_replace_rename(&incomplete, &temp)?;
                    sync_parent(&temp)?;
                }
                publish_checkpoint(1)?;
                let result = (|| {
                    if temp.exists() {
                        for entry in std::fs::read_dir(staging)? {
                            let entry = entry?;
                            if entry.file_name() != ".housecat-restore-owner" {
                                copy_tree(&entry.path(), &temp.join(entry.file_name()))?;
                            }
                        }
                        sync_directory(&temp)?;
                        durability_checkpoint(DurabilityPoint::CopiedDirectory)?;
                        sync_parent(&temp)?;
                        publish_checkpoint(3)?;
                        return Ok(());
                    }
                    std::fs::copy(
                        staging.join(".housecat-restore-owner"),
                        incomplete.join(".housecat-restore-owner"),
                    )?;
                    sync_file(&incomplete.join(".housecat-restore-owner"))?;
                    durability_checkpoint(DurabilityPoint::CopiedFile)?;
                    publish_failure_checkpoint(PublishFailure::OutputSyncAfterCopy)?;
                    publish_checkpoint(2)?;
                    for entry in std::fs::read_dir(staging)? {
                        let entry = entry?;
                        if entry.file_name() == ".housecat-restore-owner" {
                            continue;
                        }
                        copy_tree(&entry.path(), &incomplete.join(entry.file_name()))?;
                    }
                    sync_directory(&incomplete)?;
                    durability_checkpoint(DurabilityPoint::CopiedDirectory)?;
                    sync_parent(&incomplete)?;
                    publish_checkpoint(3)?;
                    no_replace_rename(&incomplete, &temp)?;
                    sync_parent(&temp)
                })();
                if let Err(error) = result {
                    // An injected interruption models a process death: retain
                    // the incomplete work so retry/recovery can resume it.
                    if error.kind() != std::io::ErrorKind::Interrupted {
                        let _ = std::fs::remove_dir_all(&incomplete);
                    }
                    return Err(error);
                }
            }
            let result = (|| {
                publish_checkpoint(4)?;
                no_replace_rename(&temp, destination)
            })();
            result?;
            sync_directory(destination)?;
            durability_checkpoint(DurabilityPoint::PublishedDirectory)?;
            publish_failure_checkpoint(PublishFailure::ParentSyncAfterCopy)?;
            sync_parent(destination)?;
            durability_checkpoint(DurabilityPoint::DestinationParent)?;
            publish_checkpoint(5)?;
            publish_checkpoint(6)?;
            if std::fs::remove_dir_all(staging).is_ok() {
                let _ = sync_parent(staging);
            } else {
                log::warn!("restore staging cleanup deferred");
            }
            Ok(())
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
fn publish_checkpoint(step: usize) -> std::io::Result<()> {
    if PUBLISH_INTERRUPT_AT.with(|value| value.get()) == step {
        PUBLISH_INTERRUPT_AT.with(|value| value.set(usize::MAX));
        return Err(std::io::Error::new(
            std::io::ErrorKind::Interrupted,
            "injected interruption",
        ));
    }
    Ok(())
}

#[cfg(not(test))]
fn publish_checkpoint(_step: usize) -> std::io::Result<()> {
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PublishFailure {
    Rename,
    Copy,
    ParentSyncAfterRename,
    OutputSyncAfterCopy,
    ParentSyncAfterCopy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DurabilityPoint {
    ExtractedFile,
    ExtractedDirectory,
    CopiedFile,
    CopiedDirectory,
    PublishedDirectory,
    DestinationParent,
    OwnerSentinel,
}

#[cfg(test)]
fn publish_failure_checkpoint(failure: PublishFailure) -> std::io::Result<()> {
    if PUBLISH_FAILURE.with(|value| value.get()) == Some(failure) {
        PUBLISH_FAILURE.with(|value| value.set(None));
        return Err(std::io::Error::new(
            std::io::ErrorKind::Interrupted,
            format!("injected publish failure: {failure:?}"),
        ));
    }
    Ok(())
}

#[cfg(not(test))]
fn publish_failure_checkpoint(_failure: PublishFailure) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
use std::cell::Cell;
#[cfg(test)]
thread_local! { static PUBLISH_FORCE_EXDEV: Cell<bool> = const { Cell::new(false) }; }
#[cfg(test)]
thread_local! { static PUBLISH_INTERRUPT_AT: Cell<usize> = const { Cell::new(usize::MAX) }; }
#[cfg(test)]
thread_local! { static PUBLISH_FAILURE: Cell<Option<PublishFailure>> = const { Cell::new(None) }; }
#[cfg(test)]
thread_local! { static PUBLISH_CLEANUP_FAILURE: Cell<bool> = const { Cell::new(false) }; }
#[cfg(test)]
thread_local! { static DURABILITY_FAILURE: Cell<Option<DurabilityPoint>> = const { Cell::new(None) }; }
#[cfg(test)]
fn set_publish_failure(failure: Option<PublishFailure>) {
    PUBLISH_FAILURE.with(|value| value.set(failure));
}
#[cfg(test)]
fn set_publish_cleanup_failure(failure: bool) {
    PUBLISH_CLEANUP_FAILURE.with(|value| value.set(failure));
}
#[cfg(test)]
fn set_durability_failure(point: Option<DurabilityPoint>) {
    DURABILITY_FAILURE.with(|value| value.set(point));
}
#[cfg(test)]
fn durability_checkpoint(point: DurabilityPoint) -> std::io::Result<()> {
    if DURABILITY_FAILURE.with(|value| value.get()) == Some(point) {
        DURABILITY_FAILURE.with(|value| value.set(None));
        return Err(std::io::Error::new(
            std::io::ErrorKind::Interrupted,
            format!("injected durability failure: {point:?}"),
        ));
    }
    Ok(())
}
#[cfg(not(test))]
fn durability_checkpoint(_point: DurabilityPoint) -> std::io::Result<()> {
    Ok(())
}
#[cfg(test)]
fn set_force_cross_device(force: bool) {
    PUBLISH_FORCE_EXDEV.with(|value| value.set(force));
}
#[cfg(test)]
fn force_cross_device() -> bool {
    PUBLISH_FORCE_EXDEV.with(Cell::get)
}
#[cfg(not(test))]
fn force_cross_device() -> bool {
    false
}

#[cfg(windows)]
pub(crate) fn no_replace_rename(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    // A zero flag means fail-if-existing; MOVEFILE_REPLACE_EXISTING is
    // deliberately not supplied. WRITE_THROUGH closes the durability window.
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), 0x00000008) } != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn no_replace_rename(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let source = CString::new(source.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::other("invalid source"))?;
    let destination = CString::new(destination.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::other("invalid destination"))?;
    let rc = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            destination.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn no_replace_rename(source: &Path, destination: &Path) -> std::io::Result<()> {
    // macOS provides the directory-aware, atomic RENAME_EXCL operation through
    // renameatx_np.  Unlike rename(2), it fails if the destination appeared
    // after validation and therefore cannot clobber a competitor.
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    const RENAME_EXCL: libc::c_uint = 0x0000_0004;
    extern "C" {
        fn renameatx_np(
            from: libc::c_int,
            from_path: *const libc::c_char,
            to: libc::c_int,
            to_path: *const libc::c_char,
            flags: libc::c_uint,
        ) -> libc::c_int;
    }
    let source = CString::new(source.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::other("invalid source"))?;
    let destination = CString::new(destination.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::other("invalid destination"))?;
    let rc = unsafe {
        renameatx_np(
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            destination.as_ptr(),
            RENAME_EXCL,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(all(unix, not(target_os = "linux"), not(target_os = "macos")))]
pub(crate) fn no_replace_rename(_source: &Path, _destination: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "atomic no-replace rename unavailable",
    ))
}

fn reservation_path(
    db: &Database,
    destination: &Path,
    restore_id: &str,
) -> ProjectBackupResult<PathBuf> {
    let name = destination
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| ProjectBackupError::Invalid("invalid restore destination".into()))?;
    if name == "."
        || name == ".."
        || destination
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(ProjectBackupError::Invalid(
            "unsafe restore destination".into(),
        ));
    }
    let root = db
        .path()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(".housecat-restores");
    std::fs::create_dir_all(&root)?;
    destination
        .parent()
        .ok_or_else(|| ProjectBackupError::Invalid("destination has no parent".into()))?;
    // Immutable per-restore reservation: it is never reused for a later
    // restore targeting the same destination.
    if restore_id.is_empty() || restore_id.contains(['/', '\\']) {
        return Err(ProjectBackupError::Invalid("unsafe restore id".into()));
    }
    Ok(root.join(format!("{restore_id}.reservation")))
}

fn remove_owned_reservation(path: &Path, token: &str) {
    // Lock and inspect the same handle. Never unlink this shared pathname:
    // keeping the inode in place prevents an old handle from deleting a later
    // generation (ABA). An empty file is the released state.
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
    {
        if file.try_lock_exclusive().is_ok() {
            let mut contents = String::new();
            use std::io::Read;
            if file.read_to_string(&mut contents).is_ok() && contents == token {
                use std::io::Seek;
                let _ = file.set_len(0);
                let _ = file.seek(std::io::SeekFrom::Start(0));
            }
            let _ = fs2::FileExt::unlock(&file);
        }
    }
}

struct OwnedLock {
    file: Option<File>,
}

impl OwnedLock {
    fn release(mut self) {
        if let Some(mut file) = self.file.take() {
            use std::io::{Seek, SeekFrom};
            if file.set_len(0).is_ok() {
                let _ = file.seek(SeekFrom::Start(0));
                let _ = file.sync_all();
            }
            let _ = fs2::FileExt::unlock(&file);
        }
    }

    #[cfg(test)]
    fn unlock_preserving_token(mut self) -> std::io::Result<()> {
        if let Some(file) = self.file.take() {
            fs2::FileExt::unlock(&file)?;
        }
        Ok(())
    }
}

impl Drop for OwnedLock {
    fn drop(&mut self) {
        if let Some(mut file) = self.file.take() {
            use std::io::{Seek, SeekFrom};
            if file.set_len(0).is_ok() {
                let _ = file.seek(SeekFrom::Start(0));
                let _ = file.sync_all();
            }
            let _ = fs2::FileExt::unlock(&file);
        }
    }
}

fn acquire_owned_lock_handle(path: &Path, token: &str) -> std::io::Result<OwnedLock> {
    use std::io::{Read, Seek, Write};
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.lock_exclusive()?;
    let mut contents = String::new();
    file.read_to_string(&mut contents)?;
    if !contents.is_empty() {
        let _ = fs2::FileExt::unlock(&file);
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "owned lock is held",
        ));
    }
    file.set_len(0)?;
    file.seek(std::io::SeekFrom::Start(0))?;
    file.write_all(token.as_bytes())?;
    file.flush()?;
    file.sync_all()?;
    Ok(OwnedLock {
        file: Some(file),
    })
}

#[cfg(test)]
fn acquire_owned_lock(path: &Path, token: &str) -> std::io::Result<()> {
    let lock = acquire_owned_lock_handle(path, token)?;
    // Compatibility helper for callers/tests that only need to reserve a
    // pathname. The lock is intentionally released while its token remains,
    // preserving the old reservation semantics.
    lock.unlock_preserving_token()
}

fn destination_lock_path(db: &Database, destination: &Path) -> ProjectBackupResult<PathBuf> {
    let parent = destination
        .parent()
        .ok_or_else(|| ProjectBackupError::Invalid("destination has no parent".into()))?
        .canonicalize()?;
    let name = destination
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| ProjectBackupError::Invalid("invalid destination name".into()))?;
    #[cfg(any(windows, target_os = "macos"))]
    let name = name.to_lowercase();
    let root = db
        .path()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(".housecat-restores");
    std::fs::create_dir_all(&root)?;
    let parent_identity = parent.to_string_lossy();
    #[cfg(any(windows, target_os = "macos"))]
    let parent_identity = parent_identity.to_lowercase();
    let key = blake3::hash(format!("{parent_identity}\\{name}").as_bytes()).to_hex();
    Ok(root.join(format!("{key}.destination-lock")))
}

pub fn recover_pending_restores(db: &Database) -> ProjectBackupResult<()> {
    let parent = db
        .path()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(".housecat-restores");
    if !parent.exists() {
        std::fs::create_dir_all(&parent)?;
        sync_directory(&parent)?;
        sync_parent(&parent)?;
    }
    // The journal is authoritative.  Recreate a missing marker in the
    // controlled root so a crash between journal commit and marker creation
    // remains discoverable; never accept a journal id as an arbitrary path.
    let journal_rows: Vec<(String, String)> = {
        let conn = db.get()?;
        let mut stmt = conn.prepare("SELECT restore_id, token FROM restore_journal")?;
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    for (restore_id, token) in journal_rows {
        if restore_id.is_empty()
            || restore_id.contains(['/', '\\'])
            || restore_id == "."
            || restore_id == ".."
        {
            log::warn!("ignoring restore journal with unsafe id");
            continue;
        }
        let marker = parent.join(format!("{restore_id}.json"));
        if !marker.exists() {
            let pending = serde_json::to_vec(&PendingRestore {
                restore_id: restore_id.clone(),
                token,
                destination: None,
                publish_path: None,
            })?;
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&marker)
            {
                Ok(mut file) => {
                    use std::io::Write;
                    file.write_all(&pending)?;
                    file.sync_all()?;
                    sync_parent(&marker)?;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(ProjectBackupError::Io(error)),
            }
        }
    }
    for entry in std::fs::read_dir(parent)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Err(_error) = recover_pending_restore(db, &path) {
                log::warn!("pending restore remains recoverable: restore_recovery_failed");
            }
        }
    }
    Ok(())
}

/// Contract, format-2 rule (B1 in the freeze review) on the restore path:
/// a `segments` table whose rows all lack `target_present` was produced at
/// schema 9 and is lifted row by row — empty text is `("",0)`, nonempty
/// text is `(text,1)`; a table whose rows all carry the column keeps every
/// exact pair, admitted only as a JSON integer 0/1 consistent with the text;
/// a table that mixes the two populations has no single provenance and is
/// rejected as a whole. Nothing else about the rows changes.
fn lift_format2_segment_presence(
    rows: &mut [BTreeMap<String, serde_json::Value>],
) -> ProjectBackupResult<()> {
    let with_column = rows.iter().filter(|row| row.contains_key("target_present")).count();
    if with_column != 0 && with_column != rows.len() {
        return Err(ProjectBackupError::Invalid(format!(
            "segments table is mixed: {with_column} of {} rows carry target_present; a format-2 segments table must carry the column on every row or on none",
            rows.len()
        )));
    }
    for row in rows.iter_mut() {
        let Some(serde_json::Value::String(target)) = row.get("target") else {
            return Err(ProjectBackupError::Invalid(
                "segments row target is not a text value; its presence cannot be settled".into(),
            ));
        };
        match row.get("target_present") {
            None => {
                let present = i64::from(!target.is_empty());
                row.insert("target_present".into(), serde_json::json!(present));
            }
            Some(serde_json::Value::Number(number)) if number.is_i64() && matches!(number.as_i64(), Some(0 | 1)) => {
                if number.as_i64() == Some(0) && !target.is_empty() {
                    return Err(ProjectBackupError::Invalid(
                        "segments row has target_present 0 with a nonempty target".into(),
                    ));
                }
            }
            Some(other) => {
                return Err(ProjectBackupError::Invalid(format!(
                    "segments row target_present must be the JSON integer 0 or 1, not {other}"
                )));
            }
        }
    }
    Ok(())
}

fn validate_archive_ownership(
    decoded: &[(String, ArchiveTable)],
    project_id: Uuid,
) -> ProjectBackupResult<()> {
    let id = project_id.to_string();
    let table = |name: &str| {
        decoded
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, t)| &t.rows)
            .ok_or_else(|| ProjectBackupError::Invalid(format!("missing table {name}")))
    };
    let projects = table("projects")?;
    if projects.len() != 1 || projects[0].get("id").and_then(|v| v.as_str()) != Some(&id) {
        return Err(ProjectBackupError::Invalid(
            "manifest/project mismatch".into(),
        ));
    }
    let owned_ids = |name: &str, key: &str| -> ProjectBackupResult<HashSet<String>> {
        Ok(table(name)?
            .iter()
            .filter_map(|r| r.get(key).and_then(|v| v.as_str()).map(str::to_owned))
            .collect())
    };
    let referenced_clients: HashSet<String> = projects
        .iter()
        .chain(table("translation_memories")?.iter())
        .chain(table("glossaries")?.iter())
        .filter_map(|row| {
            row.get("client_id")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
        })
        .collect();
    let archived_clients = owned_ids_from_rows(table("clients")?);
    if referenced_clients
        .iter()
        .any(|client| !archived_clients.contains(client))
    {
        return Err(ProjectBackupError::Invalid(
            "archive omits referenced client".into(),
        ));
    }
    if archived_clients
        .iter()
        .any(|client| !referenced_clients.contains(client))
    {
        return Err(ProjectBackupError::Invalid(
            "archive contains unrelated client".into(),
        ));
    }
    for name in [
        "project_files",
        "segments",
        "project_tm_links",
        "project_glossary_links",
        "project_character_cards",
        "rework_requests",
    ] {
        for row in table(name)? {
            if row.get("project_id").and_then(|v| v.as_str()) != Some(&id) {
                return Err(ProjectBackupError::Invalid(format!(
                    "{name} row outside project"
                )));
            }
        }
    }
    let file_ids = owned_ids("project_files", "id")?;
    for row in table("segments")? {
        if !file_ids.contains(row.get("file_id").and_then(|v| v.as_str()).unwrap_or("")) {
            return Err(ProjectBackupError::Invalid(
                "segment references foreign file".into(),
            ));
        }
    }
    let tm_ids = owned_ids("translation_memories", "id")?;
    let mut linked_tm_ids: HashSet<String> = table("project_tm_links")?
        .iter()
        .filter_map(|r| r.get("tm_id").and_then(|v| v.as_str()).map(str::to_owned))
        .collect();
    linked_tm_ids.extend(archive_project_settings_ids(table("projects")?, "tm_ids"));
    if tm_ids.iter().any(|id| !linked_tm_ids.contains(id)) {
        return Err(ProjectBackupError::Invalid(
            "archive contains unlinked TM".into(),
        ));
    }
    for row in table("project_tm_links")? {
        if !tm_ids.contains(row.get("tm_id").and_then(|v| v.as_str()).unwrap_or("")) {
            return Err(ProjectBackupError::Invalid(
                "TM link references foreign TM".into(),
            ));
        }
    }
    for row in table("translation_units")? {
        if !tm_ids.contains(row.get("tm_id").and_then(|v| v.as_str()).unwrap_or("")) {
            return Err(ProjectBackupError::Invalid(
                "TU references foreign TM".into(),
            ));
        }
    }
    let glossary_ids = owned_ids("glossaries", "id")?;
    let mut linked_glossary_ids: HashSet<String> = table("project_glossary_links")?
        .iter()
        .filter_map(|r| {
            r.get("glossary_id")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
        })
        .collect();
    linked_glossary_ids.extend(archive_project_settings_ids(table("projects")?, "glossary_ids"));
    if glossary_ids
        .iter()
        .any(|id| !linked_glossary_ids.contains(id))
    {
        return Err(ProjectBackupError::Invalid(
            "archive contains unlinked glossary".into(),
        ));
    }
    for row in table("project_glossary_links")? {
        if !glossary_ids.contains(
            row.get("glossary_id")
                .and_then(|v| v.as_str())
                .unwrap_or(""),
        ) {
            return Err(ProjectBackupError::Invalid(
                "glossary link references foreign glossary".into(),
            ));
        }
    }
    for row in table("glossary_entries")? {
        if !glossary_ids.contains(
            row.get("glossary_id")
                .and_then(|v| v.as_str())
                .unwrap_or(""),
        ) {
            return Err(ProjectBackupError::Invalid(
                "entry references foreign glossary".into(),
            ));
        }
    }
    let card_ids = owned_ids("character_cards", "id")?;
    let linked_card_ids: HashSet<String> = table("project_character_cards")?
        .iter()
        .filter_map(|r| r.get("character_card_id").and_then(|v| v.as_str()).map(str::to_owned))
        .collect();
    for row in table("character_cards")? {
        let owner = row.get("project_id").and_then(|v| v.as_str()).unwrap_or("");
        let card_id = row.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if owner.is_empty() || (owner != id && !linked_card_ids.contains(card_id)) {
            return Err(ProjectBackupError::Invalid("character card has invalid owner".into()));
        }
    }
    for row in table("project_character_cards")? {
        if row.get("project_id").and_then(|v| v.as_str()) != Some(&id)
            || !card_ids.contains(
                row.get("character_card_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or(""),
            )
        {
            return Err(ProjectBackupError::Invalid(
                "project card link references foreign row".into(),
            ));
        }
    }
    for row in table("character_card_revisions")? {
        if !card_ids.contains(row.get("card_id").and_then(|v| v.as_str()).unwrap_or("")) {
            return Err(ProjectBackupError::Invalid(
                "revision references foreign card".into(),
            ));
        }
    }
    // The retired speaker-link member is checked by the old-archive reader
    // when it converts it (`legacy_archive::upgrade_format2`).
    let segment_ids = owned_ids("segments", "id")?;
    for row in table("rework_requests")? {
        if !segment_ids.contains(row.get("segment_id").and_then(|v| v.as_str()).unwrap_or(""))
            || !card_ids.contains(row.get("card_id").and_then(|v| v.as_str()).unwrap_or(""))
        {
            return Err(ProjectBackupError::Invalid(
                "rework references foreign row".into(),
            ));
        }
    }
    Ok(())
}

fn validate_manifest_assets(
    assets: &[ManifestAsset],
    decoded: &[(String, ArchiveTable)],
    zip: &mut ZipArchive<File>,
) -> ProjectBackupResult<()> {
    let files = decoded
        .iter()
        .find(|(n, _)| n == "project_files")
        .map(|(_, t)| &t.rows)
        .ok_or_else(|| ProjectBackupError::Invalid("missing project files".into()))?;
    let cards = decoded
        .iter()
        .find(|(n, _)| n == "character_cards")
        .map(|(_, t)| &t.rows)
        .ok_or_else(|| ProjectBackupError::Invalid("missing character cards".into()))?;
    let mut keys = HashSet::new();
    let mut members = HashSet::new();
    let mut restored_paths = HashSet::new();
    for asset in assets {
        if !keys.insert((asset.table.clone(), asset.row_id.clone()))
            || !members.insert(asset.member.clone())
            || !restored_paths.insert(asset.restored_path.clone())
        {
            return Err(ProjectBackupError::Invalid(
                "duplicate manifest asset identity".into(),
            ));
        }
        let expected_member = if asset.table == "project_files" {
            format!("assets/files/{}", asset.restored_path)
        } else if asset.restored_path.starts_with("avatars/") {
            format!("assets/{}", asset.restored_path)
        } else {
            String::new()
        };
        if asset.member != expected_member {
            return Err(ProjectBackupError::Invalid(
                "manifest member/path mismatch".into(),
            ));
        }
        let rows = match asset.table.as_str() {
            "project_files" => files,
            "character_cards" => cards,
            _ => {
                return Err(ProjectBackupError::Invalid(
                    "manifest contains an unsupported asset table".into(),
                ))
            }
        };
        let row = rows
            .iter()
            .find(|r| r.get("id").and_then(|v| v.as_str()) == Some(asset.row_id.as_str()))
            .ok_or_else(|| ProjectBackupError::Invalid("manifest references unknown row".into()))?;
        if asset.table == "project_files"
            && row.get("relative_path").and_then(|v| v.as_str()).is_none()
        {
            return Err(ProjectBackupError::Invalid(
                "project file path is not a string".into(),
            ));
        }
        if asset.table == "project_files" {
            let path = row
                .get("relative_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    ProjectBackupError::Invalid("project file path is not a string".into())
                })?;
            if asset.restored_path != path.replace('\\', "/") {
                return Err(ProjectBackupError::Invalid(
                    "manifest file path mismatch".into(),
                ));
            }
        }
        if asset.table == "character_cards"
            && row.get("avatar_path").is_none_or(|v| v.is_null())
        {
            return Err(ProjectBackupError::Invalid(
                "manifest maps card without avatar".into(),
            ));
        }
        zip.by_name(&asset.member)?;
    }
    for row in files {
        let id = row
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ProjectBackupError::Invalid("project file has invalid id".into()))?;
        if !assets
            .iter()
            .any(|a| a.table == "project_files" && a.row_id == id)
        {
            return Err(ProjectBackupError::Invalid(
                "manifest missing project file asset".into(),
            ));
        }
    }
    for row in cards {
        if row.get("avatar_path").is_some_and(|v| !v.is_null()) {
            let id = row.get("id").and_then(|v| v.as_str()).ok_or_else(|| {
                ProjectBackupError::Invalid("character card has invalid id".into())
            })?;
            if !assets
                .iter()
                .any(|a| a.table == "character_cards" && a.row_id == id)
            {
                return Err(ProjectBackupError::Invalid(
                    "manifest missing character card avatar".into(),
                ));
            }
        }
    }
    Ok(())
}

fn archive_project_settings_ids(
    projects: &[BTreeMap<String, serde_json::Value>],
    key: &str,
) -> HashSet<String> {
    projects
        .first()
        .and_then(|row| row.get("settings"))
        .and_then(|value| value.as_str())
        .and_then(|value| serde_json::from_str::<serde_json::Value>(value).ok())
        .and_then(|value| value.get(key).cloned())
        .and_then(|value| value.as_array().cloned())
        .into_iter()
        .flatten()
        .filter_map(|value| value.as_str().map(str::to_owned))
        .collect()
}

fn owned_ids_from_rows(rows: &[BTreeMap<String, serde_json::Value>]) -> HashSet<String> {
    rows.iter()
        .filter_map(|row| {
            row.get("id")
                .and_then(|value| value.as_str())
                .map(str::to_owned)
        })
        .collect()
}

/// The destination as the old-archive reader's format-2 conversion asks it.
struct Format2Live<'c>(&'c Connection);

impl crate::db::legacy_archive::Format2Destination for Format2Live<'_> {
    fn live_card(&self, card_id: &str) -> rusqlite::Result<Option<(Option<String>, Option<String>)>> {
        self.0
            .query_row(
                "SELECT character_id, phase_id FROM character_cards WHERE id = ?1",
                [card_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
    }

    fn character_exists(&self, character_id: &str) -> rusqlite::Result<bool> {
        self.0.query_row("SELECT EXISTS(SELECT 1 FROM characters WHERE id = ?1)", [character_id], |r| r.get(0))
    }

    fn phase_exists(&self, phase_id: &str) -> rusqlite::Result<bool> {
        self.0.query_row("SELECT EXISTS(SELECT 1 FROM character_phases WHERE id = ?1)", [phase_id], |r| r.get(0))
    }

    fn global_alias(&self, alias_normalized: &str) -> rusqlite::Result<Option<String>> {
        self.0
            .query_row(
                "SELECT character_id FROM character_aliases WHERE alias_normalized = ?1 AND project_id IS NULL",
                [alias_normalized],
                |r| r.get(0),
            )
            .optional()
    }
}

fn is_reconcilable_table(table: &str) -> bool {
    matches!(
        table,
        "clients"
            | "translation_memories"
            | "translation_units"
            | "glossaries"
            | "glossary_entries"
            | "character_cards"
            | "character_card_revisions"
    )
}

/// Return the archive identity used for collision checks.  Most tables have a
/// textual id; production character-card revisions intentionally use their
/// composite `(card_id, revision)` key and never had an `id` column.
fn archive_row_key(
    table: &str,
    row: &BTreeMap<String, serde_json::Value>,
) -> ProjectBackupResult<Option<String>> {
    if table == "character_card_revisions" {
        let card_id = row
            .get("card_id")
            .and_then(|value| value.as_str())
            .ok_or_else(|| ProjectBackupError::Invalid("revision has invalid card_id".into()))?;
        let revision = row
            .get("revision")
            .and_then(|value| value.as_i64())
            .ok_or_else(|| ProjectBackupError::Invalid("revision has invalid revision".into()))?;
        return Ok(Some(format!("{card_id}:{revision}")));
    }
    row
        .get("id")
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| ProjectBackupError::Invalid(format!("{table} row has a non-string id")))
        })
        .transpose()
}

/// Return `Some(true)` when a key exists and its payload matches exactly,
/// `Some(false)` for a conflicting payload, and `None` when the key is absent.
fn existing_row_matches(
    conn: &Connection,
    table: &str,
    row: &BTreeMap<String, serde_json::Value>,
    key: &str,
) -> ProjectBackupResult<Option<bool>> {
    let (where_sql, key_values) = if table == "character_card_revisions" {
        let card_id = row.get("card_id").and_then(|v| v.as_str()).ok_or_else(|| {
            ProjectBackupError::Invalid("revision has invalid card_id".into())
        })?;
        let revision = row.get("revision").and_then(|v| v.as_i64()).ok_or_else(|| {
            ProjectBackupError::Invalid("revision has invalid revision".into())
        })?;
        (
            "\"card_id\"=?1 AND \"revision\"=?2".to_owned(),
            vec![SqlValue::Text(card_id.to_owned()), SqlValue::Integer(revision)],
        )
    } else {
        (
            "\"id\"=?1".to_owned(),
            vec![SqlValue::Text(key.to_owned())],
        )
    };
    let columns = table_columns(conn, table)?;
    // Every archived row must carry the complete table payload.  An archive
    // that supplies only an id is not an authenticated representation of a
    // shared resource and must not be allowed to adopt an existing row.
    if columns.iter().any(|column| !row.contains_key(column)) {
        return Err(ProjectBackupError::Invalid(format!(
            "{table} row is missing required columns"
        )));
    }
    let sql = format!(
        "SELECT {} FROM {} WHERE {}",
        columns.iter().map(|c| quote_identifier(c)).collect::<Result<Vec<_>, _>>()?.join(","),
        quote_identifier(table)?,
        where_sql
    );
    let existing: Option<Vec<SqlValue>> = conn
        .query_row(&sql, params_from_iter(key_values), |row| {
            (0..columns.len())
                .map(|index| Ok(row.get_ref(index)?.to_owned().into()))
                .collect()
        })
        .optional()?;
    let Some(existing) = existing else { return Ok(None) };
    for (index, column) in columns.iter().enumerate() {
        // A shared card may be canonically owned by a different project; the
        // card payload itself (including its avatar identity) must still match.
        if table == "character_cards" && column == "project_id" {
            continue;
        }
        let Some(value) = row.get(column) else {
            continue;
        };
        if json_to_sql(value)? != existing[index] {
            return Ok(Some(false));
        }
    }
    Ok(Some(true))
}

#[derive(Debug, Serialize, Deserialize)]
struct JournalRow {
    table: String,
    key: String,
    #[serde(default)]
    row: Option<BTreeMap<String, serde_json::Value>>,
}

fn journal_rows_from_json(value: &str) -> ProjectBackupResult<Vec<JournalRow>> {
    let raw: serde_json::Value = serde_json::from_str(value)?;
    let rows = raw.as_array().ok_or_else(|| {
        ProjectBackupError::Invalid("restore journal row identities are not an array".into())
    })?;
    rows.iter()
        .map(|value| {
            if let Ok(row) = serde_json::from_value::<JournalRow>(value.clone()) {
                return Ok(row);
            }
            let tuple = value.as_array().ok_or_else(|| {
                ProjectBackupError::Invalid("invalid restore journal row identity".into())
            })?;
            if tuple.len() != 2 {
                return Err(ProjectBackupError::Invalid(
                    "invalid restore journal row identity".into(),
                ));
            }
            Ok(JournalRow {
                table: tuple[0].as_str().ok_or_else(|| {
                    ProjectBackupError::Invalid("invalid restore journal table".into())
                })?.to_owned(),
                key: tuple[1].as_str().ok_or_else(|| {
                    ProjectBackupError::Invalid("invalid restore journal key".into())
                })?.to_owned(),
                row: None,
            })
        })
        .collect()
}

/// What rollback does with one journaled row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum JournalRowDisposition {
    /// The row is exactly what the restore wrote and nothing outside the
    /// restore depends on it: delete it.
    Remove,
    /// The row changed, or a row the restore does not own still references
    /// it (directly, or through a foreign key that would cascade): keep it
    /// and its journal entry.
    Retain,
    /// The row no longer exists; there is nothing to delete or record.
    Absent,
}

/// One `ON DELETE CASCADE` foreign key from `child` to a journaled parent.
struct CascadeDependent {
    child: String,
    from: Vec<String>,
    to: Vec<String>,
    /// The child is a link table the restore populates without journaling
    /// (no `id` column). Its rows for the restored project are the restore's
    /// own and may cascade; rows for any other project are external.
    restore_owned_by_project: bool,
}

/// Cascade dependents of every table, derived from the live schema rather
/// than a hand-maintained list so a new child table cannot silently reopen
/// the cascade hole.
struct CascadeIndex {
    dependents: BTreeMap<String, Vec<CascadeDependent>>,
}

impl CascadeIndex {
    fn load(conn: &Connection) -> ProjectBackupResult<Self> {
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let mut dependents: BTreeMap<String, Vec<CascadeDependent>> = BTreeMap::new();
        for child in &tables {
            // (id, seq, table, from, to, on_update, on_delete, match)
            let keys: Vec<(i64, String, String, Option<String>, String)> = conn
                .prepare(&format!("PRAGMA foreign_key_list({})", quote_identifier(child)?))?
                .query_map([], |row| {
                    Ok((row.get(0)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(6)?))
                })?
                .collect::<Result<_, _>>()?;
            if keys.is_empty() {
                continue;
            }
            let columns = table_columns(conn, child)?;
            let restore_owned_by_project = child != "character_card_revisions"
                && TABLES.iter().any(|(name, _)| name == child)
                && !columns.iter().any(|column| column == "id")
                && columns.iter().any(|column| column == "project_id");
            // Composite keys arrive as several rows sharing one id.
            let mut grouped: BTreeMap<i64, (String, Vec<String>, Vec<String>)> = BTreeMap::new();
            for (id, parent, from, to, on_delete) in keys {
                if !on_delete.eq_ignore_ascii_case("CASCADE") {
                    continue;
                }
                let to = match to {
                    Some(to) => to,
                    None => primary_key_column(conn, &parent)?,
                };
                let entry = grouped
                    .entry(id)
                    .or_insert_with(|| (parent.clone(), Vec::new(), Vec::new()));
                entry.1.push(from);
                entry.2.push(to);
            }
            for (_, (parent, from, to)) in grouped {
                dependents.entry(parent).or_default().push(CascadeDependent {
                    child: child.clone(),
                    from,
                    to,
                    restore_owned_by_project,
                });
            }
        }
        Ok(Self { dependents })
    }

    /// True when a row outside the restore's ownership would be deleted by
    /// the cascade from this parent row.
    fn has_surviving_dependent(
        &self,
        conn: &Connection,
        table: &str,
        row: &BTreeMap<String, serde_json::Value>,
        project_id: &str,
    ) -> ProjectBackupResult<bool> {
        let Some(dependents) = self.dependents.get(table) else {
            return Ok(false);
        };
        for dependent in dependents {
            let mut values = Vec::with_capacity(dependent.to.len() + 1);
            let mut predicate = Vec::with_capacity(dependent.to.len() + 1);
            for (index, (from, to)) in dependent.from.iter().zip(&dependent.to).enumerate() {
                let value = row.get(to).ok_or_else(|| {
                    ProjectBackupError::Invalid(format!(
                        "{table} journal payload lacks cascade key column {to}"
                    ))
                })?;
                values.push(json_to_sql(value)?);
                predicate.push(format!("{}=?{}", quote_identifier(from)?, index + 1));
            }
            if dependent.restore_owned_by_project {
                values.push(SqlValue::Text(project_id.to_owned()));
                predicate.push(format!("project_id<>?{}", values.len()));
            }
            let sql = format!(
                "SELECT EXISTS(SELECT 1 FROM {} WHERE {})",
                quote_identifier(&dependent.child)?,
                predicate.join(" AND "),
            );
            let exists: bool = conn.query_row(&sql, params_from_iter(values), |r| r.get(0))?;
            if exists {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn primary_key_column(conn: &Connection, table: &str) -> ProjectBackupResult<String> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", quote_identifier(table)?))?;
    let keys: Vec<String> = stmt
        .query_map([], |row| Ok((row.get::<_, String>(1)?, row.get::<_, i64>(5)?)))?
        .filter_map(|row| row.map(|(name, pk)| (pk > 0).then_some(name)).transpose())
        .collect::<Result<_, _>>()?;
    match keys.as_slice() {
        [single] => Ok(single.clone()),
        _ => Err(ProjectBackupError::Invalid(format!(
            "cannot derive the cascade key of {table}"
        ))),
    }
}

fn journal_row_disposition(
    conn: &Connection,
    journal_row: &JournalRow,
    project_id: &str,
    cascade: &CascadeIndex,
) -> ProjectBackupResult<JournalRowDisposition> {
    let Some(row) = journal_row.row.as_ref() else {
        // Pre-payload journals cannot prove a row was not adopted or changed;
        // retain legacy compatibility while never treating them as an exact
        // ownership proof for newly written journals.
        return Ok(JournalRowDisposition::Remove);
    };
    match current_row_matches_exact(conn, &journal_row.table, row, &journal_row.key)? {
        None => return Ok(JournalRowDisposition::Absent),
        Some(false) => return Ok(JournalRowDisposition::Retain),
        Some(true) => {}
    }
    if row_has_external_reference(conn, &journal_row.table, row, project_id, cascade)? {
        return Ok(JournalRowDisposition::Retain);
    }
    Ok(JournalRowDisposition::Remove)
}

/// `Some(true)` when the row exists with exactly the journaled payload,
/// `Some(false)` when it exists with different content, `None` when absent.
fn current_row_matches_exact(
    conn: &Connection,
    table: &str,
    expected: &BTreeMap<String, serde_json::Value>,
    key: &str,
) -> ProjectBackupResult<Option<bool>> {
    let (where_sql, values) = if table == "character_card_revisions" {
        let card_id = expected.get("card_id").and_then(|value| value.as_str()).ok_or_else(|| {
            ProjectBackupError::Invalid("revision has invalid card_id".into())
        })?;
        let revision = expected.get("revision").and_then(|value| value.as_i64()).ok_or_else(|| {
            ProjectBackupError::Invalid("revision has invalid revision".into())
        })?;
        (
            "card_id=?1 AND revision=?2".to_owned(),
            vec![SqlValue::Text(card_id.to_owned()), SqlValue::Integer(revision)],
        )
    } else {
        (
            "id=?1".to_owned(),
            vec![SqlValue::Text(key.to_owned())],
        )
    };
    let columns = table_columns(conn, table)?;
    let sql = format!(
        "SELECT {} FROM {} WHERE {}",
        columns.iter().map(|column| quote_identifier(column)).collect::<Result<Vec<_>, _>>()?.join(","),
        quote_identifier(table)?,
        where_sql,
    );
    let Some(actual) = conn
        .query_row(&sql, params_from_iter(values), |row| {
            (0..columns.len())
                .map(|index| Ok(row.get_ref(index)?.to_owned().into()))
                .collect::<rusqlite::Result<Vec<SqlValue>>>()
        })
        .optional()?
    else {
        return Ok(None);
    };
    Ok(Some(columns.iter().enumerate().all(|(index, column)| {
        expected
            .get(column)
            .and_then(|value| json_to_sql(value).ok())
            .is_some_and(|value| value == actual[index])
    })))
}

/// True when deleting this journaled row would remove or orphan something
/// the restore does not own: a cross-project link to a shared resource, or
/// any child row that the schema would cascade-delete with it.
fn row_has_external_reference(
    conn: &Connection,
    table: &str,
    row: &BTreeMap<String, serde_json::Value>,
    project_id: &str,
    cascade: &CascadeIndex,
) -> ProjectBackupResult<bool> {
    if cascade.has_surviving_dependent(conn, table, row, project_id)? {
        return Ok(true);
    }
    let key = row.get("id").and_then(|value| value.as_str()).unwrap_or_default();
    let exists = match table {
        "projects" => conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM project_files WHERE project_id=?1)
             OR EXISTS(SELECT 1 FROM segments WHERE project_id=?1)
             OR EXISTS(SELECT 1 FROM character_cards WHERE project_id=?1)
             OR EXISTS(SELECT 1 FROM character_aliases WHERE project_id=?1)
             OR EXISTS(SELECT 1 FROM rework_requests WHERE project_id=?1)",
            [project_id],
            |r| r.get(0),
        )?,
        "translation_memories" => conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM project_tm_links WHERE tm_id=?1 AND project_id<>?2)",
            params![key, project_id],
            |r| r.get(0),
        )?,
        "translation_units" => conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM project_tm_links WHERE tm_id=(SELECT tm_id FROM translation_units WHERE id=?1) AND project_id<>?2)",
            params![key, project_id],
            |r| r.get(0),
        )?,
        "glossaries" => conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM project_glossary_links WHERE glossary_id=?1 AND project_id<>?2)",
            params![key, project_id],
            |r| r.get(0),
        )?,
        "glossary_entries" => conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM project_glossary_links WHERE glossary_id=(SELECT glossary_id FROM glossary_entries WHERE id=?1) AND project_id<>?2)",
            params![key, project_id],
            |r| r.get(0),
        )?,
        "character_cards" => conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM character_cards WHERE id=?1 AND project_id<>?2) OR EXISTS(SELECT 1 FROM project_character_cards WHERE character_card_id=?1 AND project_id<>?2)",
            params![key, project_id],
            |r| r.get(0),
        )?,
        "character_card_revisions" => conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM character_cards c JOIN character_card_revisions r ON r.card_id=c.id WHERE r.card_id=?1 AND r.revision=?2 AND c.project_id<>?3) OR EXISTS(SELECT 1 FROM project_character_cards WHERE character_card_id=?1 AND project_id<>?3)",
            params![row.get("card_id").and_then(|value| value.as_str()).unwrap_or_default(), row.get("revision").and_then(|value| value.as_i64()).unwrap_or_default(), project_id],
            |r| r.get(0),
        )?,
        "clients" => conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM projects WHERE client_id=?1 AND id<>?2) OR EXISTS(SELECT 1 FROM translation_memories WHERE client_id=?1 AND tm_type<>'master') OR EXISTS(SELECT 1 FROM glossaries WHERE client_id=?1)",
            params![key, project_id],
            |r| r.get(0),
        )?,
        _ => false,
    };
    Ok(exists)
}

fn dump_rows(
    conn: &Connection,
    table: &str,
    predicate: &str,
    id: &str,
) -> ProjectBackupResult<Vec<BTreeMap<String, serde_json::Value>>> {
    let mut stmt = conn.prepare(&format!("SELECT * FROM {table} WHERE {predicate}"))?;
    let columns = stmt
        .column_names()
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    let mapped = stmt.query_map(params![id], |row| {
        let mut out = BTreeMap::new();
        for (i, column) in columns.iter().enumerate() {
            out.insert(column.clone(), sql_to_json(row.get_ref(i)?));
        }
        Ok(out)
    })?;
    let mut rows = Vec::new();
    for row in mapped {
        if rows.len() >= MAX_TABLE_ROWS {
            return Err(ProjectBackupError::Invalid(format!(
                "table {table} exceeds the row limit"
            )));
        }
        rows.push(row?);
    }
    Ok(rows)
}

fn sql_to_json(value: rusqlite::types::ValueRef<'_>) -> serde_json::Value {
    match value {
        rusqlite::types::ValueRef::Null => serde_json::Value::Null,
        rusqlite::types::ValueRef::Integer(v) => v.into(),
        rusqlite::types::ValueRef::Real(v) => serde_json::json!(v),
        rusqlite::types::ValueRef::Text(v) => String::from_utf8_lossy(v).into(),
        rusqlite::types::ValueRef::Blob(v) => serde_json::json!({"blob": hex::encode(v)}),
    }
}

fn json_to_sql(value: &serde_json::Value) -> ProjectBackupResult<SqlValue> {
    Ok(match value {
        serde_json::Value::Null => SqlValue::Null,
        serde_json::Value::Bool(v) => SqlValue::Integer(*v as i64),
        serde_json::Value::Number(v) if v.is_i64() => SqlValue::Integer(v
            .as_i64()
            .ok_or_else(|| ProjectBackupError::Invalid("invalid integer value".into()))?),
        serde_json::Value::Number(v) => SqlValue::Real(v
            .as_f64()
            .ok_or_else(|| ProjectBackupError::Invalid("invalid real value".into()))?),
        serde_json::Value::String(v) => SqlValue::Text(v.clone()),
        serde_json::Value::Object(v) if v.len() == 1 => {
            let Some(blob) = v.get("blob").and_then(serde_json::Value::as_str) else {
                return Err(ProjectBackupError::Invalid(
                    "unsupported object value".into(),
                ));
            };
            SqlValue::Blob(
                hex::decode(blob)
                    .map_err(|e| ProjectBackupError::Invalid(e.to_string()))?,
            )
        }
        _ => return Err(ProjectBackupError::Invalid("unsupported value".into())),
    })
}

fn quote_identifier(identifier: &str) -> ProjectBackupResult<String> {
    if identifier.is_empty() || identifier.contains('\0') {
        return Err(ProjectBackupError::Invalid("invalid identifier".into()));
    }
    Ok(format!("\"{}\"", identifier.replace('"', "\"\"")))
}

fn table_columns(conn: &Connection, table: &str) -> ProjectBackupResult<Vec<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", quote_identifier(table)?))?;
    let columns = stmt
        .query_map([], |row| row.get(1))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(columns)
}

fn validate_archive_destination(db: &Database, destination: &Path) -> ProjectBackupResult<()> {
    let db_path = db.path();
    let forbidden = [
        db_path.clone(),
        db_path.with_extension("db-wal"),
        db_path.with_extension("db-shm"),
    ];
    if forbidden.iter().any(|path| same_path(path, destination)) {
        return Err(ProjectBackupError::Invalid(
            "backup destination is a database file".into(),
        ));
    }
    if destination.exists() {
        return Err(ProjectBackupError::Invalid(
            "backup destination already exists".into(),
        ));
    }
    Ok(())
}

fn validate_archive_source(db: &Database, archive: &Path) -> ProjectBackupResult<()> {
    if same_path(db.path(), archive)
        || same_path(&db.path().with_extension("db-wal"), archive)
        || same_path(&db.path().with_extension("db-shm"), archive)
    {
        return Err(ProjectBackupError::Invalid(
            "archive source is a database file".into(),
        ));
    }
    Ok(())
}

fn same_path(left: &Path, right: &Path) -> bool {
    let left = left.canonicalize().unwrap_or_else(|_| left.to_path_buf());
    let right = right.canonicalize().unwrap_or_else(|_| right.to_path_buf());
    left == right
}

/// Serialize archive metadata into a bounded buffer. serde_json writes
/// incrementally, so a malformed or unexpectedly large database value cannot
/// cause an unbounded temporary allocation before the archive limit is known.
fn serialize_json_limited<T: Serialize>(
    value: &T,
    max_bytes: u64,
    pretty: bool,
) -> ProjectBackupResult<Vec<u8>> {
    struct LimitedBuffer {
        bytes: Vec<u8>,
        max_bytes: u64,
    }

    impl Write for LimitedBuffer {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let next = (self.bytes.len() as u64)
                .checked_add(bytes.len() as u64)
                .ok_or_else(|| std::io::Error::other("serialized archive size overflow"))?;
            if next > self.max_bytes {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "serialized archive entry exceeds the size limit",
                ));
            }
            self.bytes.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let mut buffer = LimitedBuffer {
        bytes: Vec::new(),
        max_bytes,
    };
    let result = if pretty {
        serde_json::to_writer_pretty(&mut buffer, value)
    } else {
        serde_json::to_writer(&mut buffer, value)
    };
    result.map_err(|error| {
        if error.is_io() {
            ProjectBackupError::Invalid("serialized archive entry exceeds the size limit".into())
        } else {
            ProjectBackupError::Json(error)
        }
    })?;
    Ok(buffer.bytes)
}

fn copy_limited<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    max_bytes: u64,
    declared_size: u64,
) -> ProjectBackupResult<u64> {
    let mut buffer = [0u8; 64 * 1024];
    let mut copied = 0u64;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        let next = copied
            .checked_add(read as u64)
            .ok_or_else(|| ProjectBackupError::Invalid("expanded size overflow".into()))?;
        if next > max_bytes {
            return Err(ProjectBackupError::Invalid(
                "expanded entry exceeds the size limit".into(),
            ));
        }
        if next > declared_size {
            return Err(ProjectBackupError::Invalid(
                "entry exceeds its declared size; entry size changed while it was being archived"
                    .into(),
            ));
        }
        writer.write_all(&buffer[..read])?;
        copied = next;
    }
    if copied != declared_size {
        return Err(ProjectBackupError::Invalid(
            "entry size changed while it was being archived".into(),
        ));
    }
    Ok(copied)
}

#[cfg(unix)]
fn sync_parent(path: &Path) -> std::io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    File::open(parent)?.sync_all()?;
    Ok(())
}

#[cfg(windows)]
fn sync_parent(path: &Path) -> std::io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    sync_directory(parent)
}

#[cfg(all(not(unix), not(windows)))]
fn sync_parent(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

struct DestinationGuard {
    path: Option<PathBuf>,
    identity: Option<FileIdentity>,
    handle: Option<File>,
    cleanup_attempted: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FileIdentity {
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
    #[cfg(not(unix))]
    created: Option<std::time::SystemTime>,
}

fn file_identity(file: &File) -> std::io::Result<FileIdentity> {
    let metadata = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        return Ok(FileIdentity {
            device: metadata.dev(),
            inode: metadata.ino(),
        });
    }
    #[cfg(not(unix))]
    {
        Ok(FileIdentity {
            created: metadata.created().ok(),
        })
    }
}

impl DestinationGuard {
    fn new() -> Self {
        Self {
            path: None,
            identity: None,
            handle: None,
            cleanup_attempted: false,
        }
    }

    fn arm(&mut self, destination: &Path) -> std::io::Result<()> {
        self.path = Some(destination.to_path_buf());
        let file = File::open(destination)?;
        self.identity = Some(file_identity(&file)?);
        // Keep the handle alive until cleanup/disarm. On platforms that honor
        // open-file sharing this also prevents an unrelated process from
        // replacing the authenticated file while cleanup is in flight.
        #[cfg(unix)]
        {
            self.handle = Some(file);
        }
        #[cfg(not(unix))]
        drop(file);
        Ok(())
    }

    fn disarm(&mut self) {
        self.path = None;
        self.identity = None;
        self.handle = None;
    }

    fn cleanup(&mut self) -> std::io::Result<()> {
        self.cleanup_attempted = true;
        if let Some(destination) = self.path.as_deref() {
            let current = File::open(destination).and_then(|file| file_identity(&file));
            if current.as_ref().ok().copied() != self.identity {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "published destination identity changed",
                ));
            }
            remove_published_destination(destination)?;
            self.path = None;
            self.identity = None;
            self.handle = None;
        }
        Ok(())
    }
}

impl Drop for DestinationGuard {
    fn drop(&mut self) {
        if !self.cleanup_attempted {
            let _ = self.cleanup();
        }
    }
}

fn publish_backup_no_replace(temp: &Path, destination: &Path) -> std::io::Result<()> {
    let mut destination_guard = DestinationGuard::new();
    let result = (|| {
        let initial_rename = if force_cross_device() {
            publish_failure_checkpoint(PublishFailure::Rename)?;
            Err(std::io::Error::from_raw_os_error(cross_device_error_code()))
        } else {
            publish_failure_checkpoint(PublishFailure::Rename)?;
            no_replace_rename(temp, destination)
        };
        match initial_rename {
            Ok(()) => {
                destination_guard.arm(destination)?;
                publish_failure_checkpoint(PublishFailure::ParentSyncAfterRename)?;
                sync_parent(destination)?;
                Ok(())
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::Unsupported || is_cross_device(&error) =>
            {
                // Filesystems without a no-replace rename still get strict
                // no-clobber semantics through create_new.  The destination is
                // opened only after the fully synced temporary archive exists.
                let mut input = File::open(temp)?;
                let mut output = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(destination)?;
                destination_guard.arm(destination)?;
                publish_failure_checkpoint(PublishFailure::Copy)?;
                let temp_size = std::fs::metadata(temp)?.len();
                let copy_result = copy_limited(&mut input, &mut output, temp_size, temp_size);
                if let Err(copy_error) = copy_result {
                    return Err(match copy_error {
                        ProjectBackupError::Io(error) => error,
                        ProjectBackupError::Invalid(message) => {
                            std::io::Error::new(std::io::ErrorKind::InvalidData, message)
                        }
                        other => std::io::Error::other(other.to_string()),
                    });
                }
                publish_failure_checkpoint(PublishFailure::OutputSyncAfterCopy)?;
                output.sync_all()?;
                publish_failure_checkpoint(PublishFailure::ParentSyncAfterCopy)?;
                sync_parent(destination)?;
                std::fs::remove_file(temp)?;
                Ok(())
            }
            Err(error) => Err(error),
        }
    })();
    match result {
        Ok(()) => {
            destination_guard.disarm();
            Ok(())
        }
        Err(error) => match destination_guard.cleanup() {
            Ok(()) => Err(error),
            Err(cleanup_error) => Err(std::io::Error::new(
                error.kind(),
                format!("{error}; destination cleanup failed: {cleanup_error}"),
            )),
        },
    }
}

fn remove_published_destination(path: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    if PUBLISH_CLEANUP_FAILURE.with(Cell::get) {
        return Err(std::io::Error::other("injected destination cleanup failure"));
    }
    std::fs::remove_file(path)
}

fn check_zip_entry_limits(
    name: &str,
    declared_size: u64,
    compressed_size: u64,
    max_size: u64,
) -> ProjectBackupResult<()> {
    if declared_size > max_size {
        return Err(ProjectBackupError::Invalid(format!(
            "archive entry {name} exceeds the size limit"
        )));
    }
    if declared_size > 0
        && (compressed_size == 0
            || declared_size
                > compressed_size.saturating_mul(MAX_COMPRESSION_RATIO))
    {
        return Err(ProjectBackupError::Invalid(format!(
            "archive entry {name} has an unsafe compression ratio"
        )));
    }
    Ok(())
}

struct BoundedZipReader<'a> {
    entry: zip::read::ZipFile<'a>,
    name: String,
    max_size: u64,
    declared_size: u64,
    actual_size: u64,
}

impl Read for BoundedZipReader<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let read = self.entry.read(buffer)?;
        if read == 0 {
            return Ok(0);
        }
        let next = self
            .actual_size
            .checked_add(read as u64)
            .ok_or_else(|| std::io::Error::other("expanded size overflow"))?;
        if next > self.max_size {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("archive entry {} exceeds the size limit", self.name),
            ));
        }
        if next > self.declared_size {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("archive entry {} exceeds its declared size", self.name),
            ));
        }
        self.actual_size = next;
        Ok(read)
    }
}

impl BoundedZipReader<'_> {
    fn finish(self) -> ProjectBackupResult<u64> {
        if self.actual_size != self.declared_size {
            return Err(ProjectBackupError::Invalid(format!(
                "archive entry {} has an invalid declared size",
                self.name
            )));
        }
        Ok(self.actual_size)
    }
}

fn map_streaming_table_error(error: serde_json::Error) -> ProjectBackupError {
    let message = error.to_string();
    if error.is_io() || message.contains("row limit") {
        ProjectBackupError::Invalid(message)
    } else {
        ProjectBackupError::Json(error)
    }
}

fn read_zip_table_limited(
    zip: &mut ZipArchive<File>,
    name: &str,
    max_size: u64,
    expanded_total: &mut u64,
    limits: ArchiveLimits,
    remaining_rows: &mut usize,
) -> ProjectBackupResult<ArchiveTable> {
    let entry = zip.by_name(name)?;
    let declared_size = entry.size();
    check_zip_entry_limits(name, declared_size, entry.compressed_size(), max_size)?;
    if expanded_total
        .checked_add(declared_size)
        .is_none_or(|total| total > limits.max_total_expanded_bytes)
    {
        return Err(ProjectBackupError::Invalid(
            "archive exceeds the total expanded size limit".into(),
        ));
    }

    let (table, actual_size) = {
        let reader = BoundedZipReader {
            entry,
            name: name.to_owned(),
            max_size,
            declared_size,
            actual_size: 0,
        };
        let mut reader = reader;
        let mut decoder = serde_json::Deserializer::from_reader(&mut reader);
        let row_limit = (*remaining_rows).min(MAX_TABLE_ROWS);
        let row_limit_message = if *remaining_rows < MAX_TABLE_ROWS {
            "archive exceeds the aggregate row limit"
        } else {
            "table exceeds the row limit"
        };
        let table = deserialize_archive_table_with_limit(
            &mut decoder,
            row_limit,
            row_limit_message,
        )
        .map_err(map_streaming_table_error)?;
        decoder.end().map_err(map_streaming_table_error)?;
        drop(decoder);
        let actual_size = reader.finish()?;
        (table, actual_size)
    };
    *remaining_rows = remaining_rows
        .checked_sub(table.rows.len())
        .ok_or_else(|| ProjectBackupError::Invalid("archive row count overflow".into()))?;
    *expanded_total = expanded_total
        .checked_add(actual_size)
        .ok_or_else(|| ProjectBackupError::Invalid("archive expanded size overflow".into()))?;
    if *expanded_total > limits.max_total_expanded_bytes {
        return Err(ProjectBackupError::Invalid(
            "archive exceeds the total expanded size limit".into(),
        ));
    }
    Ok(table)
}

fn read_zip_entry_limited(
    zip: &mut ZipArchive<File>,
    name: &str,
    max_size: u64,
    expanded_total: &mut u64,
    limits: ArchiveLimits,
) -> ProjectBackupResult<Vec<u8>> {
    let mut entry = zip.by_name(name)?;
    let declared_size = entry.size();
    check_zip_entry_limits(name, declared_size, entry.compressed_size(), max_size)?;
    if expanded_total
        .checked_add(declared_size)
        .is_none_or(|total| total > limits.max_total_expanded_bytes)
    {
        return Err(ProjectBackupError::Invalid(
            "archive exceeds the total expanded size limit".into(),
        ));
    }
    let capacity = usize::try_from(declared_size)
        .map_err(|_| ProjectBackupError::Invalid(format!("archive entry {name} is too large")))?;
    let mut bytes = Vec::with_capacity(capacity);
    let mut buffer = [0u8; 64 * 1024];
    let mut actual_size = 0u64;
    loop {
        let read = entry.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        actual_size = actual_size
            .checked_add(read as u64)
            .ok_or_else(|| ProjectBackupError::Invalid("expanded size overflow".into()))?;
        if actual_size > max_size || actual_size > declared_size {
            return Err(ProjectBackupError::Invalid(format!(
                "archive entry {name} exceeds its declared size"
            )));
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
    if actual_size != declared_size {
        return Err(ProjectBackupError::Invalid(format!(
            "archive entry {name} has an invalid declared size"
        )));
    }
    *expanded_total = expanded_total
        .checked_add(actual_size)
        .ok_or_else(|| ProjectBackupError::Invalid("archive expanded size overflow".into()))?;
    if *expanded_total > limits.max_total_expanded_bytes {
        return Err(ProjectBackupError::Invalid(
            "archive exceeds the total expanded size limit".into(),
        ));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use tempfile::tempdir;

    fn rewrite_project_file_asset_paths(
        source: &Path,
        destination: &Path,
        member_relative: &str,
        restored_path: &str,
    ) {
        let mut source_zip = ZipArchive::new(File::open(source).unwrap()).unwrap();
        let mut entries = Vec::new();
        for index in 0..source_zip.len() {
            let mut entry = source_zip.by_index(index).unwrap();
            let name = entry.name().to_owned();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            entries.push((name, bytes));
        }

        let manifest_entry = entries
            .iter_mut()
            .find(|(name, _)| name == "manifest.json")
            .unwrap();
        let mut manifest: ArchiveManifest = serde_json::from_slice(&manifest_entry.1).unwrap();
        assert_eq!(manifest.assets.len(), 1);
        assert_eq!(manifest.assets[0].table, "project_files");
        let original_member = manifest.assets[0].member.clone();
        let malicious_member = format!("assets/files/{member_relative}");
        manifest.assets[0].member = malicious_member.clone();
        manifest.assets[0].restored_path = restored_path.to_owned();
        manifest_entry.1 = serde_json::to_vec_pretty(&manifest).unwrap();

        let files_entry = entries
            .iter_mut()
            .find(|(name, _)| name == "project_files.json")
            .unwrap();
        let mut files: ArchiveTable = serde_json::from_slice(&files_entry.1).unwrap();
        assert_eq!(files.rows.len(), 1);
        files.rows[0].insert("relative_path".into(), restored_path.into());
        files_entry.1 = serde_json::to_vec(&files).unwrap();

        let asset_entry = entries
            .iter_mut()
            .find(|(name, _)| name == &original_member)
            .unwrap();
        asset_entry.0 = malicious_member;

        let output = File::create(destination).unwrap();
        let mut writer = ZipWriter::new(output);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, bytes) in entries {
            writer.start_file(name, options).unwrap();
            writer.write_all(&bytes).unwrap();
        }
        writer.finish().unwrap().sync_all().unwrap();
    }

    #[test]
    fn safe_relative_rejects_ntfs_alternate_data_stream_syntax_in_any_component() {
        for unsafe_path in [
            "baseasset:payload",
            "baseasset::$DATA",
            "folder:payload/report.txt",
            "folder/report.txt:payload",
            "folder/report.txt::$DATA",
        ] {
            assert_eq!(safe_relative(unsafe_path), None, "{unsafe_path}");
        }

        for safe_path in [
            "baseasset",
            "folder/report.txt",
            "資料/翻訳.txt",
            "folder/report：translated.txt",
        ] {
            assert_eq!(safe_relative(safe_path), Some(PathBuf::from(safe_path)));
        }
    }

    #[test]
    fn restore_rejects_ntfs_ads_asset_paths_before_file_or_database_changes() {
        let dir = tempdir().unwrap();
        let source_root = dir.path().join("source");
        std::fs::create_dir(&source_root).unwrap();
        std::fs::write(source_root.join("baseasset"), b"archive payload").unwrap();
        let source = Database::in_memory().unwrap();
        let project_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        source
            .get()
            .unwrap()
            .execute(
                "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'ADS','en','ja',?2,'{}')",
                params![project_id.to_string(), source_root.to_string_lossy().to_string()],
            )
            .unwrap();
        source
            .get()
            .unwrap()
            .execute(
                "INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?1,?2,'baseasset','txt','baseasset')",
                params![file_id.to_string(), project_id.to_string()],
            )
            .unwrap();
        let valid_archive = dir.path().join("valid.housecat");
        backup_project(&source, project_id, &valid_archive).unwrap();

        let restore_base = dir.path().join("restore-base");
        std::fs::create_dir(&restore_base).unwrap();
        let sentinel = restore_base.join("sentinel.txt");
        std::fs::write(&sentinel, b"do not replace").unwrap();
        let restored = Database::new(dir.path().join("restored.sqlite")).unwrap();
        let recovery_root = dir.path().join(".housecat-restores");
        // File-backed database startup creates and syncs this recovery control
        // directory even when there is no pending restore. ADS preflight must
        // leave its contents unchanged: no marker, reservation, lock, or
        // extraction staging directory belongs to the rejected archive.
        assert!(recovery_root.is_dir());
        let mut recovery_entries_before = std::fs::read_dir(&recovery_root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        recovery_entries_before.sort();

        // Each crafted value exists only as a ZIP member/manifest string. The
        // test never asks the host filesystem to create an ADS path.
        for (index, (member_relative, restored_path)) in [
            ("baseasset:payload", "baseasset"),
            ("baseasset::$DATA", "baseasset"),
            ("baseasset", "folder/report.txt:payload"),
            ("baseasset", "folder/report.txt::$DATA"),
        ]
        .into_iter()
        .enumerate()
        {
            let malformed = dir.path().join(format!("ads-{index}.housecat"));
            rewrite_project_file_asset_paths(
                &valid_archive,
                &malformed,
                member_relative,
                restored_path,
            );
            let portable = restore_base.join(format!("project-{index}"));
            let result = restore_project_to(&restored, &malformed, Some(&portable));
            assert!(matches!(
                result,
                Err(ProjectBackupError::Invalid(message))
                    if message.contains("unsafe asset member")
            ));
            assert!(!portable.exists());
            let mut recovery_entries_after = std::fs::read_dir(&recovery_root)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect::<Vec<_>>();
            recovery_entries_after.sort();
            assert_eq!(recovery_entries_after, recovery_entries_before);
            assert_eq!(std::fs::read(&sentinel).unwrap(), b"do not replace");
            assert_eq!(
                restored
                    .get()
                    .unwrap()
                    .query_row(
                        "SELECT COUNT(*) FROM projects WHERE id = ?1",
                        [project_id.to_string()],
                        |row| row.get::<_, i64>(0),
                    )
                    .unwrap(),
                0
            );
            assert_eq!(
                restored
                    .get()
                    .unwrap()
                    .query_row("SELECT COUNT(*) FROM restore_journal", [], |row| {
                        row.get::<_, i64>(0)
                    })
                    .unwrap(),
                0
            );
        }
    }

    #[test]
    fn backup_and_restore_round_trip_project_rows_and_segments() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("nested")).unwrap();
        std::fs::write(dir.path().join("nested/demo.xlf"), b"source file").unwrap();
        let source = Database::in_memory().unwrap();
        let id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        let segment_id = Uuid::new_v4();
        let card_id = Uuid::new_v4();
        {
            let conn = source.get().unwrap();
            conn.execute("INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Demo','en','ja',?2,'{}')", params![id.to_string(), dir.path().to_string_lossy().to_string()]).unwrap();
            conn.execute("INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?1,?2,'demo.xlf','xliff','nested/demo.xlf')", params![file_id.to_string(), id.to_string()]).unwrap();
            conn.execute("INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present) VALUES (?1,?2,?3,0,'Hello','こんにちは',1)", params![segment_id.to_string(), file_id.to_string(), id.to_string()]).unwrap();
            conn.execute("INSERT INTO character_cards (id,project_id,name,data,avatar_path) VALUES (?1,?2,'No Avatar','{}',NULL)", params![card_id.to_string(), id.to_string()]).unwrap();
        }
        let archive = dir.path().join("demo.housecat");
        backup_project(&source, id, &archive).unwrap();
        let restored = Database::in_memory().unwrap();
        let portable = dir.path().join("restored");
        assert_eq!(
            restore_project_to(&restored, &archive, Some(&portable)).unwrap(),
            id
        );
        assert!(portable.join("nested/demo.xlf").is_file());
        let conn = restored.get().unwrap();
        let target: String = conn
            .query_row(
                "SELECT target FROM segments WHERE id=?1",
                [segment_id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(target, "こんにちは");
        drop(conn);
        let collision = restore_project(&restored, &archive).unwrap_err();
        assert!(
            matches!(collision, ProjectBackupError::Invalid(message) if message.contains("collision"))
        );
    }

    #[test]
    fn backup_excludes_master_translation_memory_and_units() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("source.txt"), b"source").unwrap();
        let db = Database::in_memory().unwrap();
        let project = Uuid::new_v4();
        let file = Uuid::new_v4();
        let master = Uuid::new_v4();
        let project_tm = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects(id,name,source_lang,target_lang,path,settings) VALUES (?1,'P','en','ja',?2,?3)",
            params![project.to_string(), root.to_string_lossy().to_string(), serde_json::json!({"tm_ids":[project_tm.to_string(),master.to_string()]}).to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files(id,project_id,filename,format,relative_path) VALUES (?1,?2,'source.txt','txt','source.txt')",
            params![file.to_string(), project.to_string()],
        )
        .unwrap();
        for (id, kind) in [(master, "master"), (project_tm, "project")] {
            conn.execute(
                "INSERT INTO translation_memories(id,name,tm_type,source_lang,target_lang) VALUES (?1,?2,?3,'en','ja')",
                params![id.to_string(), kind, kind],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO project_tm_links(project_id,tm_id) VALUES (?1,?2)",
                params![project.to_string(), id.to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO translation_units(id,tm_id,source_lang,target_lang,source,target,source_normalized,source_hash) VALUES (?1,?2,'en','ja',?3,?4,?3,1)",
                params![Uuid::new_v4().to_string(), id.to_string(), kind, kind],
            )
            .unwrap();
        }
        drop(conn);
        let archive = dir.path().join("backup.housecat");
        backup_project(&db, project, &archive).unwrap();
        let mut zip = ZipArchive::new(File::open(archive).unwrap()).unwrap();
        let mut tms = String::new();
        zip.by_name("translation_memories.json").unwrap().read_to_string(&mut tms).unwrap();
        assert!(!tms.contains(&master.to_string()));
        assert!(tms.contains(&project_tm.to_string()));
        let mut tus = String::new();
        zip.by_name("translation_units.json").unwrap().read_to_string(&mut tus).unwrap();
        assert!(!tus.contains("master"));
        let mut links = String::new();
        zip.by_name("project_tm_links.json").unwrap().read_to_string(&mut links).unwrap();
        assert!(!links.contains(&master.to_string()));
    }

    #[test]
    fn backup_uses_authoritative_project_settings_and_repairs_master_ids() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("source.txt"), b"source").unwrap();
        let db = Database::in_memory().unwrap();
        let project = Uuid::new_v4();
        let shared_tm = Uuid::new_v4();
        let master_tm = Uuid::new_v4();
        let unit = Uuid::new_v4();
        let file = Uuid::new_v4();
        let settings = serde_json::json!({
            "tm_ids": [shared_tm.to_string(), master_tm.to_string()],
            "glossary_ids": [],
        });
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects(id,name,source_lang,target_lang,path,settings) VALUES (?1,'P','en','ja',?2,?3)",
            params![project.to_string(), root.to_string_lossy().to_string(), settings.to_string()],
        ).unwrap();
        conn.execute(
            "INSERT INTO project_files(id,project_id,filename,format,relative_path) VALUES (?1,?2,'source.txt','txt','source.txt')",
            params![file.to_string(), project.to_string()],
        ).unwrap();
        conn.execute(
            "INSERT INTO translation_memories(id,name,tm_type,source_lang,target_lang) VALUES (?1,'Shared','project','en','ja'),(?2,'Master','master','en','ja')",
            params![shared_tm.to_string(), master_tm.to_string()],
        ).unwrap();
        conn.execute(
            "INSERT INTO project_tm_links(project_id,tm_id) VALUES (?1,?2), (?1,?3)",
            params![project.to_string(), shared_tm.to_string(), master_tm.to_string()],
        ).unwrap();
        conn.execute(
            "INSERT INTO translation_units(id,tm_id,source_lang,target_lang,source,target,source_normalized,source_hash) VALUES (?1,?2,'en','ja','shared','共有','shared',1)",
            params![unit.to_string(), shared_tm.to_string()],
        ).unwrap();
        drop(conn);

        let archive = dir.path().join("settings.housecat");
        backup_project(&db, project, &archive).unwrap();
        let restored = Database::in_memory().unwrap();
        restore_project(&restored, &archive).unwrap();
        let conn = restored.get().unwrap();
        let restored_settings: serde_json::Value = serde_json::from_str(
            &conn.query_row("SELECT settings FROM projects WHERE id=?1", [project.to_string()], |r| r.get::<_, String>(0)).unwrap(),
        ).unwrap();
        assert_eq!(restored_settings["tm_ids"], serde_json::json!([shared_tm.to_string()]));
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM translation_memories WHERE id=?1", [shared_tm.to_string()], |r| r.get::<_, i64>(0)).unwrap(), 1);
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM translation_memories WHERE id=?1", [master_tm.to_string()], |r| r.get::<_, i64>(0)).unwrap(), 0);
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM translation_units WHERE id=?1", [unit.to_string()], |r| r.get::<_, i64>(0)).unwrap(), 1);
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM project_tm_links WHERE tm_id=?1", [master_tm.to_string()], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn restore_round_trips_production_character_card_revisions() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("source.txt"), b"source").unwrap();
        let source = Database::in_memory().unwrap();
        let project = Uuid::new_v4();
        let card = Uuid::new_v4();
        let conn = source.get().unwrap();
        conn.execute(
            "INSERT INTO projects(id,name,source_lang,target_lang,path,settings) VALUES (?1,'P','en','ja',?2,'{}')",
            params![project.to_string(), root.to_string_lossy().to_string()],
        ).unwrap();
        conn.execute(
            "INSERT INTO character_cards(id,project_id,name,data,revision) VALUES (?1,?2,'Hero','{\"name\":\"Hero\"}',3)",
            params![card.to_string(), project.to_string()],
        ).unwrap();
        for (revision, data) in [(1, "old"), (2, "new"), (3, "latest")] {
            conn.execute(
                "INSERT INTO character_card_revisions(card_id,revision,data,note) VALUES (?1,?2,?3,?4)",
                params![card.to_string(), revision, data, format!("note-{revision}")],
            ).unwrap();
        }
        drop(conn);
        let archive = dir.path().join("cards.housecat");
        backup_project(&source, project, &archive).unwrap();
        let restored = Database::in_memory().unwrap();
        restore_project(&restored, &archive).unwrap();
        let check = restored.get().unwrap();
        let rows = check
            .prepare("SELECT revision,data,note FROM character_card_revisions WHERE card_id=?1 ORDER BY revision")
            .unwrap()
            .query_map([card.to_string()], |r| Ok((r.get::<_, i32>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows, vec![(1, "old".into(), "note-1".into()), (2, "new".into(), "note-2".into()), (3, "latest".into(), "note-3".into())]);
    }

    #[test]
    fn restore_reconciles_identical_shared_resources_and_rejects_conflicts() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("source.txt"), b"source").unwrap();
        let source = Database::in_memory().unwrap();
        let project = Uuid::new_v4();
        let client = Uuid::new_v4();
        let tm = Uuid::new_v4();
        let tu = Uuid::new_v4();
        let glossary = Uuid::new_v4();
        let entry = Uuid::new_v4();
        let card = Uuid::new_v4();
        let conn = source.get().unwrap();
        conn.execute("INSERT INTO clients(id,name,created_at) VALUES (?1,'Shared client','2024-01-01T00:00:00Z')", [client.to_string()]).unwrap();
        conn.execute("INSERT INTO projects(id,name,source_lang,target_lang,path,settings,client_id) VALUES (?1,'P','en','ja',?2,'{}',?3)", params![project.to_string(), root.to_string_lossy().to_string(), client.to_string()]).unwrap();
        conn.execute("INSERT INTO translation_memories(id,name,tm_type,source_lang,target_lang,client_id) VALUES (?1,'Shared TM','project','en','ja',?2)", params![tm.to_string(), client.to_string()]).unwrap();
        conn.execute("INSERT INTO project_tm_links(project_id,tm_id) VALUES (?1,?2)", params![project.to_string(), tm.to_string()]).unwrap();
        conn.execute("INSERT INTO translation_units(id,tm_id,source_lang,target_lang,source,target,source_normalized,source_hash) VALUES (?1,?2,'en','ja','hello','こんにちは','hello',1)", params![tu.to_string(), tm.to_string()]).unwrap();
        conn.execute("INSERT INTO glossaries(id,name,source_lang,target_lang,client_id) VALUES (?1,'Shared glossary','en','ja',?2)", params![glossary.to_string(), client.to_string()]).unwrap();
        conn.execute("INSERT INTO glossary_entries(id,glossary_id,source_term,target_term) VALUES (?1,?2,'hello','こんにちは')", params![entry.to_string(), glossary.to_string()]).unwrap();
        conn.execute("INSERT INTO project_glossary_links(project_id,glossary_id) VALUES (?1,?2)", params![project.to_string(), glossary.to_string()]).unwrap();
        conn.execute("INSERT INTO character_cards(id,project_id,name,data,created_at,modified_at) VALUES (?1,?2,'Shared card','{}','2024-01-01T00:00:00Z','2024-01-01T00:00:00Z')", params![card.to_string(), project.to_string()]).unwrap();
        conn.execute("INSERT INTO project_character_cards(project_id,character_card_id) VALUES (?1,?2)", params![project.to_string(), card.to_string()]).unwrap();
        drop(conn);
        let archive = dir.path().join("shared.housecat");
        backup_project(&source, project, &archive).unwrap();

        let conflicting = Database::in_memory().unwrap();
        conflicting
            .get()
            .unwrap()
            .execute(
                "INSERT INTO clients(id,name) VALUES (?1,'Different client')",
                [client.to_string()],
            )
            .unwrap();
        let error = restore_project(&conflicting, &archive).unwrap_err();
        assert!(error.to_string().contains("conflicting shared resource in clients"));

        let target = Database::in_memory().unwrap();
        let owner = Uuid::new_v4();
        let conn = target.get().unwrap();
        conn.execute("INSERT INTO clients(id,name,created_at) VALUES (?1,'Shared client','2024-01-01T00:00:00Z')", [client.to_string()]).unwrap();
        conn.execute("INSERT INTO projects(id,name,source_lang,target_lang,path,settings) VALUES (?1,'Owner','en','ja','/owner','{}')", [owner.to_string()]).unwrap();
        conn.execute("INSERT INTO translation_memories(id,name,tm_type,source_lang,target_lang,client_id) VALUES (?1,'Shared TM','project','en','ja',?2)", params![tm.to_string(), client.to_string()]).unwrap();
        conn.execute("INSERT INTO translation_units(id,tm_id,source_lang,target_lang,source,target,source_normalized,source_hash) VALUES (?1,?2,'en','ja','hello','こんにちは','hello',1)", params![tu.to_string(), tm.to_string()]).unwrap();
        conn.execute("INSERT INTO glossaries(id,name,source_lang,target_lang,client_id) VALUES (?1,'Shared glossary','en','ja',?2)", params![glossary.to_string(), client.to_string()]).unwrap();
        conn.execute("INSERT INTO glossary_entries(id,glossary_id,source_term,target_term) VALUES (?1,?2,'hello','こんにちは')", params![entry.to_string(), glossary.to_string()]).unwrap();
        conn.execute("INSERT INTO character_cards(id,project_id,name,data,created_at,modified_at) VALUES (?1,?2,'Shared card','{}','2024-01-01T00:00:00Z','2024-01-01T00:00:00Z')", params![card.to_string(), owner.to_string()]).unwrap();
        drop(conn);
        restore_project(&target, &archive).unwrap();
        let conn = target.get().unwrap();
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM clients WHERE id=?1", [client.to_string()], |r| r.get::<_, i32>(0)).unwrap(), 1);
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM translation_units WHERE id=?1", [tu.to_string()], |r| r.get::<_, i32>(0)).unwrap(), 1);
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM projects WHERE id=?1", [project.to_string()], |r| r.get::<_, i32>(0)).unwrap(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn backup_rejects_project_asset_symlink_that_escapes_project_root() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        let outside = dir.path().join("secret.txt");
        std::fs::write(&outside, b"proprietary").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("source.txt")).unwrap();
        let db = Database::in_memory().unwrap();
        let project = Uuid::new_v4();
        let file = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute("INSERT INTO projects(id,name,source_lang,target_lang,path,settings) VALUES (?1,'P','en','ja',?2,'{}')", params![project.to_string(), root.to_string_lossy().to_string()]).unwrap();
        conn.execute("INSERT INTO project_files(id,project_id,filename,format,relative_path) VALUES (?1,?2,'source.txt','txt','source.txt')", params![file.to_string(), project.to_string()]).unwrap();
        drop(conn);
        let error = backup_project(&db, project, &dir.path().join("escape.housecat")).unwrap_err();
        assert!(error.to_string().contains("outside project root"));
    }

    #[test]
    fn backup_and_restore_preserves_foreign_owned_shared_card_links() {
        let dir = tempdir().unwrap();
        let source = Database::in_memory().unwrap();
        let owner = Uuid::new_v4();
        let project = Uuid::new_v4();
        let card = Uuid::new_v4();
        let file = Uuid::new_v4();
        let segment = Uuid::new_v4();
        let request = Uuid::new_v4();
        std::fs::write(dir.path().join("b.txt"), b"source").unwrap();
        let conn = source.get().unwrap();
        conn.execute("INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'A','en','ja','/a','{}'),(?2,'B','en','ja',?3,'{}')", params![owner.to_string(), project.to_string(), dir.path().to_string_lossy().to_string()]).unwrap();
        conn.execute("INSERT INTO character_cards (id,project_id,name,data) VALUES (?1,?2,'Shared','{}')", params![card.to_string(), owner.to_string()]).unwrap();
        conn.execute("INSERT INTO project_character_cards VALUES (?1,?2)", params![project.to_string(), card.to_string()]).unwrap();
        conn.execute("INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?1,?2,'b.txt','txt','b.txt')", params![file.to_string(), project.to_string()]).unwrap();
        conn.execute("INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present) VALUES (?1,?2,?3,0,'S','T',1)", params![segment.to_string(), file.to_string(), project.to_string()]).unwrap();
        conn.execute("INSERT INTO rework_requests (id,project_id,segment_id,card_id,card_revision) VALUES (?1,?2,?3,?4,1)", params![request.to_string(), project.to_string(), segment.to_string(), card.to_string()]).unwrap();
        drop(conn);
        let archive = dir.path().join("shared.housecat");
        backup_project(&source, project, &archive).unwrap();
        let relation_json = std::fs::File::open(&archive).unwrap();
        let mut zip = ZipArchive::new(relation_json).unwrap();
        let mut relation = String::new();
        zip.by_name("project_character_cards.json").unwrap().read_to_string(&mut relation).unwrap();
        assert!(relation.contains(&card.to_string()));
        drop(zip);
        let mut crafted = Vec::new();
        let mut crafted_zip = ZipArchive::new(std::fs::File::open(&archive).unwrap()).unwrap();
        for (name, _) in TABLES {
            let mut entry = crafted_zip.by_name(&format!("{name}.json")).unwrap();
            let mut bytes = String::new();
            entry.read_to_string(&mut bytes).unwrap();
            crafted.push(((*name).to_string(), serde_json::from_str::<ArchiveTable>(&bytes).unwrap()));
        }
        crafted.iter_mut().find(|(name, _)| name == "project_character_cards").unwrap().1.rows.clear();
        assert!(validate_archive_ownership(&crafted, project).is_err());
        let restored = Database::in_memory().unwrap();
        restore_project(&restored, &archive).unwrap();
        let check = restored.get().unwrap();
        assert_eq!(check.query_row("SELECT project_id FROM character_cards WHERE id=?1", [card.to_string()], |r| r.get::<_, String>(0)).unwrap(), project.to_string());
        assert_eq!(check.query_row("SELECT COUNT(*) FROM project_character_cards WHERE project_id=?1 AND character_card_id=?2", params![project.to_string(), card.to_string()], |r| r.get::<_, i32>(0)).unwrap(), 1);
        // Schema 11: the restored card is the sheet of a narrative character.
        let sheet = crate::db::card_sheet::sheet_character_id(&card.to_string()).to_string();
        assert_eq!(check.query_row("SELECT character_id FROM character_cards WHERE id=?1", [card.to_string()], |r| r.get::<_, String>(0)).unwrap(), sheet);
        assert_eq!(check.query_row("SELECT COUNT(*) FROM characters WHERE id=?1", [&sheet], |r| r.get::<_, i32>(0)).unwrap(), 1);
        assert_eq!(check.query_row("SELECT COUNT(*) FROM rework_requests WHERE id=?1", [request.to_string()], |r| r.get::<_, i32>(0)).unwrap(), 1);
        assert_eq!(source.get().unwrap().query_row("SELECT project_id FROM character_cards WHERE id=?1", [card.to_string()], |r| r.get::<_, String>(0)).unwrap(), owner.to_string());
    }

    #[test]
    fn pending_restore_recovery_rolls_back_partial_publish() {
        let dir = tempdir().unwrap();
        let destination = dir.path().join("published");
        std::fs::create_dir(&destination).unwrap();
        std::fs::write(destination.join("partial"), b"x").unwrap();
        std::fs::write(destination.join(".housecat-restore-owner"), "t").unwrap();
        let root = dir.path().join(".housecat-restores");
        std::fs::create_dir(&root).unwrap();
        let staging = root.join("r");
        std::fs::create_dir(&staging).unwrap();
        let marker = root.join("restore.json");
        let id = Uuid::new_v4();
        let db = Database::new(dir.path().join("db.sqlite")).unwrap();
        db.get().unwrap().execute("INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Pending','en','ja','/tmp','{}')", [id.to_string()]).unwrap();
        let project_row = dump_rows(&db.get().unwrap(), "projects", "id = ?1", &id.to_string())
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        db.get().unwrap().execute("INSERT INTO restore_journal (restore_id,token,project_id,destination,row_ids) VALUES ('r','t',?1,?2,?3)", params![id.to_string(), destination.to_string_lossy().to_string(), serde_json::to_string(&vec![JournalRow { table: "projects".into(), key: id.to_string(), row: Some(project_row) }]).unwrap()]).unwrap();
        // A second connection represents user work arriving after the restore
        // rows became visible. Recovery must preserve it rather than deleting
        // the project and cascading through the new card.
        let concurrent = rusqlite::Connection::open(db.path()).unwrap();
        concurrent.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        concurrent
            .execute(
                "INSERT INTO character_cards(id,project_id,name,data) VALUES ('user-card',?1,'User work','{}')",
                [id.to_string()],
            )
            .unwrap();
        std::fs::write(
            &marker,
            serde_json::to_vec(&PendingRestore {
                restore_id: "r".into(),
                token: "t".into(),
                destination: Some(destination.to_string_lossy().to_string()),
                publish_path: None,
            })
            .unwrap(),
        )
        .unwrap();
        recover_pending_restore(&db, &marker).unwrap();
        assert!(!destination.exists());
        assert!(!marker.exists());
        assert!(db
            .get()
            .unwrap()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM projects WHERE id=?1)",
                [id.to_string()],
                |r| r.get::<_, bool>(0)
            )
            .unwrap());
        assert!(db
            .get()
            .unwrap()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM character_cards WHERE id='user-card')",
                [],
                |r| r.get::<_, bool>(0),
            )
            .unwrap());
    }

    #[test]
    fn same_destination_lock_serializes_different_projects() {
        let dir = tempdir().unwrap();
        let db = Database::new(dir.path().join("db.sqlite")).unwrap();
        let destination = dir.path().join("shared-destination");
        let lock = destination_lock_path(&db, &destination).unwrap();
        std::fs::write(&lock, b"project-a-token").unwrap();
        let second = destination_lock_path(&db, &destination).unwrap();
        let result = acquire_owned_lock(&second, "project-b-token");
        assert!(matches!(result, Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists));
    }

    #[test]
    fn released_lock_cannot_be_deleted_by_an_old_handle_after_replacement() {
        let dir = tempdir().unwrap();
        let db = Database::new(dir.path().join("db.sqlite")).unwrap();
        let destination = dir.path().join("shared-destination");
        let lock = destination_lock_path(&db, &destination).unwrap();
        acquire_owned_lock(&lock, "old-token").unwrap();
        let old_handle = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&lock)
            .unwrap();
        remove_owned_reservation(&lock, "old-token");
        acquire_owned_lock(&lock, "new-token").unwrap();
        drop(old_handle);
        assert_eq!(std::fs::read_to_string(lock).unwrap(), "new-token");
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn destination_lock_is_case_normalized_on_case_insensitive_filesystems() {
        let dir = tempdir().unwrap();
        let db = Database::new(dir.path().join("db.sqlite")).unwrap();
        let lower = dir.path().join("published");
        let upper = dir.path().join("PUBLISHED");
        assert_eq!(
            destination_lock_path(&db, &lower).unwrap(),
            destination_lock_path(&db, &upper).unwrap()
        );
    }

    #[test]
    fn recovery_reuses_authenticated_publish_sibling_and_retires_it_after_promotion() {
        let dir = tempdir().unwrap();
        let destination = dir.path().join("published");
        let root = dir.path().join(".housecat-restores");
        std::fs::create_dir(&root).unwrap();
        let staging = root.join("r");
        std::fs::create_dir(&staging).unwrap();
        std::fs::write(staging.join(".housecat-restore-owner"), b"t").unwrap();
        std::fs::write(staging.join("payload"), b"complete").unwrap();
        let sibling = destination
            .parent()
            .unwrap()
            .join(".housecat-restore-publish-r");
        std::fs::create_dir(&sibling).unwrap();
        std::fs::write(sibling.join(".housecat-restore-owner"), b"t").unwrap();
        std::fs::write(sibling.join("partial"), b"resume-me").unwrap();
        let id = Uuid::new_v4();
        let db = Database::new(dir.path().join("db.sqlite")).unwrap();
        db.get().unwrap().execute("INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Pending','en','ja','/tmp','{}')", [id.to_string()]).unwrap();
        db.get().unwrap().execute("INSERT INTO restore_journal (restore_id,token,project_id,destination,row_ids,publish_path) VALUES ('r','t',?1,?2,?3,?4)", params![id.to_string(), destination.to_string_lossy().to_string(), serde_json::to_string(&vec![("projects", id.to_string())]).unwrap(), sibling.to_string_lossy().to_string()]).unwrap();
        let marker = root.join("r.json");
        std::fs::write(
            &marker,
            serde_json::to_vec(&PendingRestore {
                restore_id: "r".into(),
                token: "t".into(),
                destination: Some(destination.to_string_lossy().to_string()),
                publish_path: Some(sibling.to_string_lossy().to_string()),
            })
            .unwrap(),
        )
        .unwrap();
        recover_pending_restore(&db, &marker).unwrap();
        assert_eq!(
            std::fs::read(destination.join("payload")).unwrap(),
            b"complete"
        );
        assert!(!sibling.exists());
    }

    #[test]
    fn recovery_preserves_unauthenticated_publish_sibling() {
        let dir = tempdir().unwrap();
        let destination = dir.path().join("published");
        let root = dir.path().join(".housecat-restores");
        std::fs::create_dir(&root).unwrap();
        let staging = root.join("r");
        std::fs::create_dir(&staging).unwrap();
        std::fs::write(staging.join(".housecat-restore-owner"), b"token").unwrap();
        std::fs::write(staging.join("payload"), b"safe").unwrap();
        let sibling = destination
            .parent()
            .unwrap()
            .join(".housecat-restore-publish-r");
        std::fs::create_dir(&sibling).unwrap();
        std::fs::write(sibling.join("competitor"), b"do-not-delete").unwrap();
        let id = Uuid::new_v4();
        let db = Database::new(dir.path().join("db.sqlite")).unwrap();
        db.get().unwrap().execute("INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Pending','en','ja','/tmp','{}')", [id.to_string()]).unwrap();
        db.get().unwrap().execute("INSERT INTO restore_journal (restore_id,token,project_id,destination,row_ids,publish_path) VALUES ('r','token',?1,?2,?3,?4)", params![id.to_string(), destination.to_string_lossy().to_string(), serde_json::to_string(&vec![("projects", id.to_string())]).unwrap(), sibling.to_string_lossy().to_string()]).unwrap();
        let marker = root.join("r.json");
        std::fs::write(
            &marker,
            serde_json::to_vec(&PendingRestore {
                restore_id: "r".into(),
                token: "token".into(),
                destination: Some(destination.to_string_lossy().to_string()),
                publish_path: Some(sibling.to_string_lossy().to_string()),
            })
            .unwrap(),
        )
        .unwrap();
        PUBLISH_FORCE_EXDEV.with(|value| value.set(true));
        assert!(recover_pending_restore(&db, &marker).is_err());
        PUBLISH_FORCE_EXDEV.with(|value| value.set(false));
        assert_eq!(
            std::fs::read(sibling.join("competitor")).unwrap(),
            b"do-not-delete"
        );
    }

    #[test]
    fn archive_table_rejects_more_than_max_rows_during_decode() {
        let mut json = String::from(r#"{"name":"segments","rows":["#);
        for index in 0..=MAX_TABLE_ROWS {
            if index != 0 {
                json.push(',');
            }
            json.push_str(r#"{"id":"x"}"#);
        }
        json.push_str("]}");

        let error = serde_json::from_str::<ArchiveTable>(&json).unwrap_err();
        assert!(error.to_string().contains("row limit"));
    }

    #[test]
    fn hostile_archive_rejects_table_rows_while_streaming_before_vec_materialization() {
        let dir = tempdir().unwrap();
        let archive_path = dir.path().join("hostile.housecat");
        let mut json = String::from(r#"{"name":"segments","rows":["#);
        for index in 0..=MAX_TABLE_ROWS {
            if index != 0 {
                json.push(',');
            }
            json.push_str(r#"{"id":"x"}"#);
        }
        json.push_str("]}");
        let mut writer = ZipWriter::new(File::create(&archive_path).unwrap());
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        writer
            .start_file("segments.json", options)
            .unwrap();
        writer.write_all(json.as_bytes()).unwrap();
        writer.finish().unwrap().sync_all().unwrap();

        let mut zip = ZipArchive::new(File::open(&archive_path).unwrap()).unwrap();
        let mut expanded_total = 0;
        let mut remaining_rows = MAX_TOTAL_TABLE_ROWS;
        let error = read_zip_table_limited(
            &mut zip,
            "segments.json",
            MAX_TABLE_BYTES,
            &mut expanded_total,
            ARCHIVE_LIMITS,
            &mut remaining_rows,
        )
        .unwrap_err();
        assert!(error.to_string().contains("row limit"));
        assert_eq!(expanded_total, 0);
    }

    #[test]
    fn aggregate_table_row_limit_is_checked_by_the_streaming_decoder() {
        let dir = tempdir().unwrap();
        let archive_path = dir.path().join("aggregate.housecat");
        let json = br#"{"name":"segments","rows":[{"id":"a"},{"id":"b"}]}"#;
        let mut writer = ZipWriter::new(File::create(&archive_path).unwrap());
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        writer.start_file("segments.json", options).unwrap();
        writer.write_all(json).unwrap();
        writer.finish().unwrap().sync_all().unwrap();

        let mut zip = ZipArchive::new(File::open(&archive_path).unwrap()).unwrap();
        let mut expanded_total = 0;
        let mut remaining_rows = 1;
        let error = read_zip_table_limited(
            &mut zip,
            "segments.json",
            MAX_TABLE_BYTES,
            &mut expanded_total,
            ARCHIVE_LIMITS,
            &mut remaining_rows,
        )
        .unwrap_err();
        assert!(error.to_string().contains("aggregate row limit"));
        assert_eq!(expanded_total, 0);
    }

    #[test]
    fn same_device_publication_does_not_retire_before_destination_sync() {
        let dir = tempdir().unwrap();
        let staging = dir.path().join("staging");
        let destination = dir.path().join("published");
        std::fs::create_dir(&staging).unwrap();
        std::fs::write(staging.join(".housecat-restore-owner"), b"token").unwrap();
        std::fs::write(staging.join("payload"), b"payload").unwrap();

        set_durability_failure(Some(DurabilityPoint::PublishedDirectory));
        let result = publish_staged(&staging, &destination, None);
        set_durability_failure(None);

        assert!(matches!(
            result,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted
        ));
        assert!(destination.join("payload").is_file());
        assert!(!staging.exists());
    }

    #[test]
    fn same_device_publication_has_a_checkpoint_after_final_parent_durability() {
        let dir = tempdir().unwrap();
        let staging = dir.path().join("staging");
        let destination = dir.path().join("published");
        std::fs::create_dir(&staging).unwrap();
        std::fs::write(staging.join(".housecat-restore-owner"), b"token").unwrap();
        std::fs::write(staging.join("payload"), b"payload").unwrap();

        PUBLISH_INTERRUPT_AT.with(|value| value.set(6));
        let result = publish_staged(&staging, &destination, None);
        PUBLISH_INTERRUPT_AT.with(|value| value.set(usize::MAX));

        assert!(matches!(
            result,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted
        ));
        assert!(destination.join("payload").is_file());
        assert!(destination.join(".housecat-restore-owner").is_file());
        assert!(!staging.exists());
    }

    #[test]
    fn cross_device_publication_does_not_promote_before_copied_file_sync() {
        let dir = tempdir().unwrap();
        let staging = dir.path().join("staging");
        let destination = dir.path().join("published");
        let sibling = dir.path().join(".housecat-restore-publish-r");
        std::fs::create_dir(&staging).unwrap();
        std::fs::write(staging.join(".housecat-restore-owner"), b"token").unwrap();
        std::fs::write(staging.join("payload"), b"payload").unwrap();

        set_force_cross_device(true);
        set_durability_failure(Some(DurabilityPoint::CopiedFile));
        let result = publish_staged(&staging, &destination, Some(&sibling));
        set_durability_failure(None);
        set_force_cross_device(false);

        assert!(matches!(
            result,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted
        ));
        assert!(!destination.exists());
        assert!(sibling.exists() || sibling.with_extension(format!(
            "incomplete-{}",
            blake3::hash(b"token").to_hex()
        )).exists());
    }

    #[test]
    fn cross_device_publication_reports_parent_sync_before_retirement() {
        let dir = tempdir().unwrap();
        let staging = dir.path().join("staging");
        let destination = dir.path().join("published");
        let sibling = dir.path().join(".housecat-restore-publish-r");
        std::fs::create_dir(&staging).unwrap();
        std::fs::write(staging.join(".housecat-restore-owner"), b"token").unwrap();
        std::fs::write(staging.join("payload"), b"payload").unwrap();

        set_force_cross_device(true);
        set_durability_failure(Some(DurabilityPoint::DestinationParent));
        let result = publish_staged(&staging, &destination, Some(&sibling));
        set_durability_failure(None);
        set_force_cross_device(false);

        assert!(matches!(
            result,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted
        ));
        assert!(destination.join("payload").is_file());
    }

    #[test]
    fn cross_device_publication_has_a_checkpoint_after_final_parent_durability() {
        let dir = tempdir().unwrap();
        let staging = dir.path().join("staging");
        let destination = dir.path().join("published");
        let sibling = dir.path().join(".housecat-restore-publish-r");
        std::fs::create_dir(&staging).unwrap();
        std::fs::write(staging.join(".housecat-restore-owner"), b"token").unwrap();
        std::fs::write(staging.join("payload"), b"payload").unwrap();

        set_force_cross_device(true);
        PUBLISH_INTERRUPT_AT.with(|value| value.set(6));
        let result = publish_staged(&staging, &destination, Some(&sibling));
        PUBLISH_INTERRUPT_AT.with(|value| value.set(usize::MAX));
        set_force_cross_device(false);

        assert!(matches!(
            result,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted
        ));
        assert!(destination.join("payload").is_file());
        assert!(destination.join(".housecat-restore-owner").is_file());
        assert!(staging.exists());
    }

    #[test]
    fn restore_extraction_requires_file_and_directory_sync_before_journal() {
        let dir = tempdir().unwrap();
        let source_root = dir.path().join("source");
        std::fs::create_dir(&source_root).unwrap();
        std::fs::write(source_root.join("source.txt"), b"source").unwrap();
        let source = Database::in_memory().unwrap();
        let project_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        source
            .get()
            .unwrap()
            .execute(
                "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Sync','en','ja',?2,'{}')",
                params![project_id.to_string(), source_root.to_string_lossy().to_string()],
            )
            .unwrap();
        source
            .get()
            .unwrap()
            .execute(
                "INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?1,?2,'source.txt','txt','source.txt')",
                params![file_id.to_string(), project_id.to_string()],
            )
            .unwrap();
        let archive = dir.path().join("sync.housecat");
        backup_project(&source, project_id, &archive).unwrap();

        for point in [
            DurabilityPoint::ExtractedFile,
            DurabilityPoint::ExtractedDirectory,
        ] {
            let restored = Database::new(dir.path().join(format!("restore-{point:?}.sqlite")))
                .unwrap();
            let portable = dir.path().join(format!("portable-{point:?}"));
            set_durability_failure(Some(point));
            let result = restore_project_to(&restored, &archive, Some(&portable));
            set_durability_failure(None);
            assert!(matches!(
                result,
                Err(ProjectBackupError::Io(error))
                    if error.kind() == std::io::ErrorKind::Interrupted
            ));
            assert!(!portable.exists());
            assert_eq!(
                restored
                    .get()
                    .unwrap()
                    .query_row("SELECT COUNT(*) FROM restore_journal", [], |row| {
                        row.get::<_, i64>(0)
                    })
                    .unwrap(),
                0
            );
        }

        let restored = Database::new(dir.path().join("restore-owner.sqlite")).unwrap();
        let portable = dir.path().join("portable-owner");
        set_durability_failure(Some(DurabilityPoint::OwnerSentinel));
        assert_eq!(
            restore_project_to(&restored, &archive, Some(&portable)).unwrap(),
            project_id
        );
        set_durability_failure(None);
        assert!(portable.join("source.txt").is_file());
        assert!(portable.join(".housecat-restore-owner").is_file());
        assert_eq!(
            restored
                .get()
                .unwrap()
                .query_row(
                    "SELECT state FROM restore_journal",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .unwrap(),
            "published"
        );
        recover_pending_restores(&restored).unwrap();
        assert!(!portable.join(".housecat-restore-owner").exists());
        assert_eq!(
            restored
                .get()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM restore_journal", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            0
        );

        let restored = Database::new(dir.path().join("restore-parent.sqlite")).unwrap();
        let portable = dir.path().join("portable-parent");
        set_durability_failure(Some(DurabilityPoint::DestinationParent));
        let result = restore_project_to(&restored, &archive, Some(&portable));
        set_durability_failure(None);
        assert!(matches!(
            result,
            Err(ProjectBackupError::Io(error))
                if error.kind() == std::io::ErrorKind::Interrupted
        ));
        assert!(portable.join("source.txt").is_file());
        assert!(portable.join(".housecat-restore-owner").is_file());
        assert_eq!(
            restored
                .get()
                .unwrap()
                .query_row("SELECT state FROM restore_journal", [], |row| {
                    row.get::<_, String>(0)
                })
                .unwrap(),
            "publishing"
        );
        recover_pending_restores(&restored).unwrap();
        assert!(portable.join("source.txt").is_file());
        assert!(!portable.join(".housecat-restore-owner").exists());
        assert_eq!(
            restored
                .get()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM restore_journal", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            0
        );
        assert_eq!(
            restored
                .get()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM projects", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            1
        );
    }

    #[test]
    fn committed_restore_cleanup_failure_keeps_recovery_record_and_succeeds() {
        let dir = tempdir().unwrap();
        let destination = dir.path().join("published");
        let root = dir.path().join(".housecat-restores");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&destination).unwrap();
        std::fs::create_dir(destination.join(".housecat-restore-owner")).unwrap();

        let id = Uuid::new_v4();
        let db = Database::new(dir.path().join("db.sqlite")).unwrap();
        db.get().unwrap().execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Pending','en','ja',?2,'{}')",
            params![id.to_string(), destination.to_string_lossy().to_string()],
        ).unwrap();
        db.get().unwrap().execute(
            "INSERT INTO restore_journal (restore_id,token,project_id,destination,row_ids,state) VALUES ('r','t',?1,?2,?3,'published')",
            params![
                id.to_string(),
                destination.to_string_lossy().to_string(),
                serde_json::to_string(&vec![("projects", id.to_string())]).unwrap(),
            ],
        ).unwrap();
        let marker = root.join("r.json");
        std::fs::write(
            &marker,
            serde_json::to_vec(&PendingRestore {
                restore_id: "r".into(),
                token: "t".into(),
                destination: Some(destination.to_string_lossy().to_string()),
                publish_path: None,
            }).unwrap(),
        ).unwrap();

        assert!(recover_pending_restore(&db, &marker).is_ok());
        assert!(marker.exists());
        assert_eq!(
            db.get().unwrap().query_row(
                "SELECT state FROM restore_journal WHERE restore_id='r'",
                [],
                |row| row.get::<_, String>(0),
            ).unwrap(),
            "published"
        );
    }

    fn restore_transition_archive(dir: &Path) -> (PathBuf, Uuid) {
        let source_root = dir.join("source");
        std::fs::create_dir(&source_root).unwrap();
        std::fs::write(source_root.join("source.txt"), b"source").unwrap();
        let source = Database::in_memory().unwrap();
        let project_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        source
            .get()
            .unwrap()
            .execute(
                "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Transition','en','ja',?2,'{}')",
                params![project_id.to_string(), source_root.to_string_lossy().to_string()],
            )
            .unwrap();
        source
            .get()
            .unwrap()
            .execute(
                "INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?1,?2,'source.txt','txt','source.txt')",
                params![file_id.to_string(), project_id.to_string()],
            )
            .unwrap();
        let archive = dir.join("transition.housecat");
        backup_project(&source, project_id, &archive).unwrap();
        (archive, project_id)
    }

    fn install_publish_transition_trigger(db: &Database, trigger: &str, action: &str) {
        db.get()
            .unwrap()
            .execute_batch(&format!(
                "CREATE TRIGGER {trigger} BEFORE UPDATE OF state ON restore_journal WHEN NEW.state='published' BEGIN SELECT RAISE({action}); END;"
            ))
            .unwrap();
    }

    fn remove_publish_transition_trigger(db: &Database, trigger: &str) {
        db.get()
            .unwrap()
            .execute_batch(&format!("DROP TRIGGER {trigger};"))
            .unwrap();
    }

    fn assert_normal_publication_transition_is_recoverable(action: &str) {
        let dir = tempdir().unwrap();
        let (archive, project_id) = restore_transition_archive(dir.path());
        let restored = Database::new(dir.path().join("normal.sqlite")).unwrap();
        install_publish_transition_trigger(&restored, "block_normal_publish", action);
        let portable = dir.path().join("portable");

        assert!(restore_project_to(&restored, &archive, Some(&portable)).is_err());
        assert!(portable.join("source.txt").is_file());
        assert!(portable.join(".housecat-restore-owner").is_file());
        assert_eq!(
            restored
                .get()
                .unwrap()
                .query_row("SELECT state FROM restore_journal", [], |row| {
                    row.get::<_, String>(0)
                })
                .unwrap(),
            "publishing"
        );
        remove_publish_transition_trigger(&restored, "block_normal_publish");

        set_durability_failure(Some(DurabilityPoint::DestinationParent));
        recover_pending_restores(&restored).unwrap();
        set_durability_failure(None);
        assert!(portable.join("source.txt").is_file());
        assert!(portable.join(".housecat-restore-owner").is_file());
        assert_eq!(
            restored
                .get()
                .unwrap()
                .query_row("SELECT state FROM restore_journal", [], |row| {
                    row.get::<_, String>(0)
                })
                .unwrap(),
            "publishing"
        );

        recover_pending_restores(&restored).unwrap();
        assert!(portable.join("source.txt").is_file());
        assert!(!portable.join(".housecat-restore-owner").exists());
        assert_eq!(
            restored
                .get()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM restore_journal", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            0
        );
        assert_eq!(
            restored
                .get()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM projects WHERE id=?1", [project_id.to_string()], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            1
        );
    }

    #[test]
    fn normal_publication_transition_failure_keeps_promoted_destination() {
        assert_normal_publication_transition_is_recoverable("FAIL, 'injected transition failure'");
    }

    #[test]
    fn normal_publication_zero_row_transition_keeps_promoted_destination() {
        assert_normal_publication_transition_is_recoverable("IGNORE");
    }

    fn assert_recovery_publication_transition_is_recoverable(action: &str) {
        let dir = tempdir().unwrap();
        let destination = dir.path().join("published");
        let root = dir.path().join(".housecat-restores");
        std::fs::create_dir(&root).unwrap();
        let staging = root.join("r");
        std::fs::create_dir(&staging).unwrap();
        std::fs::write(staging.join(".housecat-restore-owner"), b"t").unwrap();
        std::fs::write(staging.join("payload"), b"complete").unwrap();
        let sibling = dir.path().join(".housecat-restore-publish-r");
        let project_id = Uuid::new_v4();
        let db = Database::new(dir.path().join("recovery.sqlite")).unwrap();
        db.get()
            .unwrap()
            .execute(
                "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Pending','en','ja','/tmp','{}')",
                [project_id.to_string()],
            )
            .unwrap();
        db.get()
            .unwrap()
            .execute(
                "INSERT INTO restore_journal (restore_id,token,project_id,destination,row_ids,state,publish_path) VALUES ('r','t',?1,?2,?3,'publishing',?4)",
                params![
                    project_id.to_string(),
                    destination.to_string_lossy().to_string(),
                    serde_json::to_string(&vec![("projects", project_id.to_string())]).unwrap(),
                    sibling.to_string_lossy().to_string(),
                ],
            )
            .unwrap();
        let marker = root.join("r.json");
        std::fs::write(
            &marker,
            serde_json::to_vec(&PendingRestore {
                restore_id: "r".into(),
                token: "t".into(),
                destination: Some(destination.to_string_lossy().to_string()),
                publish_path: Some(sibling.to_string_lossy().to_string()),
            })
            .unwrap(),
        )
        .unwrap();

        install_publish_transition_trigger(&db, "block_recovery_publish", action);
        set_force_cross_device(true);
        let first = recover_pending_restore(&db, &marker);
        set_force_cross_device(false);
        assert!(first.is_err());
        assert!(destination.join("payload").is_file());
        assert!(destination.join(".housecat-restore-owner").is_file());
        assert_eq!(
            db.get()
                .unwrap()
                .query_row("SELECT state FROM restore_journal", [], |row| {
                    row.get::<_, String>(0)
                })
                .unwrap(),
            "publishing"
        );
        remove_publish_transition_trigger(&db, "block_recovery_publish");

        set_durability_failure(Some(DurabilityPoint::DestinationParent));
        recover_pending_restores(&db).unwrap();
        set_durability_failure(None);
        assert!(destination.join("payload").is_file());
        assert!(destination.join(".housecat-restore-owner").is_file());
        assert_eq!(
            db.get()
                .unwrap()
                .query_row("SELECT state FROM restore_journal", [], |row| {
                    row.get::<_, String>(0)
                })
                .unwrap(),
            "publishing"
        );

        recover_pending_restores(&db).unwrap();
        assert!(destination.join("payload").is_file());
        assert!(!destination.join(".housecat-restore-owner").exists());
        assert!(!sibling.exists());
        assert_eq!(
            db.get()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM restore_journal", [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            0
        );
        assert_eq!(
            db.get()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM projects WHERE id=?1", [project_id.to_string()], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
            1
        );
    }

    #[test]
    fn recovery_publication_transition_failure_keeps_promoted_destination() {
        assert_recovery_publication_transition_is_recoverable("FAIL, 'injected transition failure'");
    }

    #[test]
    fn recovery_publication_zero_row_transition_keeps_promoted_destination() {
        assert_recovery_publication_transition_is_recoverable("IGNORE");
    }

    #[test]
    fn cross_device_publish_retries_after_interruption_at_each_copy_step() {
        for step in 0..5 {
            let dir = tempdir().unwrap();
            let staging = dir.path().join("staging");
            let destination = dir.path().join("published");
            let sibling = dir.path().join(".housecat-restore-publish-r");
            std::fs::create_dir(&staging).unwrap();
            std::fs::write(staging.join(".housecat-restore-owner"), b"token").unwrap();
            std::fs::write(staging.join("payload"), b"payload").unwrap();
            PUBLISH_FORCE_EXDEV.with(|value| value.set(true));
            PUBLISH_INTERRUPT_AT.with(|value| value.set(step));
            let interrupted = publish_staged(&staging, &destination, Some(&sibling));
            assert!(
                matches!(interrupted, Err(error) if error.kind() == std::io::ErrorKind::Interrupted)
            );
            publish_staged(&staging, &destination, Some(&sibling))
                .unwrap_or_else(|error| panic!("step {step}: {error}"));
            PUBLISH_FORCE_EXDEV.with(|value| value.set(false));
            assert_eq!(
                std::fs::read(destination.join("payload"))
                    .unwrap_or_else(|error| panic!("step {step} payload: {error}")),
                b"payload"
            );
            assert!(!sibling.exists());
            assert!(!sibling
                .with_extension(format!("incomplete-{}", blake3::hash(b"token").to_hex()))
                .exists());
            assert!(!staging.exists());
        }
    }

    #[test]
    fn archive_limits_reject_oversized_and_zip_bomb_entries_at_the_boundary() {
        assert!(check_zip_entry_limits(
            "assets/files/dialogue.lua",
            MAX_ASSET_BYTES,
            MAX_ASSET_BYTES.div_ceil(MAX_COMPRESSION_RATIO),
            MAX_ASSET_BYTES,
        )
        .is_ok());
        assert!(check_zip_entry_limits(
            "manifest.json",
            MAX_MANIFEST_BYTES + 1,
            1,
            MAX_MANIFEST_BYTES,
        )
        .is_err());
        assert!(check_zip_entry_limits(
            "table.json",
            201,
            1,
            MAX_TABLE_BYTES,
        )
        .is_err());
        assert!(check_zip_entry_limits("empty", 0, 0, MAX_TABLE_BYTES).is_ok());
    }

    #[test]
    fn bounded_copy_rejects_lying_sizes_without_unbounded_reads() {
        let mut reader = Cursor::new(b"12345".to_vec());
        let mut output = Vec::new();
        assert!(matches!(
            copy_limited(&mut reader, &mut output, 5, 4),
            Err(ProjectBackupError::Invalid(message)) if message.contains("size changed")
        ));

        let mut reader = Cursor::new(b"12345".to_vec());
        let mut output = Vec::new();
        assert!(matches!(
            copy_limited(&mut reader, &mut output, 4, 5),
            Err(ProjectBackupError::Invalid(message)) if message.contains("size limit")
        ));
    }

    #[test]
    fn bounded_copy_never_writes_beyond_declared_size() {
        let mut reader = Cursor::new(b"12345".to_vec());
        let mut output = CountingSink::default();
        assert!(matches!(
            copy_limited(&mut reader, &mut output, 8, 4),
            Err(ProjectBackupError::Invalid(message)) if message.contains("declared size")
        ));
        assert_eq!(output.bytes_written, 0);
        assert_eq!(output.write_calls, 0);
    }

    #[test]
    fn blob_json_requires_an_exact_string_wrapper() {
        assert!(matches!(
            json_to_sql(&serde_json::json!({"blob": "00ff"})),
            Ok(SqlValue::Blob(bytes)) if bytes == vec![0, 255]
        ));
        for value in [
            serde_json::json!({"blob": 7}),
            serde_json::json!({"blob": "00", "extra": "reject"}),
            serde_json::json!({"other": "00"}),
        ] {
            assert!(matches!(json_to_sql(&value), Err(ProjectBackupError::Invalid(_))));
        }
    }

    #[test]
    fn backup_publication_never_clobbers_an_existing_destination() {
        let dir = tempdir().unwrap();
        let temp = dir.path().join("archive.tmp");
        let destination = dir.path().join("archive.housecat");
        std::fs::write(&temp, b"new archive").unwrap();
        std::fs::write(&destination, b"existing archive").unwrap();

        let result = publish_backup_no_replace(&temp, &destination);
        assert!(matches!(
            result,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists
        ));
        assert_eq!(std::fs::read(&destination).unwrap(), b"existing archive");
        assert!(temp.exists());
    }

    #[test]
    fn archive_writer_rejects_injected_member_limit_before_creating_archive() {
        let dir = tempdir().unwrap();
        let destination = dir.path().join("too-many.housecat");
        let project_id = Uuid::new_v4().to_string();
        let tables = vec![literal_archive_table("one"), literal_archive_table("two")];
        let assets = Vec::new();
        let limits = ArchiveLimits {
            max_members: 2,
            max_manifest_bytes: 1024,
            max_table_bytes: 1024,
            max_asset_bytes: 1024,
            max_total_expanded_bytes: 4096,
        };

        assert!(matches!(
            write_backup_archive_with_limits(
                &destination,
                &project_id,
                &tables,
                &assets,
                limits,
            ),
            Err(ProjectBackupError::Invalid(message)) if message.contains("too many members")
        ));
        assert!(!destination.exists());
    }

    #[test]
    fn archive_writer_rejects_injected_aggregate_budget_before_writing() {
        let dir = tempdir().unwrap();
        let destination = dir.path().join("over-budget.housecat");
        let project_id = Uuid::new_v4().to_string();
        let asset_source = dir.path().join("asset.bin");
        std::fs::write(&asset_source, b"asset").unwrap();
        let tables = vec![literal_archive_table("one"), literal_archive_table("two")];
        let assets = vec![
            (
                asset_source,
                ManifestAsset {
                    table: "project_files".into(),
                    row_id: Uuid::new_v4().to_string(),
                    member: "assets/files/asset.bin".into(),
                    restored_path: "asset.bin".into(),
                },
            ),
        ];
        let manifest = ArchiveManifest {
            format: 2,
            project_id: project_id.clone(),
            assets: vec![ManifestAsset {
                table: assets[0].1.table.clone(),
                row_id: assets[0].1.row_id.clone(),
                member: assets[0].1.member.clone(),
                restored_path: assets[0].1.restored_path.clone(),
            }],
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
        let table_sizes = tables
            .iter()
            .map(|table| serde_json::to_vec(table).unwrap().len() as u64)
            .collect::<Vec<_>>();
        let table_bytes = table_sizes.iter().sum::<u64>();
        let asset_bytes = std::fs::metadata(&assets[0].0).unwrap().len();
        let total = manifest_bytes.len() as u64 + table_bytes + asset_bytes;
        let limits = ArchiveLimits {
            max_members: 32,
            max_manifest_bytes: 1024,
            max_table_bytes: 1024,
            max_asset_bytes: 1024,
            max_total_expanded_bytes: total - 1,
        };

        assert!(matches!(
            write_backup_archive_with_limits(
                &destination,
                &project_id,
                &tables,
                &assets,
                limits,
            ),
            Err(ProjectBackupError::Invalid(message)) if message.contains("total expanded size")
        ));
        assert!(!destination.exists());
    }

    #[test]
    fn archive_writer_accepts_exact_member_and_aggregate_boundaries() {
        let dir = tempdir().unwrap();
        let destination = dir.path().join("boundary.housecat");
        let project_id = Uuid::new_v4().to_string();
        let asset_source = dir.path().join("asset.bin");
        std::fs::write(&asset_source, b"asset").unwrap();
        let asset = ManifestAsset {
            table: "project_files".into(),
            row_id: Uuid::new_v4().to_string(),
            member: "assets/files/asset.bin".into(),
            restored_path: "asset.bin".into(),
        };
        let tables = vec![literal_archive_table("one"), literal_archive_table("two")];
        let assets = vec![(asset_source, asset)];
        let manifest = ArchiveManifest {
            format: 2,
            project_id: project_id.clone(),
            assets: vec![ManifestAsset {
                table: assets[0].1.table.clone(),
                row_id: assets[0].1.row_id.clone(),
                member: assets[0].1.member.clone(),
                restored_path: assets[0].1.restored_path.clone(),
            }],
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
        let table_sizes = tables
            .iter()
            .map(|table| serde_json::to_vec(table).unwrap().len() as u64)
            .collect::<Vec<_>>();
        let table_bytes = table_sizes.iter().sum::<u64>();
        let total = manifest_bytes.len() as u64
            + table_bytes
            + std::fs::metadata(&assets[0].0).unwrap().len();
        let limits = ArchiveLimits {
            max_members: 1 + tables.len() + assets.len(),
            max_manifest_bytes: manifest_bytes.len() as u64,
            max_table_bytes: *table_sizes.iter().max().unwrap(),
            max_asset_bytes: 5,
            max_total_expanded_bytes: total,
        };

        let mut temp_guard = write_backup_archive_with_limits(
            &destination,
            &project_id,
            &tables,
            &assets,
            limits,
        )
        .unwrap();
        temp_guard.disarm();
        let file = File::open(&destination).unwrap();
        let mut zip = ZipArchive::new(file).unwrap();
        assert_eq!(zip.len(), limits.max_members);
        let mut expanded_total = 0;
        let manifest = read_zip_entry_limited(
            &mut zip,
            "manifest.json",
            limits.max_manifest_bytes,
            &mut expanded_total,
            limits,
        )
        .unwrap();
        assert_eq!(manifest, manifest_bytes);
        let table = read_zip_entry_limited(
            &mut zip,
            "one.json",
            limits.max_table_bytes,
            &mut expanded_total,
            limits,
        )
        .unwrap();
        assert_eq!(table, serde_json::to_vec(&tables[0]).unwrap());
        let table = read_zip_entry_limited(
            &mut zip,
            "two.json",
            limits.max_table_bytes,
            &mut expanded_total,
            limits,
        )
        .unwrap();
        assert_eq!(table, serde_json::to_vec(&tables[1]).unwrap());
        let asset = read_zip_entry_limited(
            &mut zip,
            "assets/files/asset.bin",
            limits.max_asset_bytes,
            &mut expanded_total,
            limits,
        )
        .unwrap();
        assert_eq!(asset, b"asset");
        assert_eq!(expanded_total, limits.max_total_expanded_bytes);
    }

    #[test]
    fn repetitive_json_and_zero_assets_round_trip_through_real_backup_restore() {
        let dir = tempdir().unwrap();
        let source_root = dir.path().join("source");
        std::fs::create_dir_all(&source_root).unwrap();
        let zero_asset = source_root.join("zero.bin");
        std::fs::write(&zero_asset, vec![0u8; 128 * 1024]).unwrap();
        let source = Database::in_memory().unwrap();
        let project_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        let segment_id = Uuid::new_v4();
        let repeated = "repeated source text ".repeat(4096);
        {
            let conn = source.get().unwrap();
            conn.execute(
                "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Repetitive','en','ja',?2,'{}')",
                params![project_id.to_string(), source_root.to_string_lossy().to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?1,?2,'zero.bin','bin','zero.bin')",
                params![file_id.to_string(), project_id.to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present) VALUES (?1,?2,?3,0,?4,?5,1)",
                params![
                    segment_id.to_string(),
                    file_id.to_string(),
                    project_id.to_string(),
                    repeated.clone(),
                    repeated.clone()
                ],
            )
            .unwrap();
        }
        let archive = dir.path().join("repetitive.housecat");
        backup_project(&source, project_id, &archive).unwrap();
        let file = File::open(&archive).unwrap();
        let mut zip = ZipArchive::new(file).unwrap();
        for index in 0..zip.len() {
            let entry = zip.by_index(index).unwrap();
            if entry.size() > 0 {
                assert!(
                    entry.compressed_size() > 0
                        && entry.size()
                            <= entry.compressed_size().saturating_mul(MAX_COMPRESSION_RATIO),
                    "self-produced entry {} exceeds restore compression ratio",
                    entry.name()
                );
            }
        }
        drop(zip);
        let restored = Database::in_memory().unwrap();
        let portable = dir.path().join("restored");
        assert_eq!(
            restore_project_to(&restored, &archive, Some(&portable)).unwrap(),
            project_id
        );
        assert_eq!(std::fs::read(portable.join("zero.bin")).unwrap(), vec![0u8; 128 * 1024]);
    }

    #[test]
    fn archive_writer_does_not_remove_a_pre_existing_temp_path() {
        let dir = tempdir().unwrap();
        let destination = dir.path().join("pre-existing.tmp");
        std::fs::write(&destination, b"foreign temp").unwrap();
        let project_id = Uuid::new_v4().to_string();
        let tables = vec![literal_archive_table("one")];
        let assets = Vec::new();
        let result = write_backup_archive_with_limits(
            &destination,
            &project_id,
            &tables,
            &assets,
            ARCHIVE_LIMITS,
        );
        assert!(matches!(result, Err(ProjectBackupError::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists));
        assert_eq!(std::fs::read(&destination).unwrap(), b"foreign temp");
    }

    #[test]
    fn backup_publication_reports_destination_cleanup_failure() {
        let dir = tempdir().unwrap();
        let temp = dir.path().join("archive.tmp");
        let destination = dir.path().join("archive.housecat");
        std::fs::write(&temp, b"new archive").unwrap();
        set_publish_failure(Some(PublishFailure::ParentSyncAfterRename));
        set_publish_cleanup_failure(true);
        let result = publish_backup_no_replace(&temp, &destination);
        set_publish_failure(None);
        set_publish_cleanup_failure(false);
        assert!(matches!(result, Err(error) if error.to_string().contains("destination cleanup failed")));
        assert!(destination.exists());
    }

    #[derive(Default)]
    struct CountingSink {
        bytes_written: usize,
        write_calls: usize,
    }

    impl Write for CountingSink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.bytes_written += bytes.len();
            self.write_calls += 1;
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn backup_publication_cleans_owned_destination_after_durability_failures() {
        let failures = [
            (PublishFailure::ParentSyncAfterRename, false),
            (PublishFailure::OutputSyncAfterCopy, true),
            (PublishFailure::ParentSyncAfterCopy, true),
        ];
        for (failure, cross_device) in failures {
            let dir = tempdir().unwrap();
            let temp = dir.path().join("archive.tmp");
            let destination = dir.path().join("archive.housecat");
            std::fs::write(&temp, b"new archive").unwrap();
            set_publish_failure(Some(failure));
            set_force_cross_device(cross_device);
            let result = publish_backup_no_replace(&temp, &destination);
            set_publish_failure(None);
            set_force_cross_device(false);
            assert!(
                matches!(result, Err(ref error) if error.kind() == std::io::ErrorKind::Interrupted),
                "{failure:?}: {result:?}"
            );
            assert!(!destination.exists());

            std::fs::write(&temp, b"retry archive").unwrap();
            set_force_cross_device(cross_device);
            publish_backup_no_replace(&temp, &destination).unwrap();
            set_force_cross_device(false);
            assert_eq!(std::fs::read(&destination).unwrap(), b"retry archive");
        }
    }

    #[test]
    fn backup_publication_cleans_owned_destination_after_rename_or_copy_failure() {
        let failures = [(PublishFailure::Rename, false), (PublishFailure::Copy, true)];
        for (failure, cross_device) in failures {
            let dir = tempdir().unwrap();
            let temp = dir.path().join("archive.tmp");
            let destination = dir.path().join("archive.housecat");
            std::fs::write(&temp, b"new archive").unwrap();
            set_publish_failure(Some(failure));
            set_force_cross_device(cross_device);
            let result = publish_backup_no_replace(&temp, &destination);
            set_publish_failure(None);
            set_force_cross_device(false);
            assert!(
                matches!(result, Err(ref error) if error.kind() == std::io::ErrorKind::Interrupted),
                "{failure:?}: {result:?}"
            );
            assert!(!destination.exists());
            assert!(temp.exists());

            set_force_cross_device(cross_device);
            publish_backup_no_replace(&temp, &destination).unwrap();
            set_force_cross_device(false);
            assert_eq!(std::fs::read(&destination).unwrap(), b"new archive");
        }
    }

    #[test]
    fn backup_publication_failure_never_deletes_pre_existing_destination() {
        for cross_device in [false, true] {
            let dir = tempdir().unwrap();
            let temp = dir.path().join("archive.tmp");
            let destination = dir.path().join("archive.housecat");
            std::fs::write(&temp, b"new archive").unwrap();
            std::fs::write(&destination, b"existing archive").unwrap();
            set_force_cross_device(cross_device);
            let result = publish_backup_no_replace(&temp, &destination);
            set_force_cross_device(false);
            assert!(matches!(
                result,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists
            ));
            assert_eq!(std::fs::read(&destination).unwrap(), b"existing archive");
            assert!(temp.exists());
        }
    }

    #[cfg(unix)]
    #[test]
    fn destination_cleanup_preserves_a_competitor_replacement() {
        let dir = tempdir().unwrap();
        let destination = dir.path().join("archive.housecat");
        std::fs::write(&destination, b"ours").unwrap();
        let mut guard = DestinationGuard::new();
        guard.arm(&destination).unwrap();
        std::fs::remove_file(&destination).unwrap();
        std::fs::write(&destination, b"competitor").unwrap();
        assert!(guard.cleanup().is_err());
        assert_eq!(std::fs::read(destination).unwrap(), b"competitor");
    }

    #[test]
    fn existing_shared_resource_requires_complete_archive_payload() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let id = Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO translation_memories (id,name,tm_type,source_lang,target_lang) VALUES (?1,'Shared','project','en','ja')",
            [&id],
        )
        .unwrap();
        let mut row = BTreeMap::new();
        row.insert("id".into(), id.clone().into());
        let result = existing_row_matches(&conn, "translation_memories", &row, &id);
        assert!(matches!(
            result,
            Err(ProjectBackupError::Invalid(message)) if message.contains("required columns")
        ));
    }

    fn literal_archive_table(name: &str) -> ArchiveTable {
        let mut row = BTreeMap::new();
        row.insert("id".into(), name.into());
        ArchiveTable {
            name: name.into(),
            rows: vec![row],
        }
    }

    // ------------------------------------------------------------------
    // Cascade-safe rollback (L14-03).
    //
    // A restore whose publication was interrupted is rolled back by deleting
    // the journaled rows it inserted, skipping any row the translator changed
    // in the meantime. The schema cascades child rows on parent deletion, so
    // an unchanged parent must never be deleted while a child survives.
    // ------------------------------------------------------------------

    /// Tables the rollback fixture populates, in schema-parent order.
    const ROLLBACK_TABLES: &[&str] = &[
        "projects",
        "project_files",
        "segments",
        "translation_memories",
        "translation_units",
        "project_tm_links",
        "character_cards",
        "character_card_revisions",
        "character_aliases",
    ];

    type RowDump = BTreeMap<String, Vec<String>>;

    /// Exact, order-independent dump of every row in the listed tables.
    fn dump_tables(conn: &Connection, tables: &[&str]) -> RowDump {
        tables
            .iter()
            .map(|table| {
                let mut rows = dump_rows(conn, table, "?1 = ?1", "x")
                    .unwrap()
                    .into_iter()
                    .map(|row| serde_json::to_string(&row).unwrap())
                    .collect::<Vec<_>>();
                rows.sort();
                ((*table).to_owned(), rows)
            })
            .collect()
    }

    fn rows_of(dump: &RowDump, table: &str) -> Vec<String> {
        dump.get(table).cloned().unwrap_or_default()
    }

    fn rows_where(dump: &RowDump, table: &str, needle: &str) -> Vec<String> {
        rows_of(dump, table)
            .into_iter()
            .filter(|row| row.contains(needle))
            .collect()
    }

    fn journal_identities(db: &Database) -> Vec<(String, String)> {
        let row_json: String = db
            .get()
            .unwrap()
            .query_row("SELECT row_ids FROM restore_journal", [], |row| row.get(0))
            .unwrap();
        journal_rows_from_json(&row_json)
            .unwrap()
            .into_iter()
            .map(|row| (row.table, row.key))
            .collect()
    }

    fn journal_state(db: &Database) -> Option<String> {
        db.get()
            .unwrap()
            .query_row("SELECT state FROM restore_journal", [], |row| row.get(0))
            .optional()
            .unwrap()
    }

    fn journal_count(db: &Database) -> i64 {
        db.get()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM restore_journal", [], |row| row.get(0))
            .unwrap()
    }

    struct InterruptedRestore {
        db: Database,
        project_id: String,
        file_id: String,
        segment_1: String,
        segment_2: String,
        tm_id: String,
        unit_1: String,
        unit_2: String,
        card_id: String,
        destination: PathBuf,
        marker: PathBuf,
    }

    impl InterruptedRestore {
        fn avatar(&self) -> PathBuf {
            self.destination.join("avatars").join("hero.png")
        }

        fn source_file(&self) -> PathBuf {
            self.destination.join("source.txt")
        }

        /// Open a second connection representing another window's edits
        /// arriving after the restored rows became visible.
        fn external(&self) -> rusqlite::Connection {
            let conn = rusqlite::Connection::open(self.db.path()).unwrap();
            conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
            conn
        }
    }

    /// Restore a project (file + two segments, project TM + two units, card
    /// with avatar + one revision, speaker link) and interrupt it after the
    /// rows and the destination are published but before the journal reaches
    /// `published`. The journal is then returned to its pre-publication state
    /// so the next recovery pass takes the rollback branch, exactly as it does
    /// for a restore that stopped before its publication flag was durable.
    fn interrupted_restore(dir: &Path) -> InterruptedRestore {
        let source_root = dir.join("source");
        std::fs::create_dir_all(&source_root).unwrap();
        std::fs::write(source_root.join("source.txt"), b"source").unwrap();
        // Restored under `avatars/` relative to the destination.
        std::fs::write(source_root.join("hero.png"), b"png").unwrap();
        let source = Database::in_memory().unwrap();
        let project_id = Uuid::new_v4().to_string();
        let file_id = Uuid::new_v4().to_string();
        let segment_1 = Uuid::new_v4().to_string();
        let segment_2 = Uuid::new_v4().to_string();
        let tm_id = Uuid::new_v4().to_string();
        let unit_1 = Uuid::new_v4().to_string();
        let unit_2 = Uuid::new_v4().to_string();
        let card_id = Uuid::new_v4().to_string();
        {
            let conn = source.get().unwrap();
            conn.execute(
                "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Cascade','en','ja',?2,?3)",
                params![
                    project_id,
                    source_root.to_string_lossy().to_string(),
                    serde_json::json!({"tm_ids":[tm_id]}).to_string()
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?1,?2,'source.txt','txt','source.txt')",
                params![file_id, project_id],
            )
            .unwrap();
            for (id, idx, src, tgt) in [
                (&segment_1, 0, "Hello", "こんにちは"),
                (&segment_2, 1, "Goodbye", "さようなら"),
            ] {
                conn.execute(
                    "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present) VALUES (?1,?2,?3,?4,?5,?6,1)",
                    params![id, file_id, project_id, idx, src, tgt],
                )
                .unwrap();
            }
            conn.execute(
                "INSERT INTO translation_memories (id,name,tm_type,source_lang,target_lang) VALUES (?1,'Project TM','project','en','ja')",
                [&tm_id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO project_tm_links (project_id,tm_id) VALUES (?1,?2)",
                params![project_id, tm_id],
            )
            .unwrap();
            for (id, src, tgt) in [(&unit_1, "one", "一"), (&unit_2, "two", "二")] {
                conn.execute(
                    "INSERT INTO translation_units (id,tm_id,source_lang,target_lang,source,target,source_normalized,source_hash) VALUES (?1,?2,'en','ja',?3,?4,?3,1)",
                    params![id, tm_id, src, tgt],
                )
                .unwrap();
            }
            conn.execute(
                "INSERT INTO character_cards (id,project_id,name,data,avatar_path) VALUES (?1,?2,'Hero','{}',?3)",
                params![
                    card_id,
                    project_id,
                    source_root.join("hero.png").to_string_lossy().to_string()
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO character_card_revisions (card_id,revision,data,note) VALUES (?1,1,'{}','initial')",
                [&card_id],
            )
            .unwrap();
        }
        let archive = dir.join("cascade.housecat");
        backup_project(&source, Uuid::parse_str(&project_id).unwrap(), &archive).unwrap();

        let db = Database::new(dir.join("restored.sqlite")).unwrap();
        let destination = dir.join("portable");
        install_publish_transition_trigger(&db, "block_publish", "FAIL, 'interrupted'");
        assert!(restore_project_to(&db, &archive, Some(&destination)).is_err());
        remove_publish_transition_trigger(&db, "block_publish");
        assert!(destination.join(".housecat-restore-owner").is_file());
        assert!(destination.join("source.txt").is_file());
        assert!(destination.join("avatars/hero.png").is_file());
        assert_eq!(journal_state(&db).as_deref(), Some("publishing"));
        // The rows were committed and the publication flag was written; move
        // the record back to the pre-flag state so recovery must roll back.
        assert_eq!(
            db.get()
                .unwrap()
                .execute("UPDATE restore_journal SET state='pending'", [])
                .unwrap(),
            1
        );
        let restore_id: String = db
            .get()
            .unwrap()
            .query_row("SELECT restore_id FROM restore_journal", [], |row| row.get(0))
            .unwrap();
        let marker = dir.join(".housecat-restores").join(format!("{restore_id}.json"));
        assert!(marker.is_file());
        InterruptedRestore {
            db,
            project_id,
            file_id,
            segment_1,
            segment_2,
            tm_id,
            unit_1,
            unit_2,
            card_id,
            destination,
            marker,
        }
    }

    fn assert_journal_retains(db: &Database, expected: &[(&str, &str)]) {
        assert_eq!(journal_state(db).as_deref(), Some("rolled_back_partial"));
        assert_eq!(
            journal_identities(db),
            expected
                .iter()
                .map(|(table, key)| ((*table).to_owned(), (*key).to_owned()))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn rollback_keeps_unchanged_file_whose_segment_changed_externally() {
        let dir = tempdir().unwrap();
        let fx = interrupted_restore(dir.path());
        let before = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);
        assert_eq!(rows_of(&before, "segments").len(), 2);

        fx.external()
            .execute(
                "UPDATE segments SET target='さらば', edit_revision=edit_revision+1 WHERE id=?1",
                [&fx.segment_2],
            )
            .unwrap();
        let edited = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);

        recover_pending_restores(&fx.db).unwrap();

        let after = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);
        assert_eq!(
            rows_of(&after, "segments"),
            rows_where(&edited, "segments", &fx.segment_2),
            "the edited segment must survive rollback (cascade loss)"
        );
        assert_eq!(rows_of(&after, "project_files"), rows_of(&before, "project_files"));
        assert!(rows_of(&after, "projects").len() == 1);
        assert_eq!(rows_where(&after, "segments", &fx.segment_1), Vec::<String>::new());
        for table in [
            "translation_memories",
            "translation_units",
            "project_tm_links",
            "character_cards",
            "character_card_revisions",
            "character_aliases",
        ] {
            assert_eq!(rows_of(&after, table), Vec::<String>::new(), "{table}");
        }
        // Surviving rows keep their assets; removed rows lose theirs.
        assert!(fx.source_file().is_file());
        assert!(!fx.avatar().exists());
        assert!(!fx.destination.join(".housecat-restore-owner").exists());
        assert!(!fx.marker.exists());
        assert_journal_retains(
            &fx.db,
            &[
                ("projects", &fx.project_id),
                ("project_files", &fx.file_id),
                ("segments", &fx.segment_2),
            ],
        );
    }

    #[test]
    fn rollback_keeps_operation_rows_of_a_segment_that_changed_externally() {
        let dir = tempdir().unwrap();
        let fx = interrupted_restore(dir.path());
        let operation_tables = [
            "operations",
            "operation_changes",
            "operation_dispatches",
            "segment_revisions",
        ];

        // A revision-checked edit of S2 from another window: the segment row,
        // its revision history, and the operation ledger that records it.
        let external = fx.external();
        let operation_id = Uuid::new_v4().to_string();
        external
            .execute(
                "UPDATE segments SET target='さらば', edit_revision=edit_revision+1 WHERE id=?1",
                [&fx.segment_2],
            )
            .unwrap();
        external
            .execute(
                "INSERT INTO operations (id,kind,actor_id,request_schema,request_sha256,request_json,outcome_json,created_at,committed_at) VALUES (?1,'edit','human',1,'sha','{}','{}','2026-09-09T00:00:00Z','2026-09-09T00:00:00Z')",
                [&operation_id],
            )
            .unwrap();
        external
            .execute(
                "INSERT INTO operation_changes (operation_id,ordinal,entity_kind,entity_id,before_revision,after_revision) VALUES (?1,0,'segment',?2,0,1)",
                params![operation_id, fx.segment_2],
            )
            .unwrap();
        external
            .execute(
                "INSERT INTO operation_dispatches (operation_id,project_id,kind,actor_id,request_schema,request_sha256,request_json,state,created_at,completed_at) VALUES (?1,?2,'edit','human',1,'sha','{}','completed','2026-09-09T00:00:00Z','2026-09-09T00:00:00Z')",
                params![operation_id, fx.project_id],
            )
            .unwrap();
        external
            .execute(
                "INSERT INTO segment_revisions (id,segment_id,version,target_text,target_present,source_type,created_at,operation_id,edit_revision) VALUES (?1,?2,1,'さらば',1,'human','2026-09-09T00:00:00Z',?3,1)",
                params![Uuid::new_v4().to_string(), fx.segment_2, operation_id],
            )
            .unwrap();
        let edited = dump_tables(&fx.db.get().unwrap(), &operation_tables);
        for table in operation_tables {
            assert_eq!(rows_of(&edited, table).len(), 1, "{table}");
        }

        recover_pending_restores(&fx.db).unwrap();

        let after = dump_tables(&fx.db.get().unwrap(), &operation_tables);
        assert_eq!(
            after, edited,
            "a surviving segment keeps its operation and revision rows"
        );
        let rows = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);
        assert_eq!(rows_of(&rows, "segments").len(), 1);
        assert_eq!(rows_of(&rows, "project_files").len(), 1);
        assert_eq!(rows_of(&rows, "projects").len(), 1);
        assert_journal_retains(
            &fx.db,
            &[
                ("projects", &fx.project_id),
                ("project_files", &fx.file_id),
                ("segments", &fx.segment_2),
            ],
        );
    }

    #[test]
    fn rollback_keeps_unchanged_file_whose_segment_was_added_externally() {
        let dir = tempdir().unwrap();
        let fx = interrupted_restore(dir.path());
        let before = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);

        let segment_3 = Uuid::new_v4().to_string();
        fx.external()
            .execute(
                "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present) VALUES (?1,?2,?3,2,'New','新規',1)",
                params![segment_3, fx.file_id, fx.project_id],
            )
            .unwrap();
        let edited = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);

        recover_pending_restores(&fx.db).unwrap();

        let after = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);
        assert_eq!(
            rows_of(&after, "segments"),
            rows_where(&edited, "segments", &segment_3),
            "the externally added segment must survive rollback (cascade loss)"
        );
        assert_eq!(rows_of(&after, "project_files"), rows_of(&before, "project_files"));
        assert_eq!(rows_of(&after, "projects").len(), 1);
        assert_eq!(rows_of(&after, "translation_memories"), Vec::<String>::new());
        assert_eq!(rows_of(&after, "character_cards"), Vec::<String>::new());
        assert!(fx.source_file().is_file());
        assert!(!fx.avatar().exists());
        assert!(!fx.marker.exists());
        assert_journal_retains(
            &fx.db,
            &[("projects", &fx.project_id), ("project_files", &fx.file_id)],
        );
    }

    #[test]
    fn rollback_keeps_unchanged_tm_whose_unit_changed_externally() {
        let dir = tempdir().unwrap();
        let fx = interrupted_restore(dir.path());
        let before = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);

        fx.external()
            .execute(
                "UPDATE translation_units SET target='弐' WHERE id=?1",
                [&fx.unit_2],
            )
            .unwrap();
        let edited = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);

        recover_pending_restores(&fx.db).unwrap();

        let after = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);
        assert_eq!(
            rows_of(&after, "translation_units"),
            rows_where(&edited, "translation_units", &fx.unit_2),
            "the edited unit must survive rollback (cascade loss)"
        );
        assert_eq!(
            rows_of(&after, "translation_memories"),
            rows_of(&before, "translation_memories")
        );
        assert_eq!(rows_where(&after, "translation_units", &fx.unit_1), Vec::<String>::new());
        // Nothing else the restore owned survives: the project and everything
        // under it is gone, and with it the link row it cascaded.
        for table in [
            "projects",
            "project_files",
            "segments",
            "project_tm_links",
            "character_cards",
            "character_card_revisions",
            "character_aliases",
        ] {
            assert_eq!(rows_of(&after, table), Vec::<String>::new(), "{table}");
        }
        assert!(!fx.destination.exists());
        assert!(!fx.marker.exists());
        assert_journal_retains(
            &fx.db,
            &[("translation_memories", &fx.tm_id), ("translation_units", &fx.unit_2)],
        );
    }

    #[test]
    fn rollback_keeps_unchanged_card_and_avatar_when_revision_was_added_externally() {
        let dir = tempdir().unwrap();
        let fx = interrupted_restore(dir.path());
        let before = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);

        fx.external()
            .execute(
                "INSERT INTO character_card_revisions (card_id,revision,data,note) VALUES (?1,2,'{\"v\":2}','translator edit')",
                [&fx.card_id],
            )
            .unwrap();
        let edited = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);

        recover_pending_restores(&fx.db).unwrap();

        let after = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);
        assert_eq!(
            rows_of(&after, "character_card_revisions"),
            rows_where(&edited, "character_card_revisions", "translator edit"),
            "the externally added revision must survive rollback (cascade loss)"
        );
        assert_eq!(rows_of(&after, "character_cards"), rows_of(&before, "character_cards"));
        assert_eq!(rows_of(&after, "projects").len(), 1);
        // The speaker aliases of the surviving project are untouched.
        assert_eq!(rows_of(&after, "character_aliases"), rows_of(&before, "character_aliases"));
        for table in [
            "project_files",
            "segments",
            "translation_memories",
            "translation_units",
            "project_tm_links",
        ] {
            assert_eq!(rows_of(&after, table), Vec::<String>::new(), "{table}");
        }
        assert!(fx.avatar().is_file(), "surviving card keeps its avatar on disk");
        assert!(!fx.source_file().exists(), "removed file loses its asset");
        assert!(!fx.destination.join(".housecat-restore-owner").exists());
        assert!(!fx.marker.exists());
        assert_journal_retains(
            &fx.db,
            &[("projects", &fx.project_id), ("character_cards", &fx.card_id)],
        );
    }

    #[test]
    fn rollback_removes_everything_when_nothing_changed() {
        let dir = tempdir().unwrap();
        let fx = interrupted_restore(dir.path());
        recover_pending_restores(&fx.db).unwrap();
        let after = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);
        for table in ROLLBACK_TABLES {
            assert_eq!(rows_of(&after, table), Vec::<String>::new(), "{table}");
        }
        assert!(!fx.destination.exists());
        assert!(!fx.marker.exists());
        assert_eq!(journal_count(&fx.db), 0);
    }

    #[test]
    fn rollback_failure_on_a_journal_row_deletes_nothing() {
        let dir = tempdir().unwrap();
        let fx = interrupted_restore(dir.path());
        // Corrupt the third row the reverse walk will visit so the row check
        // fails after two rows have already been deleted inside the
        // transaction.
        let row_json: String = fx
            .db
            .get()
            .unwrap()
            .query_row("SELECT row_ids FROM restore_journal", [], |row| row.get(0))
            .unwrap();
        let mut rows: Vec<serde_json::Value> = serde_json::from_str(&row_json).unwrap();
        assert!(rows.len() >= 3);
        let position = rows.len() - 3;
        rows.insert(
            position,
            serde_json::json!({
                "table": "character_card_revisions",
                "key": "broken:1",
                "row": {"revision": 1, "data": "{}"}
            }),
        );
        fx.db
            .get()
            .unwrap()
            .execute(
                "UPDATE restore_journal SET row_ids=?1",
                [serde_json::to_string(&rows).unwrap()],
            )
            .unwrap();
        let before = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);
        let journal_before = journal_identities(&fx.db);

        let result = recover_pending_restore(&fx.db, &fx.marker);
        assert!(matches!(
            result,
            Err(ProjectBackupError::Invalid(message)) if message.contains("invalid card_id")
        ));

        let after = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);
        assert_eq!(after, before, "a failed rollback must delete nothing");
        assert_eq!(journal_identities(&fx.db), journal_before);
        assert_eq!(journal_state(&fx.db).as_deref(), Some("pending"));
        assert!(fx.source_file().is_file());
        assert!(fx.avatar().is_file());
        assert!(fx.destination.join(".housecat-restore-owner").is_file());
    }

    #[test]
    fn second_recovery_pass_after_partial_rollback_is_a_no_op() {
        let dir = tempdir().unwrap();
        let fx = interrupted_restore(dir.path());
        fx.external()
            .execute(
                "UPDATE segments SET target='さらば' WHERE id=?1",
                [&fx.segment_2],
            )
            .unwrap();
        recover_pending_restores(&fx.db).unwrap();
        let after_first = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);
        assert_eq!(rows_of(&after_first, "segments").len(), 1);
        let journal_first = journal_identities(&fx.db);

        // The retained journal is re-discovered at startup; recovery must
        // leave the survivors and the record alone.
        recover_pending_restores(&fx.db).unwrap();
        assert!(fx.marker.is_file());
        recover_pending_restore(&fx.db, &fx.marker).unwrap();
        let after_second = dump_tables(&fx.db.get().unwrap(), ROLLBACK_TABLES);
        assert_eq!(after_second, after_first);
        assert_eq!(journal_identities(&fx.db), journal_first);
        assert_eq!(journal_state(&fx.db).as_deref(), Some("rolled_back_partial"));
        assert!(fx.source_file().is_file());
    }

    // -----------------------------------------------------------------------
    // Format-2 presence lift on schema 10 (packet L14-06, deliverable 2)
    // -----------------------------------------------------------------------

    /// A project with the three presence populations on schema 10, backed up
    /// through the format-2 writer. Returns (dir, archive, project, segments).
    fn format2_presence_archive() -> (tempfile::TempDir, PathBuf, Uuid, [Uuid; 3]) {
        let dir = tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("source.txt"), b"source").unwrap();
        let source = Database::in_memory().unwrap();
        let project = Uuid::new_v4();
        let file = Uuid::new_v4();
        let segments = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
        {
            let conn = source.get().unwrap();
            conn.execute(
                "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Presence','en','ja',?2,'{}')",
                params![project.to_string(), root.to_string_lossy().to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?1,?2,'source.txt','txt','source.txt')",
                params![file.to_string(), project.to_string()],
            )
            .unwrap();
            for (idx, (id, target, present)) in [(segments[0], "", 0), (segments[1], "", 1), (segments[2], "x", 1)].into_iter().enumerate() {
                conn.execute(
                    "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present) VALUES (?1,?2,?3,?4,'S',?5,?6)",
                    params![id.to_string(), file.to_string(), project.to_string(), idx as i64, target, present],
                )
                .unwrap();
            }
        }
        let archive = dir.path().join("presence.housecat");
        backup_project(&source, project, &archive).unwrap();
        (dir, archive, project, segments)
    }

    /// Rewrite `segments.json` of a format-2 archive through `edit`,
    /// leaving every other member byte-identical.
    fn rewrite_format2_segments(source: &Path, destination: &Path, edit: impl FnOnce(&mut Vec<BTreeMap<String, serde_json::Value>>)) {
        let mut zip = ZipArchive::new(File::open(source).unwrap()).unwrap();
        let mut entries = Vec::new();
        for index in 0..zip.len() {
            let mut entry = zip.by_index(index).unwrap();
            let name = entry.name().to_owned();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            entries.push((name, bytes));
        }
        let member = entries.iter_mut().find(|(name, _)| name == "segments.json").unwrap();
        let mut table: ArchiveTable = serde_json::from_slice(&member.1).unwrap();
        edit(&mut table.rows);
        member.1 = serde_json::to_vec(&table).unwrap();
        let output = File::create(destination).unwrap();
        let mut writer = ZipWriter::new(output);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, bytes) in entries {
            writer.start_file(name, options).unwrap();
            writer.write_all(&bytes).unwrap();
        }
        writer.finish().unwrap().sync_all().unwrap();
    }

    fn restored_presence_pairs(db: &Database, project: Uuid) -> Vec<(String, i64)> {
        let conn = db.get().unwrap();
        let mut statement = conn
            .prepare("SELECT target, target_present FROM segments WHERE project_id=?1 ORDER BY idx")
            .unwrap();
        let rows = statement
            .query_map([project.to_string()], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        rows
    }

    #[test]
    fn format2_archive_from_schema_nine_without_target_present_restores_with_the_b1_lift() {
        // A schema-9 build's `SELECT *` on segments had no target_present, so
        // every row lacks the column. The B1 rule lifts each row: empty text
        // is ("",0), nonempty is (text,1). The present-empty pair cannot be
        // expressed by that lineage and is not invented.
        let (dir, archive, project, _) = format2_presence_archive();
        let legacy = dir.path().join("schema9.housecat");
        rewrite_format2_segments(&archive, &legacy, |rows| {
            for row in rows.iter_mut() {
                assert!(row.remove("target_present").is_some());
            }
        });
        let restored = Database::in_memory().unwrap();
        assert_eq!(restore_project_to(&restored, &legacy, Some(&dir.path().join("restored-9"))).unwrap(), project);
        assert_eq!(
            restored_presence_pairs(&restored, project),
            vec![("".to_string(), 0), ("".to_string(), 0), ("x".to_string(), 1)]
        );
        let conn = restored.get().unwrap();
        let bad: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM segments WHERE typeof(target) <> 'text' OR typeof(target_present) <> 'integer' OR target_present NOT IN (0,1) OR (target_present = 0 AND target <> '')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(bad, 0, "migration-10 presence invariant holds on the restored rows");
    }

    #[test]
    fn format2_archive_from_schema_ten_with_target_present_restores_the_exact_pairs() {
        // Rows that carry the column keep their exact pair, including the
        // present-empty segment ("",1) that the lift could never produce.
        let (dir, archive, project, _) = format2_presence_archive();
        let restored = Database::in_memory().unwrap();
        assert_eq!(restore_project_to(&restored, &archive, Some(&dir.path().join("restored-10"))).unwrap(), project);
        assert_eq!(
            restored_presence_pairs(&restored, project),
            vec![("".to_string(), 0), ("".to_string(), 1), ("x".to_string(), 1)]
        );
    }

    #[test]
    fn format2_archive_with_a_mixed_segments_table_is_rejected_before_any_insert() {
        // Some rows carry target_present and some do not: the table has no
        // single provenance and is rejected as a whole, with nothing
        // inserted and no destination created.
        let (dir, archive, project, _) = format2_presence_archive();
        let mixed = dir.path().join("mixed.housecat");
        rewrite_format2_segments(&archive, &mixed, |rows| {
            assert!(rows[1].remove("target_present").is_some());
        });
        let restored = Database::new(dir.path().join("mixed.sqlite")).unwrap();
        let destination = dir.path().join("restored-mixed");
        let error = restore_project_to(&restored, &mixed, Some(&destination)).unwrap_err();
        assert!(
            matches!(&error, ProjectBackupError::Invalid(message) if message.contains("segments") && message.contains("mixed")),
            "{error}"
        );
        assert!(!destination.exists());
        let conn = restored.get().unwrap();
        let projects: i64 = conn.query_row("SELECT COUNT(*) FROM projects WHERE id=?1", [project.to_string()], |r| r.get(0)).unwrap();
        assert_eq!(projects, 0);
        assert_eq!(conn.query_row::<i64, _, _>("SELECT COUNT(*) FROM segments", [], |r| r.get(0)).unwrap(), 0);
        assert_eq!(conn.query_row::<i64, _, _>("SELECT COUNT(*) FROM restore_journal", [], |r| r.get(0)).unwrap(), 0);
    }

    #[test]
    fn format2_archive_accepts_the_presence_column_only_as_an_exact_integer_pair() {
        // JSON true, "1", 1.0 and a nonempty text with presence 0 are not the
        // exact pair codec; each rejects with zero published result.
        let (dir, archive, _, _) = format2_presence_archive();
        for (name, value, index) in [
            ("bool", serde_json::json!(true), 2usize),
            ("string", serde_json::json!("1"), 2),
            ("float", serde_json::json!(1.0), 2),
            ("absent-nonempty", serde_json::json!(0), 2),
        ] {
            let tampered = dir.path().join(format!("{name}.housecat"));
            rewrite_format2_segments(&archive, &tampered, |rows| {
                rows[index].insert("target_present".into(), value.clone());
            });
            let restored = Database::in_memory().unwrap();
            let destination = dir.path().join(format!("restored-{name}"));
            let error = restore_project_to(&restored, &tampered, Some(&destination)).unwrap_err();
            assert!(matches!(&error, ProjectBackupError::Invalid(message) if message.contains("segments")), "{name}: {error}");
            assert!(!destination.exists(), "{name}");
            assert_eq!(restored.get().unwrap().query_row::<i64, _, _>("SELECT COUNT(*) FROM segments", [], |r| r.get(0)).unwrap(), 0, "{name}");
        }
    }
}
