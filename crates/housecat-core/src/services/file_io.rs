//! Importing and exporting a project file: one implementation for every front end.
//!
//! Before this module the desktop command, the CLI and the MCP tool each
//! carried their own copy of import, and the copies had drifted:
//!
//! | | desktop | CLI | MCP |
//! |---|---|---|---|
//! | file outside the project | copied in | referenced by absolute path | referenced by absolute path |
//! | same path imported twice | reconciled | second file row added | second file row added |
//! | speaker tags resolved through aliases | **no** | yes | yes |
//! | staged in the project's git repository | yes | no | no |
//!
//! [`import_file`] does all of it in one place: a `.docx` goes to the preserved
//! DOCX service, everything else is parsed and segmented by the project's
//! rules, and a path the project already holds is *reconciled*
//! ([`crate::services::reconcile`]) rather than replaced, so importing an
//! updated file never deletes a translation. The only thing a caller still
//! chooses is what to do with a file that lives outside the project
//! directory ([`OutsidePlacement`]), because the desktop app and the headless
//! tools have each promised their users a different answer and changing
//! either is a product decision, not a refactor.

use std::path::{Path, PathBuf};

use chrono::Utc;
use uuid::Uuid;

use crate::db::{Commit, Database, DbError, ProjectRepository, SegmentRepository};
use crate::git::GitRepo;
use crate::models::{FileFormat, FileStats, ProjectFile, Segment};
use crate::db::archive_store::AssetStore;
use crate::services::assets::AssetProducers;
use crate::models::{ActorId, OperationId};
use crate::parser::{detect_format, parsed_segment_to_model, ParsedFile, ParserError};
use crate::services::docx_delivery::{self, DocxDeliveryError, DocxImportReceipt};
use crate::services::reconcile::{self, ReconcileError, ReconcileReceipt, ReconcileRequest};
use crate::services::segmentation::{self, SegmentationError};
use crate::services::variant::{self, VariantServiceError};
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
    /// The file's bytes could not be read to be kept as the project's record
    /// of the source. Nothing was imported.
    #[error("Failed to read the file to record its source: {0}")]
    ReadSource(#[source] std::io::Error),
    /// The file was not the same before and after it was parsed, so what was
    /// parsed is not known to be what would be recorded. Nothing was
    /// imported.
    #[error("{0} changed while it was being read; nothing was imported. Import it again once it is no longer being written")]
    SourceChanged(String),
    /// The asset store refused the record of the file's source. No file row
    /// or segment was stored, and a copy this import placed in the project
    /// folder was removed again (a file it replaced there is not put back).
    #[error("Failed to record the imported file's source, so it was not imported: {0}")]
    RecordSource(#[from] crate::db::archive_store::ArchiveStoreError),
    /// An export that cannot proceed; the text is shown to the user as is.
    #[error("{0}")]
    Export(String),
    /// The project's segmentation rules refused the file.
    #[error("{}: {}", .0.code(), .0)]
    Segmentation(#[from] SegmentationError),
    /// Reconciling against the stored segments failed; nothing was changed.
    #[error("{}: {}", .0.code(), .0)]
    Reconcile(#[from] ReconcileError),
    /// The preserved DOCX service refused the document.
    #[error("{}: {}", .0.code(), .0)]
    Docx(#[from] DocxDeliveryError),
    #[error(transparent)]
    Variant(#[from] VariantServiceError),
    /// A preview was asked of an import that cannot be rolled back.
    #[error("this import cannot be previewed: {0}")]
    NoPreview(&'static str),
    /// The path is already in the project under a different format.
    #[error(
        "format_changed: {filename} was imported as {stored:?} and this file parses as {incoming:?}; remove the file from the project before importing a different format"
    )]
    FormatChanged {
        filename: String,
        stored: FileFormat,
        incoming: FileFormat,
    },
}

/// The result of an import.
#[derive(Debug, Clone)]
pub struct ImportedFile {
    pub file: ProjectFile,
    /// The segments as stored, in file order.
    pub segments: Vec<Segment>,
    pub source_lang: Option<String>,
    pub target_lang: Option<String>,
    /// Whether the project's copy was staged in its git repository.
    pub staged_in_git: bool,
    /// Set when speaker tags were present but alias resolution failed. The
    /// import itself succeeded; resolution can be run again.
    pub speaker_resolution_warning: Option<String>,
}

/// What [`import_file`] did with the path it was given.
#[derive(Debug, Clone)]
pub enum ImportOutcome {
    /// A file the project did not hold: parsed, stored, speakers resolved.
    New(Box<ImportedFile>),
    /// The project already held this path, so the updated file was reconciled
    /// against the stored segments. Nothing the translator did was deleted.
    Reconciled(Box<ReconcileReceipt>),
    /// A `.docx`, registered through the preserved DOCX service.
    PreservedDocx(Box<DocxImportReceipt>),
}

impl ImportOutcome {
    pub fn file_id(&self) -> Uuid {
        match self {
            Self::New(imported) => imported.file.id,
            Self::Reconciled(receipt) => receipt.file_id,
            Self::PreservedDocx(receipt) => receipt.file_id,
        }
    }

    pub fn filename(&self) -> String {
        match self {
            Self::New(imported) => imported.file.filename.clone(),
            Self::Reconciled(receipt) => receipt.filename.clone(),
            Self::PreservedDocx(receipt) => receipt
                .relative_path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("unknown")
                .to_string(),
        }
    }

    pub fn segment_count(&self) -> usize {
        match self {
            Self::New(imported) => imported.segments.len(),
            Self::Reconciled(receipt) => receipt.segment_count,
            Self::PreservedDocx(receipt) => receipt.unit_count,
        }
    }

    pub fn source_lang(&self) -> Option<&str> {
        match self {
            Self::New(imported) => imported.source_lang.as_deref(),
            Self::Reconciled(receipt) => receipt.source_lang.as_deref(),
            Self::PreservedDocx(_) => None,
        }
    }

    pub fn target_lang(&self) -> Option<&str> {
        match self {
            Self::New(imported) => imported.target_lang.as_deref(),
            Self::Reconciled(receipt) => receipt.target_lang.as_deref(),
            Self::PreservedDocx(_) => None,
        }
    }

    /// The new file, when this import created one.
    pub fn into_new(self) -> Option<ImportedFile> {
        match self {
            Self::New(imported) => Some(*imported),
            _ => None,
        }
    }
}

/// Import `path` into `project_id`.
///
/// Detects the format. A `.docx` is registered through
/// [`docx_delivery::import_docx_preserved`]. Anything else is parsed and
/// segmented by the project's rules, placed ([`OutsidePlacement`]) and stored;
/// its speaker tags are resolved through the project's aliases, PO plural
/// forms become variant rows, and the file is staged if the project directory
/// is a git repository. A path the project already holds is reconciled
/// instead ([`reimport_file`]). Speaker resolution and staging are
/// best-effort: a failure there does not fail the import.
///
/// `actor` is recorded on the ledger operation when the import turns out to
/// be a reconciliation (`desktop:reimport`, `cli:reimport`, ...).
pub fn import_file(
    db: &Database,
    project_id: Uuid,
    path: &Path,
    placement: OutsidePlacement,
    actor: &str,
) -> Result<ImportOutcome, FileIoError> {
    import_file_with(db, project_id, path, placement, actor, Commit::Write)
}

/// [`import_file`], kept or previewed.
///
/// With [`Commit::RollBack`] nothing is written, to the database or to disk.
/// A path the project already holds is reconciled on a transaction that is
/// rolled back, so the receipt is exact. A new file is read, parsed and
/// segmented and every refusal an import can give is given; the function
/// then returns what it would store instead of storing it (the file id in
/// that outcome names nothing). A `.docx` has no preview:
/// [`FileIoError::NoPreview`].
pub fn import_file_with(
    db: &Database,
    project_id: Uuid,
    path: &Path,
    placement: OutsidePlacement,
    actor: &str,
    commit: Commit,
) -> Result<ImportOutcome, FileIoError> {
    let format = detect_format(path);
    import_file_as_with(db, project_id, path, format, placement, actor, commit)
}

/// [`import_file`] with the format already decided.
pub fn import_file_as(
    db: &Database,
    project_id: Uuid,
    path: &Path,
    format: FileFormat,
    placement: OutsidePlacement,
    actor: &str,
) -> Result<ImportOutcome, FileIoError> {
    import_file_as_with(db, project_id, path, format, placement, actor, Commit::Write)
}

/// [`import_file_with`] with the format already decided.
pub fn import_file_as_with(
    db: &Database,
    project_id: Uuid,
    path: &Path,
    format: FileFormat,
    placement: OutsidePlacement,
    actor: &str,
    commit: Commit,
) -> Result<ImportOutcome, FileIoError> {
    if format == FileFormat::Docx {
        if commit.is_preview() {
            return Err(FileIoError::NoPreview(
                "a Word document is registered with its original bytes in the asset store, which cannot be rolled back",
            ));
        }
        let store = AssetStore::for_database(db);
        let receipt = docx_delivery::import_docx_preserved(db, &store, project_id, path)?;
        stage_in_git(db, project_id, &receipt.relative_path);
        return Ok(ImportOutcome::PreservedDocx(Box::new(receipt)));
    }

    // The project is loaded first because the segmentation rules live on it.
    // With the default (disabled) settings this is exactly
    // `parse_file_by_format`.
    let project_repo = ProjectRepository::new(db);
    let project = project_repo
        .get_project(&project_id)?
        .ok_or(FileIoError::ProjectNotFound)?;
    // The parsers read the path themselves, so the bytes kept as the file's
    // source are read here, before the parse, and again after it: only when
    // both reads agree are they known to be what was parsed. They are then
    // the bytes copied into the project and recorded in the asset store.
    // A file that cannot be read at all is the parser's to report.
    let read_before = std::fs::read(path);
    let parsed = segmentation::parse_and_segment(
        path,
        format,
        &project.settings.segmentation,
        project.source_lang.as_str(),
    )
    .map_err(|error| match error {
        SegmentationError::Parse(parser) => FileIoError::Parser(parser),
        other => FileIoError::Segmentation(other),
    })?;
    let source_bytes = read_before.map_err(FileIoError::ReadSource)?;
    if std::fs::read(path).map_err(FileIoError::ReadSource)? != source_bytes {
        return Err(FileIoError::SourceChanged(path.display().to_string()));
    }

    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("unknown")
        .to_string();

    let project_path = PathBuf::from(&project.path);
    let canonical_file = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let canonical_project = project_path
        .canonicalize()
        .unwrap_or_else(|_| project_path.clone());

    // The copy this import makes in the project folder, when it makes one
    // where no file was: removed again if the import then fails to store.
    let mut placed_copy: Option<PathBuf> = None;
    let stored_path = match canonical_file.strip_prefix(&canonical_project) {
        // Inside the project: store it relative, so the project can move.
        Ok(relative) => relative.to_path_buf(),
        Err(_) => match placement {
            OutsidePlacement::CopyIntoProject if commit.is_preview() => PathBuf::from(&filename),
            OutsidePlacement::CopyIntoProject => {
                std::fs::create_dir_all(&project_path)
                    .map_err(FileIoError::CreateProjectDirectory)?;
                let destination = project_path.join(&filename);
                let was_there = destination.exists();
                std::fs::write(&destination, &source_bytes).map_err(FileIoError::CopyIntoProject)?;
                if !was_there {
                    placed_copy = Some(destination);
                }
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
                .filter(|segment| segment.target_present)
                .count() as u32,
            total_words: 0,
            translated_words: 0,
        },
        // The parser's file-level metadata, kept so export can rebuild the
        // original document.
        metadata: parsed.metadata.properties.clone(),
    };

    // An earlier import of the same stored path is a *reimport*, not a
    // replacement. Deleting the file's segments here is how a translator lost
    // work by dragging an updated file in again.
    if let Some(existing) = project_repo
        .list_files(&project_id)?
        .into_iter()
        .find(|existing| existing.relative_path == file.relative_path)
    {
        if existing.format != format {
            return Err(FileIoError::FormatChanged {
                filename: existing.filename,
                stored: existing.format,
                incoming: format,
            });
        }
        return Ok(ImportOutcome::Reconciled(Box::new(reimport_file_with(
            db,
            existing.id,
            actor,
            commit,
        )?)));
    }

    let segments: Vec<Segment> = parsed
        .segments
        .iter()
        .enumerate()
        .map(|(index, segment)| parsed_segment_to_model(file.id, project_id, index as u32, segment))
        .collect();
    if commit.is_preview() {
        // Every refusal is behind us: what follows only stores what was
        // parsed. A preview stops here and says what would be stored.
        return Ok(ImportOutcome::New(Box::new(ImportedFile {
            file,
            segments,
            source_lang: parsed.source_lang,
            target_lang: parsed.target_lang,
            staged_in_git: false,
            speaker_resolution_warning: None,
        })));
    }
    // The file row and the bytes it was read from go in together: the asset
    // store keeps the source as the file's first generation, which is what a
    // project backup carries and a later reimport is compared against. The
    // store is the one beside the database, the same for every front end.
    let store = AssetStore::for_database(db);
    if let Err(error) = AssetProducers::new(db, &store).add_file_with_source(&file, &source_bytes) {
        if let Some(copy) = placed_copy {
            let _ = std::fs::remove_file(copy);
        }
        return Err(error.into());
    }
    let segment_repo = SegmentRepository::new(db);
    segment_repo.bulk_insert_segments(&segments)?;

    // Every plural form becomes a real, editable variant. The rows carry a
    // foreign key to segments(id), so this cannot run before the insert.
    variant::index_po_file_variants(db, file.id)?;

    // Skipped entirely when nothing carried a tag, so a file with no speaker
    // information costs no extra query.
    let speaker_resolution_warning = if segments.iter().any(|s| s.speaker_raw.is_some()) {
        voice::resolve_speakers(db, &project_id)
            .err()
            .map(|error| error.to_string())
    } else {
        None
    };

    let staged_in_git = stage_in_git(db, project_id, &file.relative_path);

    Ok(ImportOutcome::New(Box::new(ImportedFile {
        file,
        segments,
        source_lang: parsed.source_lang,
        target_lang: parsed.target_lang,
        staged_in_git,
        speaker_resolution_warning,
    })))
}

/// Stage the project's copy of a file so git stops showing it as untracked.
/// A convenience: `false` when the project is not a repository or staging
/// failed, never an error.
fn stage_in_git(db: &Database, project_id: Uuid, relative_path: &Path) -> bool {
    let Ok(Some(project)) = ProjectRepository::new(db).get_project(&project_id) else {
        return false;
    };
    let project_path = PathBuf::from(&project.path);
    GitRepo::open(&project_path)
        .ok()
        .map(|repo| repo.stage_file(&project_path.join(relative_path)).is_ok())
        .unwrap_or(false)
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
    let xliff_family = |format: FileFormat| matches!(format, FileFormat::Xliff | FileFormat::Xliff2);
    let same_format =
        requested == file.format || (xliff_family(requested) && xliff_family(file.format));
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
    // A plural form is a variant row, not metadata: render what the rows say.
    variant::project_file_variants(db, &segments, &mut parsed)?;
    // A file imported before languages were persisted, or exported to a
    // different format (which drops the source format's properties), still
    // has a language pair to declare: the project's. A missing project row
    // does not fail the export here.
    let project = project_repo.get_project(&file.project_id)?;
    if let Some(project) = &project {
        crate::parser::apply_project_language_fallback(
            &mut parsed,
            project.source_lang.as_str(),
            project.target_lang.as_str(),
        );
    }
    let mut recovered_template = false;
    if format_needs_source_template(format) && same_format {
        let project = project.ok_or(FileIoError::ProjectNotFound)?;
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
        // A plain-text script: one unit per line, written back line for line.
        // (The MCP tool could export one until it moved onto this service;
        // the desktop and the CLI always refused it as an unsupported format.)
        "txt" => crate::parser::ScriptParser::new().write_file(path, parsed),
        _ => {
            return Err(FileIoError::Export(format!(
                "Unsupported export format: {format}"
            )))
        }
    }
    .map_err(FileIoError::from)
}

// ============================================================
// Reimport
// ============================================================

/// Read a project file from disk again without destroying the translator's
/// work.
///
/// A thin caller of [`reconcile::reconcile_file`], which every front end
/// reaches through here. Unchanged units keep their row, translation, status,
/// notes, lock, voice data and revision history; a unit whose source text
/// changed keeps its translation and is flagged for review; a unit that left
/// the file carrying work is retained in the operation ledger
/// ([`reconcile::retained_removals`]). It is one transaction and one ledger
/// operation, so a failure leaves the project exactly as it was.
///
/// This replaces the earlier stopgap that refused any reimport which would
/// have dropped a worked segment: reconciliation never drops one, so there is
/// nothing left to refuse.
pub fn reimport_file(
    db: &Database,
    file_id: Uuid,
    actor: &str,
) -> Result<ReconcileReceipt, FileIoError> {
    reimport_file_with(db, file_id, actor, Commit::Write)
}

/// [`reimport_file`], kept or rolled back: with [`Commit::RollBack`] the
/// receipt says what a reimport would do and nothing is written.
pub fn reimport_file_with(
    db: &Database,
    file_id: Uuid,
    actor: &str,
    commit: Commit,
) -> Result<ReconcileReceipt, FileIoError> {
    Ok(reconcile::reconcile_file_with(
        db,
        &ReconcileRequest {
            file_id,
            actor_id: ActorId(actor.to_string()),
            operation_id: OperationId(Uuid::new_v4()),
        },
        commit,
    )?)
}

/// The reconciliation receipt as every front end reports it: the receipt,
/// plus a `notice` when worked segments were set aside, saying how many and
/// how to restore them.
pub fn reimport_json(receipt: &ReconcileReceipt) -> serde_json::Result<serde_json::Value> {
    let mut value = serde_json::to_value(receipt)?;
    if let (Some(notice), Some(object)) = (set_aside_notice(receipt), value.as_object_mut()) {
        object.insert("notice".to_string(), serde_json::Value::String(notice));
    }
    Ok(value)
}

/// An import's outcome as every front end reports it.
///
/// A new file reports its id, name, segment count and source language. A
/// `.docx` reports the preserved service's receipt. A path the project
/// already held reports the same four keys plus the reconciliation receipt
/// under `reconciled`, so a caller can see that nothing was replaced.
pub fn import_outcome_json(outcome: &ImportOutcome) -> serde_json::Result<serde_json::Value> {
    match outcome {
        ImportOutcome::PreservedDocx(receipt) => serde_json::to_value(receipt),
        ImportOutcome::New(imported) => {
            if let Some(warning) = &imported.speaker_resolution_warning {
                // stderr: stdout is the JSON result (and the MCP transport).
                eprintln!("Warning: speaker alias resolution failed after import: {warning}");
            }
            Ok(serde_json::json!({
                "file_id": imported.file.id.to_string(),
                "filename": imported.file.filename,
                "segment_count": imported.segments.len(),
                "source_lang": imported.source_lang,
            }))
        }
        ImportOutcome::Reconciled(receipt) => Ok(serde_json::json!({
            "file_id": receipt.file_id.to_string(),
            "filename": receipt.filename,
            "segment_count": receipt.segment_count,
            "source_lang": receipt.source_lang,
            "reconciled": reimport_json(receipt)?,
        })),
    }
}

// ============================================================
// Segments a reimport set aside
// ============================================================

/// What [`restore_set_aside`] did, or with `dry_run` what it would do.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RestoreOutcome {
    pub file_id: Uuid,
    pub dry_run: bool,
    /// Whether anything was written. Always `false` for a dry run, and for a
    /// call that found nothing left to restore.
    pub changed: bool,
    /// Segments put back (empty for a dry run).
    pub restored: Vec<Uuid>,
    /// Segments a dry run found it would put back.
    pub would_restore: Vec<Uuid>,
    /// Requested segments that are already in the file.
    pub already_present: Vec<Uuid>,
    /// The ledger operation, when something was written.
    pub operation_id: Option<OperationId>,
}

/// The worked segments reimports have removed from a file and that can be
/// restored, newest removal first.
pub fn list_set_aside(
    db: &Database,
    file_id: Uuid,
) -> Result<Vec<reconcile::SetAsideSegment>, FileIoError> {
    // Name a missing file as that, rather than as an empty list.
    ProjectRepository::new(db)
        .get_file(&file_id)?
        .ok_or(FileIoError::FileNotFound)?;
    Ok(reconcile::set_aside_segments(db, file_id)?)
}

/// Restore segments a reimport set aside: all of them, or the ones named.
///
/// See [`reconcile::restore_removed_segments`]. With `dry_run` nothing is
/// written and `would_restore` says what a real call would put back; the same
/// refusals apply, so a dry run that succeeds predicts a real run that does.
/// A real call made twice changes nothing the second time.
pub fn restore_set_aside(
    db: &Database,
    file_id: Uuid,
    segment_ids: Option<&[Uuid]>,
    actor: &str,
    dry_run: bool,
) -> Result<RestoreOutcome, FileIoError> {
    if !dry_run {
        let receipt = reconcile::restore_removed_segments(
            db,
            file_id,
            segment_ids,
            &ActorId(actor.to_string()),
        )?;
        return Ok(RestoreOutcome {
            file_id,
            dry_run: false,
            changed: receipt.changed,
            operation_id: receipt.changed.then_some(receipt.operation_id),
            restored: receipt.restored,
            would_restore: Vec::new(),
            already_present: receipt.already_present,
        });
    }

    let available: Vec<Uuid> = list_set_aside(db, file_id)?
        .into_iter()
        .map(|entry| entry.segment.segment_id)
        .collect();
    let mut would_restore = Vec::new();
    let mut already_present = Vec::new();
    match segment_ids {
        None => would_restore = available,
        Some(ids) => {
            let in_file: std::collections::HashSet<Uuid> = SegmentRepository::new(db)
                .list_segments_by_file(&file_id)?
                .into_iter()
                .map(|segment| segment.id)
                .collect();
            for id in ids {
                if available.contains(id) {
                    if !would_restore.contains(id) {
                        would_restore.push(*id);
                    }
                } else if in_file.contains(id) {
                    already_present.push(*id);
                } else {
                    return Err(ReconcileError::NotSetAside { segment_id: *id, file_id }.into());
                }
            }
        }
    }
    Ok(RestoreOutcome {
        file_id,
        dry_run: true,
        changed: false,
        restored: Vec::new(),
        would_restore,
        already_present,
        operation_id: None,
    })
}

/// What to tell the translator after a reimport that set worked segments
/// aside, or `None` when it set none aside.
pub fn set_aside_notice(receipt: &ReconcileReceipt) -> Option<String> {
    let count = receipt.removed_retained;
    if count == 0 {
        return None;
    }
    let (noun, verb, pronoun) = if count == 1 {
        ("segment", "is", "it")
    } else {
        ("segments", "are", "them")
    };
    Some(format!(
        "{count} {noun} with work on {pronoun} {verb} no longer in {} and {verb} set aside, not deleted. \
         Restore {pronoun} with `housecat-headless file restore-removed {}` (MCP: file_restore_removed), \
         or list {pronoun} first with `file set-aside {}`.",
        receipt.filename, receipt.file_id, receipt.file_id
    ))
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

    /// Import a path the project does not hold yet. Shadows the service
    /// function so most tests read as they always did.
    fn import_file(
        db: &Database,
        project_id: Uuid,
        path: &Path,
        placement: OutsidePlacement,
    ) -> Result<ImportedFile, FileIoError> {
        super::import_file(db, project_id, path, placement, "test:reimport")
            .map(|outcome| outcome.into_new().expect("a new file"))
    }

    fn reimport_file(db: &Database, file_id: Uuid) -> Result<ReconcileReceipt, FileIoError> {
        super::reimport_file(db, file_id, "test:reimport")
    }

    /// (kept, added, removed) as the reimport tests have always counted them.
    fn counts(receipt: &ReconcileReceipt) -> (usize, usize, usize) {
        (
            receipt.preserved + receipt.changed_source,
            receipt.added,
            receipt.removed_retained + receipt.removed_empty,
        )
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
    fn importing_the_same_path_again_reconciles_instead_of_replacing() {
        use crate::models::SegmentStatus;
        let f = fixture();
        let inside = f.project_dir.join("subs.srt");
        std::fs::write(&inside, SRT).unwrap();
        let first =
            import_file(&f.db, f.project_id, &inside, OutsidePlacement::ReferenceInPlace).unwrap();
        SegmentRepository::new(&f.db)
            .update_segment_target(&first.segments[0].id, "こんにちは。", SegmentStatus::Translated)
            .unwrap();

        let second = super::import_file(
            &f.db,
            f.project_id,
            &inside,
            OutsidePlacement::ReferenceInPlace,
            "test:reimport",
        )
        .unwrap();
        let ImportOutcome::Reconciled(receipt) = &second else {
            panic!("a second import of the same path must reconcile, got {second:?}");
        };
        assert_eq!(receipt.file_id, first.file.id);
        assert_eq!((receipt.preserved, receipt.added), (2, 0));
        let files = ProjectRepository::new(&f.db).list_files(&f.project_id).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].id, first.file.id);
        // The translation made between the two imports is still there.
        let stored = SegmentRepository::new(&f.db)
            .list_segments_by_file(&first.file.id)
            .unwrap();
        assert_eq!(stored[0].id, first.segments[0].id);
        assert_eq!(stored[0].target, "こんにちは。");
    }

    #[test]
    fn the_same_path_in_a_different_format_is_refused_by_name() {
        let f = fixture();
        let inside = f.project_dir.join("subs.srt");
        std::fs::write(&inside, SRT).unwrap();
        import_file(&f.db, f.project_id, &inside, OutsidePlacement::CopyIntoProject).unwrap();
        let error = super::import_file_as(
            &f.db,
            f.project_id,
            &inside,
            FileFormat::Txt,
            OutsidePlacement::CopyIntoProject,
            "test:reimport",
        )
        .unwrap_err();
        assert!(error.to_string().starts_with("format_changed: subs.srt"), "{error}");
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

    // ---- reimport

    fn srt(cues: &[&str]) -> String {
        cues.iter()
            .enumerate()
            .map(|(i, text)| {
                format!(
                    "{}\n00:00:{:02},000 --> 00:00:{:02},500\n{}\n",
                    i + 1,
                    i + 1,
                    i + 1,
                    text
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// (source, target, status, locked, note count, id) in file order.
    fn rows(db: &Database, file_id: Uuid) -> Vec<(String, String, crate::models::SegmentStatus, bool, usize, Uuid)> {
        SegmentRepository::new(db)
            .list_segments_by_file(&file_id)
            .unwrap()
            .into_iter()
            .map(|s| (s.source, s.target, s.status, s.locked, s.notes.len(), s.id))
            .collect()
    }

    struct Worked {
        f: Fixture,
        file_id: Uuid,
        path: PathBuf,
        ids: Vec<Uuid>,
    }

    /// A four-cue file with work on three of its segments.
    fn worked() -> Worked {
        use crate::models::SegmentStatus;
        let f = fixture();
        let path = f.project_dir.join("subs.srt");
        std::fs::write(&path, srt(&["Alpha.", "Beta.", "Gamma.", "Delta."])).unwrap();
        let imported =
            import_file(&f.db, f.project_id, &path, OutsidePlacement::CopyIntoProject).unwrap();
        let repo = SegmentRepository::new(&f.db);
        let ids: Vec<Uuid> = imported.segments.iter().map(|s| s.id).collect();
        repo.update_segment_target(&ids[0], "アルファ。", SegmentStatus::Reviewed).unwrap();
        repo.update_segment_target(&ids[1], "ベータ。", SegmentStatus::Translated).unwrap();
        repo.set_segment_locked(&ids[1], true).unwrap();
        repo.update_segment_target(&ids[3], "デルタ。", SegmentStatus::Draft).unwrap();
        Worked {
            file_id: imported.file.id,
            f,
            path,
            ids,
        }
    }

    #[test]
    fn reimporting_an_unchanged_file_keeps_every_translation_status_lock_and_id() {
        let w = worked();
        let before = rows(&w.f.db, w.file_id);
        let report = reimport_file(&w.f.db, w.file_id).unwrap();
        assert_eq!(counts(&report), (4, 0, 0));
        assert_eq!(rows(&w.f.db, w.file_id), before);
        assert_eq!(before[0].1, "アルファ。");
        assert!(before[1].3, "the lock survived");
    }

    #[test]
    fn reordered_cues_keep_their_work_and_follow_the_file_order() {
        use crate::models::SegmentStatus;
        let w = worked();
        std::fs::write(&w.path, srt(&["Delta.", "Gamma.", "Beta.", "Alpha."])).unwrap();
        let report = reimport_file(&w.f.db, w.file_id).unwrap();
        assert_eq!(counts(&report), (4, 0, 0));
        let after = rows(&w.f.db, w.file_id);
        let view: Vec<(&str, &str, SegmentStatus, bool)> = after
            .iter()
            .map(|r| (r.0.as_str(), r.1.as_str(), r.2, r.3))
            .collect();
        assert_eq!(
            view,
            vec![
                ("Delta.", "デルタ。", SegmentStatus::Draft, false),
                ("Gamma.", "", SegmentStatus::Draft, false),
                ("Beta.", "ベータ。", SegmentStatus::Translated, true),
                ("Alpha.", "アルファ。", SegmentStatus::Reviewed, false),
            ]
        );
        // Same rows, not copies: ids are unchanged.
        assert_eq!(after[3].5, w.ids[0]);
        assert_eq!(after[0].5, w.ids[3]);
    }

    #[test]
    fn added_cues_are_inserted_and_untranslated_removed_cues_are_dropped() {
        let w = worked();
        // Gamma (no work) is gone; two new cues arrive.
        std::fs::write(&w.path, srt(&["Alpha.", "New one.", "Beta.", "Delta.", "New two."])).unwrap();
        let report = reimport_file(&w.f.db, w.file_id).unwrap();
        assert_eq!(report.segment_count, 5);
        assert_eq!(report.removed_retained, 0, "nothing carrying work left the file");
        let after = rows(&w.f.db, w.file_id);
        let view: Vec<(&str, &str)> = after.iter().map(|r| (r.0.as_str(), r.1.as_str())).collect();
        assert_eq!(
            view,
            vec![
                ("Alpha.", "アルファ。"),
                ("New one.", ""),
                ("Beta.", "ベータ。"),
                ("Delta.", "デルタ。"),
                ("New two.", ""),
            ]
        );
        // The three worked rows are the same rows, not copies.
        assert_eq!((after[0].5, after[2].5, after[3].5), (w.ids[0], w.ids[1], w.ids[3]));
    }

    /// The stopgap this replaces refused these reimports outright. The
    /// reconciliation goes through, and the test is the same promise seen
    /// from the other side: after it, no translation, lock or note is gone.
    #[test]
    fn a_reimport_that_removes_or_rewrites_translated_cues_loses_no_work() {
        use crate::models::SegmentStatus;
        let w = worked();

        // A translated cue whose source text was edited keeps its row and its
        // translation, and is flagged for review instead of passing as current.
        std::fs::write(&w.path, srt(&["Alpha, revised.", "Beta.", "Gamma.", "Delta."])).unwrap();
        let report = reimport_file(&w.f.db, w.file_id).unwrap();
        assert_eq!((report.preserved, report.changed_source, report.added), (3, 1, 0));
        assert_eq!((report.removed_retained, report.removed_empty), (0, 0));
        let after = rows(&w.f.db, w.file_id);
        assert_eq!(after[0].5, w.ids[0]);
        assert_eq!((after[0].0.as_str(), after[0].1.as_str()), ("Alpha, revised.", "アルファ。"));
        assert_eq!(after[0].2, reconcile::CHANGED_SOURCE_STATUS);
        assert_ne!(after[0].2, SegmentStatus::Reviewed, "a changed source is not still reviewed");
        assert!(after[0].4 >= 1, "the note names the source it was translated against");
        // The untouched rows are exactly as they were.
        assert_eq!((after[1].1.as_str(), after[1].2, after[1].3), ("ベータ。", SegmentStatus::Translated, true));

        // A translated, locked cue removed from the file: its row goes, and its
        // complete record (translation included) is retained in the ledger.
        std::fs::write(&w.path, srt(&["Alpha, revised.", "Gamma.", "Delta."])).unwrap();
        let report = reimport_file(&w.f.db, w.file_id).unwrap();
        assert_eq!((report.removed_retained, report.removed_empty), (1, 0));
        let retained = reconcile::retained_removals(&w.f.db, report.operation_id).unwrap();
        assert_eq!(retained.len(), 1);
        assert_eq!(retained[0].segment_id, w.ids[1]);
        assert_eq!(retained[0].target, "ベータ。");
        assert!(retained[0].locked);
        let after = rows(&w.f.db, w.file_id);
        assert_eq!(after.len(), 3);
        assert_eq!(after[0].1, "アルファ。");
        assert_eq!(after[2].1, "デルタ。");
    }

    #[test]
    fn a_reimport_that_sets_work_aside_says_so_and_the_work_can_be_restored() {
        let w = worked();
        let before = rows(&w.f.db, w.file_id);
        std::fs::write(&w.path, srt(&["Alpha.", "Gamma.", "Delta."])).unwrap();
        let report = reimport_file(&w.f.db, w.file_id).unwrap();
        let notice = set_aside_notice(&report).expect("one worked segment was set aside");
        assert!(notice.starts_with("1 segment with work on it is no longer in subs.srt"), "{notice}");
        assert!(notice.contains(&format!("file restore-removed {}", w.file_id)), "{notice}");

        let listed = list_set_aside(&w.f.db, w.file_id).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].segment.target, "ベータ。");

        // A dry run reports and writes nothing.
        let preview = restore_set_aside(&w.f.db, w.file_id, None, "test:restore", true).unwrap();
        assert_eq!((preview.changed, preview.would_restore.clone()), (false, vec![w.ids[1]]));
        assert_eq!(rows(&w.f.db, w.file_id).len(), 3);

        let restored = restore_set_aside(&w.f.db, w.file_id, None, "test:restore", false).unwrap();
        assert!(restored.changed);
        assert_eq!(restored.restored, vec![w.ids[1]]);
        let after = rows(&w.f.db, w.file_id);
        let beta = after.iter().find(|row| row.5 == w.ids[1]).expect("Beta is back");
        let beta_before = before.iter().find(|row| row.5 == w.ids[1]).unwrap();
        assert_eq!(beta, beta_before, "source, translation, status, lock and notes are as they were");

        // Again: nothing to do, nothing written.
        let again = restore_set_aside(&w.f.db, w.file_id, None, "test:restore", false).unwrap();
        assert!(!again.changed);
        assert!(again.operation_id.is_none());

        // A reimport that sets nothing aside has no notice.
        std::fs::write(&w.path, srt(&["Alpha.", "Beta.", "Gamma.", "Delta."])).unwrap();
        assert!(set_aside_notice(&reimport_file(&w.f.db, w.file_id).unwrap()).is_none());
        assert!(matches!(
            list_set_aside(&w.f.db, Uuid::new_v4()),
            Err(FileIoError::FileNotFound)
        ));
    }

    #[test]
    fn a_locked_or_noted_segment_counts_as_work() {
        let w = worked();
        let repo = SegmentRepository::new(&w.f.db);
        // Gamma has no translation, but it is locked.
        repo.set_segment_locked(&w.ids[2], true).unwrap();
        std::fs::write(&w.path, srt(&["Alpha.", "Beta.", "Delta."])).unwrap();
        let report = reimport_file(&w.f.db, w.file_id).unwrap();
        // Retained, not dropped as an empty row.
        assert_eq!((report.removed_retained, report.removed_empty), (1, 0));
        let retained = reconcile::retained_removals(&w.f.db, report.operation_id).unwrap();
        assert_eq!(retained[0].segment_id, w.ids[2]);
        assert!(retained[0].locked);
    }

    #[test]
    fn duplicated_source_text_is_paired_in_file_order() {
        use crate::models::SegmentStatus;
        let f = fixture();
        let path = f.project_dir.join("dup.srt");
        std::fs::write(&path, srt(&["Yes.", "No.", "Yes."])).unwrap();
        let imported =
            import_file(&f.db, f.project_id, &path, OutsidePlacement::CopyIntoProject).unwrap();
        let repo = SegmentRepository::new(&f.db);
        repo.update_segment_target(&imported.segments[0].id, "はい。", SegmentStatus::Translated).unwrap();
        repo.update_segment_target(&imported.segments[2].id, "ええ。", SegmentStatus::Translated).unwrap();

        // A cue is inserted in front; both "Yes." rows keep their own text.
        std::fs::write(&path, srt(&["Intro.", "Yes.", "No.", "Yes."])).unwrap();
        let report = reimport_file(&f.db, imported.file.id).unwrap();
        assert_eq!(counts(&report), (3, 1, 0));
        let after = rows(&f.db, imported.file.id);
        let view: Vec<(&str, &str)> = after.iter().map(|r| (r.0.as_str(), r.1.as_str())).collect();
        assert_eq!(
            view,
            vec![("Intro.", ""), ("Yes.", "はい。"), ("No.", ""), ("Yes.", "ええ。")]
        );
    }

    #[test]
    fn reimport_errors_are_named() {
        let w = worked();
        let error = reimport_file(&w.f.db, Uuid::new_v4()).unwrap_err();
        assert!(
            matches!(&error, FileIoError::Reconcile(ReconcileError::FileNotFound(_))),
            "{error}"
        );
        assert!(error.to_string().starts_with("file_not_found: "), "{error}");

        let before = rows(&w.f.db, w.file_id);
        std::fs::remove_file(w.f.project_dir.join("subs.srt")).unwrap();
        let error = reimport_file(&w.f.db, w.file_id).unwrap_err();
        assert!(error.to_string().starts_with("source_unavailable: "), "{error}");
        // The stored segments are the only copy now, and they are untouched.
        assert_eq!(rows(&w.f.db, w.file_id), before);
    }

    // Ported from the Tauri shell's file command tests when it was removed.

    #[test]
    fn the_persisted_template_wins_over_a_changed_project_copy() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("captions.srt"), "mutated source\n").unwrap();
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
            stats: crate::models::FileStats::default(),
            metadata,
        };
        let (template, recovered) = export_template_for_file(&file, dir.path(), "srt").unwrap();
        assert_eq!(template, "persisted import\n");
        assert!(recovered.is_none(), "nothing to recover when the row holds its template");
    }

    #[test]
    fn a_docx_import_is_preserved_and_its_reimport_is_refused_naming_the_epoch() {
        const DOCX: &[u8] =
            include_bytes!("../../../../tests/fixtures/docx-target-graph/target-graph.docx");
        let f = fixture();
        let source = f.dir.path().join("doc.docx");
        std::fs::write(&source, DOCX).unwrap();
        let count = |sql: &str, id: &Uuid| -> i64 {
            f.db.get().unwrap().query_row(sql, [id.to_string()], |row| row.get(0)).unwrap()
        };

        let outcome = super::import_file(
            &f.db,
            f.project_id,
            &source,
            OutsidePlacement::CopyIntoProject,
            "test:import",
        )
        .unwrap();
        let file_id = outcome.file_id();
        let segments = outcome.segment_count() as i64;
        assert_eq!(outcome.filename(), "doc.docx");
        assert_eq!(
            count("SELECT COUNT(*) FROM preserved_documents WHERE file_id = ? AND role = 'current'", &file_id),
            1
        );
        assert_eq!(count("SELECT COUNT(*) FROM segments WHERE file_id = ?", &file_id), segments);
        assert_eq!(
            count(
                "SELECT COUNT(*) FROM segments WHERE file_id = ? \
                 AND (target_present <> 0 OR metadata NOT LIKE '%housecat:docx-unit%')",
                &file_id
            ),
            0,
            "every segment is bound to the document with an absent target"
        );
        let epoch: String = f
            .db
            .get()
            .unwrap()
            .query_row(
                "SELECT document_epoch_value FROM preserved_documents WHERE file_id = ?",
                [file_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();

        let error = reimport_file(&f.db, file_id).unwrap_err().to_string();
        assert!(error.starts_with("docx_reimport_unavailable"), "{error}");
        assert!(error.contains(&epoch), "{error}");
        assert_eq!(count("SELECT COUNT(*) FROM segments WHERE file_id = ?", &file_id), segments);

        let error = super::import_file(
            &f.db,
            f.project_id,
            &source,
            OutsidePlacement::CopyIntoProject,
            "test:import",
        )
        .unwrap_err()
        .to_string();
        assert!(error.starts_with("already_imported"), "{error}");
        assert!(error.contains(&epoch), "{error}");
        assert_eq!(
            count("SELECT COUNT(*) FROM project_files WHERE project_id = ?", &f.project_id),
            1
        );
    }
}
