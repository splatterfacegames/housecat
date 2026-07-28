//! Tauri adapter for the core filesystem/git watchers.
//!
//! The watching itself lives in [`housecat_core::watcher`], which is
//! tauri-free and reports what it saw as [`WatchEvent`]s on a channel. This
//! module is the shell half: it wires each watcher up to a channel, spawns a
//! task that forwards the events to the webview via `AppHandle::emit`, and
//! keeps the Tauri-facing types.
//!
//! The event names (`new-files-detected`, `git-status-changed`) and payload
//! shapes are the frontend's contract; see `housecat_core::events`.

use std::path::PathBuf;

use tauri::{AppHandle, Emitter};

use housecat_core::events::{WatchEvent, WatchEventReceiver, watch_event_channel};
use housecat_core::watcher::{
    GitWatcher as CoreGitWatcher, ProjectWatcher as CoreProjectWatcher,
};

// Re-exported so the event payload types keep their existing paths in this
// crate. These serialize to exactly the JSON the frontend listens for.
pub use housecat_core::events::{DetectedFile, GitStatusChanged, NewFilesDetected};

/// Forward core watch events to the webview until the sender is dropped.
///
/// The sender lives inside the `notify` callback owned by the core watcher,
/// so stopping (or replacing) a watcher drops it and this task ends on its
/// own — no separate shutdown signal needed.
fn spawn_forwarder(app_handle: AppHandle, mut rx: WatchEventReceiver) {
    tauri::async_runtime::spawn(async move {
        while let Some(event) = rx.recv().await {
            let name = event.name();
            // Emit the variant payload, not the enum, so the JSON the
            // frontend receives is unchanged.
            let result = match event {
                WatchEvent::NewFilesDetected(payload) => app_handle.emit(name, payload),
                WatchEvent::GitStatusChanged(payload) => app_handle.emit(name, payload),
            };

            match result {
                Ok(_) => log::info!("[Watcher] Event '{}' emitted successfully", name),
                Err(e) => log::error!("[Watcher] Failed to emit event '{}': {:?}", name, e),
            }
        }

        log::info!("[Watcher] Event forwarder stopped");
    });
}

/// Manages file watchers for project directories, emitting to the webview.
pub struct ProjectWatcher {
    inner: CoreProjectWatcher,
}

impl ProjectWatcher {
    pub fn new() -> Self {
        Self {
            inner: CoreProjectWatcher::new(),
        }
    }

    /// Start watching a project directory
    pub fn start_watching(
        &self,
        app_handle: AppHandle,
        project_id: String,
        project_path: PathBuf,
    ) -> Result<(), String> {
        let (tx, rx) = watch_event_channel();
        self.inner.start_watching(tx, project_id, project_path)?;
        spawn_forwarder(app_handle, rx);
        Ok(())
    }

    /// Stop watching a project directory
    pub fn stop_watching(&self, project_id: &str) -> Result<(), String> {
        self.inner.stop_watching(project_id)
    }

    /// Check if a project is being watched
    pub fn is_watching(&self, project_id: &str) -> bool {
        self.inner.is_watching(project_id)
    }
}

impl Default for ProjectWatcher {
    fn default() -> Self {
        Self::new()
    }
}

/// Manages git directory watchers, emitting to the webview.
pub struct GitWatcher {
    inner: CoreGitWatcher,
}

impl GitWatcher {
    pub fn new() -> Self {
        Self {
            inner: CoreGitWatcher::new(),
        }
    }

    /// Start watching a project's .git directory
    pub fn start_watching(
        &self,
        app_handle: AppHandle,
        project_id: String,
        project_path: PathBuf,
    ) -> Result<(), String> {
        let (tx, rx) = watch_event_channel();
        self.inner.start_watching(tx, project_id, project_path)?;
        spawn_forwarder(app_handle, rx);
        Ok(())
    }

    /// Stop watching a project's .git directory
    pub fn stop_watching(&self, project_id: &str) -> Result<(), String> {
        self.inner.stop_watching(project_id)
    }

    /// Check if a project's git is being watched
    pub fn is_watching(&self, project_id: &str) -> bool {
        self.inner.is_watching(project_id)
    }
}

impl Default for GitWatcher {
    fn default() -> Self {
        Self::new()
    }
}
