//! File import/export commands

use std::path::PathBuf;
use uuid::Uuid;
use tauri::{State, Window, Emitter};
use serde::{Serialize, Deserialize};

use housecat_core::Database;
use housecat_core::db::{ProjectRepository, SegmentRepository};
use housecat_core::models::{ProjectFile, FileStats, Segment};
use housecat_core::parser::{
    BilingualParser, detect_format, parse_file_by_format,
    XliffParser, SdlXliffParser, JsonI18nParser,
    SrtParser, VttParser, MarkdownParser, YamlParser, AndroidXmlParser,
    PoParser, ResxParser, PropertiesParser,
    ParsedFile,
};
use housecat_core::git::GitRepo;
use housecat_core::services::{tmx_io, voice};

use super::AppState;

/// Progress event payload for TM import
#[derive(Clone, Serialize)]
pub struct TmImportProgress {
    /// Current number of units processed
    pub processed: usize,
    /// Total number of units to process
    pub total: usize,
    /// Percentage complete (0-100)
    pub percentage: u8,
    /// Status message
    pub message: String,
}

#[tauri::command]
pub async fn import_file(
    state: State<'_, AppState>,
    project_id: String,
    file_path: String,
) -> Result<ImportResult, String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let path = PathBuf::from(&file_path);

    // Detect format
    let format = detect_format(&path);

    // Parse file
    let parsed = parse_file_by_format(&path, format).map_err(|e| e.to_string())?;

    // Create project file entry
    let filename = path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    // Get project to determine relative path
    let project_repo = ProjectRepository::new(&state.db);
    let project = project_repo.get_project(&project_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Project not found")?;

    // Calculate relative path from project directory
    // If file is inside project dir, store relative path. Otherwise store absolute path.
    // PathBuf::join will correctly handle both - joining with absolute path returns that path.
    let project_path = PathBuf::from(&project.path);
    let canonical_file = path.canonicalize().unwrap_or_else(|_| path.clone());
    let canonical_project = project_path.canonicalize().unwrap_or_else(|_| project_path.clone());

    let stored_path = if let Ok(rel) = canonical_file.strip_prefix(&canonical_project) {
        // File is inside project directory - store relative path
        rel.to_path_buf()
    } else {
        // File is outside project directory - store absolute path
        canonical_file
    };

    let project_file = ProjectFile {
        id: Uuid::new_v4(),
        project_id: project_uuid,
        filename: filename.clone(),
        format,
        relative_path: stored_path,
        imported_at: chrono::Utc::now(),
        modified_at: chrono::Utc::now(),
        stats: FileStats {
            total_segments: parsed.segments.len() as u32,
            translated_segments: parsed.segments.iter().filter(|s| !s.target.is_empty()).count() as u32,
            total_words: 0, // Calculate later
            translated_words: 0,
        },
    };
    
    // Save project file
    let project_repo = ProjectRepository::new(&state.db);
    project_repo.add_file(&project_file).map_err(|e| e.to_string())?;
    
    // Create segments
    let segments = parsed_to_segments(&parsed, project_file.id, project_uuid);

    // Save segments
    let segment_repo = SegmentRepository::new(&state.db);
    segment_repo.bulk_insert_segments(&segments).map_err(|e| e.to_string())?;

    // Attribute whatever speaker tags the parser found. No-op for formats
    // without a speaker convention.
    resolve_imported_speakers(&state.db, &project_uuid, &segments);

    // Stage the file in git so it's no longer shown as untracked
    // Get project to find its path
    if let Some(project) = project_repo.get_project(&project_uuid).ok().flatten() {
        if let Ok(repo) = GitRepo::open(&PathBuf::from(&project.path)) {
            // Stage the imported file
            if let Err(e) = repo.stage_file(&path) {
                // Log but don't fail - staging is nice-to-have
                eprintln!("Warning: Failed to stage imported file in git: {}", e);
            }
        }
    }

    Ok(ImportResult {
        file_id: project_file.id.to_string(),
        filename,
        segment_count: segments.len(),
        source_lang: parsed.source_lang,
        target_lang: parsed.target_lang,
    })
}

