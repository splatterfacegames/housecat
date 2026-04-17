//! File import/export commands

use std::path::PathBuf;
use uuid::Uuid;
use tauri::{State, Window, Emitter};
use serde::{Serialize, Deserialize};

use crate::db::{ProjectRepository, SegmentRepository};
use crate::models::{FileFormat, ProjectFile, FileStats, Segment};
use crate::parser::{
    BilingualParser, TmParser, detect_format,
    XliffParser, SdlXliffParser, TmxParser, DocxParser, JsonI18nParser,
    SrtParser, VttParser, MarkdownParser, YamlParser, AndroidXmlParser,
    PoParser, ResxParser, PropertiesParser,
    ParsedFile,
};
use crate::git::GitRepo;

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
    let parsed = parse_file_by_format(&path, format)?;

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
    let segments: Vec<Segment> = parsed.segments.iter().enumerate().map(|(i, s)| {
        let mut segment = Segment::new(project_file.id, project_uuid, i as u32, s.source.clone());
        segment.target = s.target.clone();
        if !s.target.is_empty() {
            segment.status = crate::models::SegmentStatus::Translated;
        }
        if let Some(ref ctx) = s.context {
            segment.metadata.resname = Some(ctx.clone());
        }
        segment.metadata.original_id = s.id.clone();
        segment.metadata.max_length = s.max_length;
        segment
    }).collect();
    
    // Save segments
    let segment_repo = SegmentRepository::new(&state.db);
    segment_repo.bulk_insert_segments(&segments).map_err(|e| e.to_string())?;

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

