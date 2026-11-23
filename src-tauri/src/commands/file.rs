//! File import/export commands

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{Emitter, State, Window};
use uuid::Uuid;

use crate::db::{ProjectRepository, SegmentRepository};
use crate::git::GitRepo;
use crate::models::{FileFormat, FileStats, ProjectFile, Segment};
use crate::parser::{
    detect_format, AndroidXmlParser, BilingualParser, JsonI18nParser, LuaTableParser,
    MarkdownParser, ParsedFile, PoParser, PropertiesParser, ResxParser, SdlXliffParser, SrtParser,
    VttParser, XliffParser, XlsxParser, YamlParser,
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
    import_file_inner(&state.db, &project_id, &file_path)
}

/// Import a `.docx` as a preserved file through `services::docx_delivery::
/// import_docx_preserved` (packet L00-02, item 2): the original is
/// registered as the file's current epoch and every unit is bound. The
/// legacy string parser is no longer an import route for DOCX; a project
/// imported before preserved delivery reaches it only through the explicit
/// `convert_legacy_docx_project` entry. Shared by the three adapters.
pub(crate) fn import_docx(
    db: &housecat_core::Database,
    project_id: Uuid,
    path: &Path,
) -> Result<ImportResult, String> {
    use housecat_core::db::archive_store::AssetStore;
    use housecat_core::services::docx_delivery::import_docx_preserved;

    let store = AssetStore::for_database(db);
    let receipt = import_docx_preserved(db, &store, project_id, path)
        .map_err(|error| format!("{}: {error}", error.code()))?;
    Ok(ImportResult {
        file_id: receipt.file_id.to_string(),
        filename: receipt
            .relative_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string(),
        segment_count: receipt.unit_count,
        source_lang: None,
        target_lang: None,
    })
}

/// The body of `import_file`, testable without a Tauri `State`.
pub(crate) fn import_file_inner(
    db: &housecat_core::Database,
    project_id: &str,
    file_path: &str,
) -> Result<ImportResult, String> {
    let project_uuid = Uuid::parse_str(project_id).map_err(|e| e.to_string())?;
    let path = PathBuf::from(file_path);

    // Detect format
    let format = detect_format(&path);
    if format == FileFormat::Docx {
        let result = import_docx(db, project_uuid, &path)?;
        stage_imported_file(db, project_uuid, Path::new(&result.filename));
        return Ok(result);
    }

    // Create project file entry
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    // Get project to determine relative path
    let project_repo = ProjectRepository::new(db);
    let project = project_repo
        .get_project(&project_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Project not found")?;

    // Parse file, then apply the project's segmentation rules. The project is
    // loaded first because those rules live on it: this is the one import
    // entry that reaches the segmentation engine, and it is the same call the
    // CLI and the MCP server make. With the default (disabled) settings it is
    // exactly `parse_file_by_format`.
    let parsed = housecat_core::services::segmentation::parse_and_segment(
        &path,
        format,
        &project.settings.segmentation,
        project.source_lang.as_str(),
    )
    .map_err(|e| format!("{}: {e}", e.code()))?;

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
                .filter(|s| s.target_present)
                .count() as u32,
            total_words: 0, // Calculate later
            translated_words: 0,
        },
        metadata: parsed.metadata.properties.clone(),
    };

    // An earlier import of the same relative path is a *reimport*, not a
    // replacement. This loop used to delete the file's segments and its row,
    // which is the same destruction `reimport_file` performed and the reason
    // a translator lost work by dragging an updated file in again rather than
    // pressing reimport. It reconciles now, through the same service.
    let project_repo = ProjectRepository::new(db);
    if let Some(existing) = project_repo
        .list_files(&project_uuid)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|f| f.relative_path == project_file.relative_path)
    {
        if existing.format != format {
            return Err(format!(
                "format_changed: {} was imported as {:?} and this file parses as {:?}; \
                 remove the file from the project before importing a different format",
                existing.filename, existing.format, format
            ));
        }
        return reimport_file_inner(db, &existing.id.to_string());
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
    SegmentRepository::new(db)
        .bulk_insert_segments(&segments)
        .map_err(|e| e.to_string())?;

    // Make every plural form a real, editable variant. The rows carry a
    // foreign key to segments(id), so this cannot run before the insert.
    housecat_core::services::variant::index_po_file_variants(db, project_file.id)
        .map_err(|e| e.to_string())?;

    // Stage the file in git so it's no longer shown as untracked
    stage_imported_file(db, project_uuid, &project_file.relative_path);

    Ok(ImportResult {
        file_id: project_file.id.to_string(),
        filename,
        segment_count: segments.len(),
        source_lang: parsed.source_lang,
        target_lang: parsed.target_lang,
    })
}

