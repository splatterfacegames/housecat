use clap::{Args, Subcommand};
use std::path::PathBuf;
use uuid::Uuid;
use housecat_core::Database;
use housecat_core::db::{ProjectRepository, SegmentRepository};
use housecat_core::models::Segment;
use housecat_core::parser::{
    BilingualParser, detect_format,
    XliffParser, SdlXliffParser, JsonI18nParser,
    SrtParser, VttParser, MarkdownParser, YamlParser, AndroidXmlParser,
    PoParser, ResxParser, PropertiesParser, ParsedFile,
};
use housecat_core::services::{tmx_io, voice};

use super::Runtime;

#[derive(Args)]
pub struct FileArgs {
    #[command(subcommand)]
    cmd: FileCommand,
}

#[derive(Subcommand)]
enum FileCommand {
    /// Import a file into a project
    Import {
        project_id: String,
        /// Path to the file to import
        file_path: String,
    },
    /// Export a file from a project
    Export {
        file_id: String,
        /// Output path
        output_path: String,
        /// Format: xliff, sdlxliff, json, srt, vtt, markdown, yaml, android_xml, po, resx, properties
        #[arg(long, default_value = "xliff")]
        format: String,
    },
    /// Export a preserved DOCX through the accepted engine, rendering the
    /// translated package from the committed target pairs under an export
    /// lease. A legacy DOCX project (no preserved epoch) is refused with
    /// `legacy_project`; run its explicit conversion first.
    ExportPreserved {
        file_id: String,
        /// Output path; replaced atomically, untouched on any failure
        output_path: String,
    },
    /// Reimport a file from disk, reconciling it against the stored
    /// segments instead of replacing them.
    ///
    /// Unchanged units keep their identity, target presence pair, status,
    /// notes, lock, speaker, phase and revision history; a unit whose source
    /// changed keeps its translation and is flagged for review; a removed
    /// unit that carried work is retained in the operation ledger. The whole
    /// thing is one transaction and one ledger operation.
    Reimport {
        file_id: String,
    },
    /// Import a TMX file into a translation memory
    ImportTmx {
        tm_id: String,
        file_path: String,
    },
    /// Export a TM to TMX
    ExportTmx {
        tm_id: String,
        output_path: String,
    },
    /// Save all project files back to disk
    SaveAll {
        project_id: String,
    },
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
///
/// Shared with the MCP shell (`mcp::server::file_import`) rather than copied:
/// an agent importing a VTT must reach the same database state a human does,
/// or the attribution work queue comes back empty for the one caller that
/// cannot look at the file itself.
pub(crate) fn parsed_to_segments(parsed: &ParsedFile, file_id: Uuid, project_id: Uuid) -> Vec<Segment> {
    parsed
        .segments
        .iter()
        .enumerate()
        .map(|(i, s)| housecat_core::parser::parsed_segment_to_model(file_id, project_id, i as u32, s))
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
///
/// Shared with the MCP shell. The warning goes to stderr, which is the only
/// stream it may use there: stdout is the JSON-RPC transport.
pub(crate) fn resolve_imported_speakers(db: &Database, project_id: &Uuid, segments: &[Segment]) {
    if !segments.iter().any(|s| s.speaker_raw.is_some()) {
        return;
    }

    if let Err(e) = voice::resolve_speakers(db, project_id) {
        eprintln!("Warning: speaker alias resolution failed after import: {}", e);
    }
}

/// The one body behind `file import` of a `.docx` and the MCP `file_import`
/// of one (packet L00-02, item 2): the preserved service registers the
/// original as the file's current epoch and binds every unit. The legacy
/// string parser is no longer an import route for DOCX; a legacy project
/// reaches it only through `convert_legacy_docx_project`. A second import
/// of the same path is the service's refusal naming the current epoch.
pub(crate) fn import_docx(
    db: &Database,
    project_id: Uuid,
    path: &std::path::Path,
) -> Result<housecat_core::services::docx_delivery::DocxImportReceipt, String> {
    use housecat_core::db::archive_store::AssetStore;
    use housecat_core::services::docx_delivery::import_docx_preserved;

    let store = AssetStore::for_database(db);
    import_docx_preserved(db, &store, project_id, path)
        .map_err(|error| format!("{}: {error}", error.code()))
}

/// The one body behind `file export-preserved` and the MCP
/// `file_export_preserved` tool: the asset store beside the database, the
/// service call, and the service's machine code in front of its message.
pub(crate) fn export_preserved(
    db: &Database,
    file_id: Uuid,
    output_path: &std::path::Path,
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

/// Reconcile one project file against the source on disk.
///
/// The body the CLI subcommand and the MCP tool both run, and the same
/// `services::reconcile::reconcile_file` the desktop `reimport_file` command
/// calls: there is one reimport in the product, not three.
pub(crate) fn reconcile(
    db: &Database,
    file_id: Uuid,
    actor: &str,
) -> Result<housecat_core::services::reconcile::ReconcileReceipt, String> {
    use housecat_core::models::{ActorId, OperationId};
    use housecat_core::services::reconcile::{reconcile_file, ReconcileRequest};

    reconcile_file(
        db,
        &ReconcileRequest {
            file_id,
            actor_id: ActorId(actor.to_string()),
            operation_id: OperationId(Uuid::new_v4()),
        },
    )
    .map_err(|error| format!("{}: {error}", error.code()))
}

impl FileArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        match &self.cmd {
            FileCommand::Import { project_id, file_path } => {
                let project_uuid = Uuid::parse_str(project_id)?;
                let path = PathBuf::from(file_path);
                let format = detect_format(&path);
                if format == housecat_core::models::FileFormat::Docx {
                    let receipt = import_docx(&rt.db, project_uuid, &path)
                        .map_err(|e| anyhow::anyhow!("{}", e))?;
                    println!("{}", serde_json::to_string_pretty(&receipt)?);
                    return Ok(());
                }
                let filename = path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown")
                    .to_string();

                let project_repo = ProjectRepository::new(&rt.db);
                let project = project_repo.get_project(&project_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("Project not found"))?;

                // The project is loaded first because the segmentation rules
                // live on it. Same core entry as the desktop shell and the
                // MCP server; with the default (disabled) settings this is
                // exactly `parse_file_by_format`.
                let parsed = housecat_core::services::segmentation::parse_and_segment(
                    &path,
                    format,
                    &project.settings.segmentation,
                    project.source_lang.as_str(),
                )
                .map_err(|e| anyhow::anyhow!("{}: {e}", e.code()))?;

                let project_path = PathBuf::from(&project.path);
                let canonical_file = path.canonicalize().unwrap_or_else(|_| path.clone());
                let canonical_project = project_path.canonicalize().unwrap_or_else(|_| project_path.clone());

                let stored_path = if let Ok(rel) = canonical_file.strip_prefix(&canonical_project) {
                    rel.to_path_buf()
                } else {
                    canonical_file
                };

                use housecat_core::models::{ProjectFile, FileStats};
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
                        translated_segments: parsed.segments.iter().filter(|s| s.target_present).count() as u32,
                        total_words: 0,
                        translated_words: 0,
                    },
                    // The parser's file-level metadata, kept so export can
                    // rebuild the original document. VTT refuses to export
                    // without its template.
                    metadata: parsed.metadata.properties.clone(),
                };

                project_repo.add_file(&project_file)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                let segments = parsed_to_segments(&parsed, project_file.id, project_uuid);

                let segment_repo = SegmentRepository::new(&rt.db);
                segment_repo.bulk_insert_segments(&segments)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                // Make every plural form a real, editable variant. The rows
                // carry a foreign key to segments(id), so this cannot run
                // before the insert.
                housecat_core::services::variant::index_po_file_variants(&rt.db, project_file.id)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                resolve_imported_speakers(&rt.db, &project_uuid, &segments);

                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "file_id": project_file.id.to_string(),
                    "filename": filename,
                    "segment_count": segments.len(),
                    "source_lang": parsed.source_lang,
                }))?);
            }
            FileCommand::Export { file_id, output_path, format } => {
                let file_uuid = Uuid::parse_str(file_id)?;
                let path = PathBuf::from(output_path);
                let segment_repo = SegmentRepository::new(&rt.db);
                let segments = segment_repo.list_segments_by_file(&file_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let project_repo = ProjectRepository::new(&rt.db);
                let file_info = project_repo.get_file(&file_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("File not found"))?;

                // Core's projection, not a third copy of it: `save-all` below
                // writes the same segments through the same function, and the
                // two must not disagree about what a segment carries back out.
                //
                // The stored template describes the document this file was
                // imported from, so it only applies when writing that same
                // format back. Handing a VTT template to the SRT writer asks it
                // to patch cues into a document it did not come from.
                let same_format =
                    housecat_core::models::FileFormat::from_extension(&format) == file_info.format;
                let template = if same_format {
                    file_info.metadata.clone()
                } else {
                    Default::default()
                };
                let mut parsed = housecat_core::parser::segments_to_parsed_file(
                    &segments, file_info.format, &file_info.filename, &template,
                )?;
                // A plural form is a variant row, not metadata.
                housecat_core::services::variant::project_file_variants(
                    &rt.db, &segments, &mut parsed,
                )
                .map_err(|e| anyhow::anyhow!("{}", e))?;
                // Same fallback the desktop export uses: a file that never
                // persisted a language pair still belongs to a project that
                // declares one. Non-fatal if the project row is gone.
                if let Ok(Some(project)) = project_repo.get_project(&file_info.project_id) {
                    housecat_core::parser::apply_project_language_fallback(
                        &mut parsed,
                        project.source_lang.as_str(),
                        project.target_lang.as_str(),
                    );
                }

                match format.as_str() {
                    "xliff" => XliffParser::new().write_file(&path, &parsed),
                    "sdlxliff" => SdlXliffParser::new().write_file(&path, &parsed),
                    "json" => JsonI18nParser::new().write_file(&path, &parsed),
                    "srt" => SrtParser::new().write_file(&path, &parsed),
                    "vtt" => VttParser::new().write_file(&path, &parsed),
                    "markdown" | "md" => MarkdownParser::new().write_file(&path, &parsed),
                    "yaml" | "yml" => YamlParser::new().write_file(&path, &parsed),
                    "android_xml" | "xml" => AndroidXmlParser::new().write_file(&path, &parsed),
                    "po" => PoParser::new().write_file(&path, &parsed),
                    "resx" => ResxParser::new().write_file(&path, &parsed),
                    "properties" => PropertiesParser::new().write_file(&path, &parsed),
                    _ => return Err(anyhow::anyhow!("Unsupported export format: {}", format)),
                }.map_err(|e| anyhow::anyhow!("{}", e))?;

                println!("{}", serde_json::json!({ "exported": output_path }));
            }
            FileCommand::ExportPreserved { file_id, output_path } => {
                let file_uuid = Uuid::parse_str(file_id)?;
                let path = PathBuf::from(output_path);
                let receipt = export_preserved(&rt.db, file_uuid, &path)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&receipt)?);
            }
            FileCommand::Reimport { file_id } => {
                let file_uuid = Uuid::parse_str(file_id)?;
                let receipt = reconcile(&rt.db, file_uuid, "cli:reimport")
                    .map_err(|error| anyhow::anyhow!("{}", error))?;
                println!("{}", serde_json::to_string_pretty(&receipt)?);
            }
            FileCommand::ImportTmx { tm_id, file_path } => {
                let tm_uuid = Uuid::parse_str(tm_id)?;
                let path = PathBuf::from(file_path);

                // No progress reporter: this subcommand has no progress flag,
                // and stdout is reserved for the JSON result.
                let total = tmx_io::import_tmx(&rt.db, tm_uuid, &path, None)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                println!("{}", serde_json::json!({ "imported": total, "total": total }));
            }
            FileCommand::ExportTmx { tm_id, output_path } => {
                let tm_uuid = Uuid::parse_str(tm_id)?;
                let path = PathBuf::from(output_path);

                tmx_io::export_tmx(&rt.db, tm_uuid, &path)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                println!("{}", serde_json::json!({ "exported": output_path }));
            }
            FileCommand::SaveAll { project_id } => {
                let project_uuid = Uuid::parse_str(project_id)?;
                let project_repo = ProjectRepository::new(&rt.db);
                let project = project_repo.get_project(&project_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("Project not found"))?;

                let files = project_repo.list_files(&project_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                let segment_repo = SegmentRepository::new(&rt.db);
                let mut saved_count = 0usize;
                let mut failed = Vec::new();

                for file_info in files {
                    let full_path = PathBuf::from(&project.path).join(&file_info.relative_path);
                    let result: anyhow::Result<()> = (|| {
                        let segments = segment_repo.list_segments_by_file(&file_info.id)
                            .map_err(|e| anyhow::anyhow!("reading segments: {}", e))?;
                        let mut parsed = housecat_core::parser::segments_to_parsed_file(
                            &segments, file_info.format, &file_info.filename, &file_info.metadata,
                        ).map_err(|e| anyhow::anyhow!("projecting segments: {}", e))?;
                        housecat_core::services::variant::project_file_variants(
                            &rt.db, &segments, &mut parsed,
                        )
                        .map_err(|e| anyhow::anyhow!("projecting variants: {}", e))?;
                        housecat_core::parser::apply_project_language_fallback(
                            &mut parsed,
                            project.source_lang.as_str(),
                            project.target_lang.as_str(),
                        );
                        housecat_core::parser::write_file_by_format(&full_path, &parsed)
                            .map_err(|e| anyhow::anyhow!("writing file: {}", e))?;
                        Ok(())
                    })();

                    match result {
                        Ok(()) => saved_count += 1,
                        Err(error) => failed.push(serde_json::json!({
                            "file_id": file_info.id.to_string(),
                            "path": full_path.to_string_lossy(),
                            "error": error.to_string(),
                        })),
                    }
                }
                let failed_count = failed.len();
                println!("{}", serde_json::json!({ "saved": saved_count, "failed": failed }));
                if failed_count > 0 {
                    return Err(anyhow::anyhow!("save-all failed for {} file(s)", failed_count));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::HashMap;
    use std::fs;
    use std::path::Path;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    use housecat_core::db::CharacterRepository;
    use housecat_core::models::{
        AttributionSource, Character, CharacterAlias, LanguageCode, Project,
    };
    use housecat_core::AppState;

    /// A uniquely named directory removed when the test finishes.
    ///
    /// `tempfile` is not a dependency of this crate, and the database is always
    /// in-memory here, so nothing this test does can reach the real one at the
    /// platform data directory.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock before unix epoch")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "housecat-import-{}-{}-{}-{}",
                tag,
                std::process::id(),
                nanos,
                COUNTER.fetch_add(1, Ordering::Relaxed),
            ));
            fs::create_dir_all(&path).expect("could not create temp directory");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A runtime over an in-memory database. Never touches a file on disk.
    fn runtime() -> Runtime {
        let db = Arc::new(Database::in_memory().expect("in-memory database"));
        Runtime {
            state: AppState { db: Arc::clone(&db) },
            db,
        }
    }

    fn make_project(rt: &Runtime, dir: &Path) -> Uuid {
        let project = Project::new(
            "Speaker Import".to_string(),
            LanguageCode::new("ja").unwrap(),
            LanguageCode::new("en").unwrap(),
            dir.to_path_buf(),
        );
        ProjectRepository::new(&rt.db)
            .create_project(&project)
            .expect("create project");
        project.id
    }

    async fn import(rt: &Runtime, project_id: &Uuid, file: &Path) {
        FileArgs {
            cmd: FileCommand::Import {
                project_id: project_id.to_string(),
                file_path: file.to_string_lossy().into_owned(),
            },
        }
        .run(rt)
        .await
        .expect("import failed");
    }

    fn imported_segments(rt: &Runtime, project_id: &Uuid) -> Vec<Segment> {
        let mut segments = SegmentRepository::new(&rt.db)
            .list_segments_by_project(project_id)
            .expect("list segments");
        segments.sort_by_key(|s| s.index);
        segments
    }

    /// Four cues: two unambiguously Miyako's, one with no voice span, one that
    /// names two speakers and is therefore ambiguous. Per the extraction
    /// contract, ambiguity resolves to absence.
    const VTT_WITH_SPEAKERS: &str = "WEBVTT\n\
        \n\
        1\n\
        00:00:01.000 --> 00:00:03.000\n\
        <v Miyako>おはよう。\n\
        \n\
        2\n\
        00:00:03.500 --> 00:00:05.000\n\
        The wind picked up.\n\
        \n\
        3\n\
        00:00:05.500 --> 00:00:07.000\n\
        <v Miyako>またね。\n\
        \n\
        4\n\
        00:00:07.500 --> 00:00:09.000\n\
        <v Miyako>Hello.\n\
        <v Roland>Hi.\n";

    /// The same file with every voice span removed — the regression control.
    const VTT_WITHOUT_SPEAKERS: &str = "WEBVTT\n\
        \n\
        1\n\
        00:00:01.000 --> 00:00:03.000\n\
        おはよう。\n\
        \n\
        2\n\
        00:00:03.500 --> 00:00:05.000\n\
        The wind picked up.\n\
        \n\
        3\n\
        00:00:05.500 --> 00:00:07.000\n\
        またね。\n\
        \n\
        4\n\
        00:00:07.500 --> 00:00:09.000\n\
        Hello.\n\
        Hi.\n";

    // ---------------------------------------------------------------
    // The B10 gate
    // ---------------------------------------------------------------

    /// Import a VTT with `<v Miyako>` cues, add an alias, re-resolve, and check
    /// that `speaker_id` lands on exactly the right rows and nowhere else.
    #[tokio::test]
    async fn vtt_speaker_tags_import_then_resolve_to_exactly_their_segments() {
        let tmp = TempDir::new("vtt-speakers");
        let rt = runtime();
        let project_id = make_project(&rt, tmp.path());

        let file = tmp.path().join("scene.vtt");
        fs::write(&file, VTT_WITH_SPEAKERS).unwrap();
        import(&rt, &project_id, &file).await;

        // --- The raw tag lands verbatim, on exactly the unambiguous cues.
        let segments = imported_segments(&rt, &project_id);
        assert_eq!(segments.len(), 4);
        assert_eq!(
            segments
                .iter()
                .map(|s| s.speaker_raw.as_deref())
                .collect::<Vec<_>>(),
            vec![Some("Miyako"), None, Some("Miyako"), None],
            "speaker_raw did not follow the extraction contract",
        );

        // Nothing is attributed yet: no alias exists, and import must not invent
        // one.
        assert!(segments.iter().all(|s| s.speaker_id.is_none()));
        assert!(segments.iter().all(|s| s.speaker_source.is_none()));
        assert_eq!(
            CharacterRepository::new(&rt.db)
                .list_characters()
                .unwrap()
                .len(),
            0,
            "import auto-created a character from a tag",
        );

        // --- The dropped-properties bug: every cue's timecodes survived.
        for segment in &segments {
            assert!(
                segment.metadata.properties.contains_key("timecode_start")
                    && segment.metadata.properties.contains_key("timecode_end"),
                "segment {} lost its round-trip properties: {:?}",
                segment.index,
                segment.metadata.properties,
            );
        }
        assert_eq!(
            segments[0].metadata.properties.get("timecode_start").map(String::as_str),
            Some("00:00:01.000"),
        );

        // --- Add the alias a translator would add from the work queue.
        let char_repo = CharacterRepository::new(&rt.db);
        let miyako = Character::new("miyako".to_string(), "Miyako".to_string());
        char_repo.create_character(&miyako).unwrap();
        char_repo
            .add_alias(&CharacterAlias::new(
                miyako.id,
                Some(project_id),
                "Miyako".to_string(),
            ))
            .unwrap();

        let resolved = voice::resolve_speakers(&rt.db, &project_id).unwrap();
        assert_eq!(resolved.segments_resolved, 2);
        assert_eq!(resolved.tags_resolved, 1);

        let segments = imported_segments(&rt, &project_id);
        for segment in &segments {
            match segment.index {
                0 | 2 => {
                    assert_eq!(
                        segment.speaker_id,
                        Some(miyako.id),
                        "cue {} should be Miyako's",
                        segment.index,
                    );
                    assert_eq!(segment.speaker_source, Some(AttributionSource::Alias));
                }
                _ => {
                    assert_eq!(
                        segment.speaker_id, None,
                        "cue {} was attributed without evidence",
                        segment.index,
                    );
                    assert_eq!(segment.speaker_source, None);
                }
            }
            // The evidence survives resolution, always.
            assert_eq!(
                segment.speaker_raw.is_some(),
                matches!(segment.index, 0 | 2),
            );
        }
    }

    /// Importing after the alias already exists attributes in one step — this is
    /// the path a real second import takes, and it must reach the same state.
    #[tokio::test]
    async fn import_resolves_against_aliases_that_already_exist() {
        let tmp = TempDir::new("vtt-preexisting-alias");
        let rt = runtime();
        let project_id = make_project(&rt, tmp.path());

        let char_repo = CharacterRepository::new(&rt.db);
        let miyako = Character::new("miyako".to_string(), "Miyako".to_string());
        char_repo.create_character(&miyako).unwrap();
        char_repo
            .add_alias(&CharacterAlias::new(miyako.id, None, "miyako".to_string()))
            .unwrap();

        let file = tmp.path().join("scene.vtt");
        fs::write(&file, VTT_WITH_SPEAKERS).unwrap();
        import(&rt, &project_id, &file).await;

        let attributed: Vec<u32> = imported_segments(&rt, &project_id)
            .into_iter()
            .filter(|s| s.speaker_id == Some(miyako.id))
            .map(|s| s.index)
            .collect();
        assert_eq!(attributed, vec![0, 2], "import did not resolve the alias");
    }

    /// A tag nothing matches never becomes a character. It stays raw, and it
    /// stays unattributed, so a human can decide.
    #[tokio::test]
    async fn unmatched_tags_never_create_characters() {
        let tmp = TempDir::new("vtt-unmatched");
        let rt = runtime();
        let project_id = make_project(&rt, tmp.path());

        let file = tmp.path().join("scene.vtt");
        fs::write(&file, VTT_WITH_SPEAKERS).unwrap();
        import(&rt, &project_id, &file).await;

        assert!(CharacterRepository::new(&rt.db)
            .list_characters()
            .unwrap()
            .is_empty());

        let unresolved = voice::resolve_speakers(&rt.db, &project_id).unwrap();
        assert_eq!(unresolved.segments_resolved, 0);
        assert!(CharacterRepository::new(&rt.db)
            .list_characters()
            .unwrap()
            .is_empty());
        assert!(
            unresolved.unresolved.iter().any(|u| u.speaker_raw == "Miyako"),
            "the unattributed work queue lost the tag: {:?}",
            unresolved.unresolved,
        );
    }

    // ---------------------------------------------------------------
    // The regression that matters most
    // ---------------------------------------------------------------

    /// A file with no speaker information imports exactly as it did before this
    /// change: every speaker column NULL, and every field import already set
    /// still set.
    #[tokio::test]
    async fn speakerless_import_is_unchanged() {
        let tmp = TempDir::new("speakerless");
        let rt = runtime();
        let project_id = make_project(&rt, tmp.path());

        let file = tmp.path().join("scene.vtt");
        fs::write(&file, VTT_WITHOUT_SPEAKERS).unwrap();
        import(&rt, &project_id, &file).await;

        let segments = imported_segments(&rt, &project_id);
        assert_eq!(segments.len(), 4);

        for segment in &segments {
            assert_eq!(segment.speaker_raw, None, "cue {} invented a tag", segment.index);
            assert_eq!(segment.speaker_id, None);
            assert_eq!(segment.speaker_source, None);
            assert_eq!(segment.phase_id, None);
            assert_eq!(segment.phase_source, None);
        }

        // Everything import used to set, still set, unchanged.
        assert_eq!(segments[0].source, "おはよう。");
        assert_eq!(segments[0].metadata.original_id.as_deref(), Some("1"));
        assert!(segments.iter().all(|s| s.target.is_empty()));
        assert!(segments
            .iter()
            .all(|s| s.status == housecat_core::models::SegmentStatus::Draft));

        // And no character was conjured out of a file that named nobody.
        assert!(CharacterRepository::new(&rt.db)
            .list_characters()
            .unwrap()
            .is_empty());
    }

    /// The canonical dispatch table covers formats the shell's own copy never
    /// did. A `.csv` used to fail at import with "Unsupported file format".
    #[tokio::test]
    async fn formats_the_local_dispatch_copy_lacked_now_import() {
        let tmp = TempDir::new("dispatch");
        let rt = runtime();
        let project_id = make_project(&rt, tmp.path());

        let file = tmp.path().join("script.csv");
        // Default column map: source is column 0, target column 1.
        fs::write(&file, "source,target\nHello,\nGoodbye,\n").unwrap();
        import(&rt, &project_id, &file).await;

        let segments = imported_segments(&rt, &project_id);
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].source, "Hello");
        // No speaker column was configured, so the parser names nobody.
        assert!(segments.iter().all(|s| s.speaker_raw.is_none()));
    }

    /// `properties` reaching `metadata.properties` is what the round trip needs;
    /// this pins the projection itself, independent of any one format.
    #[test]
    fn parsed_to_segments_carries_properties_and_speaker() {
        let mut properties = HashMap::new();
        properties.insert("timecode_start".to_string(), "00:00:01.000".to_string());

        let parsed = ParsedFile {
            segments: vec![housecat_core::parser::ParsedSegment {
                id: Some("cue-1".to_string()),
                source: "おはよう。".to_string(),
                target: String::new(),
                target_present: false,
                state: Some("needs-review-translation".into()),
                notes: vec!["確認してください".into()],
                context: Some("scene-1".to_string()),
                max_length: Some(40),
                speaker: Some("  Miyako  ".to_string()),
                properties,
            }],
            source_lang: None,
            target_lang: None,
            format: housecat_core::models::FileFormat::Vtt,
            metadata: Default::default(),
        };

        let segments = parsed_to_segments(&parsed, Uuid::new_v4(), Uuid::new_v4());
        assert_eq!(segments[0].speaker_raw.as_deref(), Some("  Miyako  "));
        assert_eq!(
            segments[0].metadata.properties.get("timecode_start").map(String::as_str),
            Some("00:00:01.000"),
        );
        assert_eq!(segments[0].metadata.resname.as_deref(), Some("scene-1"));
        assert_eq!(segments[0].metadata.original_id.as_deref(), Some("cue-1"));
        assert_eq!(segments[0].metadata.max_length, Some(40));
        assert_eq!(segments[0].metadata.state_qualifier.as_deref(), Some("needs-review-translation"));
        assert_eq!(segments[0].notes[0].content, "確認してください");
        let restored = housecat_core::parser::segments_to_parsed_file(
            &segments, parsed.format, "fixture.vtt", &Default::default()).unwrap();
        assert_eq!(restored.segments[0].state, parsed.segments[0].state);
        assert_eq!(restored.segments[0].notes, parsed.segments[0].notes);
    }

    // ---------------------------------------------------------------
    // The export half of the round trip
    // ---------------------------------------------------------------

    /// The rows a legacy DOCX import left behind: the string parser's
    /// positional segments and no preserved row.
    fn seed_legacy_docx(rt: &Runtime, project_id: &Uuid, path: &Path, bytes: &[u8]) -> Uuid {
        use housecat_core::models::{FileFormat, FileStats, ProjectFile};
        let parsed = housecat_core::parser::DocxParser::new().parse_bytes(bytes).unwrap();
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id: *project_id,
            filename: path.file_name().unwrap().to_string_lossy().into_owned(),
            format: FileFormat::Docx,
            relative_path: PathBuf::from(path.file_name().unwrap()),
            imported_at: chrono::Utc::now(),
            modified_at: chrono::Utc::now(),
            stats: FileStats::default(),
            metadata: parsed.metadata.properties.clone(),
        };
        ProjectRepository::new(&rt.db).add_file(&file).unwrap();
        let segments = parsed_to_segments(&parsed, file.id, *project_id);
        SegmentRepository::new(&rt.db).bulk_insert_segments(&segments).unwrap();
        file.id
    }

    fn only_file_id(rt: &Runtime, project_id: &Uuid) -> Uuid {
        ProjectRepository::new(&rt.db)
            .list_files(project_id)
            .expect("list files")[0]
            .id
    }

    async fn export(rt: &Runtime, file_id: &Uuid, to: &Path, format: &str) -> String {
        FileArgs {
            cmd: FileCommand::Export {
                file_id: file_id.to_string(),
                output_path: to.to_string_lossy().into_owned(),
                format: format.to_string(),
            },
        }
        .run(rt)
        .await
        .expect("export failed");
        fs::read_to_string(to).expect("exported file is not readable")
    }

    /// Import a VTT carrying `<v Speaker>` cues, export it, and check that both
    /// halves of what the parser observed came back out.
    ///
    /// Export used to hardcode `speaker: None` and an empty property map, so
    /// the timecodes were replaced by a synthesized 5-second ladder starting at
    /// zero and every cue's real timing was lost. Nothing compensated for it:
    /// the VTT writer's fallback is silent by construction, which is why a
    /// lossy write-back looked like a working one.
    #[tokio::test]
    async fn vtt_speakers_and_timecodes_survive_the_export() {
        let tmp = TempDir::new("vtt-export");
        let rt = runtime();
        let project_id = make_project(&rt, tmp.path());

        let file = tmp.path().join("scene.vtt");
        fs::write(&file, VTT_WITH_SPEAKERS).unwrap();
        import(&rt, &project_id, &file).await;

        let file_id = only_file_id(&rt, &project_id);
        let out = tmp.path().join("exported.vtt");
        let written = export(&rt, &file_id, &out, "vtt").await;

        // The real timings, not the ladder the writer invents when the
        // properties are missing.
        assert!(
            written.contains("00:00:01.000 --> 00:00:03.000")
                && written.contains("00:00:03.500 --> 00:00:05.000")
                && written.contains("00:00:05.500 --> 00:00:07.000")
                && written.contains("00:00:07.500 --> 00:00:09.000"),
            "cue timings did not survive the export:\n{written}",
        );
        assert!(
            !written.contains("00:00:00.000 --> 00:00:04.000"),
            "the export synthesized timecodes instead of using the stored ones:\n{written}",
        );

        // The voice spans are part of the cue text, which is stored verbatim,
        // so they come back with it.
        assert!(written.contains("<v Miyako>おはよう。"), "{written}");
        assert!(written.contains("<v Miyako>またね。"), "{written}");

        // And the file re-parses to exactly the same segments it was built
        // from: same sources, same speakers, same timings.
        let reparsed = housecat_core::parser::VttParser::new()
            .parse_file(&out)
            .expect("the exported VTT does not re-parse");
        let original = housecat_core::parser::VttParser::new()
            .parse_file(&file)
            .expect("fixture does not parse");

        assert_eq!(reparsed.segments.len(), original.segments.len());
        for (before, after) in original.segments.iter().zip(reparsed.segments.iter()) {
            assert_eq!(after.source, before.source, "cue text changed");
            assert_eq!(after.speaker, before.speaker, "speaker changed");
            assert_eq!(
                after.properties.get("timecode_start"),
                before.properties.get("timecode_start"),
            );
            assert_eq!(
                after.properties.get("timecode_end"),
                before.properties.get("timecode_end"),
            );
        }
    }

    /// The same trip for the dominant game-script deliverable: `ID, Speaker,
    /// JP, EN` in a spreadsheet.
    ///
    /// The speaker column is opt-in, so this drives the parser directly rather
    /// than through `file import` (which builds a bare `CsvParser`), and pushes
    /// the result through the same database projection both shells use.
    #[test]
    fn csv_speaker_column_survives_the_database_projection() {
        use housecat_core::models::FileFormat;
        use housecat_core::parser::csv::{game_script_parser, CsvParser};
        use housecat_core::parser::segments_to_parsed_file;

        const GAME_SCRIPT: &str = "id,speaker,jp,en\r\n\
SC01_0010,ミヤコ,\"あら、いらっしゃい。\",\r\n\
SC01_0020,???,「……」,\r\n\
SC01_0030,,ナレーション行です。,\r\n";

        let parsed = game_script_parser()
            .parse_bytes(GAME_SCRIPT.as_bytes())
            .unwrap();

        let segments = parsed_to_segments(&parsed, Uuid::new_v4(), Uuid::new_v4());
        assert_eq!(
            segments
                .iter()
                .map(|s| s.speaker_raw.as_deref())
                .collect::<Vec<_>>(),
            vec![Some("ミヤコ"), Some("???"), None],
        );

        // Back out again, through the projection export uses.
        let exported =
            segments_to_parsed_file(&segments, FileFormat::Csv, "script.csv", &Default::default())
                .unwrap();
        assert_eq!(
            exported
                .segments
                .iter()
                .map(|s| s.speaker.as_deref())
                .collect::<Vec<_>>(),
            vec![Some("ミヤコ"), Some("???"), None],
            "export dropped the speaker column",
        );

        // Every verbatim field the parser retained for byte-exact write-back
        // is still there, so the untranslated columns are not reconstructed
        // from guesses.
        assert_eq!(
            exported.segments[0].properties.get("csv_field_0").map(String::as_str),
            Some("SC01_0010"),
        );
        assert_eq!(
            exported.segments[0].properties.get("csv_field_1").map(String::as_str),
            Some("ミヤコ"),
        );
        assert_eq!(
            exported.segments[0].properties.get("csv_eol").map(String::as_str),
            Some("\r\n"),
        );

        // Rendered with the same column map, the rows come back unchanged —
        // including the CRLF terminators and the quoting of row 1.
        let rendered = game_script_parser().render(&exported);
        assert!(
            rendered.contains("SC01_0010,ミヤコ,\"あら、いらっしゃい。\",\r\n"),
            "the row was not reproduced verbatim:\n{rendered}",
        );
        assert!(rendered.contains("SC01_0020,???,「……」,\r\n"), "{rendered}");

        let reparsed = game_script_parser().parse_bytes(rendered.as_bytes()).unwrap();
        assert_eq!(reparsed.segments[0].speaker.as_deref(), Some("ミヤコ"));
        assert_eq!(reparsed.segments[0].source, "あら、いらっしゃい。");
        assert_eq!(reparsed.segments[1].speaker.as_deref(), Some("???"));
        assert_eq!(reparsed.segments[2].speaker, None);

        // A bare writer — what `write_file_by_format` builds — reads the column
        // map off the file it was parsed with, so it does not clobber columns
        // 0 and 1. The file-level metadata is not persisted in the database,
        // which is why this is asserted on the parser's own round trip.
        assert_eq!(CsvParser::new().render(&parsed), GAME_SCRIPT);
    }

    /// The regression that covers every existing user file: a file with no
    /// speaker data anywhere exports byte-for-byte what it exported before the
    /// export path learned about speakers and properties.
    ///
    /// The three format families are all represented: one that reads no
    /// per-segment properties at all (XLIFF, JSON), and one that does (VTT).
    /// For the first two the bytes are unchanged, character for character. For
    /// VTT the timings are now the file's own instead of a synthesized ladder —
    /// that is the properties fix working, and it is speaker-independent.
    #[tokio::test]
    async fn speakerless_export_is_unchanged() {
        let tmp = TempDir::new("speakerless-export");
        let rt = runtime();
        let project_id = make_project(&rt, tmp.path());

        let file = tmp.path().join("scene.vtt");
        fs::write(&file, VTT_WITHOUT_SPEAKERS).unwrap();
        import(&rt, &project_id, &file).await;
        let file_id = only_file_id(&rt, &project_id);

        // --- Formats that read no per-segment properties: byte-identical.
        // These strings were captured from the exporter before this change.
        //
        // Updated by L06-05. The captured XLIFF encoded two defects rather
        // than any speaker behaviour: it had no `source-language`, which
        // XLIFF 1.2 makes a required attribute of <file> (the pair now comes
        // from the project this file belongs to), and it wrote
        // `<target></target>` for segments that have no target at all,
        // putting empty translations into the client's document. The segment
        // text, ids and order — what this test is about — are unchanged.
        let xliff = export(&rt, &file_id, &tmp.path().join("out.xlf"), "xliff").await;
        assert_eq!(
            xliff,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n  \
             <file source-language=\"ja\" target-language=\"en\" datatype=\"plaintext\" \
             original=\"scene.vtt\">\n    \
             <body>\n      \
             <trans-unit id=\"1\">\n        \
             <source>おはよう。</source>\n      \
             </trans-unit>\n      \
             <trans-unit id=\"2\">\n        \
             <source>The wind picked up.</source>\n      \
             </trans-unit>\n      \
             <trans-unit id=\"3\">\n        \
             <source>またね。</source>\n      \
             </trans-unit>\n      \
             <trans-unit id=\"4\">\n        \
             <source>Hello.\nHi.</source>\n      \
             </trans-unit>\n    \
             </body>\n  \
             </file>\n\
             </xliff>",
        );

        let json = export(&rt, &file_id, &tmp.path().join("out.json"), "json").await;
        assert_eq!(
            json,
            "{\n  \"1\": \"おはよう。\",\n  \"2\": \"The wind picked up.\",\n  \
             \"3\": \"またね。\",\n  \"4\": \"Hello.\\nHi.\"\n}",
        );

        // --- VTT: no speaker artifacts anywhere, and the cue text is exactly
        // what went in.
        let vtt = export(&rt, &file_id, &tmp.path().join("out.vtt"), "vtt").await;
        assert!(
            !vtt.contains("<v"),
            "a speakerless file grew a voice span on export:\n{vtt}",
        );
        // Byte-identical to what was imported, which is what "unchanged"
        // means here. This writer patches cue text into the original
        // document rather than regenerating one, so cue identifiers, blank
        // lines and the trailing newline all survive exactly as authored.
        assert_eq!(
            vtt, VTT_WITHOUT_SPEAKERS,
            "a speakerless VTT round trip must return the file it was given",
        );
    }

    /// `file export-preserved` reaches the service: a legacy DOCX import is
    /// refused with `legacy_project` naming the conversion entry, nothing
    /// is written, and the ordinary `file export` DOCX refusal is unchanged.
    #[tokio::test]
    async fn export_preserved_reaches_the_service_and_export_is_untouched() {
        const DOCX: &[u8] =
            include_bytes!("../../../../tests/fixtures/docx-target-graph/target-graph.docx");
        let tmp = TempDir::new("docx-preserved");
        let rt = runtime();
        let project_id = make_project(&rt, tmp.path());
        let file = tmp.path().join("legacy.docx");
        fs::write(&file, DOCX).unwrap();
        // A project imported before preserved delivery: the legacy string
        // parser's rows, seeded directly. `file import` no longer produces
        // them (L00-02, item 2); the scenario it proved is unchanged.
        let file_id = seed_legacy_docx(&rt, &project_id, &file, DOCX);
        let out = tmp.path().join("out.docx");

        let error = FileArgs {
            cmd: FileCommand::ExportPreserved {
                file_id: file_id.to_string(),
                output_path: out.to_string_lossy().into_owned(),
            },
        }
        .run(&rt)
        .await
        .unwrap_err()
        .to_string();
        assert!(error.starts_with("legacy_project: "), "{error}");
        assert!(error.contains("convert_legacy_docx_project"), "{error}");
        assert!(!out.exists());

        let error = FileArgs {
            cmd: FileCommand::Export {
                file_id: file_id.to_string(),
                output_path: out.to_string_lossy().into_owned(),
                format: "docx".into(),
            },
        }
        .run(&rt)
        .await
        .unwrap_err()
        .to_string();
        assert_eq!(error, "Unsupported export format: docx");
        assert!(!out.exists());
    }

    /// Cross-format subtitle export must not leak one format's millisecond
    /// separator into the other. Only reachable now that properties survive:
    /// before, both writers always synthesized their own timecodes.
    #[tokio::test]
    async fn exporting_a_vtt_as_srt_writes_srt_timecodes() {
        let tmp = TempDir::new("vtt-as-srt");
        let rt = runtime();
        let project_id = make_project(&rt, tmp.path());

        let file = tmp.path().join("scene.vtt");
        fs::write(&file, VTT_WITHOUT_SPEAKERS).unwrap();
        import(&rt, &project_id, &file).await;
        let file_id = only_file_id(&rt, &project_id);

        let srt = export(&rt, &file_id, &tmp.path().join("out.srt"), "srt").await;
        assert!(
            srt.contains("00:00:01,000 --> 00:00:03,000"),
            "SRT export did not use SRT timecodes:\n{srt}",
        );
        for line in srt.lines().filter(|l| l.contains("-->")) {
            assert!(
                !line.contains('.'),
                "a WebVTT millisecond separator reached an SRT file: {line}",
            );
        }
    }
}