/// Project a parsed file onto database segments.
///
/// Two things happen here that did not before:
///
/// - `ParsedSegment::speaker` becomes `segments.speaker_raw`, copied verbatim.
///   The raw tag is the evidence; normalization and alias resolution happen
///   afterwards, against the alias table, never here.
/// - `ParsedSegment::properties` becomes `metadata.properties`. Import used to
///   drop it on the floor, taking every format's write-back context with it —
///   VTT timecodes, CSV columns, PO comments — which is why speaker-bearing
///   formats could not round-trip.
///
/// A file whose parser found no speaker leaves `speaker_raw` `None` on every
/// segment, and a parser that recorded no properties leaves the map empty, so
/// this is a no-op for every format that has no speaker convention.
fn parsed_to_segments(parsed: &ParsedFile, file_id: Uuid, project_id: Uuid) -> Vec<Segment> {
    parsed
        .segments
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut segment = Segment::new(file_id, project_id, i as u32, s.source.clone());
            segment.target = s.target.clone();
            if !s.target.is_empty() {
                segment.status = housecat_core::models::SegmentStatus::Translated;
            }
            if let Some(ref ctx) = s.context {
                segment.metadata.resname = Some(ctx.clone());
            }
            segment.metadata.original_id = s.id.clone();
            segment.metadata.max_length = s.max_length;
            segment.metadata.properties = s.properties.clone();
            segment.speaker_raw = s.speaker.clone();
            segment
        })
        .collect()
}