/// Stage the project's copy of an imported file so git no longer shows it
/// as untracked. Best effort: a failure is logged, never fatal.
fn stage_imported_file(db: &housecat_core::Database, project_id: Uuid, relative_path: &Path) {
    if let Some(project) = ProjectRepository::new(db).get_project(&project_id).ok().flatten() {
        if let Ok(repo) = GitRepo::open(&PathBuf::from(&project.path)) {
            let staged_path = PathBuf::from(&project.path).join(relative_path);
            if repo.stage_file(&staged_path).is_err() {
                log::warn!("file_stage_failed");
            }
        }
    }
}

/// Parse an import using the core dispatch table.
///
/// The shell used to carry its own copy of this match, which silently drifted:
/// FileFormat has Csv and Txt variants and core has parsers for both, but
/// neither had an arm here, so picking such a file reported it unsupported.
pub(crate) fn parse_file_by_format(path: &Path, format: FileFormat) -> Result<ParsedFile, String> {
    crate::parser::parse_file_by_format(path, format).map_err(|e| e.to_string())
}

#[derive(Debug, serde::Serialize)]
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
    reimport_file_inner(&state.db, &file_id)
}

// `refuse_docx_reimport` used to live here (packet L02-11, item 8). Its
// message said reimport "is L02's reconciliation path, which does not exist
// yet". Reconciliation exists now, so that sentence had to go — and a
// preserved DOCX is still refused, by `services::reconcile::
// refuse_preserved_docx`, for a reason that is actually true: a second import
// of a preserved document is a new *document epoch*, and reconciliation
// neither registers nor retires one. A preserved unit is identified by its
// part URI, paragraph path and content-graph digest, not by a parsed unit id,
// so this service has nothing to match on. Routing DOCX through it would need
// the epoch machinery (`services::assets::retire_current_epoch_in_tx` and the
// preserved import's rebinding), which this slice does not touch.

