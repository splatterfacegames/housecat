//! Folder watcher & alert feed (journey H-32).
//!
//! Provides two complementary primitives that share the same file-discovery
//! rules so the Slint desktop shell, the headless CLI, and MCP agents see the
//! exact same alert feed:
//!
//! 1. [`scan_project_folder`]: deterministic snapshot scan of a project's
//!    folder for newly dropped translatable files (`NewFile`) and externally
//!    modified already-imported files (`ModifiedFile`), minus any alert
//!    fingerprints the translator explicitly dismissed.
//! 2. [`ProjectWatcher`]: live OS filesystem watcher (`notify`) emitting
//!    [`crate::events::WatchEvent`] values on an unbounded channel for the
//!    desktop shell.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use chrono::{DateTime, Utc};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::db::{Database, DbError, ProjectRepository};
use crate::events::{DetectedFile, GitStatusChanged, NewFilesDetected, WatchEvent, WatchEventSender};
use crate::models::{FileFormat, ProjectFile};

#[derive(Debug, Error)]
pub enum WatcherError {
    #[error("database error: {0}")]
    Database(#[from] DbError),
    #[error("project {0} not found")]
    ProjectNotFound(Uuid),
    #[error("project folder {0} does not exist")]
    FolderMissing(String),
    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),
    #[error("watcher error: {0}")]
    Notify(#[from] notify::Error),
}

/// Kind of alert surfaced by the folder watcher feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderAlertKind {
    /// A translatable file appeared in the project folder that has not been imported yet.
    NewFile,
    /// An already-imported project file changed on disk since its last import/reimport.
    ModifiedFile,
}

/// One alert in the project folder alert feed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderAlert {
    /// Stable fingerprint for dismissing this exact alert (`"{rel}:{size}:{mtime_secs}"`).
    pub fingerprint: String,
    pub kind: FolderAlertKind,
    pub path: String,
    pub relative_path: String,
    pub filename: String,
    pub format: String,
    pub size: u64,
    pub modified_at: String,
    /// Set for `ModifiedFile`; `None` for `NewFile`.
    pub existing_file_id: Option<Uuid>,
}

/// Result of scanning a project folder for alerts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderScanReport {
    pub project_id: Uuid,
    pub project_path: String,
    pub alerts: Vec<FolderAlert>,
    pub new_files: usize,
    pub modified_files: usize,
    pub dismissed_count: usize,
}

/// Directory names skipped during recursive project scans.
fn is_ignored_dir(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with('.')
        || lower.ends_with(".byron")
        || matches!(
            lower.as_str(),
            "byron-kits" | "node_modules" | "target" | "dist" | "build" | "__pycache__"
        )
}

/// Formats ignored as raw source drops (TMX/TBX are memories/glossaries, not source files).
fn is_translatable_format(fmt: FileFormat) -> bool {
    !matches!(fmt, FileFormat::Unknown | FileFormat::Tmx | FileFormat::Tbx)
}

fn normalize_rel(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

fn walk_project_dir(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, String)>) -> Result<(), WatcherError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if ft.is_dir() {
            if !is_ignored_dir(&name) && !path.join("byron.json").is_file() {
                walk_project_dir(root, &path, out)?;
            }
            continue;
        }
        if !ft.is_file() || name.starts_with('.') {
            continue;
        }
        if let Ok(rel) = path.strip_prefix(root) {
            let rel_str = normalize_rel(rel);
            out.push((path, rel_str));
        }
    }
    Ok(())
}

/// Scan a project's directory for newly discovered or externally modified translatable files.
pub fn scan_project_folder(
    db: &Database,
    project_id: Uuid,
    include_dismissed: bool,
) -> Result<FolderScanReport, WatcherError> {
    let repo = ProjectRepository::new(db);
    let project = repo
        .get_project(&project_id)?
        .ok_or(WatcherError::ProjectNotFound(project_id))?;

    if !project.path.is_dir() {
        return Err(WatcherError::FolderMissing(project.path.display().to_string()));
    }

    let existing_files = repo.list_files(&project_id)?;
    let mut by_rel: HashMap<String, &ProjectFile> = HashMap::new();
    let mut by_abs: HashMap<PathBuf, &ProjectFile> = HashMap::new();
    for file in &existing_files {
        let rel = normalize_rel(&file.relative_path);
        by_rel.insert(rel.clone(), file);
        let resolved = if file.relative_path.is_absolute() {
            file.relative_path.clone()
        } else {
            project.path.join(&file.relative_path)
        };
        if let Ok(canon) = resolved.canonicalize() {
            by_abs.insert(canon, file);
        }
        by_abs.insert(resolved, file);
    }

    let dismissed: HashSet<&str> = project
        .settings
        .dismissed_alerts
        .iter()
        .map(String::as_str)
        .collect();

    let mut discovered = Vec::new();
    walk_project_dir(&project.path, &project.path, &mut discovered)?;
    discovered.sort_by(|a, b| a.1.cmp(&b.1));

    let mut alerts = Vec::new();
    let mut dismissed_count = 0usize;

    for (abs_path, rel_path) in discovered {
        let format = FileFormat::from_path(&abs_path);
        if !is_translatable_format(format) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&abs_path) else {
            continue;
        };
        let size = meta.len();
        let mtime = meta.modified().ok();
        let mtime_secs = mtime
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let modified_dt: DateTime<Utc> = mtime
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(Utc::now);

        let existing = by_rel
            .get(&rel_path)
            .copied()
            .or_else(|| {
                abs_path
                    .canonicalize()
                    .ok()
                    .and_then(|c| by_abs.get(&c).copied())
            })
            .or_else(|| by_abs.get(&abs_path).copied());

        let (kind, existing_file_id) = match existing {
            None => (FolderAlertKind::NewFile, None),
            Some(file) => {
                // Report ModifiedFile only when the disk mtime is strictly newer
                // than the file's recorded modified_at (with 2s filesystem granularity slack).
                let file_mtime = file.modified_at.timestamp();
                if (mtime_secs as i64) > file_mtime + 2 {
                    (FolderAlertKind::ModifiedFile, Some(file.id))
                } else {
                    continue;
                }
            }
        };

        let fingerprint = format!("{rel_path}:{size}:{mtime_secs}");
        if !include_dismissed && dismissed.contains(fingerprint.as_str()) {
            dismissed_count += 1;
            continue;
        }

        let filename = abs_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| rel_path.clone());

        alerts.push(FolderAlert {
            fingerprint,
            kind,
            path: abs_path.display().to_string(),
            relative_path: rel_path,
            filename,
            format: format.as_str().to_string(),
            size,
            modified_at: modified_dt.to_rfc3339(),
            existing_file_id,
        });
    }

    let new_files = alerts.iter().filter(|a| a.kind == FolderAlertKind::NewFile).count();
    let modified_files = alerts
        .iter()
        .filter(|a| a.kind == FolderAlertKind::ModifiedFile)
        .count();

    Ok(FolderScanReport {
        project_id,
        project_path: project.path.display().to_string(),
        alerts,
        new_files,
        modified_files,
        dismissed_count,
    })
}

