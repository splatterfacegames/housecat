//! Self-contained project backup and restore archives.

use rusqlite::{params, params_from_iter, types::Value as SqlValue, Connection};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    path::{Path, PathBuf},
};
use thiserror::Error;
use uuid::Uuid;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

use super::{Database, DbError};

const TABLES: &[(&str, &str)] = &[
    (
        "clients",
        "id IN (SELECT client_id FROM projects WHERE id = ?1 UNION SELECT client_id FROM translation_memories WHERE id IN (SELECT tm_id FROM project_tm_links WHERE project_id = ?1) UNION SELECT client_id FROM glossaries WHERE id IN (SELECT glossary_id FROM project_glossary_links WHERE project_id = ?1))",
    ),
    ("projects", "id = ?1"),
    ("project_files", "project_id = ?1"),
    ("segments", "project_id = ?1"),
    (
        "translation_memories",
        "id IN (SELECT tm_id FROM project_tm_links WHERE project_id = ?1)",
    ),
    (
        "translation_units",
        "tm_id IN (SELECT tm_id FROM project_tm_links WHERE project_id = ?1)",
    ),
    ("project_tm_links", "project_id = ?1"),
    (
        "glossaries",
        "id IN (SELECT glossary_id FROM project_glossary_links WHERE project_id = ?1)",
    ),
    (
        "glossary_entries",
        "glossary_id IN (SELECT glossary_id FROM project_glossary_links WHERE project_id = ?1)",
    ),
    ("project_glossary_links", "project_id = ?1"),
    ("character_cards", "project_id = ?1"),
    (
        "character_card_revisions",
        "card_id IN (SELECT id FROM character_cards WHERE project_id = ?1)",
    ),
    ("speaker_card_links", "project_id = ?1"),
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

#[derive(Debug, Serialize, Deserialize)]
struct ArchiveTable {
    name: String,
    rows: Vec<BTreeMap<String, serde_json::Value>>,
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
    for (name, predicate) in TABLES {
        tables.push(ArchiveTable {
            name: (*name).into(),
            rows: dump_rows(&read_tx, name, predicate, &id)?,
        });
    }
    if tables
        .iter()
        .find(|table| table.name == "projects")
        .map(|table| table.rows.is_empty())
        .unwrap_or(true)
    {
        return Err(ProjectBackupError::NotFound(project_id));
    }
    let mut assets: Vec<(PathBuf, String)> = Vec::new();
    if let Some(project) = read_json_row(&id, &read_tx, "projects")? {
        if let Some(root) = project.get("path").and_then(|v| v.as_str()) {
            let mut used = HashSet::new();
            for (source, relative, prefix) in asset_paths(&read_tx, &id, root)? {
                let base = format!(
                    "assets/{}/{}",
                    prefix,
                    relative.to_string_lossy().replace('\\', "/")
                );
                let member = if used.insert(base.clone()) {
                    base
                } else {
                    format!(
                        "{}-{}",
                        base,
                        &blake3::hash(source.to_string_lossy().as_bytes()).to_hex()[..12]
                    )
                };
                assets.push((source, member));
            }
        }
    }
    validate_archive_destination(db, destination)?;
    let temp = destination.with_extension(format!("tmp-{}", Uuid::new_v4()));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    zip.start_file("manifest.json", options)?;
    zip.write_all(
        serde_json::to_string_pretty(&serde_json::json!({"format": 1, "project_id": id, "assets": assets.iter().map(|(_, member)| member).collect::<Vec<_>>() }))?
            .as_bytes(),
    )?;
    for table in tables {
        zip.start_file(format!("{}.json", table.name), options)?;
        zip.write_all(serde_json::to_vec(&table)?.as_slice())?;
    }
    for (source, member) in assets {
        let mut bytes = Vec::new();
        let mut input = File::open(&source)?;
        std::io::Read::read_to_end(&mut input, &mut bytes)?;
        if bytes.is_empty() {
            return Err(ProjectBackupError::Invalid(format!(
                "required asset is empty: {}",
                source.display()
            )));
        }
        zip.start_file(format!("{}", member), options)?;
        zip.write_all(&bytes)?;
    }
    read_tx.commit()?;
    zip.finish()?;
    if destination.exists() {
        let _ = std::fs::remove_file(&temp);
        return Err(ProjectBackupError::Invalid(
            "backup destination already exists".into(),
        ));
    }
    // hard_link is a no-replace publish primitive on supported local filesystems;
    // unlike rename it cannot clobber a destination created after validation.
    if let Err(error) = std::fs::hard_link(&temp, destination) {
        let _ = std::fs::remove_file(&temp);
        return Err(ProjectBackupError::Io(error));
    }
    if let Err(error) = std::fs::remove_file(&temp) {
        let _ = std::fs::remove_file(destination);
        return Err(ProjectBackupError::Io(error));
    }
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
) -> ProjectBackupResult<Vec<(PathBuf, PathBuf, &'static str)>> {
    let mut paths = Vec::new();
    for row in dump_rows(conn, "project_files", "project_id = ?1", id)? {
        if let Some(path) = row
            .get("relative_path")
            .and_then(|v| v.as_str())
            .and_then(safe_relative)
        {
            let source = Path::new(root).join(&path);
            if !source.is_file() {
                return Err(ProjectBackupError::Invalid(format!(
                    "project asset is missing: {}",
                    source.display()
                )));
            }
            paths.push((source, path, "files"));
        }
    }
    for row in dump_rows(conn, "character_cards", "project_id = ?1", id)? {
        if let Some(path) = row
            .get("avatar_path")
            .and_then(|v| v.as_str())
            .map(PathBuf::from)
        {
            if !path.is_file() {
                return Err(ProjectBackupError::Invalid(format!(
                    "avatar asset is missing: {}",
                    path.display()
                )));
            }
            let relative = path
                .strip_prefix(root)
                .ok()
                .and_then(|value| safe_relative(value.to_string_lossy().as_ref()))
                .or_else(|| {
                    path.file_name()
                        .and_then(|value| safe_relative(value.to_string_lossy().as_ref()))
                })
                .ok_or_else(|| {
                    ProjectBackupError::Invalid(format!("unsafe avatar path: {}", path.display()))
                })?;
            paths.push((path, relative, "avatars"));
        }
    }
    Ok(paths)
}

fn safe_relative(value: &str) -> Option<PathBuf> {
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
    validate_archive_source(db, archive)?;
    let file = File::open(archive)?;
    let mut zip = ZipArchive::new(file)?;
    let mut manifest = String::new();
    zip.by_name("manifest.json")?
        .read_to_string(&mut manifest)?;
    let manifest_value: serde_json::Value = serde_json::from_str(&manifest)?;
    let project_id: Uuid = manifest_value["project_id"]
        .as_str()
        .ok_or_else(|| ProjectBackupError::Invalid("manifest has no project_id".into()))?
        .parse()
        .map_err(|_| ProjectBackupError::Invalid("manifest has invalid project_id".into()))?;
    if let Some(assets) = manifest_value["assets"].as_array() {
        for member in assets.iter().filter_map(|value| value.as_str()) {
            if !member.starts_with("assets/")
                || member.contains("..")
                || zip.by_name(member).is_err()
            {
                return Err(ProjectBackupError::Invalid(format!(
                    "missing or unsafe asset member: {}",
                    member
                )));
            }
        }
    }
    let mut conn = db.get()?;
    let mut decoded = Vec::new();
    for (name, _) in TABLES {
        let mut entry = zip.by_name(&format!("{}.json", name))?;
        let mut bytes = String::new();
        entry.read_to_string(&mut bytes)?;
        decoded.push((
            (*name).to_string(),
            serde_json::from_str::<ArchiveTable>(&bytes)?,
        ));
    }
    validate_archive_ownership(&decoded, project_id)?;
    let restore_temp = if let Some(destination) = portable_path {
        if destination.exists() {
            return Err(ProjectBackupError::Invalid(
                "restore destination must not exist".into(),
            ));
        }
        let temp = destination.with_file_name(format!(".housecat-restore-{}", Uuid::new_v4()));
        std::fs::create_dir(&temp)?;
        let result: ProjectBackupResult<()> = (|| {
            for index in 0..zip.len() {
                let mut entry = zip.by_index(index)?;
                let name = entry.name().to_string();
                let Some(relative) = name.strip_prefix("assets/") else {
                    continue;
                };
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
                std::io::copy(&mut entry, &mut output)?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            let _ = std::fs::remove_dir_all(&temp);
            return Err(error);
        }
        Some(temp)
    } else {
        None
    };
    let read_conn = &conn;
    for (name, table) in &decoded {
        let key = match name.as_str() {
            "projects"
            | "project_files"
            | "segments"
            | "translation_memories"
            | "translation_units"
            | "glossaries"
            | "glossary_entries"
            | "character_cards"
            | "character_card_revisions"
            | "clients" => table
                .rows
                .iter()
                .filter_map(|row| row.get("id"))
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        for value in key {
            let id = value.as_str().unwrap_or_default();
            let exists: bool = read_conn.query_row(
                &format!(
                    "SELECT EXISTS(SELECT 1 FROM {} WHERE id=?1)",
                    quote_identifier(name)?
                ),
                [id],
                |r| r.get(0),
            )?;
            if exists {
                return Err(ProjectBackupError::Invalid(format!(
                    "collision in {} for {}",
                    name, id
                )));
            }
        }
    }
    let tx = conn.transaction()?;
    let source_root = decoded
        .iter()
        .find(|(name, _)| name == "projects")
        .and_then(|(_, table)| table.rows.first())
        .and_then(|row| row.get("path"))
        .and_then(|value| value.as_str())
        .map(PathBuf::from);
    // Parents first, then children; foreign keys remain enabled throughout.
    for (name, mut table) in decoded {
        if table.name != name || !TABLES.iter().any(|(allowed, _)| *allowed == name) {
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
            if let Some(path) = portable_path {
                for row in &mut table.rows {
                    if let Some(avatar) = row
                        .get("avatar_path")
                        .and_then(|v| v.as_str())
                        .map(PathBuf::from)
                    {
                        let relative = source_root
                            .as_ref()
                            .and_then(|root| avatar.strip_prefix(root).ok())
                            .and_then(|value| safe_relative(value.to_string_lossy().as_ref()))
                            .or_else(|| {
                                avatar
                                    .file_name()
                                    .and_then(|name| safe_relative(&name.to_string_lossy()))
                            })
                            .ok_or_else(|| {
                                ProjectBackupError::Invalid("unsafe avatar path".into())
                            })?;
                        row.insert(
                            "avatar_path".into(),
                            path.join("avatars")
                                .join(relative)
                                .to_string_lossy()
                                .into_owned()
                                .into(),
                        );
                    }
                }
            }
        }
        for row in table.rows {
            let columns: Vec<_> = row.keys().map(String::as_str).collect();
            let allowed_columns = table_columns(&tx, &name)?;
            if columns
                .iter()
                .any(|column| !allowed_columns.iter().any(|allowed| allowed == column))
            {
                return Err(ProjectBackupError::Invalid(format!(
                    "unsupported column in {}",
                    name
                )));
            }
            let placeholders = (1..=columns.len())
                .map(|i| format!("?{}", i))
                .collect::<Vec<_>>()
                .join(",");
            let sql = format!(
                "INSERT INTO {} ({}) VALUES ({})",
                name,
                columns
                    .iter()
                    .map(|column| quote_identifier(column).unwrap())
                    .collect::<Vec<_>>()
                    .join(","),
                placeholders
            );
            let values = columns
                .iter()
                .map(|c| json_to_sql(row.get(*c).unwrap()))
                .collect::<Result<Vec<_>, _>>()?;
            tx.execute(&sql, params_from_iter(values))?;
        }
    }
    if let (Some(temp), Some(destination)) = (&restore_temp, portable_path) {
        std::fs::rename(temp, destination)?;
    }
    if let Err(error) = tx.commit() {
        if let Some(destination) = portable_path {
            let _ = std::fs::remove_dir_all(destination);
        }
        return Err(ProjectBackupError::Database(error));
    }
    Ok(project_id)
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
            .ok_or_else(|| ProjectBackupError::Invalid(format!("missing table {}", name)))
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
        "character_cards",
        "speaker_card_links",
        "rework_requests",
    ] {
        for row in table(name)? {
            if row.get("project_id").and_then(|v| v.as_str()) != Some(&id) {
                return Err(ProjectBackupError::Invalid(format!(
                    "{} row outside project",
                    name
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
    let linked_tm_ids: HashSet<String> = table("project_tm_links")?
        .iter()
        .filter_map(|r| r.get("tm_id").and_then(|v| v.as_str()).map(str::to_owned))
        .collect();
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
    let linked_glossary_ids: HashSet<String> = table("project_glossary_links")?
        .iter()
        .filter_map(|r| {
            r.get("glossary_id")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
        })
        .collect();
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
    for row in table("character_card_revisions")? {
        if !card_ids.contains(row.get("card_id").and_then(|v| v.as_str()).unwrap_or("")) {
            return Err(ProjectBackupError::Invalid(
                "revision references foreign card".into(),
            ));
        }
    }
    for row in table("speaker_card_links")? {
        if !card_ids.contains(row.get("card_id").and_then(|v| v.as_str()).unwrap_or("")) {
            return Err(ProjectBackupError::Invalid(
                "speaker link references foreign card".into(),
            ));
        }
    }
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

fn owned_ids_from_rows(rows: &[BTreeMap<String, serde_json::Value>]) -> HashSet<String> {
    rows.iter()
        .filter_map(|row| {
            row.get("id")
                .and_then(|value| value.as_str())
                .map(str::to_owned)
        })
        .collect()
}

fn dump_rows(
    conn: &Connection,
    table: &str,
    predicate: &str,
    id: &str,
) -> ProjectBackupResult<Vec<BTreeMap<String, serde_json::Value>>> {
    let mut stmt = conn.prepare(&format!("SELECT * FROM {} WHERE {}", table, predicate))?;
    let columns = stmt
        .column_names()
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    let rows = stmt
        .query_map(params![id], |row| {
            let mut out = BTreeMap::new();
            for (i, column) in columns.iter().enumerate() {
                out.insert(column.clone(), sql_to_json(row.get_ref(i)?));
            }
            Ok(out)
        })?
        .collect::<Result<Vec<_>, _>>()?;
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
        serde_json::Value::Number(v) if v.is_i64() => SqlValue::Integer(v.as_i64().unwrap()),
        serde_json::Value::Number(v) => SqlValue::Real(v.as_f64().unwrap()),
        serde_json::Value::String(v) => SqlValue::Text(v.clone()),
        serde_json::Value::Object(v) if v.get("blob").is_some() => SqlValue::Blob(
            hex::decode(v["blob"].as_str().unwrap())
                .map_err(|e| ProjectBackupError::Invalid(e.to_string()))?,
        ),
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

use std::io::{Read, Write};

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn backup_and_restore_round_trip_project_rows_and_segments() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("nested")).unwrap();
        std::fs::write(dir.path().join("nested/demo.xlf"), b"source file").unwrap();
        let source = Database::in_memory().unwrap();
        let id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        let segment_id = Uuid::new_v4();
        {
            let conn = source.get().unwrap();
            conn.execute("INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'Demo','en','ja',?2,'{}')", params![id.to_string(), dir.path().to_string_lossy().to_string()]).unwrap();
            conn.execute("INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?1,?2,'demo.xlf','xliff','nested/demo.xlf')", params![file_id.to_string(), id.to_string()]).unwrap();
            conn.execute("INSERT INTO segments (id,file_id,project_id,idx,source,target) VALUES (?1,?2,?3,0,'Hello','こんにちは')", params![segment_id.to_string(), file_id.to_string(), id.to_string()]).unwrap();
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
}
