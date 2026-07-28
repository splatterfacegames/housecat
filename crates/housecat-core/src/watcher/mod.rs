//! Filesystem and git watching.
//!
//! Watches project folders and reports when new importable files are
//! detected, and watches `.git` directories for external git changes.
//!
//! These watchers know nothing about the UI. They are handed a
//! [`WatchEventSender`] and push [`WatchEvent`]s down it; forwarding those to
//! a webview (or a log, or a test) is the shell's job.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};

use crate::events::{DetectedFile, GitStatusChanged, NewFilesDetected, WatchEvent, WatchEventSender};
use crate::models::FileFormat;

/// Manages file watchers for project directories
pub struct ProjectWatcher {
    /// Active watchers by project ID
    watchers: Arc<Mutex<HashMap<String, WatcherHandle>>>,
    /// Known files per project (to detect new vs existing)
    known_files: Arc<Mutex<HashMap<String, HashSet<PathBuf>>>>,
    /// Pending files being written (to debounce)
    pending_files: Arc<Mutex<HashMap<PathBuf, std::time::Instant>>>,
}

struct WatcherHandle {
    _watcher: RecommendedWatcher,
}

impl ProjectWatcher {
    pub fn new() -> Self {
        Self {
            watchers: Arc::new(Mutex::new(HashMap::new())),
            known_files: Arc::new(Mutex::new(HashMap::new())),
            pending_files: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Start watching a project directory
    ///
    /// `events` is moved into the `notify` callback, so dropping this
    /// watcher (via [`ProjectWatcher::stop_watching`] or by starting a
    /// replacement) drops the sender and lets the shell's forwarding task
    /// finish on its own.
    pub fn start_watching(
        &self,
        events: WatchEventSender,
        project_id: String,
        project_path: PathBuf,
    ) -> Result<(), String> {
        // Canonicalize the path for Windows compatibility
        let canonical_path = project_path.canonicalize()
            .unwrap_or_else(|_| project_path.clone());

        log::info!("[Watcher] Starting to watch: {} at {:?} (canonical: {:?})",
            project_id, project_path, canonical_path);

        // Stop any existing watcher for this project
        self.stop_watching(&project_id)?;

        // Scan existing files first
        let existing_files = self.scan_existing_files(&canonical_path);
        log::info!("[Watcher] Found {} existing files", existing_files.len());
        {
            let mut known = self.known_files.lock().map_err(|e| e.to_string())?;
            known.insert(project_id.clone(), existing_files);
        }

        let project_id_clone = project_id.clone();
        let known_files = Arc::clone(&self.known_files);
        let pending_files = Arc::clone(&self.pending_files);
        let watch_path = canonical_path.clone();

        // Create watcher with event handler
        let mut watcher = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                log::info!("[Watcher] Event callback triggered");
                match res {
                    Ok(event) => {
                        log::info!("[Watcher] Raw event: {:?}", event.kind);

                        // Only care about Create and Modify events
                        let dominated_by_create = matches!(
                            event.kind,
                            notify::EventKind::Create(_) | notify::EventKind::Modify(_)
                        );

                        if !dominated_by_create {
                            return;
                        }

                        for path in event.paths {
                            log::info!("[Watcher] Processing path: {:?}", path);

                            // Skip directories
                            if !path.is_file() {
                                log::info!("[Watcher] Skipping (not a file): {:?}", path);
                                continue;
                            }

                            // Check if importable
                            if !is_importable_file(&path) {
                                log::info!("[Watcher] Skipping (not importable): {:?}", path);
                                continue;
                            }

                            // Simple debounce: track pending files
                            let now = std::time::Instant::now();
                            {
                                let mut pending = pending_files.lock().unwrap();
                                if let Some(last_seen) = pending.get(&path) {
                                    if now.duration_since(*last_seen) < Duration::from_millis(1000) {
                                        log::info!("[Watcher] Skipping (debounce): {:?}", path);
                                        pending.insert(path.clone(), now);
                                        continue;
                                    }
                                }
                                pending.insert(path.clone(), now);
                            }

                            // Check if we already know about this file
                            let is_new = {
                                let known = known_files.lock().ok();
                                known
                                    .map(|k| {
                                        k.get(&project_id_clone)
                                            .map(|files| !files.contains(&path))
                                            .unwrap_or(true)
                                    })
                                    .unwrap_or(true)
                            };

                            log::info!("[Watcher] File is_new: {}", is_new);

                            if is_new {
                                // Add to known files
                                if let Ok(mut known) = known_files.lock() {
                                    if let Some(files) = known.get_mut(&project_id_clone) {
                                        files.insert(path.clone());
                                    }
                                }

                                // Get file info and report the event
                                if let Ok(metadata) = std::fs::metadata(&path) {
                                    // Skip if file is still being written (size is 0)
                                    if metadata.len() == 0 {
                                        log::info!("[Watcher] Skipping (empty file): {:?}", path);
                                        continue;
                                    }

                                    let format = FileFormat::from_path(&path);
                                    log::info!(
                                        "[Watcher] Detected new file: {:?}, format: {:?}",
                                        path,
                                        format
                                    );

                                    let detected = DetectedFile {
                                        path: path.to_string_lossy().to_string(),
                                        filename: path
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("unknown")
                                            .to_string(),
                                        format: format_to_string(format),
                                        size: metadata.len(),
                                    };

                                    log::info!("[Watcher] Sending event for: {}", detected.filename);
                                    // Unbounded send: this is a synchronous
                                    // `notify` callback thread, so neither
                                    // blocking nor awaiting is acceptable
                                    // here. The events are tiny and already
                                    // debounced, so the queue cannot grow.
                                    match events.send(WatchEvent::NewFilesDetected(NewFilesDetected {
                                        project_id: project_id_clone.clone(),
                                        files: vec![detected],
                                    })) {
                                        Ok(_) => log::info!("[Watcher] Event sent successfully"),
                                        Err(e) => log::error!("[Watcher] Failed to send event: {:?}", e),
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        log::error!("[Watcher] Watch error: {:?}", e);
                    }
                }
            },
            Config::default(),
        )
        .map_err(|e| format!("Failed to create watcher: {}", e))?;

        // Start watching BEFORE storing
        watcher
            .watch(&watch_path, RecursiveMode::Recursive)
            .map_err(|e| format!("Failed to watch directory: {}", e))?;

        log::info!("[Watcher] Watcher.watch() succeeded for {:?}", watch_path);

        // Now store the watcher to keep it alive
        {
            let mut watchers = self.watchers.lock().map_err(|e| e.to_string())?;
            watchers.insert(project_id, WatcherHandle { _watcher: watcher });
        }

        log::info!("[Watcher] Successfully started watching: {:?}", canonical_path);
        Ok(())
    }

    /// Stop watching a project directory
    pub fn stop_watching(&self, project_id: &str) -> Result<(), String> {
        let mut watchers = self.watchers.lock().map_err(|e| e.to_string())?;
        if watchers.remove(project_id).is_some() {
            log::info!("[Watcher] Stopped watching project: {}", project_id);
        }

        // Also clean up known files
        let mut known = self.known_files.lock().map_err(|e| e.to_string())?;
        known.remove(project_id);

        Ok(())
    }

    /// Check if a project is being watched
    pub fn is_watching(&self, project_id: &str) -> bool {
        self.watchers
            .lock()
            .ok()
            .map(|w| w.contains_key(project_id))
            .unwrap_or(false)
    }

    /// Scan existing files in a directory
    fn scan_existing_files(&self, path: &Path) -> HashSet<PathBuf> {
        let mut files = HashSet::new();

        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                let entry_path = entry.path();
                if entry_path.is_file() && is_importable_file(&entry_path) {
                    files.insert(entry_path);
                } else if entry_path.is_dir() {
                    // Recursively scan subdirectories
                    files.extend(self.scan_existing_files(&entry_path));
                }
            }
        }

        files
    }
}

impl Default for ProjectWatcher {
    fn default() -> Self {
        Self::new()
    }
}

/// Check if a file is importable based on its extension
fn is_importable_file(path: &Path) -> bool {
    let format = FileFormat::from_path(path);
    !matches!(format, FileFormat::Unknown)
}

/// Convert FileFormat to string for serialization
fn format_to_string(format: FileFormat) -> String {
    match format {
        FileFormat::Xliff => "xliff".to_string(),
        FileFormat::Xliff2 => "xliff2".to_string(),
        FileFormat::SdlXliff => "sdlxliff".to_string(),
        FileFormat::Tmx => "tmx".to_string(),
        FileFormat::Tbx => "tbx".to_string(),
        FileFormat::Docx => "docx".to_string(),
        FileFormat::Xlsx => "xlsx".to_string(),
        FileFormat::Pptx => "pptx".to_string(),
        FileFormat::Json => "json".to_string(),
        FileFormat::Yaml => "yaml".to_string(),
        FileFormat::Xml => "xml".to_string(),
        FileFormat::Html => "html".to_string(),
        FileFormat::Markdown => "markdown".to_string(),
        FileFormat::Txt => "txt".to_string(),
        FileFormat::Po => "po".to_string(),
        FileFormat::Resx => "resx".to_string(),
        FileFormat::Properties => "properties".to_string(),
        FileFormat::Srt => "srt".to_string(),
        FileFormat::Vtt => "vtt".to_string(),
        FileFormat::AndroidXml => "android_xml".to_string(),
        FileFormat::Csv => "csv".to_string(),
        FileFormat::Idml => "idml".to_string(),
        FileFormat::Mif => "mif".to_string(),
        FileFormat::Unknown => "unknown".to_string(),
    }
}

// =============================================================================
// Git Directory Watcher
// =============================================================================

/// Manages git directory watchers for detecting external git changes
pub struct GitWatcher {
    /// Active watchers by project ID
    watchers: Arc<Mutex<HashMap<String, WatcherHandle>>>,
    /// Debounce tracking per project
    last_event: Arc<Mutex<HashMap<String, std::time::Instant>>>,
}

impl GitWatcher {
    pub fn new() -> Self {
        Self {
            watchers: Arc::new(Mutex::new(HashMap::new())),
            last_event: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Start watching a project's .git directory
    ///
    /// `events` is moved into the `notify` callback; see
    /// [`ProjectWatcher::start_watching`] for the lifecycle.
    pub fn start_watching(
        &self,
        events: WatchEventSender,
        project_id: String,
        project_path: PathBuf,
    ) -> Result<(), String> {
        let git_dir = project_path.join(".git");
        if !git_dir.exists() {
            return Err("Not a git repository".to_string());
        }

        // Canonicalize for Windows
        let canonical_git_dir = git_dir.canonicalize()
            .unwrap_or_else(|_| git_dir.clone());

        log::info!("[GitWatcher] Starting to watch: {} at {:?}", project_id, canonical_git_dir);

        // Stop any existing watcher
        self.stop_watching(&project_id)?;

        let project_id_clone = project_id.clone();
        let last_event = Arc::clone(&self.last_event);

        // Create watcher
        let mut watcher = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                match res {
                    Ok(event) => {
                        // Only care about modifications
                        if !matches!(
                            event.kind,
                            notify::EventKind::Create(_) | notify::EventKind::Modify(_) | notify::EventKind::Remove(_)
                        ) {
                            return;
                        }

                        // Check if this is a relevant git file
                        let is_relevant = event.paths.iter().any(|p| {
                            let path_str = p.to_string_lossy();
                            // Watch for: HEAD, index, refs/*, COMMIT_EDITMSG, logs/*
                            path_str.contains("HEAD") ||
                            path_str.contains("index") ||
                            path_str.contains("refs") ||
                            path_str.contains("COMMIT_EDITMSG") ||
                            path_str.contains("logs")
                        });

                        if !is_relevant {
                            return;
                        }

                        // Debounce: only report every 500ms per project
                        let now = std::time::Instant::now();
                        {
                            let mut last = last_event.lock().unwrap();
                            if let Some(last_time) = last.get(&project_id_clone) {
                                if now.duration_since(*last_time) < Duration::from_millis(500) {
                                    return;
                                }
                            }
                            last.insert(project_id_clone.clone(), now);
                        }

                        // Determine change type
                        let change_type = event.paths.iter()
                            .find_map(|p| {
                                let s = p.to_string_lossy();
                                if s.contains("refs") { Some("refs") }
                                else if s.contains("HEAD") { Some("head") }
                                else if s.contains("index") { Some("index") }
                                else if s.contains("COMMIT_EDITMSG") { Some("commit") }
                                else { Some("other") }
                            })
                            .unwrap_or("other")
                            .to_string();

                        log::info!("[GitWatcher] Git change detected: {} ({})", project_id_clone, change_type);

                        // Report the event. Unbounded send: this is a
                        // synchronous `notify` callback thread where a
                        // blocking send is not acceptable, and the payload is
                        // two short strings.
                        if let Err(e) = events.send(WatchEvent::GitStatusChanged(GitStatusChanged {
                            project_id: project_id_clone.clone(),
                            change_type,
                        })) {
                            log::error!("[GitWatcher] Failed to send event: {:?}", e);
                        }
                    }
                    Err(e) => {
                        log::error!("[GitWatcher] Watch error: {:?}", e);
                    }
                }
            },
            Config::default(),
        )
        .map_err(|e| format!("Failed to create git watcher: {}", e))?;

        // Watch the .git directory
        watcher
            .watch(&canonical_git_dir, RecursiveMode::Recursive)
            .map_err(|e| format!("Failed to watch .git directory: {}", e))?;

        // Store watcher
        {
            let mut watchers = self.watchers.lock().map_err(|e| e.to_string())?;
            watchers.insert(project_id.clone(), WatcherHandle { _watcher: watcher });
        }

        log::info!("[GitWatcher] Successfully started watching: {:?}", canonical_git_dir);
        Ok(())
    }

    /// Stop watching a project's .git directory
    pub fn stop_watching(&self, project_id: &str) -> Result<(), String> {
        let mut watchers = self.watchers.lock().map_err(|e| e.to_string())?;
        if watchers.remove(project_id).is_some() {
            log::info!("[GitWatcher] Stopped watching project: {}", project_id);
        }
        Ok(())
    }

    /// Check if a project's git is being watched
    pub fn is_watching(&self, project_id: &str) -> bool {
        self.watchers
            .lock()
            .ok()
            .map(|w| w.contains_key(project_id))
            .unwrap_or(false)
    }
}

impl Default for GitWatcher {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::watch_event_channel;

    #[test]
    fn importable_detection_ignores_unknown_extensions() {
        assert!(is_importable_file(Path::new("a.xliff")));
        assert!(is_importable_file(Path::new("a.tmx")));
        assert!(!is_importable_file(Path::new("a.wobble")));
    }

    #[test]
    fn start_watching_reports_no_git_repo() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, _rx) = watch_event_channel();

        let watcher = GitWatcher::new();
        let err = watcher
            .start_watching(tx, "p".to_string(), dir.path().to_path_buf())
            .unwrap_err();
        assert_eq!(err, "Not a git repository");
        assert!(!watcher.is_watching("p"));
    }

    #[test]
    fn project_watcher_tracks_watched_projects() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, _rx) = watch_event_channel();

        let watcher = ProjectWatcher::new();
        assert!(!watcher.is_watching("p"));

        watcher
            .start_watching(tx, "p".to_string(), dir.path().to_path_buf())
            .unwrap();
        assert!(watcher.is_watching("p"));

        watcher.stop_watching("p").unwrap();
        assert!(!watcher.is_watching("p"));
    }
}
