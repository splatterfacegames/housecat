//! Importing and exporting a project file: one implementation for every front end.
//!
//! Before this module the desktop command, the CLI and the MCP tool each
//! carried their own copy of import, and the copies had drifted:
//!
//! | | desktop | CLI | MCP |
//! |---|---|---|---|
//! | file outside the project | copied in | referenced by absolute path | referenced by absolute path |
//! | same path imported twice | earlier import replaced | second file row added | second file row added |
//! | speaker tags resolved through aliases | **no** | yes | yes |
//! | staged in the project's git repository | yes | no | no |
//!
//! [`import_file`] does all of it in one place. The only thing a caller still
//! chooses is what to do with a file that lives outside the project
//! directory ([`OutsidePlacement`]), because the desktop app and the headless
//! tools have each promised their users a different answer and changing
//! either is a product decision, not a refactor.

use std::path::{Path, PathBuf};

use chrono::Utc;
use uuid::Uuid;

use crate::db::{Database, DbError, ProjectRepository, SegmentRepository};
use crate::git::GitRepo;
use crate::models::{FileFormat, FileStats, ProjectFile, Segment};
use crate::parser::{
    detect_format, parse_file_by_format, parsed_segment_to_model, ParsedFile, ParserError,
};
use crate::services::voice;

/// What to do with an imported file that is not inside the project directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutsidePlacement {
    /// Copy it into the project directory and work from the copy, so exports,
    /// checkpoints and git never touch the original. The desktop app's rule.
    CopyIntoProject,
    /// Leave it where it is and record its absolute path. The CLI's and the
    /// MCP server's rule.
    ReferenceInPlace,
}