#[cfg(test)]
mod docx_import_tests {
    //! Packet L00-02, item 2: `file import` of a `.docx` yields a preserved
    //! epoch and bound segments; a second import is refused naming it.

    use std::sync::Arc;

    use uuid::Uuid;

    use super::*;
    use housecat_core::models::{LanguageCode, Project};
    use housecat_core::AppState;

    const DOCX: &[u8] = include_bytes!("../../../../tests/fixtures/docx-target-graph/target-graph.docx");

    fn runtime() -> Runtime {
        let db = Arc::new(Database::in_memory().expect("in-memory database"));
        Runtime {
            state: AppState { db: Arc::clone(&db) },
            db,
        }
    }

    fn count(db: &Database, sql: &str, id: &Uuid) -> i64 {
        db.get().unwrap().query_row(sql, [id.to_string()], |row| row.get(0)).unwrap()
    }

    #[tokio::test]
    async fn import_routes_docx_to_the_preserved_service() {
        let dir = std::env::temp_dir().join(format!("housecat-cli-docx-{}-{}", std::process::id(), Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("doc.docx");
        std::fs::write(&source, DOCX).unwrap();
        let rt = runtime();
        let project = Project::new(
            "docx".into(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
            dir.clone(),
        );
        ProjectRepository::new(&rt.db).create_project(&project).unwrap();
        FileArgs {
            cmd: FileCommand::Import {
                project_id: project.id.to_string(),
                file_path: source.to_string_lossy().into_owned(),
            },
        }
        .run(&rt)
        .await
        .unwrap();
        let file_id: String = rt
            .db
            .get()
            .unwrap()
            .query_row("SELECT id FROM project_files WHERE project_id = ?", [project.id.to_string()], |row| row.get(0))
            .unwrap();
        let file_id = Uuid::parse_str(&file_id).unwrap();
        assert_eq!(count(&rt.db, "SELECT COUNT(*) FROM preserved_documents WHERE file_id = ? AND role = 'current'", &file_id), 1);
        assert!(count(&rt.db, "SELECT COUNT(*) FROM segments WHERE file_id = ?", &file_id) > 0);
        assert_eq!(
            count(&rt.db, "SELECT COUNT(*) FROM segments WHERE file_id = ? AND (target_present <> 0 OR metadata NOT LIKE '%housecat:docx-unit%')", &file_id),
            0,
            "every segment is absent and bound; no legacy row"
        );
        // A second import is refused naming the epoch; nothing new is written.
        let error = FileArgs {
            cmd: FileCommand::Import {
                project_id: project.id.to_string(),
                file_path: source.to_string_lossy().into_owned(),
            },
        }
        .run(&rt)
        .await
        .unwrap_err()
        .to_string();
        assert!(error.starts_with("already_imported"), "{error}");
        assert_eq!(count(&rt.db, "SELECT COUNT(*) FROM project_files WHERE project_id = ?", &project.id), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
