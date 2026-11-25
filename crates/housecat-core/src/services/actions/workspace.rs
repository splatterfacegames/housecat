//! The workspace as a whole: a snapshot of everything, a snapshot restored,
//! and a git checkpoint of a project's folder.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::{
    optional, optional_from_context, require_project, required, write, Action, Args, Context, Db,
    Failure, ParamKind,
};
use crate::db::archive_store::AssetStore;
use crate::git::GitRepo;
use crate::services::workspace_snapshot;

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: super::read(
            "schema_report",
            "Show the schema upgrade report",
            "Read what the one-way upgrade to schema 11 did to this database: the narrative \
             character and phase each character card was made the sheet of (keyed from the \
             card's id, never matched by name), the aliases its speaker links became, and \
             every link not converted with why (`conflict`: the tag already resolved to \
             another character, and the existing alias was kept). Returns `schema_version`, \
             `ran` (false when no migration to 11 ran on this database, as for an in-memory \
             one), `from_version`, `created_at`, `conflicts` (how many), `report` \
             (structured), `text` (the same, readable), `one_way: true`, and the absolute \
             `report_file` and `pre_v11_backup` paths when those files exist beside the \
             database. Read-only.",
            "H-29",
            &[],
        ),
        run: schema_report,
    },
    Action {
        spec: write(
            "workspace_snapshot",
            "Snapshot the whole workspace",
            "Capture the whole workspace - every table including unknown ones, settings and \
             stored credentials as bytes, FTS state, every owned asset generation and every \
             journal - activating none of it. Local file operation. Returns the absolute \
             `destination`. A destination that already exists is refused: a snapshot never \
             replaces a file, so a repeat needs a new path. A dry run builds the whole \
             snapshot in the system's temporary folder and deletes it, so it is as slow as \
             the real thing and tells you whether the real thing would succeed.",
            "H-29",
            &[required("destination", ParamKind::Path, "Local path to write the snapshot to")],
        ),
        run: snapshot,
    },
    Action {
        spec: write(
            "workspace_restore",
            "Restore a workspace snapshot",
            "Restore a workspace snapshot into a fresh directory. Nothing is activated: no \
             provider is enabled, no operation is replayed, and unresolved journals stay \
             quarantined with their bytes intact. Local file operation. Returns `archive`, \
             `workspace_dir` and `activated: false`. A directory that already exists is \
             refused, so a repeat needs a new one. A dry run restores into the system's \
             temporary folder and deletes the result.",
            "H-29",
            &[
                required("archive", ParamKind::Path, "Local path to the snapshot"),
                required("workspace_dir", ParamKind::Path, "Fresh directory to restore into"),
            ],
        ),
        run: restore,
    },
    Action {
        spec: write(
            "git_checkpoint_create",
            "Checkpoint the project folder",
            "Commit all current changes in a project's git repository, new files included. \
             Name the folder with `path`, or the project with `project_id`. Returns the \
             `commit` id and the absolute `path`. When nothing has changed since the last \
             checkpoint no commit is made: `commit` is the existing one and `changed` is \
             false. A dry run says whether there is anything to commit.",
            "H-40",
            &[
                required("message", ParamKind::Text, "Commit message"),
                optional("path", ParamKind::Path, "Project directory; leave out to use the project's own folder")
                    .aliases(&["project_path"]),
                optional_from_context(
                    "project_id",
                    Context::Project,
                    "The project whose folder to checkpoint, when `path` is left out",
                ),
            ],
        ),
        run: git_checkpoint_create,
    },
];

fn snapshot_failure(error: impl std::fmt::Display, next: &str) -> Failure {
    Failure::new(format!("{error}."), next)
}

/// A scratch place for a dry run, removed when it goes out of scope.
fn scratch() -> Result<tempfile::TempDir, Failure> {
    tempfile::Builder::new().prefix("housecat-dry-run-").tempdir().map_err(|error| {
        Failure::new(
            format!("A temporary folder for the dry run could not be made: {error}."),
            "Free some space in the system's temporary folder, or call again without `dry_run`.",
        )
    })
}