/// Errors from [`import_file`].
#[derive(Debug, thiserror::Error)]
pub enum FileIoError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error(transparent)]
    Parser(#[from] ParserError),
    #[error("Project not found")]
    ProjectNotFound,
    #[error("Failed to create project directory")]
    CreateProjectDirectory(#[source] std::io::Error),
    #[error("Failed to copy imported file into project")]
    CopyIntoProject(#[source] std::io::Error),
    #[error("File not found")]
    FileNotFound,
    /// An export that cannot proceed; the text is shown to the user as is.
    #[error("{0}")]
    Export(String),
}

/// The result of an import.
#[derive(Debug, Clone)]
pub struct ImportedFile {
    pub file: ProjectFile,
    /// The segments as stored, in file order.
    pub segments: Vec<Segment>,
    pub source_lang: Option<String>,
    pub target_lang: Option<String>,
    /// File rows this import replaced (an earlier import of the same path).
    pub replaced_files: usize,
    /// Whether the project's copy was staged in its git repository.
    pub staged_in_git: bool,
    /// Set when speaker tags were present but alias resolution failed. The
    /// import itself succeeded; resolution can be run again.
    pub speaker_resolution_warning: Option<String>,
}

/// Import `path` into `project_id`.
///
/// Detects the format, parses, places the file ([`OutsidePlacement`]),
/// replaces any earlier import of the same stored path, stores the segments,
/// resolves speaker tags through the project's aliases, and stages the file
/// if the project directory is a git repository. Speaker resolution and
/// staging are best-effort: a failure there does not fail the import.
pub fn import_file(
    db: &Database,
    project_id: Uuid,
    path: &Path,
    placement: OutsidePlacement,
) -> Result<ImportedFile, FileIoError> {
    let format = detect_format(path);
    import_file_as(db, project_id, path, format, placement)
}

/// [`import_file`] with the format already decided.
pub fn import_file_as(
    db: &Database,
    project_id: Uuid,
    path: &Path,
    format: FileFormat,
    placement: OutsidePlacement,
) -> Result<ImportedFile, FileIoError> {
    let parsed = parse_file_by_format(path, format)?;

    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("unknown")
        .to_string();

    let project_repo = ProjectRepository::new(db);
    let project = project_repo
        .get_project(&project_id)?
        .ok_or(FileIoError::ProjectNotFound)?;

    let project_path = PathBuf::from(&project.path);
    let canonical_file = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let canonical_project = project_path
        .canonicalize()
        .unwrap_or_else(|_| project_path.clone());

    let stored_path = match canonical_file.strip_prefix(&canonical_project) {
        // Inside the project: store it relative, so the project can move.
        Ok(relative) => relative.to_path_buf(),
        Err(_) => match placement {
            OutsidePlacement::CopyIntoProject => {
                std::fs::create_dir_all(&project_path)
                    .map_err(FileIoError::CreateProjectDirectory)?;
                std::fs::copy(&canonical_file, project_path.join(&filename))
                    .map_err(FileIoError::CopyIntoProject)?;
                PathBuf::from(&filename)
            }
            OutsidePlacement::ReferenceInPlace => canonical_file.clone(),
        },
    };

    let now = Utc::now();
    let file = ProjectFile {
        id: Uuid::new_v4(),
        project_id,
        filename,
        format,
        relative_path: stored_path,
        imported_at: now,
        modified_at: now,
        stats: FileStats {
            total_segments: parsed.segments.len() as u32,
            translated_segments: parsed
                .segments
                .iter()
                .filter(|segment| !segment.target.is_empty())
                .count() as u32,
            total_words: 0,
            translated_words: 0,
        },
        // The parser's file-level metadata, kept so export can rebuild the
        // original document.
        metadata: parsed.metadata.properties.clone(),
    };

    // An earlier import of the same stored path is replaced, not duplicated.
    let segment_repo = SegmentRepository::new(db);
    let mut replaced_files = 0;
    for existing in project_repo
        .list_files(&project_id)?
        .iter()
        .filter(|existing| existing.relative_path == file.relative_path)
    {
        segment_repo.delete_segments_by_file(&existing.id)?;
        project_repo.delete_file(&existing.id)?;
        replaced_files += 1;
    }
    project_repo.add_file(&file)?;

    let segments: Vec<Segment> = parsed
        .segments
        .iter()
        .enumerate()
        .map(|(index, segment)| parsed_segment_to_model(file.id, project_id, index as u32, segment))
        .collect();
    segment_repo.bulk_insert_segments(&segments)?;

    // Skipped entirely when nothing carried a tag, so a file with no speaker
    // information costs no extra query.
    let speaker_resolution_warning = if segments.iter().any(|s| s.speaker_raw.is_some()) {
        voice::resolve_speakers(db, &project_id)
            .err()
            .map(|error| error.to_string())
    } else {
        None
    };

    // Staging is a convenience: the file stops showing as untracked.
    let staged_in_git = GitRepo::open(&project_path)
        .ok()
        .map(|repo| repo.stage_file(&project_path.join(&file.relative_path)).is_ok())
        .unwrap_or(false);

    Ok(ImportedFile {
        file,
        segments,
        source_lang: parsed.source_lang,
        target_lang: parsed.target_lang,
        replaced_files,
        staged_in_git,
        speaker_resolution_warning,
    })
}

// ============================================================
// Export
// ============================================================

/// The result of [`export_file`].
#[derive(Debug, Clone)]
pub struct ExportedFile {
    pub file: ProjectFile,
    pub segment_count: usize,
    /// Whether a missing import template was recovered from the project's
    /// copy of the file and stored, so the next export does not need the file.
    pub recovered_template: bool,
}

/// Export a file's segments to `output_path` in `format`.
///
/// `format` is a format id or extension (`srt`, `android_xml`, `md`, ...),
/// the same spellings every front end has always accepted.
///
/// Formats that rewrite strings in place need the imported file as a template,
/// so untranslated lines and non-translatable fields survive the export. The
/// template is only used when the export format is the file's own: a PO
/// file's stored template handed to the JSON writer fails the document
/// outright. A file imported before templates were stored has its template
/// recovered from the project's copy and persisted.
pub fn export_file(
    db: &Database,
    file_id: Uuid,
    output_path: &Path,
    format: &str,
) -> Result<ExportedFile, FileIoError> {
    let segments = SegmentRepository::new(db).list_segments_by_file(&file_id)?;
    let project_repo = ProjectRepository::new(db);
    let file = project_repo
        .get_file(&file_id)?
        .ok_or(FileIoError::FileNotFound)?;

    let requested = {
        let by_id = FileFormat::from_id(format);
        if by_id == FileFormat::Unknown {
            FileFormat::from_extension(format)
        } else {
            by_id
        }
    };
    // The stored metadata describes the document this file was imported
    // from, so it only applies when writing that same format back. Handing a
    // VTT file's template to the SRT writer asks it to patch cues into a
    // document it did not come from, and the writer refuses. (The desktop
    // command used to pass it regardless; the CLI withheld it. This is the
    // CLI's rule.)
    let same_format = requested == file.format;
    let stored_metadata = if same_format {
        file.metadata.clone()
    } else {
        Default::default()
    };
    let mut parsed = crate::parser::segments_to_parsed_file(
        &segments,
        file.format,
        &file.filename,
        &stored_metadata,
    )?;
    let mut recovered_template = false;
    if format_needs_source_template(format) && same_format {
        let project = project_repo
            .get_project(&file.project_id)?
            .ok_or(FileIoError::ProjectNotFound)?;
        let key = template_key(format);
        let (template, recovered) = export_template_for_file(&file, &project.path, format)?;
        if let Some(recovered) = recovered {
            project_repo.update_file_metadata(&file_id, &recovered)?;
            recovered_template = true;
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
                newline_style(&template).to_string(),
            );
        }
    }

    write_parsed_file(output_path, format, &parsed)?;
    Ok(ExportedFile {
        file,
        segment_count: segments.len(),
        recovered_template,
    })
}

fn template_key(format: &str) -> &'static str {
    if format == "lua" {
        crate::parser::lua_table::TEMPLATE_KEY
    } else {
        crate::parser::SOURCE_TEMPLATE_KEY
    }
}

