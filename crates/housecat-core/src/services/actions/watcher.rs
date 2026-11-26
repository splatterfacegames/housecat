//! Folder watcher alert feed actions (journey H-32).

use serde_json::{json, Value};

use super::{
    from_context, optional, read, to_value, write, Action, Args, Context, Db, Failure, ParamKind,
    NEXT_PROJECT, NEXT_RETRY, PROJECT,
};
use crate::services::watcher::{self, WatcherError};

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: read(
            "project_folder_scan",
            "Scan project folder for new or changed files",
            "Scan a project's folder for newly dropped translatable files (`new_file`) and \
             externally modified imported files (`modified_file`), excluding dismissed alerts \
             unless `include_dismissed` is true. Returns `alerts`, `new_files`, `modified_files` \
             and `dismissed_count`. Reads only.",
            "H-32",
            &[
                from_context("project_id", Context::Project, PROJECT),
                optional(
                    "include_dismissed",
                    ParamKind::Boolean,
                    "Include previously dismissed alerts (default false)",
                ),
            ],
        ),
        run: project_folder_scan,
    },
    Action {
        spec: write(
            "project_alert_dismiss",
            "Dismiss a folder watcher alert",
            "Dismiss one folder watcher alert by its `fingerprint` (from project_folder_scan) so \
             it no longer appears in the alert feed, or pass `clear: true` to restore all \
             dismissed alerts. Safe to repeat: dismissing an already-dismissed alert reports \
             `changed: false`. Returns `dismissed_count` and `changed`.",
            "H-32",
            &[
                from_context("project_id", Context::Project, PROJECT),
                optional(
                    "fingerprint",
                    ParamKind::Text,
                    "Alert fingerprint from project_folder_scan",
                ),
                optional(
                    "clear",
                    ParamKind::Boolean,
                    "Clear all dismissed alerts for this project (default false)",
                ),
            ],
        )
        .for_programs(),
        run: project_alert_dismiss,
    },
];

fn watcher_failure(error: WatcherError) -> Failure {
    let next = match &error {
        WatcherError::ProjectNotFound(_) => NEXT_PROJECT,
        WatcherError::FolderMissing(_) => {
            "Check that the project folder still exists on disk, then run project_folder_scan again."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(error.to_string(), next)
}

fn project_folder_scan(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let include_dismissed = args.boolean("include_dismissed").unwrap_or(false);
    let report = watcher::scan_project_folder(db, project_id, include_dismissed)
        .map_err(watcher_failure)?;
    to_value(&report)
}

fn project_alert_dismiss(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let clear = args.boolean("clear").unwrap_or(false);
    let fingerprint = args.text("fingerprint");
    if !clear && fingerprint.is_none() {
        return Err(Failure::new(
            "`project_alert_dismiss` needs `fingerprint` or `clear: true`.",
            "Pass `fingerprint` from project_folder_scan, or pass `clear: true` to un-dismiss all alerts.",
        ));
    }
    let (dismissed_count, changed) =
        watcher::dismiss_alert(db, project_id, fingerprint, clear, args.dry_run)
            .map_err(watcher_failure)?;
    Ok(json!({
        "project_id": project_id,
        "dismissed_count": dismissed_count,
        "changed": changed,
    }))
}
