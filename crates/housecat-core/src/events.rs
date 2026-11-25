//! Runtime events emitted by core and consumed by a shell.
//!
//! Core has no idea what a webview is. It describes *what happened* as a
//! [`WatchEvent`] and pushes it down a channel; whichever shell owns the
//! process (the Tauri desktop app, the headless binary, a test) decides what
//! to do with it.
//!
//! The event *names* and payload shapes below are part of the desktop app's
//! IPC contract with its frontend. `new-files-detected` and
//! `git-status-changed` are listened for by name in the React code, and the
//! payload structs serialize to exactly the JSON the frontend expects
//! (the old React app's `src/types/project.ts`). Do not rename fields.

use serde::{Deserialize, Serialize};

/// Event name for [`WatchEvent::NewFilesDetected`].
pub const NEW_FILES_DETECTED: &str = "new-files-detected";

/// Event name for [`WatchEvent::GitStatusChanged`].
pub const GIT_STATUS_CHANGED: &str = "git-status-changed";

/// Payload for the `new-files-detected` event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewFilesDetected {
    /// Project ID being watched
    pub project_id: String,
    /// List of new file paths detected
    pub files: Vec<DetectedFile>,
}

/// Payload for the `git-status-changed` event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitStatusChanged {
    /// Project ID whose git status changed
    pub project_id: String,
    /// Type of change (commit, index, refs, etc.)
    pub change_type: String,
}

/// Information about a detected file
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedFile {
    /// Full path to the file
    pub path: String,
    /// Filename only
    pub filename: String,
    /// Detected format
    pub format: String,
    /// File size in bytes
    pub size: u64,
}

/// Something the filesystem/git watchers noticed.
///
/// One variant per shell-facing event name; the variant payload *is* the
/// payload the shell forwards, so the wire format stays the shell's business
/// and core never has to know it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WatchEvent {
    /// New importable files appeared in a watched project directory.
    NewFilesDetected(NewFilesDetected),
    /// A watched project's `.git` directory changed underneath us.
    GitStatusChanged(GitStatusChanged),
}

impl WatchEvent {
    /// The shell-facing event name for this event.
    pub fn name(&self) -> &'static str {
        match self {
            WatchEvent::NewFilesDetected(_) => NEW_FILES_DETECTED,
            WatchEvent::GitStatusChanged(_) => GIT_STATUS_CHANGED,
        }
    }
}

/// Sending half of a [`WatchEvent`] channel.
///
/// Deliberately unbounded: the `notify` watcher callbacks run on a
/// synchronous OS-notification thread where neither a blocking send nor an
/// `.await` is acceptable, and dropping events would mean silently missing a
/// file the user just dropped into the project folder. The events are tiny
/// and arrive at human speed (already debounced by the watchers), so the
/// unbounded queue cannot meaningfully grow.
pub type WatchEventSender = tokio::sync::mpsc::UnboundedSender<WatchEvent>;

/// Receiving half of a [`WatchEvent`] channel.
pub type WatchEventReceiver = tokio::sync::mpsc::UnboundedReceiver<WatchEvent>;

/// Create a [`WatchEvent`] channel.
///
/// Exposed as a function so shells do not need a direct `tokio` dependency
/// just to name the channel halves.
pub fn watch_event_channel() -> (WatchEventSender, WatchEventReceiver) {
    tokio::sync::mpsc::unbounded_channel()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frontend listens for these names verbatim; a rename is a silent
    /// break, so pin them here.
    #[test]
    fn event_names_are_stable() {
        assert_eq!(NEW_FILES_DETECTED, "new-files-detected");
        assert_eq!(GIT_STATUS_CHANGED, "git-status-changed");

        let files = WatchEvent::NewFilesDetected(NewFilesDetected {
            project_id: "p".into(),
            files: vec![],
        });
        assert_eq!(files.name(), "new-files-detected");

        let git = WatchEvent::GitStatusChanged(GitStatusChanged {
            project_id: "p".into(),
            change_type: "refs".into(),
        });
        assert_eq!(git.name(), "git-status-changed");
    }

    /// The shell emits the *variant payload*, not the enum, so these are the
    /// exact JSON shapes the webview receives.
    #[test]
    fn new_files_detected_payload_shape() {
        let payload = NewFilesDetected {
            project_id: "proj-1".into(),
            files: vec![DetectedFile {
                path: "C:\\a\\b.xliff".into(),
                filename: "b.xliff".into(),
                format: "xliff".into(),
                size: 42,
            }],
        };

        let json = serde_json::to_value(&payload).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "project_id": "proj-1",
                "files": [{
                    "path": "C:\\a\\b.xliff",
                    "filename": "b.xliff",
                    "format": "xliff",
                    "size": 42
                }]
            })
        );
    }

    #[test]
    fn git_status_changed_payload_shape() {
        let payload = GitStatusChanged {
            project_id: "proj-1".into(),
            change_type: "index".into(),
        };

        let json = serde_json::to_value(&payload).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "project_id": "proj-1",
                "change_type": "index"
            })
        );
    }
}