/// Resolve the raw speaker tags an import just wrote, through the alias table.
///
/// **Skipped entirely when nothing carried a tag**, so a file with no speaker
/// information imports exactly as it did before speaker capture existed: not one
/// extra query is issued.
///
/// A tag no alias matches is left unresolved and surfaces in the unattributed
/// work queue. **Characters are never auto-created from tags** — that is
/// [`voice::resolve_speakers`]'s guarantee, and this call site adds nothing to
/// it. Failure is reported but not fatal: the raw tags are already durable, and
/// re-running resolution later fixes everything a failed pass missed.
fn resolve_imported_speakers(db: &Database, project_id: &Uuid, segments: &[Segment]) {
    if !segments.iter().any(|s| s.speaker_raw.is_some()) {
        return;
    }

    if let Err(e) = voice::resolve_speakers(db, project_id) {
        log::warn!("Speaker alias resolution failed after import: {}", e);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub file_id: String,
    pub filename: String,
    pub segment_count: usize,
    pub source_lang: Option<String>,
    pub target_lang: Option<String>,
}

/// Reimport a file, refreshing all segments from disk
#[tauri::command]
pub async fn reimport_file(
    state: State<'_, AppState>,
    file_id: String,
) -> Result<ImportResult, String> {
    let file_uuid = Uuid::parse_str(&file_id).map_err(|e| e.to_string())?;
    println!("[reimport] Starting reimport for file: {}", file_id);

    // Get file info
    let project_repo = ProjectRepository::new(&state.db);
    let file_info = project_repo.get_file(&file_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("File not found")?;
    println!("[reimport] File info: {} (format: {:?})", file_info.filename, file_info.format);
    println!("[reimport] Stored relative_path: {:?}", file_info.relative_path);

    // Get project to find absolute path
    let project = project_repo.get_project(&file_info.project_id)
        .map_err(|e| e.to_string())?
        .ok_or("Project not found")?;
    println!("[reimport] Project path: {:?}", project.path);

    // Construct absolute path - join handles both relative and absolute paths
    // If relative_path is absolute, join returns it as-is
    let project_path = PathBuf::from(&project.path);
    let file_path = project_path.join(&file_info.relative_path);
    println!("[reimport] Resolved file path: {:?}", file_path);

    if !file_path.exists() {
        return Err(format!("File not found at: {:?}. The file may have been moved or the stored path is incorrect.", file_path));
    }

    // Parse file
    println!("[reimport] Parsing file...");
    let parsed = parse_file_by_format(&file_path, file_info.format).map_err(|e| e.to_string())?;
    println!("[reimport] Parsed {} segments", parsed.segments.len());

    // Log first few segment IDs for debugging
    for (i, seg) in parsed.segments.iter().take(3).enumerate() {
        println!("[reimport] Segment {}: id={:?}, source={:.30}...", i, seg.id, seg.source);
    }

    // Delete existing segments for this file
    let segment_repo = SegmentRepository::new(&state.db);
    let deleted_count = segment_repo.delete_segments_by_file(&file_uuid)
        .map_err(|e| e.to_string())?;
    println!("[reimport] Deleted {} existing segments", deleted_count);

    // Create new segments
    let segments = parsed_to_segments(&parsed, file_uuid, file_info.project_id);

    // Log first few created segments for debugging
    for (i, seg) in segments.iter().take(3).enumerate() {
        println!("[reimport] Created segment {}: original_id={:?}", i, seg.metadata.original_id);
    }

    // Save segments
    segment_repo.bulk_insert_segments(&segments).map_err(|e| e.to_string())?;
    println!("[reimport] Inserted {} new segments", segments.len());

    // Re-attribute: reimport rebuilt the rows, so the speaker ids went with the
    // old ones. Raw tags survived in the file, so alias resolution restores them.
    resolve_imported_speakers(&state.db, &file_info.project_id, &segments);

    // Update file stats and modified_at timestamp
    let translated_count = segments.iter().filter(|s| !s.target.is_empty()).count() as u32;
    let mut updated_file = file_info.clone();
    updated_file.stats = FileStats {
        total_segments: segments.len() as u32,
        translated_segments: translated_count,
        total_words: 0, // TODO: Calculate word count
        translated_words: 0,
    };
    updated_file.modified_at = chrono::Utc::now();
    project_repo.update_file(&updated_file).map_err(|e| e.to_string())?;
    println!("[reimport] Updated file stats: {} total, {} translated", segments.len(), translated_count);

    Ok(ImportResult {
        file_id: file_uuid.to_string(),
        filename: updated_file.filename,
        segment_count: segments.len(),
        source_lang: parsed.source_lang,
        target_lang: parsed.target_lang,
    })
}

/// Result of batch reimport operation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchReimportResult {
    pub successful: Vec<ImportResult>,
    pub failed: Vec<BatchReimportError>,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchReimportError {
    pub file_id: String,
    pub filename: String,
    pub error: String,
}

/// Reimport multiple files at once - deletes all existing entries (including duplicates) and re-imports fresh
#[tauri::command]
pub async fn batch_reimport_files(
    state: State<'_, AppState>,
    file_ids: Vec<String>,
) -> Result<BatchReimportResult, String> {
    use std::collections::HashMap;

    let mut successful = Vec::new();
    let mut failed = Vec::new();
    let mut projects_with_speakers: std::collections::HashSet<Uuid> = std::collections::HashSet::new();

    // Step 1: Collect unique file paths and their info, detecting duplicates
    let project_repo = ProjectRepository::new(&state.db);
    let segment_repo = SegmentRepository::new(&state.db);

    // Map from relative_path -> (project_id, all file_ids with this path)
    let mut path_to_files: HashMap<PathBuf, (Uuid, Vec<Uuid>)> = HashMap::new();
    let mut project_path: Option<PathBuf> = None;

    for file_id in &file_ids {
        let file_uuid = match Uuid::parse_str(file_id) {
            Ok(uuid) => uuid,
            Err(_) => continue,
        };

        let file_info = match project_repo.get_file(&file_uuid) {
            Ok(Some(info)) => info,
            _ => continue,
        };

        // Get project path (should be same for all files)
        if project_path.is_none() {
            if let Ok(Some(project)) = project_repo.get_project(&file_info.project_id) {
                project_path = Some(PathBuf::from(&project.path));
            }
        }

        let rel_path = file_info.relative_path.clone();
        path_to_files
            .entry(rel_path)
            .or_insert_with(|| (file_info.project_id, Vec::new()))
            .1
            .push(file_uuid);
    }

    let project_path = match project_path {
        Some(p) => p,
        None => return Err("No valid files found".to_string()),
    };

    let unique_file_count = path_to_files.len();

    // Step 2: For each unique path, delete ALL file entries and re-import fresh
    for (rel_path, (project_id, file_uuids)) in path_to_files {
        let full_path = project_path.join(&rel_path);
        let filename = rel_path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();

        // Delete segments and file entries for ALL duplicates
        for file_uuid in &file_uuids {
            let _ = segment_repo.delete_segments_by_file(file_uuid);
            let _ = project_repo.delete_file(file_uuid);
        }

        // Check if file exists on disk
        if !full_path.exists() {
            failed.push(BatchReimportError {
                file_id: file_uuids.first().map(|u| u.to_string()).unwrap_or_default(),
                filename: filename.clone(),
                error: format!("File not found at: {:?}", full_path),
            });
            continue;
        }

        // Detect format and parse
        let format = detect_format(&full_path);
        let parsed = match parse_file_by_format(&full_path, format).map_err(|e| e.to_string()) {
            Ok(p) => p,
            Err(e) => {
                failed.push(BatchReimportError {
                    file_id: "".to_string(),
                    filename: filename.clone(),
                    error: e.to_string(),
                });
                continue;
            }
        };

        // Create new file entry
        let new_file = ProjectFile {
            id: Uuid::new_v4(),
            project_id,
            filename: filename.clone(),
            format,
            relative_path: rel_path.clone(),
            imported_at: chrono::Utc::now(),
            modified_at: chrono::Utc::now(),
            stats: FileStats {
                total_segments: parsed.segments.len() as u32,
                translated_segments: parsed.segments.iter().filter(|s| !s.target.is_empty()).count() as u32,
                total_words: 0,
                translated_words: 0,
            },
        };

        if let Err(e) = project_repo.add_file(&new_file) {
            failed.push(BatchReimportError {
                file_id: "".to_string(),
                filename: filename.clone(),
                error: format!("Failed to create file entry: {}", e),
            });
            continue;
        }

        // Create segments
        let segments = parsed_to_segments(&parsed, new_file.id, project_id);

        if let Err(e) = segment_repo.bulk_insert_segments(&segments) {
            failed.push(BatchReimportError {
                file_id: new_file.id.to_string(),
                filename: filename.clone(),
                error: format!("Failed to insert segments: {}", e),
            });
            continue;
        }

        // Resolution is project-wide, so it is deferred to one pass after the
        // loop rather than run per file: a batch of N files would otherwise scan
        // the project N times to reach the same end state.
        if segments.iter().any(|s| s.speaker_raw.is_some()) {
            projects_with_speakers.insert(project_id);
        }

        successful.push(ImportResult {
            file_id: new_file.id.to_string(),
            filename,
            segment_count: segments.len(),
            source_lang: parsed.source_lang,
            target_lang: parsed.target_lang,
        });
    }

    // Re-attribute once per project that actually saw a speaker tag. A batch
    // containing no speaker-bearing file issues no query at all.
    for project_id in projects_with_speakers {
        if let Err(e) = voice::resolve_speakers(&state.db, &project_id) {
            log::warn!("Speaker alias resolution failed after batch reimport: {}", e);
        }
    }

    Ok(BatchReimportResult {
        successful,
        failed,
        total: unique_file_count,
    })
}

#[tauri::command]
pub async fn export_file(
    state: State<'_, AppState>,
    file_id: String,
    output_path: String,
    format: String,
) -> Result<(), String> {
    let file_uuid = Uuid::parse_str(&file_id).map_err(|e| e.to_string())?;
    let path = PathBuf::from(&output_path);
    
    // Get segments
    let segment_repo = SegmentRepository::new(&state.db);
    let segments = segment_repo.list_segments_by_file(&file_uuid).map_err(|e| e.to_string())?;
    
    // Get file info
    let project_repo = ProjectRepository::new(&state.db);
    let file_info = project_repo.get_file(&file_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("File not found")?;
    
    // Convert to ParsedFile
    let parsed = ParsedFile {
        segments: segments.iter().map(|s| housecat_core::parser::ParsedSegment {
            speaker: None,
            id: s.metadata.original_id.clone(),
            source: s.source.clone(),
            target: s.target.clone(),
            state: None,
            notes: Vec::new(),
            context: s.metadata.resname.clone(),
            max_length: s.metadata.max_length,
            properties: std::collections::HashMap::new(),
        }).collect(),
        source_lang: None,
        target_lang: None,
        format: file_info.format,
        metadata: housecat_core::parser::FileMetadata {
            original_file: Some(file_info.filename),
            ..Default::default()
        },
    };
    
    // Write file
    match format.as_str() {
        "xliff" => XliffParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "sdlxliff" => SdlXliffParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "json" => JsonI18nParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "srt" => SrtParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "vtt" => VttParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "markdown" | "md" => MarkdownParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "yaml" | "yml" => YamlParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "android_xml" | "androidxml" | "xml" => AndroidXmlParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "po" | "pot" => PoParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "resx" | "resw" => ResxParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "properties" => PropertiesParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        _ => Err(format!("Unsupported export format: {}", format)),
    }
}

/// Save all project files back to disk
#[tauri::command]
pub async fn save_project_files(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<usize, String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;

    // Get project
    let project_repo = ProjectRepository::new(&state.db);
    let project = project_repo.get_project(&project_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Project not found")?;

    // Get all files in project
    let files = project_repo.list_files(&project_uuid)
        .map_err(|e| e.to_string())?;

    let segment_repo = SegmentRepository::new(&state.db);
    let mut saved_count = 0;

    for file_info in files {
        // Get segments for this file
        let segments = segment_repo.list_segments_by_file(&file_info.id)
            .map_err(|e| e.to_string())?;

        // Build full path
        let full_path = project.path.join(&file_info.relative_path);

        // Convert to ParsedFile and write using the parser for its format
        let parsed = housecat_core::parser::segments_to_parsed_file(
            &segments, file_info.format, &file_info.filename,
        );

        if housecat_core::parser::write_file_by_format(&full_path, &parsed).is_ok() {
            saved_count += 1;
        }
    }

    Ok(saved_count)
}

#[tauri::command]
pub async fn import_tmx(
    state: State<'_, AppState>,
    window: Window,
    tm_id: String,
    file_path: String,
) -> Result<usize, String> {
    let tm_uuid = Uuid::parse_str(&tm_id).map_err(|e| e.to_string())?;
    let path = PathBuf::from(&file_path);

    // The service does the work and hands us progress; forwarding it to the
    // webview is the only part that belongs to the shell.
    let emit = |p: tmx_io::ImportProgress| {
        let _ = window.emit("tm-import-progress", TmImportProgress {
            processed: p.processed,
            total: p.total,
            percentage: p.percentage,
            message: p.message,
        });
    };

    tmx_io::import_tmx(&state.db, tm_uuid, &path, Some(&emit))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn export_tmx(
    state: State<'_, AppState>,
    tm_id: String,
    output_path: String,
) -> Result<(), String> {
    let tm_uuid = Uuid::parse_str(&tm_id).map_err(|e| e.to_string())?;
    let path = PathBuf::from(&output_path);

    tmx_io::export_tmx(&state.db, tm_uuid, &path).map_err(|e| e.to_string())
}
