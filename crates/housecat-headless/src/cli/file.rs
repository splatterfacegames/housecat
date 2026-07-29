use clap::{Args, Subcommand};
use std::path::PathBuf;
use uuid::Uuid;
use housecat_core::Database;
use housecat_core::db::{ProjectRepository, SegmentRepository};
use housecat_core::models::{Segment, SegmentStatus};
use housecat_core::parser::{
    BilingualParser, detect_format, parse_file_by_format,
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
fn parsed_to_segments(parsed: &ParsedFile, file_id: Uuid, project_id: Uuid) -> Vec<Segment> {
    parsed
        .segments
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut segment = Segment::new(file_id, project_id, i as u32, s.source.clone());
            segment.target = s.target.clone();
            if !s.target.is_empty() {
                segment.status = SegmentStatus::Translated;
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
        eprintln!("Warning: speaker alias resolution failed after import: {}", e);
    }
}

impl FileArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        match &self.cmd {
            FileCommand::Import { project_id, file_path } => {
                let project_uuid = Uuid::parse_str(project_id)?;
                let path = PathBuf::from(file_path);
                let format = detect_format(&path);
                let parsed = parse_file_by_format(&path, format).map_err(|e| anyhow::anyhow!("{}", e))?;

                let filename = path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown")
                    .to_string();

                let project_repo = ProjectRepository::new(&rt.db);
                let project = project_repo.get_project(&project_uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("Project not found"))?;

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
                        translated_segments: parsed.segments.iter().filter(|s| !s.target.is_empty()).count() as u32,
                        total_words: 0,
                        translated_words: 0,
                    },
                };

                project_repo.add_file(&project_file)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                let segments = parsed_to_segments(&parsed, project_file.id, project_uuid);

                let segment_repo = SegmentRepository::new(&rt.db);
                segment_repo.bulk_insert_segments(&segments)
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
                    metadata: Default::default(),
                };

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

                for file_info in files {
                    let segments = segment_repo.list_segments_by_file(&file_info.id)
                        .map_err(|e| anyhow::anyhow!("{}", e))?;
                    let parsed = housecat_core::parser::segments_to_parsed_file(
                        &segments, file_info.format, &file_info.filename,
                    );
                    let full_path = PathBuf::from(&project.path).join(&file_info.relative_path);
                    if housecat_core::parser::write_file_by_format(&full_path, &parsed).is_ok() {
                        saved_count += 1;
                    }
                }
                println!("{}", serde_json::json!({ "saved": saved_count }));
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
                state: None,
                notes: Vec::new(),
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
    }
}
