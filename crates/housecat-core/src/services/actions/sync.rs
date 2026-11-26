//! Deterministic project sync-bundle actions (journey H-41).

use serde_json::{json, Value};

use super::{
    from_context, optional, read, required, to_value, write, Action, Args, Context, Db, Failure,
    ParamKind, NEXT_PROJECT, NEXT_RETRY, PROJECT,
};
use crate::services::sync::{self, ConflictPolicy, SyncError};

fn policy_schema() -> Value {
    json!({ "type": "string", "enum": ["flag_review", "keep_local", "take_incoming"] })
}

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: write(
            "sync_bundle_export",
            "Export a deterministic project sync bundle",
            "Export a deterministic, transport-agnostic JSON sync bundle (`housecat-sync-v1` \
             with content SHA-256) carrying translations, statuses, locks, notes, glossary terms, \
             and character cards for teammate or multi-device sync. Refuses `.byron` destinations \
             and symlinks. Safe to repeat (`changed: false` when identical). Supports `dry_run`.",
            "H-41",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("output_path", ParamKind::Path, "Destination `.json` path for the sync bundle (outside any `.byron` folder)"),
            ],
        ),
        run: sync_bundle_export,
    },
    Action {
        spec: read(
            "sync_bundle_inspect",
            "Preview conflicts in an incoming sync bundle",
            "Verify an incoming `housecat-sync-v1` sync bundle's SHA-256 and preview every \
             segment update, unchanged line, unmatched line, glossary/card addition, and \
             diverged-translation conflict against this project without writing anything.",
            "H-41",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("bundle_path", ParamKind::Path, "Path to the incoming `.json` sync bundle"),
            ],
        ),
        run: sync_bundle_inspect,
    },
    Action {
        spec: write(
            "sync_bundle_import",
            "Merge an incoming project sync bundle",
            "Apply a verified `housecat-sync-v1` sync bundle to a project: fast-forwards clean \
             non-conflicting translations, adds missing glossary terms and character cards, and \
             handles diverged local vs incoming edits according to `conflict_policy` \
             (`flag_review` default keeps local target, sets `rejected` and records incoming \
             translation in a warning note; `keep_local`; or `take_incoming`). Supports `dry_run` \
             and idempotency.",
            "H-41",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("bundle_path", ParamKind::Path, "Path to the incoming `.json` sync bundle"),
                optional("conflict_policy", ParamKind::Text, "How to resolve diverged translations: flag_review (default), keep_local, or take_incoming")
                    .schema(policy_schema),
            ],
        ),
        run: sync_bundle_import,
    },
];

fn sync_failure(error: SyncError) -> Failure {
    let next = match &error {
        SyncError::ProjectNotFound(_) => NEXT_PROJECT,
        SyncError::FileMissing(_) => "Check that `bundle_path` exists and is readable, then try again.",
        SyncError::InvalidBundle(_) => {
            "Provide an unmodified `housecat-sync-v1` file exported by sync_bundle_export."
        }
        SyncError::LanguageMismatch { .. } => {
            "Import this sync bundle into a project with the matching source and target languages."
        }
        SyncError::InvalidPolicy(_) => {
            "Pass `conflict_policy` as `flag_review`, `keep_local`, or `take_incoming`."
        }
        SyncError::ByronGuard(_) | SyncError::SymlinkDestination(_) => {
            "Choose a real destination path outside every `.byron` folder and imported kit folder."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(error.to_string(), next)
}

fn sync_bundle_export(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let report = sync::export_sync_bundle(
        db,
        args.uuid("project_id"),
        &args.path("output_path"),
        args.dry_run,
    )
    .map_err(sync_failure)?;
    to_value(&report)
}

fn sync_bundle_inspect(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let report = sync::inspect_sync_bundle(db, args.uuid("project_id"), &args.path("bundle_path"))
        .map_err(sync_failure)?;
    to_value(&report)
}

fn sync_bundle_import(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let policy = match args.text("conflict_policy") {
        Some(raw) => ConflictPolicy::parse(raw).map_err(sync_failure)?,
        None => ConflictPolicy::FlagReview,
    };
    let report = sync::import_sync_bundle(
        db,
        args.uuid("project_id"),
        &args.path("bundle_path"),
        policy,
        args.dry_run,
    )
    .map_err(sync_failure)?;
    to_value(&report)
}
