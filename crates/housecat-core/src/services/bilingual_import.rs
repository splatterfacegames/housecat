//! Importing a bilingual document straight into a translation memory.
//!
//! # Why this exists
//!
//! The operation was desktop-only (`commands/file.rs::import_bilingual_to_tm`)
//! and reimplemented the import loop inline. Two things were wrong with the
//! copy, beyond it being a copy:
//!
//! 1. **It was not atomic.** It chunked `bulk_insert_tus` in 500-row batches,
//!    each its own transaction, so a failure at row 600 of 5,000 left a
//!    half-populated memory that looked like a successful smaller import.
//!    `tmx_io::import_tmx` — the same job from a different file format — has
//!    always been one transaction. These now agree.
//! 2. **Its units could never reach 101% or 102%.** They were built with
//!    `TranslationUnit::new`, which carries no context at all, so a document
//!    imported this way could never contribute a context match, however
//!    faithfully its segments sat next to each other in the file. Units now
//!    carry their neighbours' source the way
//!    [`crate::services::tm_write::add_segment_to_tm`] does.
//!
//! # What counts as a neighbour
//!
//! The neighbours are the adjacent segments **in the file**, taken before the
//! untranslated rows are filtered out. That is deliberate: context matching
//! asks "what came before this line in the document", and the answer does not
//! change because the line before it happened to be untranslated. Filtering
//! first would silently splice unrelated sentences together and mint 101%
//! matches that never existed.

use std::path::Path;

use uuid::Uuid;

use crate::db::{tm_repo, Commit, Database, DbError, TmRepository};
use crate::models::{FileFormat, LanguageCode, TranslationUnit};
use crate::parser::{detect_format, parse_file_by_format, ParserError};
use crate::services::tmx_io::ImportProgress;

/// Number of units converted between progress reports.
const BATCH_SIZE: usize = 500;

/// Errors from a bilingual import.
#[derive(Debug, thiserror::Error)]
pub enum BilingualImportError {
    /// Reading or parsing the document failed.
    #[error(transparent)]
    Parser(#[from] ParserError),

    /// A database operation failed.
    #[error(transparent)]
    Database(#[from] DbError),

    /// A raw SQLite failure on the import's own transaction.
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),

    /// The requested translation memory does not exist.
    #[error("TM not found")]
    TmNotFound,

    /// The document had no row with both a source and a translation, so there
    /// is nothing to learn. Reported rather than silently importing nothing.
    #[error("No translated rows found in file")]
    NothingToImport,
}

fn report(progress: Option<&dyn Fn(ImportProgress)>, update: ImportProgress) {
    if let Some(reporter) = progress {
        reporter(update);
    }
}

/// Import every translated row of a bilingual document into `tm_id`, in one
/// transaction.
///
/// Returns the number of units written. Rows without a source or without a
/// translation are skipped — there is nothing in them to reuse — but they
/// still count as neighbours for the rows around them.
pub fn import_bilingual_to_tm(
    db: &Database,
    tm_id: Uuid,
    path: &Path,
    progress: Option<&dyn Fn(ImportProgress)>,
) -> Result<usize, BilingualImportError> {
    Ok(import_bilingual_to_tm_with(db, tm_id, path, progress, Commit::Write)?.imported)
}

/// What [`import_bilingual_to_tm_with`] did, or with a rollback would do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct BilingualImportReport {
    /// Rows in the document that carry a source and a translation.
    pub read: usize,
    /// Units added to the memory.
    pub imported: usize,
    /// Units left out because the memory already held them (same languages,
    /// source, target and neighbours), which is what makes importing the same
    /// document twice add nothing.
    pub skipped: usize,
}

/// [`import_bilingual_to_tm`], kept or rolled back (a preview). One
/// transaction either way.
pub fn import_bilingual_to_tm_with(
    db: &Database,
    tm_id: Uuid,
    path: &Path,
    progress: Option<&dyn Fn(ImportProgress)>,
    commit: Commit,
) -> Result<BilingualImportReport, BilingualImportError> {
    import_bilingual_to_tm_with_failpoint(db, tm_id, path, progress, None, commit)
}

/// Test seam: runs inside the transaction, after every unit is inserted and
/// before the commit. A failure there must leave the memory untouched.
type FailPoint<'a> = &'a dyn Fn() -> Result<(), BilingualImportError>;

