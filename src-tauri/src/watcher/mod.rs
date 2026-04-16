//! File system watcher for detecting new files in project directories
//!
//! Watches project folders and emits events when new importable files are detected.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter};

use crate::models::FileFormat;

/// Event emitted when new files are detected
#[derive(Debug, Clone, serde::Serialize)]
pub struct NewFilesDetected {
    /// Project ID being watched
    pub project_id: String,
    /// List of new file paths detected
    pub files: Vec<DetectedFile>,
}

/// Information about a detected file
#[derive(Debug, Clone, serde::Serialize)]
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
    pub fn start_watching(
        &self,
        app_handle: AppHandle,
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

                                // Get file info and emit event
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

                                    log::info!("[Watcher] Emitting event for: {}", detected.filename);
                                    match app_handle.emit(
                                        "new-files-detected",
                                        NewFilesDetected {
                                            project_id: project_id_clone.clone(),
                                            files: vec![detected],
                                        },
                                    ) {
                                        Ok(_) => log::info!("[Watcher] Event emitted successfully"),
                                        Err(e) => log::error!("[Watcher] Failed to emit event: {:?}", e),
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
