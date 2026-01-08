//! File import/export commands

use std::path::PathBuf;
use uuid::Uuid;
use tauri::State;

use crate::db::{ProjectRepository, SegmentRepository};
use crate::models::{FileFormat, ProjectFile, FileStats, Segment};
use crate::parser::{
    BilingualParser, TmParser, detect_format,
    XliffParser, TmxParser, DocxParser, JsonI18nParser, SrtParser, AndroidXmlParser,
    ParsedFile,
};

use super::AppState;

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
    
    let project_file = ProjectFile {
        id: Uuid::new_v4(),
        project_id: project_uuid,
        filename: filename.clone(),
        format,
        relative_path: PathBuf::from(&filename),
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
        FileFormat::Xliff | FileFormat::Xliff2 | FileFormat::SdlXliff => {
            XliffParser::new().parse_file(path).map_err(|e| e.to_string())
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
        FileFormat::AndroidXml => {
            AndroidXmlParser::new().parse_file(path).map_err(|e| e.to_string())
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

#[derive(serde::Serialize)]
pub struct ImportResult {
    pub file_id: String,
    pub filename: String,
    pub segment_count: usize,
    pub source_lang: Option<String>,
    pub target_lang: Option<String>,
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
        "json" => JsonI18nParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "srt" => SrtParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        "android_xml" | "androidxml" | "xml" => AndroidXmlParser::new().write_file(&path, &parsed).map_err(|e| e.to_string()),
        _ => Err(format!("Unsupported export format: {}", format)),
    }
}

#[tauri::command]
pub async fn import_tmx(
    state: State<'_, AppState>,
    tm_id: String,
    file_path: String,
) -> Result<usize, String> {
    let tm_uuid = Uuid::parse_str(&tm_id).map_err(|e| e.to_string())?;
    let path = PathBuf::from(&file_path);
    
    let parsed = TmxParser::new().parse_file(&path).map_err(|e| e.to_string())?;
    
    let tus: Vec<crate::models::TranslationUnit> = parsed.units.iter().map(|tu| {
        crate::models::TranslationUnit::new(
            tm_uuid,
            crate::models::LanguageCode::new_unchecked(&tu.source_lang),
            crate::models::LanguageCode::new_unchecked(&tu.target_lang),
            tu.source.clone(),
            tu.target.clone(),
        )
    }).collect();
    
    let repo = crate::db::TmRepository::new(&state.db);
    repo.bulk_insert_tus(&tus).map_err(|e| e.to_string())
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