/// Dismiss a folder alert fingerprint (or clear all dismissals) on a project.
pub fn dismiss_alert(
    db: &Database,
    project_id: Uuid,
    fingerprint: Option<&str>,
    clear: bool,
    dry_run: bool,
) -> Result<(usize, bool), WatcherError> {
    let repo = ProjectRepository::new(db);
    let mut project = repo
        .get_project(&project_id)?
        .ok_or(WatcherError::ProjectNotFound(project_id))?;

    let changed = if clear {
        let had = !project.settings.dismissed_alerts.is_empty();
        project.settings.dismissed_alerts.clear();
        had
    } else if let Some(fp) = fingerprint {
        if project.settings.dismissed_alerts.iter().any(|x| x == fp) {
            false
        } else {
            project.settings.dismissed_alerts.push(fp.to_string());
            true
        }
    } else {
        false
    };

    if changed && !dry_run {
        repo.update_project(&project)?;
    }

    Ok((project.settings.dismissed_alerts.len(), changed))
}

/// Live filesystem watcher for a project folder, emitting [`WatchEvent`]s to a shell.
pub struct ProjectWatcher {
    _watcher: RecommendedWatcher,
    pub project_id: Uuid,
    pub path: PathBuf,
}

impl ProjectWatcher {
    /// Start watching `project_path` for new/modified translatable files and `.git` changes.
    pub fn start(
        project_id: Uuid,
        project_path: PathBuf,
        sender: WatchEventSender,
    ) -> Result<Self, WatcherError> {
        if !project_path.is_dir() {
            return Err(WatcherError::FolderMissing(project_path.display().to_string()));
        }
        let pid_str = project_id.to_string();
        let root = project_path.clone();
        let seen: Arc<Mutex<BTreeMap<PathBuf, u64>>> = Arc::new(Mutex::new(BTreeMap::new()));

        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let Ok(event) = res else { return };
            match event.kind {
                EventKind::Create(_) | EventKind::Modify(_) => {}
                _ => return,
            }
            let mut detected = Vec::new();
            let mut git_changed = false;

            for path in event.paths {
                if let Ok(rel) = path.strip_prefix(&root) {
                    let first = rel
                        .components()
                        .next()
                        .map(|c| c.as_os_str().to_string_lossy().to_string())
                        .unwrap_or_default();
                    if first == ".git" {
                        git_changed = true;
                        continue;
                    }
                    if is_ignored_dir(&first) {
                        continue;
                    }
                }
                if !path.is_file() {
                    continue;
                }
                let fmt = FileFormat::from_path(&path);
                if !is_translatable_format(fmt) {
                    continue;
                }
                let Ok(meta) = std::fs::metadata(&path) else { continue };
                let size = meta.len();
                let stamp = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() ^ size)
                    .unwrap_or(size);
                if let Ok(mut guard) = seen.lock() {
                    if guard.get(&path) == Some(&stamp) {
                        continue;
                    }
                    guard.insert(path.clone(), stamp);
                }
                let filename = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                detected.push(DetectedFile {
                    path: path.display().to_string(),
                    filename,
                    format: fmt.as_str().to_string(),
                    size,
                });
            }

            if !detected.is_empty() {
                let _ = sender.send(WatchEvent::NewFilesDetected(NewFilesDetected {
                    project_id: pid_str.clone(),
                    files: detected,
                }));
            }
            if git_changed {
                let _ = sender.send(WatchEvent::GitStatusChanged(GitStatusChanged {
                    project_id: pid_str.clone(),
                    change_type: "modified".to_string(),
                }));
            }
        })?;

        watcher.watch(&project_path, RecursiveMode::Recursive)?;
        Ok(Self {
            _watcher: watcher,
            project_id,
            path: project_path,
        })
    }
}