fn parse_file_by_format(path: &PathBuf, format: FileFormat) -> Result<ParsedFile, String> {
    match format {
        FileFormat::Xliff | FileFormat::Xliff2 => {
            XliffParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::SdlXliff => {
            SdlXliffParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Docx => {
            DocxParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Json => {
            JsonI18nParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Srt => {
            SrtParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Vtt => {
            VttParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Markdown => {
            MarkdownParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Yaml => {
            YamlParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::AndroidXml => {
            AndroidXmlParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Po => {
            PoParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Resx => {
            ResxParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Properties => {
            PropertiesParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Xml => {
            // Check if it's an Android XML by path heuristics
            if crate::models::FileFormat::from_path(path) == FileFormat::AndroidXml {
                AndroidXmlParser::new().parse_file(path).map_err(|e| e.to_string())
            } else {
                Err(format!("Generic XML format not supported. Use XLIFF or Android strings.xml"))
            }
        }
        _ => Err(format!("Unsupported file format: {:?}", format)),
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
    let parsed = parse_file_by_format(&file_path, file_info.format)?;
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
    let segments: Vec<Segment> = parsed.segments.iter().enumerate().map(|(i, s)| {
        let mut segment = Segment::new(file_uuid, file_info.project_id, i as u32, s.source.clone());
        segment.target = s.target.clone();
        if !s.target.is_empty() {
            segment.status = crate::models::SegmentStatus::Translated;
        }
        if let Some(ref ctx) = s.context {
            segment.metadata.resname = Some(ctx.clone());
        }
        segment.metadata.original_id = s.id.clone();
        segment.metadata.max_length = s.max_length;
        segment
    }).collect();

    // Log first few created segments for debugging
    for (i, seg) in segments.iter().take(3).enumerate() {
        println!("[reimport] Created segment {}: original_id={:?}", i, seg.metadata.original_id);
    }

    // Save segments
    segment_repo.bulk_insert_segments(&segments).map_err(|e| e.to_string())?;
    println!("[reimport] Inserted {} new segments", segments.len());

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
        let parsed = match parse_file_by_format(&full_path, format) {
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
        let segments: Vec<Segment> = parsed.segments.iter().enumerate().map(|(i, s)| {
            let mut segment = Segment::new(new_file.id, project_id, i as u32, s.source.clone());
            segment.target = s.target.clone();
            if !s.target.is_empty() {
                segment.status = crate::models::SegmentStatus::Translated;
            }
            if let Some(ref ctx) = s.context {
                segment.metadata.resname = Some(ctx.clone());
            }
            segment.metadata.original_id = s.id.clone();
            segment.metadata.max_length = s.max_length;
            segment
        }).collect();

        if let Err(e) = segment_repo.bulk_insert_segments(&segments) {
            failed.push(BatchReimportError {
                file_id: new_file.id.to_string(),
                filename: filename.clone(),
                error: format!("Failed to insert segments: {}", e),
            });
            continue;
        }

        successful.push(ImportResult {
            file_id: new_file.id.to_string(),
            filename,
            segment_count: segments.len(),
            source_lang: parsed.source_lang,
            target_lang: parsed.target_lang,
        });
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
        segments: segments.iter().map(|s| crate::parser::ParsedSegment {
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
        metadata: crate::parser::FileMetadata {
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

        // Convert to ParsedFile
        let parsed = ParsedFile {
            segments: segments.iter().map(|s| crate::parser::ParsedSegment {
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
            metadata: crate::parser::FileMetadata {
                original_file: Some(file_info.filename.clone()),
                ..Default::default()
            },
        };

        // Get format string
        let format_str = format!("{:?}", file_info.format).to_lowercase();

        // Write file based on format
        let result = match format_str.as_str() {
            "xliff" | "xliff2" => XliffParser::new().write_file(&full_path, &parsed),
            "sdlxliff" => SdlXliffParser::new().write_file(&full_path, &parsed),
            "json" => JsonI18nParser::new().write_file(&full_path, &parsed),
            "srt" => SrtParser::new().write_file(&full_path, &parsed),
            "vtt" => VttParser::new().write_file(&full_path, &parsed),
            "markdown" => MarkdownParser::new().write_file(&full_path, &parsed),
            "yaml" => YamlParser::new().write_file(&full_path, &parsed),
            "xml" => AndroidXmlParser::new().write_file(&full_path, &parsed),
            "po" => PoParser::new().write_file(&full_path, &parsed),
            "resx" => ResxParser::new().write_file(&full_path, &parsed),
            "properties" => PropertiesParser::new().write_file(&full_path, &parsed),
            _ => {
                // Skip unsupported formats
                continue;
            }
        };

        if result.is_ok() {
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
    
    // Emit parsing started
    let _ = window.emit("tm-import-progress", TmImportProgress {
        processed: 0,
        total: 0,
        percentage: 0,
        message: "Parsing TMX file...".to_string(),
    });
    
    let parsed = TmxParser::new().parse_file(&path).map_err(|e| e.to_string())?;
    let total = parsed.units.len();
    
    // Emit parsing complete
    let _ = window.emit("tm-import-progress", TmImportProgress {
        processed: 0,
        total,
        percentage: 5,
        message: format!("Parsed {} translation units", total),
    });
    
    // Convert to internal format in batches with progress
    let batch_size = 500;
    let mut all_tus: Vec<crate::models::TranslationUnit> = Vec::with_capacity(total);
    
    for (i, tu) in parsed.units.iter().enumerate() {
        all_tus.push(crate::models::TranslationUnit::new(
            tm_uuid,
            crate::models::LanguageCode::new_unchecked(&tu.source_lang),
            crate::models::LanguageCode::new_unchecked(&tu.target_lang),
            tu.source.clone(),
            tu.target.clone(),
        ));
        
        // Emit progress every batch_size units
        if (i + 1) % batch_size == 0 || i + 1 == total {
            let percentage = ((i + 1) as f64 / total as f64 * 45.0 + 5.0) as u8; // 5-50%
            let _ = window.emit("tm-import-progress", TmImportProgress {
                processed: i + 1,
                total,
                percentage,
                message: format!("Converting {} of {} units...", i + 1, total),
            });
        }
    }
    
    // Emit inserting started
    let _ = window.emit("tm-import-progress", TmImportProgress {
        processed: total,
        total,
        percentage: 50,
        message: "Inserting into database...".to_string(),
    });
    
    let repo = crate::db::TmRepository::new(&state.db);
    
    // Insert in batches with progress
    let mut inserted = 0;
    for chunk in all_tus.chunks(batch_size) {
        repo.bulk_insert_tus(chunk).map_err(|e| e.to_string())?;
        inserted += chunk.len();
        
        let percentage = (50.0 + (inserted as f64 / total as f64 * 50.0)) as u8; // 50-100%
        let _ = window.emit("tm-import-progress", TmImportProgress {
            processed: inserted,
            total,
            percentage,
            message: format!("Inserted {} of {} units...", inserted, total),
        });
    }
    
    // Emit complete
    let _ = window.emit("tm-import-progress", TmImportProgress {
        processed: total,
        total,
        percentage: 100,
        message: format!("Import complete: {} units added", total),
    });
    
    Ok(total)
}

#[tauri::command]
pub async fn export_tmx(
    state: State<'_, AppState>,
    tm_id: String,
    output_path: String,
) -> Result<(), String> {
    let tm_uuid = Uuid::parse_str(&tm_id).map_err(|e| e.to_string())?;
    let path = PathBuf::from(&output_path);
    
    let repo = crate::db::TmRepository::new(&state.db);
    let tm = repo.get_tm(&tm_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("TM not found")?;
    
    // Get all TUs (simplified - would need pagination for large TMs)
    let tus = repo.get_tus_for_fuzzy(
        &[tm_uuid],
        tm.source_lang.as_str(),
        tm.target_lang.as_str(),
        0,
        100000,
    ).map_err(|e| e.to_string())?;
    
    let parsed_tm = crate::parser::ParsedTm {
        units: tus.iter().map(|tu| crate::parser::ParsedTu {
            source: tu.source.clone(),
            target: tu.target.clone(),
            source_lang: tu.source_lang.to_string(),
            target_lang: tu.target_lang.to_string(),
            creation_date: Some(tu.created_at.to_rfc3339()),
            created_by: tu.created_by.clone(),
            change_date: Some(tu.modified_at.to_rfc3339()),
            properties: std::collections::HashMap::new(),
        }).collect(),
        source_lang: Some(tm.source_lang.to_string()),
        target_lang: Some(tm.target_lang.to_string()),
        metadata: crate::parser::TmMetadata {
            creation_tool: Some("HouseCat".to_string()),
            src_lang: Some(tm.source_lang.to_string()),
            ..Default::default()
        },
    };
    
    TmxParser::new().write_file(&path, &parsed_tm).map_err(|e| e.to_string())
}