fn snapshot(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    const NEXT: &str = "Pass as `destination` a path that does not exist yet, in a folder that \
                        can be written to; the database must be a file, not in memory.";
    let destination = args.path("destination");
    let store = AssetStore::for_database(db);
    if args.dry_run {
        // The service's own first refusal, about the path the real run uses.
        if destination.exists() {
            return Err(snapshot_failure("snapshot destination already exists", NEXT));
        }
        let scratch = scratch()?;
        workspace_snapshot::snapshot_workspace(db, &store, &scratch.path().join("snapshot"))
            .map_err(|error| snapshot_failure(error, NEXT))?;
        return Ok(json!({ "destination": destination, "would_snapshot": true }));
    }
    workspace_snapshot::snapshot_workspace(db, &store, &destination)
        .map_err(|error| snapshot_failure(error, NEXT))?;
    Ok(json!({ "destination": destination, "changed": true }))
}

fn restore(_db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    const NEXT: &str = "Pass as `archive` a snapshot workspace_snapshot wrote, and as \
                        `workspace_dir` a directory that does not exist yet.";
    let archive = args.path("archive");
    let workspace_dir = args.path("workspace_dir");
    let run = |into: &Path| {
        workspace_snapshot::restore_workspace_snapshot(&archive, into)
            .map_err(|error| snapshot_failure(error, NEXT))
    };
    if args.dry_run {
        if workspace_dir.exists() {
            return Err(snapshot_failure(
                "a workspace snapshot is restored into a fresh directory only; the destination exists",
                NEXT,
            ));
        }
        let scratch = scratch()?;
        run(&scratch.path().join("workspace"))?;
        return Ok(json!({
            "archive": archive,
            "workspace_dir": workspace_dir,
            "activated": false,
            "would_restore": true,
        }));
    }
    run(&workspace_dir)?;
    Ok(json!({
        "archive": archive,
        "workspace_dir": workspace_dir,
        "activated": false,
        "changed": true,
    }))
}

fn folder(db: &Db, args: &Args<'_>) -> Result<PathBuf, Failure> {
    if args.text("path").is_some() {
        return Ok(args.path("path"));
    }
    match args.opt_uuid("project_id") {
        Some(id) => Ok(super::absolute(&require_project(db, id)?.path)),
        None => Err(Failure::new(
            "No project folder was named.",
            "Pass `path` (the project's directory) or `project_id` (project_list lists the \
             projects).",
        )),
    }
}

fn git_checkpoint_create(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let path = folder(db, args)?;
    let message = args.text("message").unwrap_or_default();
    let failure = |error: crate::git::GitError| {
        Failure::new(
            format!("The checkpoint could not be made in {}: {error}.", path.display()),
            "Check that the folder is a project folder with a git repository that has at least \
             one commit (project_create makes one); pass it as `path`, or pass `project_id`.",
        )
    };
    let repo = GitRepo::open(&path).map_err(failure)?;
    let pending = repo.has_checkpointable_changes().map_err(failure)?;
    if !pending || args.dry_run {
        let head = repo.head_commit_id().map_err(failure)?;
        let mut result = json!({ "commit": head, "path": path, "changed": false });
        if args.dry_run {
            result["would_commit"] = json!(pending);
        }
        return Ok(result);
    }
    let commit = repo.create_checkpoint(message).map_err(failure)?;
    Ok(json!({ "commit": commit, "path": path, "changed": true }))
}

fn schema_report(db: &Db, _args: &Args<'_>) -> Result<Value, Failure> {
    use crate::db::migrations;
    let conn = db.get().map_err(super::storage_failure)?;
    let stored = migrations::stored_v11_report(&conn).map_err(super::storage_failure)?;
    let path = db.path();
    let file_backed = path.as_os_str() != ":memory:";
    let existing = |candidate: PathBuf| (file_backed && candidate.is_file()).then_some(candidate);
    let report_file = existing(migrations::v11_report_path(path));
    let backup = existing(migrations::pre_v11_path(path));
    let version = migrations::get_version(&conn).map_err(super::storage_failure)?;
    let mut out = json!({
        "schema_version": version,
        "one_way": true,
        "ran": stored.is_some(),
        "report_file": report_file,
        "pre_v11_backup": backup,
    });
    if let Some(stored) = stored {
        out["from_version"] = json!(stored.from_version);
        out["created_at"] = json!(stored.created_at);
        out["conflicts"] = json!(stored.report.conflicts().count());
        out["text"] = json!(stored.report.to_text(backup.as_deref()));
        out["report"] = super::to_value(&stored.report)?;
    }
    Ok(out)
}
