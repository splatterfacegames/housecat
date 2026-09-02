//! File import/export commands

use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{Emitter, State, Window};
use uuid::Uuid;

use crate::db::{ProjectRepository, SegmentRepository};
use crate::git::GitRepo;
use crate::models::{FileFormat, FileStats, ProjectFile, Segment};
use crate::parser::{
    detect_format, AndroidXmlParser, BilingualParser, DocxParser, JsonI18nParser, LuaTableParser,
    MarkdownParser, ParsedFile, PoParser, PropertiesParser, ResxParser, SdlXliffParser, SrtParser,
    TmParser, TmxParser, VttParser, XliffParser, XlsxParser, YamlParser,
};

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
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    // Get project to determine relative path
    let project_repo = ProjectRepository::new(&state.db);
    let project = project_repo
        .get_project(&project_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Project not found")?;

    // Files live inside the project directory so exports, checkpoints and git
    // never touch the assets the translator imported from.
    let project_path = PathBuf::from(&project.path);
    let canonical_file = path.canonicalize().unwrap_or_else(|_| path.clone());
    let canonical_project = project_path
        .canonicalize()
        .unwrap_or_else(|_| project_path.clone());

    let stored_path = match canonical_file.strip_prefix(&canonical_project) {
        Ok(rel) => rel.to_path_buf(),
        Err(_) => {
            std::fs::create_dir_all(&project_path)
                .map_err(|_| "Failed to create project directory".to_string())?;
            let destination = project_path.join(&filename);
            std::fs::copy(&canonical_file, &destination)
                .map_err(|_| "Failed to copy imported file into project".to_string())?;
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
            translated_segments: parsed
                .segments
                .iter()
                .filter(|s| !s.target.is_empty())
                .count() as u32,
            total_words: 0, // Calculate later
            translated_words: 0,
        },
        metadata: parsed.metadata.properties.clone(),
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
    project_repo
        .add_file(&project_file)
        .map_err(|e| e.to_string())?;

    // Create segments
    let segments: Vec<Segment> = parsed
        .segments
        .iter()
        .enumerate()
        .map(|(i, s)| parsed_segment_to_model(project_file.id, project_uuid, i as u32, s))
        .collect();

    // Save segments
    segment_repo
        .bulk_insert_segments(&segments)
        .map_err(|e| e.to_string())?;

    // Stage the file in git so it's no longer shown as untracked
    // Get project to find its path
    if let Some(project) = project_repo.get_project(&project_uuid).ok().flatten() {
        if let Ok(repo) = GitRepo::open(&PathBuf::from(&project.path)) {
            // Stage the project's copy of the imported file
            let staged_path = PathBuf::from(&project.path).join(&project_file.relative_path);
            if repo.stage_file(&staged_path).is_err() {
                // Log but don't fail - staging is nice-to-have
                log::warn!("file_stage_failed");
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
        FileFormat::Xliff | FileFormat::Xliff2 => XliffParser::new()
            .parse_file(path)
            .map_err(|e| e.to_string()),
        FileFormat::SdlXliff => SdlXliffParser::new()
            .parse_file(path)
            .map_err(|e| e.to_string()),
        FileFormat::Docx => DocxParser::new()
            .parse_file(path)
            .map_err(|e| e.to_string()),
        FileFormat::Json => JsonI18nParser::new()
            .parse_file(path)
            .map_err(|e| e.to_string()),
        FileFormat::Srt => SrtParser::new().parse_file(path).map_err(|e| e.to_string()),
        FileFormat::Vtt => VttParser::new().parse_file(path).map_err(|e| e.to_string()),
        FileFormat::Markdown => MarkdownParser::new()
            .parse_file(path)
            .map_err(|e| e.to_string()),
        FileFormat::Yaml => YamlParser::new()
            .parse_file(path)
            .map_err(|e| e.to_string()),
        FileFormat::AndroidXml => AndroidXmlParser::new()
            .parse_file(path)
            .map_err(|e| e.to_string()),
        FileFormat::Po => PoParser::new().parse_file(path).map_err(|e| e.to_string()),
        FileFormat::Resx => ResxParser::new()
            .parse_file(path)
            .map_err(|e| e.to_string()),
        FileFormat::Properties => PropertiesParser::new()
            .parse_file(path)
            .map_err(|e| e.to_string()),
        FileFormat::Lua => LuaTableParser::new()
            .parse_file(path)
            .map_err(|e| e.to_string()),
        FileFormat::Xlsx => XlsxParser::new()
            .parse_file(path)
            .map_err(|e| e.to_string()),
        FileFormat::Xml => {
            // Check if it's an Android XML by path heuristics
            if crate::models::FileFormat::from_path(path) == FileFormat::AndroidXml {
                AndroidXmlParser::new()
                    .parse_file(path)
                    .map_err(|e| e.to_string())
            } else {
                Err(
                    "Generic XML format not supported. Use XLIFF or Android strings.xml"
                        .to_string(),
                )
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
    // Get file info
    let project_repo = ProjectRepository::new(&state.db);
    let file_info = project_repo
        .get_file(&file_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("File not found")?;

    // Get project to find absolute path
    let project = project_repo
        .get_project(&file_info.project_id)
        .map_err(|e| e.to_string())?
        .ok_or("Project not found")?;

    // Construct absolute path - join handles both relative and absolute paths
    // If relative_path is absolute, join returns it as-is
    let project_path = PathBuf::from(&project.path);
    let file_path = project_path.join(&file_info.relative_path);
    if !file_path.exists() {
        return Err("Imported file is unavailable".to_string());
    }

    // Parse file
    let parsed = parse_file_by_format(&file_path, file_info.format)?;

    // Delete existing segments for this file
    let segment_repo = SegmentRepository::new(&state.db);
    segment_repo
        .delete_segments_by_file(&file_uuid)
        .map_err(|e| e.to_string())?;

    // Create new segments
    let segments: Vec<Segment> = parsed
        .segments
        .iter()
        .enumerate()
        .map(|(i, s)| parsed_segment_to_model(file_uuid, file_info.project_id, i as u32, s))
        .collect();

    // Save segments
    segment_repo
        .bulk_insert_segments(&segments)
        .map_err(|e| e.to_string())?;
    project_repo
        .update_file_metadata(&file_uuid, &parsed.metadata.properties)
        .map_err(|e| e.to_string())?;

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
    let segments = segment_repo
        .list_segments_by_file(&file_uuid)
        .map_err(|e| e.to_string())?;

    // Get file info
    let project_repo = ProjectRepository::new(&state.db);
    let file_info = project_repo
        .get_file(&file_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("File not found")?;

    // Convert to ParsedFile
    let mut parsed = parsed_file_from_database(&file_info, &segments);
    // Formats that rewrite strings in place need the imported file as a template,
    // so untranslated lines and non-translatable fields survive the export.
    if format_needs_source_template(&format) {
        let project = project_repo
            .get_project(&file_info.project_id)
            .map_err(|e| e.to_string())?
            .ok_or("Project not found")?;
        let key = if format == "lua" {
            crate::parser::lua_table::TEMPLATE_KEY
        } else {
            crate::parser::SOURCE_TEMPLATE_KEY
        };
        let (template, recovered) = export_template_for_file(&file_info, &project.path, &format)?;
        if let Some(recovered) = recovered {
            project_repo
                .update_file_metadata(&file_uuid, &recovered)
                .map_err(|e| e.to_string())?;
        }
        parsed
            .metadata
            .properties
            .insert(key.to_string(), template.clone());
        if format != "lua"
            && !parsed
                .metadata
                .properties
                .contains_key(crate::parser::SOURCE_NEWLINE_KEY)
        {
            parsed.metadata.properties.insert(
                crate::parser::SOURCE_NEWLINE_KEY.to_string(),
                if template.contains("\r\n") {
                    "crlf"
                } else {
                    "lf"
                }
                .to_string(),
            );
        }
    }

    write_parsed_file(&path, format.as_str(), &parsed)
}

/// Return the persisted import template. Legacy rows without one are
/// recovered from the project copy and returned as metadata for persistence.
fn export_template_for_file(
    file_info: &ProjectFile,
    project_path: &Path,
    format: &str,
) -> Result<(String, Option<std::collections::HashMap<String, String>>), String> {
    let key = if format == "lua" {
        crate::parser::lua_table::TEMPLATE_KEY
    } else {
        crate::parser::SOURCE_TEMPLATE_KEY
    };
    if let Some(template) = file_info
        .metadata
        .get(key)
        .filter(|template| !template.is_empty())
    {
        return Ok((template.clone(), None));
    }
    let source_path = project_path.join(&file_info.relative_path);
    let template = std::fs::read_to_string(&source_path)
        .map_err(|_| "Structured export requires the imported source template".to_string())?;
    if template.is_empty() {
        return Err("Structured export source template is empty".to_string());
    }
    let mut recovered = std::collections::HashMap::new();
    recovered.insert(key.to_string(), template.clone());
    if format != "lua" {
        recovered.insert(
            crate::parser::SOURCE_NEWLINE_KEY.to_string(),
            if template.contains("\r\n") {
                "crlf"
            } else {
                "lf"
            }
            .to_string(),
        );
    }
    Ok((template, Some(recovered)))
}

fn format_needs_source_template(format: &str) -> bool {
    matches!(
        format,
        "lua" | "srt" | "vtt" | "markdown" | "md" | "yaml" | "yml" | "po" | "pot" | "sdlxliff"
    )
}

fn parsed_segment_to_model(
    file_id: Uuid,
    project_id: Uuid,
    index: u32,
    parsed: &crate::parser::ParsedSegment,
) -> Segment {
    let mut segment = Segment::new(file_id, project_id, index, parsed.source.clone());
    segment.target = parsed.target.clone();
    if !parsed.target.is_empty() {
        segment.status = crate::models::SegmentStatus::Translated;
    }
    if let Some(state) = &parsed.state {
        segment.metadata.state_qualifier = Some(state.clone());
        segment
            .metadata
            .properties
            .insert("state".to_string(), state.clone());
    }
    if let Some(ctx) = &parsed.context {
        segment.metadata.resname = Some(ctx.clone());
    }
    segment.metadata.original_id = parsed.id.clone();
    segment.metadata.max_length = parsed.max_length;
    segment
        .metadata
        .properties
        .extend(parsed.properties.clone());
    segment.notes = parsed
        .notes
        .iter()
        .map(|note| crate::models::SegmentNote::new(note.clone(), crate::models::NoteType::Comment))
        .collect();
    segment
}

fn model_to_parsed_segment(segment: &Segment) -> crate::parser::ParsedSegment {
    let mut properties = segment.metadata.properties.clone();
    let explicit_state = properties.remove("state");
    let state = segment.metadata.state_qualifier.clone().or(explicit_state);
    crate::parser::ParsedSegment {
        id: segment.metadata.original_id.clone(),
        source: segment.source.clone(),
        target: segment.target.clone(),
        state,
        notes: segment.notes.iter().map(|n| n.content.clone()).collect(),
        context: segment.metadata.resname.clone(),
        max_length: segment.metadata.max_length,
        properties,
    }
}

fn parsed_file_from_database(file_info: &ProjectFile, segments: &[Segment]) -> ParsedFile {
    ParsedFile {
        segments: segments.iter().map(model_to_parsed_segment).collect(),
        source_lang: None,
        target_lang: None,
        format: file_info.format,
        metadata: crate::parser::FileMetadata {
            original_file: Some(file_info.filename.clone()),
            properties: file_info.metadata.clone(),
            ..Default::default()
        },
    }
}

/// Serialize a parsed file with the writer matching `format`
pub(crate) fn write_parsed_file(
    path: &Path,
    format: &str,
    parsed: &ParsedFile,
) -> Result<(), String> {
    match format {
        "xliff" => XliffParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "sdlxliff" => SdlXliffParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "json" => JsonI18nParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "srt" => SrtParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "vtt" => VttParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "markdown" | "md" => MarkdownParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "yaml" | "yml" => YamlParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "android_xml" | "androidxml" | "xml" => AndroidXmlParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "po" | "pot" => PoParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "resx" | "resw" => ResxParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "properties" => PropertiesParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "lua" => LuaTableParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
        "xlsx" => XlsxParser::new()
            .write_file(path, parsed)
            .map_err(|e| e.to_string()),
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
    let _ = window.emit(
        "tm-import-progress",
        TmImportProgress {
            processed: 0,
            total: 0,
            percentage: 0,
            message: "Parsing TMX file...".to_string(),
        },
    );

    let parsed = TmxParser::new()
        .parse_file(&path)
        .map_err(|e| e.to_string())?;
    let total = parsed.units.len();

    // Emit parsing complete
    let _ = window.emit(
        "tm-import-progress",
        TmImportProgress {
            processed: 0,
            total,
            percentage: 5,
            message: format!("Parsed {} translation units", total),
        },
    );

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
            let _ = window.emit(
                "tm-import-progress",
                TmImportProgress {
                    processed: i + 1,
                    total,
                    percentage,
                    message: format!("Converting {} of {} units...", i + 1, total),
                },
            );
        }
    }

    // Emit inserting started
    let _ = window.emit(
        "tm-import-progress",
        TmImportProgress {
            processed: total,
            total,
            percentage: 50,
            message: "Inserting into database...".to_string(),
        },
    );

    let repo = crate::db::TmRepository::new(&state.db);

    // Insert in batches with progress
    let mut inserted = 0;
    for chunk in all_tus.chunks(batch_size) {
        repo.bulk_insert_tus(chunk).map_err(|e| e.to_string())?;
        inserted += chunk.len();

        let percentage = (50.0 + (inserted as f64 / total as f64 * 50.0)) as u8; // 50-100%
        let _ = window.emit(
            "tm-import-progress",
            TmImportProgress {
                processed: inserted,
                total,
                percentage,
                message: format!("Inserted {} of {} units...", inserted, total),
            },
        );
    }

    // Emit complete
    let _ = window.emit(
        "tm-import-progress",
        TmImportProgress {
            processed: total,
            total,
            percentage: 100,
            message: format!("Import complete: {} units added", total),
        },
    );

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

    let _ = window.emit(
        "tm-import-progress",
        TmImportProgress {
            processed: 0,
            total: 0,
            percentage: 0,
            message: "Parsing file...".to_string(),
        },
    );

    let parsed = parse_file_by_format(&path, detect_format(&path))?;

    let source_lang = crate::models::LanguageCode::new_unchecked(
        parsed
            .source_lang
            .as_deref()
            .unwrap_or(tm.source_lang.as_str()),
    );
    let target_lang = crate::models::LanguageCode::new_unchecked(
        parsed
            .target_lang
            .as_deref()
            .unwrap_or(tm.target_lang.as_str()),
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

        let _ = window.emit(
            "tm-import-progress",
            TmImportProgress {
                processed: inserted,
                total,
                percentage: ((inserted as f64 / total as f64) * 100.0) as u8,
                message: format!("Inserted {} of {} units...", inserted, total),
            },
        );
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
    let tm = repo
        .get_tm(&tm_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("TM not found")?;

    // Get all TUs (simplified - would need pagination for large TMs)
    let tus = repo
        .get_tus_for_fuzzy(
            &[tm_uuid],
            tm.source_lang.as_str(),
            tm.target_lang.as_str(),
            0,
            100000,
        )
        .map_err(|e| e.to_string())?;

    let parsed_tm = crate::parser::ParsedTm {
        units: tus
            .iter()
            .map(|tu| crate::parser::ParsedTu {
                source: tu.source.clone(),
                target: tu.target.clone(),
                source_lang: tu.source_lang.to_string(),
                target_lang: tu.target_lang.to_string(),
                creation_date: Some(tu.created_at.to_rfc3339()),
                created_by: tu.created_by.clone(),
                change_date: Some(tu.modified_at.to_rfc3339()),
                properties: std::collections::HashMap::new(),
            })
            .collect(),
        source_lang: Some(tm.source_lang.to_string()),
        target_lang: Some(tm.target_lang.to_string()),
        metadata: crate::parser::TmMetadata {
            creation_tool: Some("HouseCat".to_string()),
            src_lang: Some(tm.source_lang.to_string()),
            ..Default::default()
        },
    };

    TmxParser::new()
        .write_file(&path, &parsed_tm)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_command_preserves_lua_unsupported_shape_message() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text_credits.lua");
        std::fs::write(
            &path,
            "local t = {}\nt.credits = { { \"Ada\", \"Writer\" } }\nreturn t\n",
        )
        .unwrap();
        let error = parse_file_by_format(&path, FileFormat::Lua).unwrap_err();
        assert!(error.contains("unsupported"), "{error}");
    }

    #[test]
    fn parsed_segment_database_projection_is_lossless_for_structured_fields() {
        let mut properties = std::collections::HashMap::new();
        properties.insert("msgid_plural".into(), "Many".into());
        properties.insert("flags".into(), "fuzzy".into());
        let parsed = crate::parser::ParsedSegment {
            id: Some("entry-1".into()),
            source: "One".into(),
            target: "Une".into(),
            state: Some("translated".into()),
            notes: vec!["translator note".into()],
            context: Some("menu".into()),
            max_length: Some(42),
            properties,
        };
        let model = parsed_segment_to_model(Uuid::nil(), Uuid::nil(), 0, &parsed);
        let roundtrip = model_to_parsed_segment(&model);
        assert_eq!(roundtrip.id, parsed.id);
        assert_eq!(roundtrip.state, parsed.state);
        assert_eq!(roundtrip.notes, parsed.notes);
        assert_eq!(roundtrip.properties, parsed.properties);
        assert_eq!(roundtrip.context, parsed.context);
        assert_eq!(roundtrip.max_length, parsed.max_length);
    }

    #[test]
    fn command_database_roundtrip_reconstructs_legacy_srt_template() {
        let dir = tempfile::tempdir().unwrap();
        let source_path = dir.path().join("captions.srt");
        let source = "007\r\n00:00:01,000 --> 00:00:02,000\r\nHello\r\n\r\n";
        std::fs::write(&source_path, source).unwrap();
        let parsed = parse_file_by_format(&source_path, FileFormat::Srt).unwrap();
        let db = crate::db::Database::in_memory().unwrap();
        let project = crate::models::Project::new(
            "roundtrip".into(),
            crate::models::LanguageCode::new_unchecked("en"),
            crate::models::LanguageCode::new_unchecked("ja"),
            dir.path().to_path_buf(),
        );
        let project_repo = ProjectRepository::new(&db);
        project_repo.create_project(&project).unwrap();
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id: project.id,
            filename: "captions.srt".into(),
            format: FileFormat::Srt,
            relative_path: "captions.srt".into(),
            imported_at: chrono::Utc::now(),
            modified_at: chrono::Utc::now(),
            stats: FileStats {
                total_segments: 1,
                translated_segments: 0,
                total_words: 0,
                translated_words: 0,
            },
            metadata: std::collections::HashMap::new(),
        };
        project_repo.add_file(&file).unwrap();
        let segment_repo = SegmentRepository::new(&db);
        let mut model = parsed_segment_to_model(file.id, project.id, 0, &parsed.segments[0]);
        model.target = "Bonjour".into();
        segment_repo.bulk_insert_segments(&[model]).unwrap();
        let loaded_file = project_repo.get_file(&file.id).unwrap().unwrap();
        let loaded_segments = segment_repo.list_segments_by_file(&file.id).unwrap();
        let mut export = parsed_file_from_database(&loaded_file, &loaded_segments);
        // This is the legacy-row recovery performed by export_file.
        export
            .metadata
            .properties
            .insert(crate::parser::SOURCE_TEMPLATE_KEY.into(), source.into());
        export
            .metadata
            .properties
            .insert(crate::parser::SOURCE_NEWLINE_KEY.into(), "crlf".into());
        let out = dir.path().join("out.srt");
        write_parsed_file(&out, "srt", &export).unwrap();
        assert_eq!(
            std::fs::read_to_string(out).unwrap(),
            "007\r\n00:00:01,000 --> 00:00:02,000\r\nBonjour\r\n\r\n"
        );
    }

    #[test]
    fn export_template_prefers_persisted_database_template_after_source_mutation() {
        let dir = tempfile::tempdir().unwrap();
        let source_path = dir.path().join("captions.srt");
        std::fs::write(&source_path, "mutated source\n").unwrap();
        let mut metadata = std::collections::HashMap::new();
        metadata.insert(
            crate::parser::SOURCE_TEMPLATE_KEY.to_string(),
            "persisted import\n".to_string(),
        );
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id: Uuid::new_v4(),
            filename: "captions.srt".into(),
            format: FileFormat::Srt,
            relative_path: "captions.srt".into(),
            imported_at: chrono::Utc::now(),
            modified_at: chrono::Utc::now(),
            stats: FileStats::default(),
            metadata,
        };
        let (template, recovered) = export_template_for_file(&file, dir.path(), "srt").unwrap();
        assert_eq!(template, "persisted import\n");
        assert!(recovered.is_none());
    }
}
