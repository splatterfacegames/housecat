//! File import/export commands

use std::path::{Path, PathBuf};
use uuid::Uuid;
use tauri::{State, Window, Emitter};
use serde::Serialize;

use crate::db::{ProjectRepository, SegmentRepository};
use crate::models::{FileFormat, ProjectFile, FileStats, Segment};
use crate::parser::{
    BilingualParser, TmParser, detect_format,
    XliffParser, SdlXliffParser, TmxParser, DocxParser, JsonI18nParser,
    SrtParser, VttParser, MarkdownParser, YamlParser, AndroidXmlParser,
    PoParser, ResxParser, PropertiesParser, LuaTableParser, XlsxParser,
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

    // Files live inside the project directory so exports, checkpoints and git
    // never touch the assets the translator imported from.
    let project_path = PathBuf::from(&project.path);
    let canonical_file = path.canonicalize().unwrap_or_else(|_| path.clone());
    let canonical_project = project_path.canonicalize().unwrap_or_else(|_| project_path.clone());

    let stored_path = match canonical_file.strip_prefix(&canonical_project) {
        Ok(rel) => rel.to_path_buf(),
        Err(_) => {
            std::fs::create_dir_all(&project_path)
                .map_err(|e| format!("Failed to create project directory: {}", e))?;
            let destination = project_path.join(&filename);
            std::fs::copy(&canonical_file, &destination)
                .map_err(|e| format!("Failed to copy file into project: {}", e))?;
            PathBuf::from(&filename)
        }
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
    
    // Save project file, replacing any earlier import of the same path
    let project_repo = ProjectRepository::new(&state.db);
    let segment_repo = SegmentRepository::new(&state.db);
    for existing in project_repo
        .list_files(&project_uuid)
        .map_err(|e| e.to_string())?
        .iter()
        .filter(|f| f.relative_path == project_file.relative_path)
    {
        segment_repo
            .delete_segments_by_file(&existing.id)
            .map_err(|e| e.to_string())?;
        project_repo
            .delete_file(&existing.id)
            .map_err(|e| e.to_string())?;
    }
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
    segment_repo.bulk_insert_segments(&segments).map_err(|e| e.to_string())?;

    // Stage the file in git so it's no longer shown as untracked
    // Get project to find its path
    if let Some(project) = project_repo.get_project(&project_uuid).ok().flatten() {
        if let Ok(repo) = GitRepo::open(&PathBuf::from(&project.path)) {
            // Stage the project's copy of the imported file
            let staged_path = PathBuf::from(&project.path).join(&project_file.relative_path);
            if let Err(e) = repo.stage_file(&staged_path) {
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

pub(crate) fn parse_file_by_format(path: &Path, format: FileFormat) -> Result<ParsedFile, String> {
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
        FileFormat::Lua => {
            LuaTableParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Xlsx => {
            XlsxParser::new().parse_file(path).map_err(|e| e.to_string())
        }
        FileFormat::Xml => {
            // Check if it's an Android XML by path heuristics
            if crate::models::FileFormat::from_path(path) == FileFormat::AndroidXml {
                AndroidXmlParser::new().parse_file(path).map_err(|e| e.to_string())
            } else {
                Err("Generic XML format not supported. Use XLIFF or Android strings.xml".to_string())
            }
        }
        _ => Err(format!("Unsupported file format: {:?}", format)),
    }
}

#[derive(serde::Serialize)]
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

    Ok(ImportResult {
        file_id: file_uuid.to_string(),
        filename: file_info.filename,
        segment_count: segments.len(),
        source_lang: parsed.source_lang,
        target_lang: parsed.target_lang,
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
    let mut parsed = ParsedFile {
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

    // Formats that rewrite strings in place need the imported file as a template,
    // so untranslated lines and non-translatable fields survive the export.
    if matches!(format.as_str(), "lua") {
        if let Some(project) = project_repo
            .get_project(&file_info.project_id)
            .map_err(|e| e.to_string())?
        {
            let source_path = PathBuf::from(&project.path).join(&file_info.relative_path);
            if let Ok(template) = std::fs::read_to_string(&source_path) {
                parsed.metadata.properties.insert(
                    crate::parser::lua_table::TEMPLATE_KEY.to_string(),
                    template,
                );
            }
        }
    }

    write_parsed_file(&path, format.as_str(), &parsed)
}

/// Serialize a parsed file with the writer matching `format`
pub(crate) fn write_parsed_file(
    path: &Path,
    format: &str,
    parsed: &ParsedFile,
) -> Result<(), String> {
    match format {
        "xliff" => XliffParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "sdlxliff" => SdlXliffParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "json" => JsonI18nParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "srt" => SrtParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "vtt" => VttParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "markdown" | "md" => MarkdownParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "yaml" | "yml" => YamlParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "android_xml" | "androidxml" | "xml" => AndroidXmlParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "po" | "pot" => PoParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "resx" | "resw" => ResxParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "properties" => PropertiesParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "lua" => LuaTableParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        "xlsx" => XlsxParser::new().write_file(path, parsed).map_err(|e| e.to_string()),
        _ => Err(format!("Unsupported export format: {}", format)),
    }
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

/// Import any supported bilingual file (spreadsheet, XLIFF, PO, ...) into a TM.
///
/// Rows without a translation are skipped, so a partially translated
/// spreadsheet can be used to pre-translate a project.
#[tauri::command]
pub async fn import_bilingual_to_tm(
    state: State<'_, AppState>,
    window: Window,
    tm_id: String,
    file_path: String,
) -> Result<usize, String> {
    let tm_uuid = Uuid::parse_str(&tm_id).map_err(|e| e.to_string())?;
    let path = PathBuf::from(&file_path);

    let repo = crate::db::TmRepository::new(&state.db);
    let tm = repo
        .get_tm(&tm_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("TM not found")?;

    let _ = window.emit("tm-import-progress", TmImportProgress {
        processed: 0,
        total: 0,
        percentage: 0,
        message: "Parsing file...".to_string(),
    });

    let parsed = parse_file_by_format(&path, detect_format(&path))?;

    let source_lang = crate::models::LanguageCode::new_unchecked(
        parsed.source_lang.as_deref().unwrap_or(tm.source_lang.as_str()),
    );
    let target_lang = crate::models::LanguageCode::new_unchecked(
        parsed.target_lang.as_deref().unwrap_or(tm.target_lang.as_str()),
    );

    let tus: Vec<crate::models::TranslationUnit> = parsed
        .segments
        .iter()
        .filter(|s| !s.source.trim().is_empty() && !s.target.trim().is_empty())
        .map(|s| {
            crate::models::TranslationUnit::new(
                tm_uuid,
                source_lang.clone(),
                target_lang.clone(),
                s.source.clone(),
                s.target.clone(),
            )
        })
        .collect();

    let total = tus.len();
    if total == 0 {
        return Err("No translated rows found in file".to_string());
    }

    let mut inserted = 0;
    for chunk in tus.chunks(500) {
        repo.bulk_insert_tus(chunk).map_err(|e| e.to_string())?;
        inserted += chunk.len();

        let _ = window.emit("tm-import-progress", TmImportProgress {
            processed: inserted,
            total,
            percentage: ((inserted as f64 / total as f64) * 100.0) as u8,
            message: format!("Inserted {} of {} units...", inserted, total),
        });
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_command_preserves_lua_unsupported_shape_message() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text_credits.lua");
        std::fs::write(&path, "local t = {}\nt.credits = { { \"Ada\", \"Writer\" } }\nreturn t\n").unwrap();
        let error = parse_file_by_format(&path, FileFormat::Lua).unwrap_err();
        assert!(error.contains("unsupported"), "{error}");
    }
}