fn newline_style(template: &str) -> &'static str {
    if template.contains("\r\n") {
        "crlf"
    } else {
        "lf"
    }
}

/// Return the persisted import template. Legacy rows without one are
/// recovered from the project copy and returned as metadata for persistence.
pub fn export_template_for_file(
    file: &ProjectFile,
    project_path: &Path,
    format: &str,
) -> Result<(String, Option<std::collections::HashMap<String, String>>), FileIoError> {
    let key = template_key(format);
    if let Some(template) = file
        .metadata
        .get(key)
        .filter(|template| !template.is_empty())
    {
        return Ok((template.clone(), None));
    }
    let source_path = project_path.join(&file.relative_path);
    let template = std::fs::read_to_string(&source_path).map_err(|_| {
        FileIoError::Export("Structured export requires the imported source template".to_string())
    })?;
    if template.is_empty() {
        return Err(FileIoError::Export(
            "Structured export source template is empty".to_string(),
        ));
    }
    let mut recovered = std::collections::HashMap::new();
    recovered.insert(key.to_string(), template.clone());
    if format != "lua" {
        recovered.insert(
            crate::parser::SOURCE_NEWLINE_KEY.to_string(),
            newline_style(&template).to_string(),
        );
    }
    Ok((template, Some(recovered)))
}

/// Whether `format`'s writer patches the imported document rather than
/// generating a new one.
pub fn format_needs_source_template(format: &str) -> bool {
    matches!(
        format,
        "lua" | "srt" | "vtt" | "markdown" | "md" | "yaml" | "yml" | "po" | "pot" | "properties"
            | "sdlxliff" | "html" | "htm" | "xhtml" | "xlf" | "xliff" | "resx" | "resw" | "json"
            | "android_xml" | "xml"
    )
}

