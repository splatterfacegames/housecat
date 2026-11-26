//! Project backup and restore (journey H-29).
//!
//! Moves `project_backup` and `project_restore` onto the action registry so
//! the Slint desktop shell, CLI (`housecat-headless do`), and MCP agents share
//! one typed description with `dry_run`, `changed`, and `{ error, next }`.

use std::path::PathBuf;

use serde_json::{json, Value};

use super::{
    from_context, require_project, required, storage_failure, write, Action, Args, Context, Db,
    Failure, ParamKind, NEXT_RETRY, PROJECT,
};
use crate::db::archive_store::AssetStore;
use crate::db::project_archive_v3::{peek_format, read_archive, ARCHIVE_FORMAT, ARCHIVE_LIMITS};
use crate::db::ProjectRepository;
use crate::services::archive::{self, ArchiveError};
use crate::services::byron_kit;

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: write(
            "project_backup",
            "Back up this project to an archive",
            "Write a complete-history format-3 project archive (including Byron kit tables when \
             present, asset generations, and provenance) to `destination`. Refuses destinations \
             inside any `.byron` folder. With `dry_run`, validates the project and reports what \
             would be archived without writing a file. Returns `project_id`, `destination`, \
             `snapshot_id` and `members`.",
            "H-29",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required(
                    "destination",
                    ParamKind::Path,
                    "Local file path to write the project archive to (outside any `.byron` folder)",
                ),
            ],
        ),
        run: project_backup,
    },
    Action {
        spec: write(
            "project_restore",
            "Restore a project from an archive",
            "Restore a HouseCat project archive into this database. The archive's own manifest \
             decides the reader (format-3 successor reader, including Byron kit tables, or legacy \
             format-2 reader). Hostile, tampered, or unsupported-format archives are refused \
             atomically without modifying the database. With `dry_run`, validates the archive and \
             reports its format and contents without modifying the database. Returns `project_id` \
             and `archive`.",
            "H-29",
            &[required(
                "archive",
                ParamKind::Path,
                "Local path to the project archive file to restore",
            )],
        ),
        run: project_restore,
    },
];

fn archive_failure(error: ArchiveError) -> Failure {
    let next = match &error {
        ArchiveError::NotFound(_) => super::NEXT_PROJECT.to_string(),
        ArchiveError::AdmissionBusy => {
            "Another restore or recovery is running against this database; wait for it to finish and try again.".to_string()
        }
        ArchiveError::AdmissionBlocked { .. } => {
            "A previous restore is pending recovery; resolve or recover it before running another backup or restore.".to_string()
        }
        ArchiveError::Collision(_) => {
            "This project (or one of its records) already exists in this database; restore into a fresh database or remove the conflicting project first.".to_string()
        }
        ArchiveError::Invalid(_) | ArchiveError::Codec(_) | ArchiveError::Unsupported(_) => {
            "Check that the archive path points to an unmodified HouseCat backup archive of a supported format.".to_string()
        }
        ArchiveError::Io(_) => {
            "Check that the path exists (for restore) or its parent directory is writable (for backup), then try again.".to_string()
        }
        _ => NEXT_RETRY.to_string(),
    };
    Failure::new(error.to_string(), next)
}

fn project_backup(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let destination = args.path("destination");
    require_project(db, project_id)?;

    // Never write a backup inside any Byron folder or imported kit root.
    let kit_roots: Vec<PathBuf> = byron_kit::list_kits(db, project_id)
        .unwrap_or_default()
        .into_iter()
        .map(|k| PathBuf::from(k.kit_path))
        .collect();
    byron_kit::refuse_byron_destination(&destination, &kit_roots).map_err(|e| {
        Failure::new(
            e.to_string(),
            "Choose a `destination` outside every `.byron` folder and imported kit folder.",
        )
    })?;

    let store = AssetStore::for_database(db);
    if args.dry_run {
        // Verify shared admission and report what would be archived without writing.
        let _admission = archive::shared_admission(db, &store).map_err(archive_failure)?;
        let files = ProjectRepository::new(db)
            .list_files(&project_id)
            .map_err(storage_failure)?;
        let kits = byron_kit::list_kits(db, project_id).unwrap_or_default();
        return Ok(json!({
            "would_backup": true,
            "project_id": project_id.to_string(),
            "destination": destination.to_string_lossy(),
            "exists": destination.is_file(),
            "format": ARCHIVE_FORMAT,
            "files": files.len(),
            "kits": kits.len(),
            "changed": false,
        }));
    }

    let receipt = archive::backup_project_v3(db, &store, project_id, &destination)
        .map_err(archive_failure)?;
    Ok(json!({
        "project_id": project_id.to_string(),
        "destination": destination.to_string_lossy(),
        "snapshot_id": receipt.snapshot_id.to_string(),
        "members": receipt.members.len(),
        "changed": true,
    }))
}

fn project_restore(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let archive_path = args.path("archive");
    if !archive_path.is_file() {
        return Err(Failure::new(
            format!("Archive {} does not exist.", archive_path.display()),
            "Pass `archive` pointing to an existing HouseCat backup archive file.",
        ));
    }

    let store = AssetStore::for_database(db);
    let is_v3 = archive::is_successor_archive(&archive_path).map_err(archive_failure)?;

    if args.dry_run {
        let format = peek_format(&archive_path).map_err(|e| archive_failure(ArchiveError::Codec(e)))?;
        if is_v3 {
            let parsed = read_archive(&archive_path, &ARCHIVE_LIMITS)
                .map_err(|e| archive_failure(ArchiveError::Codec(e)))?;
            let has_kits = parsed
                .manifest
                .tables
                .iter()
                .any(|t| t.name == "byron_kits");
            return Ok(json!({
                "would_restore": true,
                "archive": archive_path.to_string_lossy(),
                "format": format,
                "tables": parsed.manifest.tables.len(),
                "assets": parsed.manifest.assets.len(),
                "has_kits": has_kits,
                "changed": false,
            }));
        }
        return Ok(json!({
            "would_restore": true,
            "archive": archive_path.to_string_lossy(),
            "format": format,
            "legacy_format": true,
            "changed": false,
        }));
    }

    let project_id = if is_v3 {
        let root = db
            .path()
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        archive::restore_project_v3(db, &store, &archive_path, &root)
            .map_err(archive_failure)?
            .project_id
    } else {
        crate::db::restore_project(db, &archive_path).map_err(|e| {
            Failure::new(
                e.to_string(),
                "Check that the archive is a valid HouseCat backup and does not collide with an existing project.",
            )
        })?
    };

    Ok(json!({
        "project_id": project_id.to_string(),
        "archive": archive_path.to_string_lossy(),
        "changed": true,
    }))
}
