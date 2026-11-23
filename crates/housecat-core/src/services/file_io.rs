//! Importing a file into a project: one implementation for every front end.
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
use crate::parser::{detect_format, parse_file_by_format, parsed_segment_to_model, ParserError};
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
}