/// Serialize a parsed file with the writer matching `format`.
pub fn write_parsed_file(path: &Path, format: &str, parsed: &ParsedFile) -> Result<(), FileIoError> {
    use crate::parser::{
        AndroidXmlParser, BilingualParser, CsvParser, HtmlParser, JsonI18nParser, LuaTableParser,
        MarkdownParser, PoParser, PropertiesParser, ResxParser, SdlXliffParser, SrtParser,
        VttParser, XliffParser, XlsxParser, YamlParser,
    };
    match format {
        "xliff" => XliffParser::new().write_file(path, parsed),
        "sdlxliff" => SdlXliffParser::new().write_file(path, parsed),
        "json" => JsonI18nParser::new().write_file(path, parsed),
        "srt" => SrtParser::new().write_file(path, parsed),
        "vtt" => VttParser::new().write_file(path, parsed),
        "markdown" | "md" => MarkdownParser::new().write_file(path, parsed),
        "yaml" | "yml" => YamlParser::new().write_file(path, parsed),
        "android_xml" | "androidxml" | "xml" => AndroidXmlParser::new().write_file(path, parsed),
        "po" | "pot" => PoParser::new().write_file(path, parsed),
        "resx" | "resw" => ResxParser::new().write_file(path, parsed),
        "properties" => PropertiesParser::new().write_file(path, parsed),
        "lua" => LuaTableParser::new().write_file(path, parsed),
        "html" | "htm" | "xhtml" => HtmlParser::new().write_file(path, parsed),
        "csv" => CsvParser::new().write_file(path, parsed),
        "xlsx" => XlsxParser::new().write_file(path, parsed),
        _ => {
            return Err(FileIoError::Export(format!(
                "Unsupported export format: {format}"
            )))
        }
    }
    .map_err(FileIoError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{LanguageCode, Project};

    struct Fixture {
        dir: tempfile::TempDir,
        db: Database,
        project_id: Uuid,
        project_dir: PathBuf,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let project_dir = dir.path().join("project");
        std::fs::create_dir_all(&project_dir).unwrap();
        let db = Database::new(dir.path().join("file_io.db")).unwrap();
        let project = Project::new(
            "file io".into(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
            project_dir.clone(),
        );
        ProjectRepository::new(&db).create_project(&project).unwrap();
        Fixture {
            dir,
            db,
            project_id: project.id,
            project_dir,
        }
    }

    const SRT: &str = "1\n00:00:01,000 --> 00:00:02,000\nHello.\n\n2\n00:00:03,000 --> 00:00:04,000\nGoodbye.\n";

    #[test]
    fn a_file_outside_the_project_is_copied_in_when_asked() {
        let f = fixture();
        let outside = f.dir.path().join("elsewhere").join("subs.srt");
        std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
        std::fs::write(&outside, SRT).unwrap();

        let imported =
            import_file(&f.db, f.project_id, &outside, OutsidePlacement::CopyIntoProject).unwrap();
        assert_eq!(imported.file.format, FileFormat::Srt);
        assert_eq!(imported.file.relative_path, PathBuf::from("subs.srt"));
        assert_eq!(std::fs::read_to_string(f.project_dir.join("subs.srt")).unwrap(), SRT);
        // The original is untouched.
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), SRT);
        let sources: Vec<&str> = imported.segments.iter().map(|s| s.source.as_str()).collect();
        assert_eq!(sources, ["Hello.", "Goodbye."]);
        assert_eq!(imported.file.stats.total_segments, 2);
        assert_eq!(imported.replaced_files, 0);

        let stored = SegmentRepository::new(&f.db)
            .list_segments_by_file(&imported.file.id)
            .unwrap();
        assert_eq!(stored.len(), 2);
    }

    #[test]
    fn a_file_outside_the_project_is_referenced_in_place_when_asked() {
        let f = fixture();
        let outside = f.dir.path().join("subs.srt");
        std::fs::write(&outside, SRT).unwrap();

        let imported =
            import_file(&f.db, f.project_id, &outside, OutsidePlacement::ReferenceInPlace).unwrap();
        assert_eq!(imported.file.relative_path, outside.canonicalize().unwrap());
        assert!(!f.project_dir.join("subs.srt").exists());
    }

    #[test]
    fn a_file_inside_the_project_is_stored_relative_under_either_placement() {
        for placement in [
            OutsidePlacement::CopyIntoProject,
            OutsidePlacement::ReferenceInPlace,
        ] {
            let f = fixture();
            let inside = f.project_dir.join("sub").join("subs.srt");
            std::fs::create_dir_all(inside.parent().unwrap()).unwrap();
            std::fs::write(&inside, SRT).unwrap();
            let imported = import_file(&f.db, f.project_id, &inside, placement).unwrap();
            assert_eq!(
                imported.file.relative_path,
                PathBuf::from("sub").join("subs.srt")
            );
        }
    }

    #[test]
    fn importing_the_same_path_again_replaces_the_earlier_import() {
        let f = fixture();
        let inside = f.project_dir.join("subs.srt");
        std::fs::write(&inside, SRT).unwrap();
        let first =
            import_file(&f.db, f.project_id, &inside, OutsidePlacement::ReferenceInPlace).unwrap();
        let second =
            import_file(&f.db, f.project_id, &inside, OutsidePlacement::ReferenceInPlace).unwrap();
        assert_eq!(second.replaced_files, 1);
        let files = ProjectRepository::new(&f.db).list_files(&f.project_id).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].id, second.file.id);
        assert!(SegmentRepository::new(&f.db)
            .list_segments_by_file(&first.file.id)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn a_missing_project_and_an_unparseable_file_are_named_errors() {
        let f = fixture();
        let inside = f.project_dir.join("subs.srt");
        std::fs::write(&inside, SRT).unwrap();
        assert!(matches!(
            import_file(&f.db, Uuid::new_v4(), &inside, OutsidePlacement::CopyIntoProject),
            Err(FileIoError::ProjectNotFound)
        ));
        let unknown = f.project_dir.join("notes.unknownext");
        std::fs::write(&unknown, "x").unwrap();
        assert!(matches!(
            import_file(&f.db, f.project_id, &unknown, OutsidePlacement::CopyIntoProject),
            Err(FileIoError::Parser(_))
        ));
        // Neither attempt left a file row behind.
        assert!(ProjectRepository::new(&f.db)
            .list_files(&f.project_id)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn an_import_into_a_git_project_is_staged() {
        let f = fixture();
        GitRepo::init(&f.project_dir).unwrap();
        let outside = f.dir.path().join("subs.srt");
        std::fs::write(&outside, SRT).unwrap();
        let imported =
            import_file(&f.db, f.project_id, &outside, OutsidePlacement::CopyIntoProject).unwrap();
        assert!(imported.staged_in_git);

        let plain = fixture();
        let outside = plain.dir.path().join("subs.srt");
        std::fs::write(&outside, SRT).unwrap();
        let imported = import_file(
            &plain.db,
            plain.project_id,
            &outside,
            OutsidePlacement::CopyIntoProject,
        )
        .unwrap();
        assert!(!imported.staged_in_git);
    }

    const VTT: &str = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello.\n\n00:00:03.000 --> 00:00:04.000\nGoodbye.\n";

    #[test]
    fn an_untouched_file_exports_byte_for_byte_in_its_own_format() {
        let f = fixture();
        let inside = f.project_dir.join("subs.srt");
        std::fs::write(&inside, SRT).unwrap();
        let imported =
            import_file(&f.db, f.project_id, &inside, OutsidePlacement::CopyIntoProject).unwrap();
        let out = f.dir.path().join("out.srt");
        let exported = export_file(&f.db, imported.file.id, &out, "srt").unwrap();
        assert_eq!(exported.segment_count, 2);
        assert!(!exported.recovered_template);
        assert_eq!(std::fs::read_to_string(&out).unwrap(), SRT);
    }

    #[test]
    fn a_cross_format_export_does_not_hand_the_writer_the_wrong_template() {
        // The desktop command used to pass a file's stored template to
        // whatever writer was asked for; the SRT writer then refused a VTT
        // document ("template cue structure does not match").
        let f = fixture();
        let inside = f.project_dir.join("scene.vtt");
        std::fs::write(&inside, VTT).unwrap();
        let imported =
            import_file(&f.db, f.project_id, &inside, OutsidePlacement::CopyIntoProject).unwrap();
        let out = f.dir.path().join("scene.srt");
        export_file(&f.db, imported.file.id, &out, "srt").expect("vtt exports as srt");
        let srt = std::fs::read_to_string(&out).unwrap();
        assert!(srt.contains("00:00:01,000 --> 00:00:02,000"), "{srt}");
        assert!(srt.contains("Hello."));
        assert!(!srt.contains("WEBVTT"));
    }

    #[test]
    fn export_errors_are_named() {
        let f = fixture();
        let out = f.dir.path().join("out.srt");
        assert!(matches!(
            export_file(&f.db, Uuid::new_v4(), &out, "srt"),
            Err(FileIoError::FileNotFound)
        ));
        let inside = f.project_dir.join("subs.srt");
        std::fs::write(&inside, SRT).unwrap();
        let imported =
            import_file(&f.db, f.project_id, &inside, OutsidePlacement::CopyIntoProject).unwrap();
        let error = export_file(&f.db, imported.file.id, &out, "not-a-format").unwrap_err();
        assert_eq!(error.to_string(), "Unsupported export format: not-a-format");
        assert!(!out.exists());
    }

    #[test]
    fn a_legacy_row_without_a_template_recovers_it_from_the_project_copy() {
        let f = fixture();
        let inside = f.project_dir.join("subs.srt");
        std::fs::write(&inside, SRT).unwrap();
        let imported =
            import_file(&f.db, f.project_id, &inside, OutsidePlacement::CopyIntoProject).unwrap();
        // A row from before templates were stored.
        ProjectRepository::new(&f.db)
            .update_file_metadata(&imported.file.id, &Default::default())
            .unwrap();
        let out = f.dir.path().join("out.srt");
        let exported = export_file(&f.db, imported.file.id, &out, "srt").unwrap();
        assert!(exported.recovered_template);
        assert_eq!(std::fs::read_to_string(&out).unwrap(), SRT);
        // The second export finds it stored.
        let again = export_file(&f.db, imported.file.id, &out, "srt").unwrap();
        assert!(!again.recovered_template);
    }
}