/// The body of `reimport_file`, testable without a Tauri `State`.
///
/// This used to be the whole operation, and the operation was: delete every
/// segment in the file and insert freshly minted ones. It is now a thin
/// caller of `services::reconcile::reconcile_file`, which the CLI subcommand
/// and the MCP tool call identically — so there is no second reimport to
/// drift, and the headless surfaces can reimport at all, which they could
/// not before.
///
/// The command's return type is unchanged, so the frontend binding is
/// untouched. The richer [`ReconcileReceipt`](housecat_core::services::reconcile::ReconcileReceipt)
/// — how many units were preserved, flagged, added or retained — is what the
/// headless adapters print.
pub(crate) fn reimport_file_inner(
    db: &housecat_core::Database,
    file_id: &str,
) -> Result<ImportResult, String> {
    use housecat_core::models::{ActorId, OperationId};
    use housecat_core::services::reconcile::{reconcile_file, ReconcileRequest};

    let file_uuid = Uuid::parse_str(file_id).map_err(|e| e.to_string())?;
    let receipt = reconcile_file(
        db,
        &ReconcileRequest {
            file_id: file_uuid,
            actor_id: ActorId("desktop:reimport".to_string()),
            operation_id: OperationId(Uuid::new_v4()),
        },
    )
    .map_err(|error| format!("{}: {error}", error.code()))?;

    Ok(ImportResult {
        file_id: receipt.file_id.to_string(),
        filename: receipt.filename,
        segment_count: receipt.segment_count,
        source_lang: receipt.source_lang,
        target_lang: receipt.target_lang,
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
    let mut parsed =
        parsed_file_from_database(&file_info, &segments).map_err(|error| error.to_string())?;
    // A plural form is a variant row, not metadata: render what the rows say.
    housecat_core::services::variant::project_file_variants(&state.db, &segments, &mut parsed)
        .map_err(|error| error.to_string())?;
    // A file imported before languages were persisted, or exported to a
    // different format (which drops the source format's properties), still
    // has a language pair to declare: the project's. Non-fatal by design —
    // a missing project row must not turn an export into an error here.
    if let Ok(Some(project)) = project_repo.get_project(&file_info.project_id) {
        crate::parser::apply_project_language_fallback(
            &mut parsed,
            project.source_lang.as_str(),
            project.target_lang.as_str(),
        );
    }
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

/// Export a preserved DOCX through the accepted engine (packet L07-03).
///
/// A distinct entry from `export_file`, which stays the string-writer path:
/// this one renders from the committed presence pairs under the service's
/// export lease and publishes atomically. A legacy DOCX project (no
/// preserved epoch) is refused with `legacy_project`, naming the explicit
/// conversion entry; nothing here sniffs a format or falls back.
#[tauri::command]
pub async fn export_file_preserved(
    state: State<'_, AppState>,
    file_id: String,
    output_path: String,
) -> Result<housecat_core::services::docx_delivery::DocxExportReceipt, String> {
    let file_uuid = Uuid::parse_str(&file_id).map_err(|e| e.to_string())?;
    let path = PathBuf::from(&output_path);
    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || export_preserved(&db, file_uuid, &path))
        .await
        .map_err(|error| error.to_string())?
}

/// The thin body of `export_file_preserved`: build the asset store beside
/// the database, call the service, map the error to `code: message`.
pub(crate) fn export_preserved(
    db: &housecat_core::Database,
    file_id: Uuid,
    output_path: &Path,
) -> Result<housecat_core::services::docx_delivery::DocxExportReceipt, String> {
    use housecat_core::db::archive_store::AssetStore;
    use housecat_core::services::docx_delivery::{export_docx_preserved, DocxExportRequest};

    let store = AssetStore::for_database(db);
    export_docx_preserved(
        db,
        &store,
        &DocxExportRequest {
            file_id,
            destination: output_path,
            expected_revisions: &[],
        },
    )
    .map_err(|error| format!("{}: {error}", error.code()))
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

use housecat_core::parser::parsed_segment_to_model;
#[cfg(test)]
use housecat_core::parser::model_to_parsed_segment;

fn parsed_file_from_database(
    file_info: &ProjectFile,
    segments: &[Segment],
) -> crate::parser::ParserResult<ParsedFile> {
    crate::parser::segments_to_parsed_file(
        segments,
        file_info.format,
        &file_info.filename,
        &file_info.metadata,
    )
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
        _ => Err(format!("Unsupported export format: {format}")),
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

    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        housecat_core::services::tmx_io::import_tmx(
            &db, tm_uuid, &path,
            Some(&|progress| {
                let _ = window.emit("tm-import-progress", TmImportProgress {
                    processed: progress.processed, total: progress.total,
                    percentage: progress.percentage, message: progress.message,
                });
            }),
        ).map_err(|e| e.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Import a bilingual document straight into a TM.
///
/// The loop used to live inline here, chunked in 500-row batches so a
/// mid-import failure left a half-populated memory, and built its units with
/// no context so they could never reach 101% or 102%. Both are fixed in
/// `services::bilingual_import`, which the CLI and the MCP server also call.
#[tauri::command]
pub async fn import_bilingual_to_tm(
    state: State<'_, AppState>,
    window: Window,
    tm_id: String,
    file_path: String,
) -> Result<usize, String> {
    let tm_uuid = Uuid::parse_str(&tm_id).map_err(|e| e.to_string())?;
    let path = PathBuf::from(&file_path);
    let db = Arc::clone(&state.db);

    tauri::async_runtime::spawn_blocking(move || {
        housecat_core::services::bilingual_import::import_bilingual_to_tm(
            &db,
            tm_uuid,
            &path,
            Some(&|progress| {
                let _ = window.emit("tm-import-progress", TmImportProgress {
                    processed: progress.processed, total: progress.total,
                    percentage: progress.percentage, message: progress.message,
                });
            }),
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn export_tmx(
    state: State<'_, AppState>,
    tm_id: String,
    output_path: String,
) -> Result<(), String> {
    let tm_uuid = Uuid::parse_str(&tm_id).map_err(|e| e.to_string())?;
    let path = PathBuf::from(&output_path);

    let db = state.db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        housecat_core::services::tmx_io::export_tmx(&db, tm_uuid, &path)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project set up for the two segmentation tests below: the imported
    /// file lives inside the project directory, so `import_file_inner` stores
    /// it by relative path instead of copying it.
    fn segmentation_project(
        dir: &std::path::Path,
        settings: housecat_core::models::SegmentationSettings,
    ) -> (crate::db::Database, Uuid) {
        // A file-backed database, not `in_memory()`: the in-memory pool is
        // capped at one connection, and `import_file_inner` legitimately holds
        // more than one at a time.
        let db = crate::db::Database::new(dir.join("segmentation.db")).unwrap();
        let mut project = crate::models::Project::new(
            "segmentation".into(),
            crate::models::LanguageCode::new_unchecked("en"),
            crate::models::LanguageCode::new_unchecked("ja"),
            dir.to_path_buf(),
        );
        project.settings.segmentation = settings;
        ProjectRepository::new(&db).create_project(&project).unwrap();
        (db, project.id)
    }

    const SEGMENTATION_SCRIPT: &str = "Dr. Acme arrived.  He left.\nOne. Two.\n";

    /// Import has never segmented anything. A project that sets nothing must
    /// keep producing the parser's units — one per line for `Txt`.
    #[test]
    fn import_does_not_segment_a_project_that_asked_for_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.txt");
        std::fs::write(&path, SEGMENTATION_SCRIPT).unwrap();
        let (db, project_id) =
            segmentation_project(dir.path(), Default::default());

        let result = import_file_inner(&db, &project_id.to_string(), path.to_str().unwrap())
            .expect("import");
        let file_id = Uuid::parse_str(&result.file_id).unwrap();
        let sources: Vec<String> = SegmentRepository::new(&db)
            .list_segments_by_file(&file_id)
            .unwrap()
            .into_iter()
            .map(|segment| segment.source)
            .collect();
        assert_eq!(sources, ["Dr. Acme arrived.  He left.", "One. Two."]);
    }

    /// The engine, reached from the desktop import path at last — and the
    /// conservation property asserted end to end rather than only inside the
    /// engine: every non-whitespace scalar of the file survives into the
    /// stored segments, in order.
    #[test]
    fn import_segments_an_enabled_project_and_conserves_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scene.txt");
        std::fs::write(&path, SEGMENTATION_SCRIPT).unwrap();
        let (db, project_id) = segmentation_project(
            dir.path(),
            housecat_core::models::SegmentationSettings {
                enabled: true,
                ..Default::default()
            },
        );

        let result = import_file_inner(&db, &project_id.to_string(), path.to_str().unwrap())
            .expect("import");
        let file_id = Uuid::parse_str(&result.file_id).unwrap();
        let sources: Vec<String> = SegmentRepository::new(&db)
            .list_segments_by_file(&file_id)
            .unwrap()
            .into_iter()
            .map(|segment| segment.source)
            .collect();
        // `Dr.` is a built-in abbreviation and is not a boundary.
        assert_eq!(sources, ["Dr. Acme arrived.", "He left.", "One.", "Two."]);
        assert_eq!(result.segment_count, 4);

        let material = |text: &str| -> String {
            text.chars().filter(|c| !c.is_whitespace()).collect()
        };
        assert_eq!(
            material(&sources.concat()),
            material(SEGMENTATION_SCRIPT),
            "segmentation dropped source text on the way into the database"
        );
    }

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
            target_present: true,
            state: Some("translated".into()),
            notes: vec!["translator note".into()],
            context: Some("menu".into()),
            max_length: Some(42),
            speaker: None,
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
        model.target_present = true;
        segment_repo.bulk_insert_segments(&[model]).unwrap();
        let loaded_file = project_repo.get_file(&file.id).unwrap().unwrap();
        let loaded_segments = segment_repo.list_segments_by_file(&file.id).unwrap();
        let mut export = parsed_file_from_database(&loaded_file, &loaded_segments).unwrap();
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

    /// The preserved export entry reaches the service: a legacy DOCX file is
    /// refused with the service's `legacy_project` code naming the
    /// conversion entry, nothing is written, and `export_file`'s own DOCX
    /// behaviour is untouched.
    #[test]
    fn export_file_preserved_reaches_the_service_and_export_file_is_untouched() {
        const DOCX: &[u8] =
            include_bytes!("../../../tests/fixtures/docx-target-graph/target-graph.docx");
        let dir = tempfile::tempdir().unwrap();
        let source_path = dir.path().join("legacy.docx");
        std::fs::write(&source_path, DOCX).unwrap();
        let parsed = parse_file_by_format(&source_path, FileFormat::Docx).unwrap();
        let db = crate::db::Database::in_memory().unwrap();
        let project = crate::models::Project::new(
            "legacy docx".into(),
            crate::models::LanguageCode::new_unchecked("en"),
            crate::models::LanguageCode::new_unchecked("ja"),
            dir.path().to_path_buf(),
        );
        let projects = ProjectRepository::new(&db);
        projects.create_project(&project).unwrap();
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id: project.id,
            filename: "legacy.docx".into(),
            format: FileFormat::Docx,
            relative_path: "legacy.docx".into(),
            imported_at: chrono::Utc::now(),
            modified_at: chrono::Utc::now(),
            stats: FileStats::default(),
            metadata: parsed.metadata.properties.clone(),
        };
        projects.add_file(&file).unwrap();
        let rows: Vec<_> = parsed
            .segments
            .iter()
            .enumerate()
            .map(|(i, segment)| parsed_segment_to_model(file.id, project.id, i as u32, segment))
            .collect();
        SegmentRepository::new(&db).bulk_insert_segments(&rows).unwrap();

        let out = dir.path().join("out.docx");
        let error = export_preserved(&db, file.id, &out).unwrap_err();
        assert!(error.starts_with("legacy_project: "), "{error}");
        assert!(error.contains("convert_legacy_docx_project"), "{error}");
        assert!(!out.exists());
        // An unknown file is the service's file_not_found, not a panic.
        let error = export_preserved(&db, Uuid::new_v4(), &out).unwrap_err();
        assert!(error.starts_with("file_not_found: "), "{error}");
        // `export_file`'s string-writer path still refuses DOCX exactly as
        // before, through the same table.
        let loaded = projects.get_file(&file.id).unwrap().unwrap();
        let segments = SegmentRepository::new(&db).list_segments_by_file(&file.id).unwrap();
        let parsed = parsed_file_from_database(&loaded, &segments).unwrap();
        let error = write_parsed_file(&out, "docx", &parsed).unwrap_err();
        assert_eq!(error, "Unsupported export format: docx");
        assert!(!out.exists());
    }

    #[test]
    fn sdlxliff_database_projection_preserves_noop_and_exact_target_edit() {
        const SOURCE: &str = include_str!("../../../tests/acceptance/competitive/bilingual/sdlxliff-preserved-v1.sdlxliff");
        const EDITED: &str = include_str!("../../../tests/acceptance/competitive/bilingual/sdlxliff-preserved-v1.single-edit.sdlxliff");
        let dir = tempfile::tempdir().unwrap();
        let source_path = dir.path().join("fixture.sdlxliff");
        std::fs::write(&source_path, SOURCE).unwrap();
        let parsed = parse_file_by_format(&source_path, FileFormat::SdlXliff).unwrap();
        let db = crate::db::Database::in_memory().unwrap();
        let project = crate::models::Project::new(
            "SDL database roundtrip".into(),
            crate::models::LanguageCode::new_unchecked("en-US"),
            crate::models::LanguageCode::new_unchecked("ja-JP"),
            dir.path().to_path_buf(),
        );
        let projects = ProjectRepository::new(&db);
        projects.create_project(&project).unwrap();
        let file = ProjectFile {
            id: Uuid::new_v4(), project_id: project.id,
            filename: "renamed-in-database.sdlxliff".into(), format: FileFormat::SdlXliff,
            relative_path: "fixture.sdlxliff".into(),
            imported_at: chrono::Utc::now(), modified_at: chrono::Utc::now(),
            stats: FileStats::default(), metadata: parsed.metadata.properties.clone(),
        };
        projects.add_file(&file).unwrap();
        let rows: Vec<_> = parsed.segments.iter().enumerate()
            .map(|(i, segment)| parsed_segment_to_model(file.id, project.id, i as u32, segment)).collect();
        let segments = SegmentRepository::new(&db);
        segments.bulk_insert_segments(&rows).unwrap();
        // The imported template, not the current source on disk, is authoritative.
        std::fs::write(&source_path, "changed after import").unwrap();
        let loaded_file = projects.get_file(&file.id).unwrap().unwrap();
        let loaded_rows = segments.list_segments_by_file(&file.id).unwrap();
        let output = parsed_file_from_database(&loaded_file, &loaded_rows).unwrap();
        assert_eq!(output.source_lang, parsed.source_lang);
        assert_eq!(output.target_lang, parsed.target_lang);
        assert_eq!(output.metadata.original_file.as_deref(), Some("client/source/readme.txt"));
        assert_eq!(output.segments[0].state, parsed.segments[0].state);
        assert_eq!(output.segments[0].notes, parsed.segments[0].notes);
        assert_eq!(
            output.segments[0].properties.get("housecat:sdl-binding:v1"),
            parsed.segments[0].properties.get("housecat:sdl-binding:v1"),
        );
        assert!(output.metadata.properties.contains_key("source_template"));
        assert!(output
            .metadata
            .properties
            .contains_key("housecat:sdl-file-identity:v1"));
        let out = dir.path().join("result.sdlxliff");
        write_parsed_file(&out, "sdlxliff", &output).unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), SOURCE);
        let expected = SdlXliffParser::new().parse_bytes(EDITED.as_bytes()).unwrap();
        let edited_index = parsed.segments.iter().zip(&expected.segments)
            .position(|(before, after)| before.target != after.target).unwrap();
        segments.update_segment_target(
            &loaded_rows[edited_index].id,
            &expected.segments[edited_index].target,
            loaded_rows[edited_index].status,
        ).unwrap();
        let edited_rows = segments.list_segments_by_file(&file.id).unwrap();
        let edited_output = parsed_file_from_database(&loaded_file, &edited_rows).unwrap();
        write_parsed_file(&out, "sdlxliff", &edited_output).unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), EDITED);
    }
}

#[cfg(test)]
#[path = "file_reconcile_tests.rs"]
mod reconcile_tests;

#[cfg(test)]
mod docx_import_tests {
    //! Packet L00-02, item 2: the desktop import routes `.docx` to the
    //! preserved service and reimport of a DOCX is refused by name.

    use super::*;
    use crate::db::ProjectRepository;
    use crate::models::{LanguageCode, Project};

    const DOCX: &[u8] = include_bytes!("../../../tests/fixtures/docx-target-graph/target-graph.docx");

    fn count(db: &housecat_core::Database, sql: &str, id: &Uuid) -> i64 {
        db.get().unwrap().query_row(sql, [id.to_string()], |row| row.get(0)).unwrap()
    }

    #[test]
    fn import_file_registers_a_preserved_epoch_and_reimport_is_refused_naming_it() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("doc.docx");
        std::fs::write(&source, DOCX).unwrap();
        let db = housecat_core::Database::in_memory().unwrap();
        let project = Project::new(
            "docx import".into(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
            dir.path().to_path_buf(),
        );
        ProjectRepository::new(&db).create_project(&project).unwrap();

        let result = import_file_inner(&db, &project.id.to_string(), &source.to_string_lossy()).unwrap();
        let file_id = Uuid::parse_str(&result.file_id).unwrap();
        assert_eq!(result.filename, "doc.docx");
        // One current preserved epoch for the file, and every segment bound
        // with an absent target: no legacy row exists.
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM preserved_documents WHERE file_id = ? AND role = 'current'", &file_id),
            1
        );
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM segments WHERE file_id = ?", &file_id),
            result.segment_count as i64
        );
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM segments WHERE file_id = ? AND (target_present <> 0 OR metadata NOT LIKE '%housecat:docx-unit%')", &file_id),
            0
        );
        let epoch: String = db
            .get()
            .unwrap()
            .query_row(
                "SELECT document_epoch_value FROM preserved_documents WHERE file_id = ?",
                [file_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();

        // Reimport by file id is refused naming the current epoch; the rows
        // are untouched.
        let error = reimport_file_inner(&db, &result.file_id).unwrap_err();
        assert!(error.starts_with("docx_reimport_unavailable"), "{error}");
        assert!(error.contains(&epoch), "{error}");
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM segments WHERE file_id = ?", &file_id),
            result.segment_count as i64
        );
        // A second import of the same path is the service's refusal, also
        // naming the epoch.
        let error = import_file_inner(&db, &project.id.to_string(), &source.to_string_lossy()).unwrap_err();
        assert!(error.starts_with("already_imported"), "{error}");
        assert!(error.contains(&epoch), "{error}");
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM project_files WHERE project_id = ?", &project.id),
            1
        );
    }
}