pub(crate) fn import_bilingual_to_tm_with_failpoint(
    db: &Database,
    tm_id: Uuid,
    path: &Path,
    progress: Option<&dyn Fn(ImportProgress)>,
    before_commit: Option<FailPoint<'_>>,
    commit: Commit,
) -> Result<BilingualImportReport, BilingualImportError> {
    let repo = TmRepository::new(db);
    let tm = repo.get_tm(&tm_id)?.ok_or(BilingualImportError::TmNotFound)?;

    report(
        progress,
        ImportProgress {
            processed: 0,
            total: 0,
            percentage: 0,
            message: "Parsing file...".to_string(),
        },
    );

    let format: FileFormat = detect_format(path);
    let parsed = parse_file_by_format(path, format)?;

    // The file's own language declaration wins; the memory's pair is the
    // fallback, exactly as the desktop copy decided it.
    let source_lang = LanguageCode::new_unchecked(
        parsed
            .source_lang
            .as_deref()
            .unwrap_or(tm.source_lang.as_str()),
    );
    let target_lang = LanguageCode::new_unchecked(
        parsed
            .target_lang
            .as_deref()
            .unwrap_or(tm.target_lang.as_str()),
    );

    let segments = &parsed.segments;
    let mut units: Vec<TranslationUnit> = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        // Presence is a pair, and an import lift can only ever produce
        // `target_present == !target.is_empty()`; what disqualifies a row here
        // is that there is no translation to reuse, which is a statement about
        // the text and is checked as one.
        if segment.source.trim().is_empty() || segment.target.trim().is_empty() {
            continue;
        }
        units.push(TranslationUnit::with_context(
            tm_id,
            source_lang.clone(),
            target_lang.clone(),
            segment.source.clone(),
            segment.target.clone(),
            index
                .checked_sub(1)
                .and_then(|prev| segments.get(prev))
                .map(|s| s.source.clone()),
            segments.get(index + 1).map(|s| s.source.clone()),
        ));

        if units.len().is_multiple_of(BATCH_SIZE) {
            report(
                progress,
                ImportProgress {
                    processed: units.len(),
                    total: segments.len(),
                    percentage: ((units.len() as f64 / segments.len().max(1) as f64) * 45.0 + 5.0)
                        as u8,
                    message: format!("Converting {} units...", units.len()),
                },
            );
        }
    }

    let total = units.len();
    if total == 0 {
        return Err(BilingualImportError::NothingToImport);
    }

    report(
        progress,
        ImportProgress {
            processed: total,
            total,
            percentage: 50,
            message: "Inserting into database...".to_string(),
        },
    );

    // One transaction for the whole document. A failure anywhere leaves the
    // memory exactly as it was, rather than the partially populated memory a
    // chunked loop leaves behind.
    let mut conn = db.get()?;
    // IMMEDIATE: it reads what the memory holds before it writes.
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let stored = crate::services::tmx_io::stored_unit_keys(&tx, tm_id, &units)?;
    units.retain(|unit| !stored.contains(&crate::services::tmx_io::unit_key(unit)));
    let imported = tm_repo::insert_tus(&tx, &units)?;
    if let Some(failpoint) = before_commit {
        failpoint()?;
    }
    commit.finish(tx)?;

    report(
        progress,
        ImportProgress {
            processed: total,
            total,
            percentage: 100,
            message: format!("Import complete: {imported} units added"),
        },
    );

    Ok(BilingualImportReport { read: total, imported, skipped: total - imported })
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::Write;

    use crate::models::{LanguageCode as Lang, TranslationMemory};

    /// A uniquely named directory removed when the test finishes.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "housecat-bilingual-{}-{}-{:?}",
                tag,
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A four-row bilingual CSV whose second row is untranslated, so the
    /// neighbour rule has something to prove.
    fn csv(dir: &TempDir) -> std::path::PathBuf {
        let path = dir.0.join("bilingual.csv");
        let mut file = std::fs::File::create(&path).unwrap();
        writeln!(file, "source,target").unwrap();
        writeln!(file, "one,eins").unwrap();
        writeln!(file, "two,").unwrap();
        writeln!(file, "three,drei").unwrap();
        writeln!(file, "four,vier").unwrap();
        path
    }

    fn memory(db: &Database) -> Uuid {
        let tm = TranslationMemory::new_master(
            "Import".into(),
            Lang::new_unchecked("en"),
            Lang::new_unchecked("de"),
        );
        TmRepository::new(db).create_tm(&tm).unwrap();
        tm.id
    }

    /// The import reads what the memory holds and then writes. Another
    /// connection committing in between must make it wait, not fail: the
    /// transaction is IMMEDIATE.
    #[test]
    fn an_import_waits_for_a_concurrent_writer_instead_of_failing() {
        let dir = TempDir::new("concurrent");
        let path = csv(&dir);
        let db = std::sync::Arc::new(Database::new(dir.0.join("tm.db")).unwrap());
        let tm_id = memory(&db);
        // Seed the memory so the import has stored units to read first.
        assert_eq!(import_bilingual_to_tm(&db, tm_id, &path, None).unwrap(), 3);
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(file, "five,fuenf").unwrap();
        drop(file);

        let (locked, wait) = std::sync::mpsc::channel();
        let writer = {
            let db = std::sync::Arc::clone(&db);
            std::thread::spawn(move || {
                let mut conn = db.get().unwrap();
                let tx = conn
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .unwrap();
                tx.execute(
                    "UPDATE translation_memories SET description = 'touched' WHERE id = ?",
                    [tm_id.to_string()],
                )
                .unwrap();
                locked.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(400));
                tx.commit().unwrap();
            })
        };
        wait.recv().unwrap();
        let report = import_bilingual_to_tm_with(&db, tm_id, &path, None, Commit::Write)
            .expect("the import waits for the other writer");
        writer.join().unwrap();
        // "four" gained a neighbour, so it is a different unit from the one
        // stored (context is part of what a unit is); "five" is new.
        assert_eq!(report.read, 4);
        assert_eq!(report.imported + report.skipped, 4);
        assert!(report.imported >= 1 && report.skipped >= 2, "{report:?}");
    }

    fn stored(db: &Database, tm_id: &Uuid) -> Vec<TranslationUnit> {
        TmRepository::new(db)
            .export_snapshot(tm_id)
            .unwrap()
            .map(|(_, units)| units)
            .unwrap_or_default()
    }

    #[test]
    fn untranslated_rows_are_skipped_but_still_count_as_neighbours() {
        let dir = TempDir::new("context");
        let path = csv(&dir);
        let db = Database::in_memory().unwrap();
        let tm_id = memory(&db);

        let imported = import_bilingual_to_tm(&db, tm_id, &path, None).unwrap();
        assert_eq!(imported, 3, "the untranslated row is not learned");

        let mut units = stored(&db, &tm_id);
        units.sort_by(|a, b| a.source.cmp(&b.source));
        let by_source = |source: &str| -> TranslationUnit {
            units.iter().find(|u| u.source == source).unwrap().clone()
        };

        // "three" sits between "two" (untranslated) and "four" in the file,
        // and that is what its context says — the document's order, not the
        // filtered order.
        let three = by_source("three");
        assert_eq!(three.context_prev.as_deref(), Some("two"));
        assert_eq!(three.context_next.as_deref(), Some("four"));
        assert!(
            three.context_prev_hash.is_some(),
            "101% matching needs the hash, which TranslationUnit::new never set"
        );

        let one = by_source("one");
        assert_eq!(one.context_prev, None, "the first row has no predecessor");
        assert_eq!(one.context_next.as_deref(), Some("two"));

        let four = by_source("four");
        assert_eq!(four.context_next, None);
    }

    /// The invariant the packet asks for: an import that fails midway leaves
    /// **zero** units, where the chunked desktop copy left a prefix.
    #[test]
    fn a_failure_before_commit_leaves_zero_units() {
        let dir = TempDir::new("atomic");
        let path = csv(&dir);
        let db = Database::in_memory().unwrap();
        let tm_id = memory(&db);

        let result = import_bilingual_to_tm_with_failpoint(
            &db,
            tm_id,
            &path,
            None,
            Some(&|| Err(BilingualImportError::NothingToImport)),
            Commit::Write,
        );
        assert!(result.is_err(), "{result:?}");

        assert!(stored(&db, &tm_id).is_empty(), "a partial memory survived");
        let count: i64 = db
            .get()
            .unwrap()
            .query_row(
                "SELECT entry_count FROM translation_memories WHERE id = ?",
                [tm_id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0, "the entry count moved without the units");
    }

    #[test]
    fn an_unknown_memory_is_an_error() {
        let dir = TempDir::new("missing-tm");
        let path = csv(&dir);
        let db = Database::in_memory().unwrap();
        assert!(matches!(
            import_bilingual_to_tm(&db, Uuid::new_v4(), &path, None),
            Err(BilingualImportError::TmNotFound)
        ));
    }

    #[test]
    fn a_document_with_no_translations_is_reported_not_silently_empty() {
        let dir = TempDir::new("nothing");
        let path = dir.0.join("empty.csv");
        let mut file = std::fs::File::create(&path).unwrap();
        writeln!(file, "source,target").unwrap();
        writeln!(file, "one,").unwrap();
        drop(file);

        let db = Database::in_memory().unwrap();
        let tm_id = memory(&db);
        assert!(matches!(
            import_bilingual_to_tm(&db, tm_id, &path, None),
            Err(BilingualImportError::NothingToImport)
        ));
    }
}
