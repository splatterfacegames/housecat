//! TBX glossary import/export shared by the desktop shell, the CLI, and MCP.
//!
//! Mirrors `tmx_io`: parsing and serialization live in `parser::tbx`, the
//! database work in `db::glossary_repo`, and this module only orchestrates —
//! so no adapter can drift into its own dialect or transaction policy.

use std::path::Path;

use uuid::Uuid;

use crate::db::{glossary_repo, Commit, Database, DbError, GlossaryRepository};
use crate::models::{GlossaryEntry, PartOfSpeech, TermStatus};
use crate::parser::{ParsedTermEntry, ParsedTermbase, ParserError, TermbaseParser, TbxParser};

/// Errors that can occur during TBX import or export.
#[derive(Debug, thiserror::Error)]
pub enum TbxIoError {
    /// Reading or writing the TBX file failed.
    #[error(transparent)]
    Parser(#[from] ParserError),

    /// A database operation failed.
    #[error(transparent)]
    Database(#[from] DbError),

    /// The requested glossary does not exist.
    #[error("Glossary not found")]
    GlossaryNotFound,

    /// The TBX output could not be committed to its destination.
    #[error("TBX output could not be committed: {0}")]
    Output(#[from] std::io::Error),
}

fn imported_entry(glossary_id: Uuid, parsed: &ParsedTermEntry) -> GlossaryEntry {
    let mut entry = GlossaryEntry::new(
        glossary_id,
        parsed.source_term.clone(),
        parsed.target_term.clone(),
    );
    entry.pos = parsed
        .pos
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| pos_from_tbx(value));
    entry.source_definition = parsed.definition.clone();
    entry.target_definition = parsed.target_definition.clone();
    entry.subject = parsed.subject.clone();
    entry.notes = parsed.notes.clone();
    entry.source_synonyms = non_empty(parsed.source_synonyms.clone());
    entry.target_synonyms = non_empty(parsed.target_synonyms.clone());
    entry.forbidden_terms = non_empty(parsed.forbidden_terms.clone());
    // A term with no translation yet (an author's source-only termbase, a
    // Byron kit's glossary) is kept, but is not approved: an approved entry
    // must have both forms, and one without would stop terminology
    // recognition, and so QA, for the whole project.
    if entry.source_term.trim().is_empty() || entry.target_term.trim().is_empty() {
        entry.status = TermStatus::Pending;
    }
    entry
}

/// Term lists with no usable form normalize to empty — an entry with blank
/// strings for synonyms would otherwise keep shadow rows that never match.
fn non_empty(terms: Vec<String>) -> Vec<String> {
    terms
        .into_iter()
        .map(|term| term.trim().to_string())
        .filter(|term| !term.is_empty())
        .collect()
}

/// Map a TBX `partOfSpeech` note onto the glossary model. Recognized TBX names
/// and abbreviations map to their variants; a non-empty value the model does
/// not name still records that the term carried a part of speech.
fn pos_from_tbx(value: &str) -> PartOfSpeech {
    match value.to_lowercase().as_str() {
        "noun" | "n." => PartOfSpeech::Noun,
        "verb" | "v." => PartOfSpeech::Verb,
        "adjective" | "adj." => PartOfSpeech::Adjective,
        "adverb" | "adv." => PartOfSpeech::Adverb,
        "pronoun" | "pron." => PartOfSpeech::Pronoun,
        "preposition" | "prep." => PartOfSpeech::Preposition,
        "conjunction" | "conj." => PartOfSpeech::Conjunction,
        "interjection" | "interj." => PartOfSpeech::Interjection,
        "article" | "art." => PartOfSpeech::Article,
        "determiner" | "det." => PartOfSpeech::Determiner,
        "abbreviation" | "abbr." => PartOfSpeech::Abbreviation,
        "phrase" | "phr." => PartOfSpeech::Phrase,
        _ => PartOfSpeech::Other,
    }
}

/// Import a TBX file into the glossary `glossary_id`.
///
/// Returns the number of entries **added**: an entry the glossary already
/// holds is not added again ([`TbxImportOptions::skip_existing`] says what
/// that means). The whole batch lands in a single
/// transaction, so a malformed file or a late write failure leaves the
/// glossary untouched.
pub fn import_tbx(
    db: &Database,
    glossary_id: Uuid,
    path: &Path,
) -> Result<usize, TbxIoError> {
    let options = TbxImportOptions { commit: Commit::Write, skip_existing: true };
    Ok(import_tbx_with(db, glossary_id, path, options)?.imported)
}

/// How [`import_tbx_with`] treats what it read.
#[derive(Debug, Clone, Copy, Default)]
pub struct TbxImportOptions {
    /// Keep the import or roll it back (a preview).
    pub commit: Commit,
    /// Leave out an entry the glossary already holds, so importing the same
    /// file again adds nothing. "Already holds" is: the same source term,
    /// target term, part of speech, both definitions, subject, notes, and the
    /// three lists (source synonyms, target synonyms, forbidden terms). Status,
    /// examples, case and exact-match flags and dates are not compared.
    /// [`import_tbx`], which the desktop app, the CLI and the registry action
    /// all reach, sets it.
    pub skip_existing: bool,
}

/// What [`import_tbx_with`] did, or with a rollback what it would do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct TbxImportReport {
    /// Entries in the file that have a source term.
    pub read: usize,
    /// Entries added to the glossary.
    pub imported: usize,
    /// Entries left out because the glossary already held them.
    pub skipped: usize,
}

/// [`import_tbx`] with a say in whether the import is kept and whether
/// entries the glossary already holds are added again. One transaction.
pub fn import_tbx_with(
    db: &Database,
    glossary_id: Uuid,
    path: &Path,
    options: TbxImportOptions,
) -> Result<TbxImportReport, TbxIoError> {
    let repo = GlossaryRepository::new(db);
    repo.get_glossary(&glossary_id)?.ok_or(TbxIoError::GlossaryNotFound)?;

    let parsed = TbxParser::new().parse_file(path)?;
    let mut entries: Vec<GlossaryEntry> = parsed
        .entries
        .iter()
        // An untranslated term is pending work, not absent data: entries keep
        // their source and every descriptive field even when no target form
        // exists yet.
        .filter(|parsed| !parsed.source_term.trim().is_empty())
        .map(|parsed| imported_entry(glossary_id, parsed))
        .collect();

    let read = entries.len();
    let mut conn = db.get()?;
    // IMMEDIATE: it reads what the glossary holds before it writes.
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(DbError::from)?;
    if options.skip_existing {
        let stored = glossary_repo::stored_entry_keys(&tx, &glossary_id)?;
        entries.retain(|entry| !stored.contains(&glossary_repo::entry_key(entry)));
    }
    let imported = glossary_repo::insert_entries(&tx, &entries)?;
    options.commit.finish(tx).map_err(DbError::from)?;
    Ok(TbxImportReport { read, imported, skipped: read - imported })
}

/// Export the glossary `glossary_id` to a TBX file at `path`.
///
/// The file is staged in the destination directory, flushed and synced, then
/// atomically published — a serialization or write failure never truncates a
/// termbase the client already has.
pub fn export_tbx(db: &Database, glossary_id: Uuid, path: &Path) -> Result<(), TbxIoError> {
    export_tbx_with(db, glossary_id, path, Commit::Write).map(|_| ())
}

/// [`export_tbx`], written or previewed. Returns how many entries the file
/// holds. With [`Commit::RollBack`] every check runs and nothing is written.
pub fn export_tbx_with(
    db: &Database,
    glossary_id: Uuid,
    path: &Path,
    commit: Commit,
) -> Result<usize, TbxIoError> {
    let repo = GlossaryRepository::new(db);
    let glossary = repo
        .get_glossary(&glossary_id)?
        .ok_or(TbxIoError::GlossaryNotFound)?;
    let entries = repo.list_entries(&glossary_id)?;

    let parsed = ParsedTermbase {
        entries: entries
            .iter()
            .map(|entry| ParsedTermEntry {
                source_term: entry.source_term.clone(),
                source_synonyms: entry.source_synonyms.clone(),
                target_term: entry.target_term.clone(),
                target_synonyms: entry.target_synonyms.clone(),
                forbidden_terms: entry.forbidden_terms.clone(),
                pos: entry.pos.as_ref().map(glossary_repo::pos_to_str).map(str::to_string),
                definition: entry.source_definition.clone(),
                target_definition: entry.target_definition.clone(),
                subject: entry.subject.clone(),
                notes: entry.notes.clone(),
            })
            .collect(),
        source_lang: Some(glossary.source_lang.to_string()),
        target_lang: Some(glossary.target_lang.to_string()),
    };

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let entries = parsed.entries.len();
    if commit.is_preview() {
        return Ok(entries);
    }
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    TbxParser::new().write_to(staged.as_file_mut(), &parsed)?;
    staged.as_file().sync_all()?;
    staged.persist(path).map_err(|e| e.error)?;
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::models::{Glossary, LanguageCode};

    fn new_glossary(db: &Database) -> Glossary {
        let glossary = Glossary::new(
            "Game terms".to_string(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
        );
        GlossaryRepository::new(db)
            .create_glossary(&glossary)
            .unwrap();
        glossary
    }

    fn write_tbx(dir: &tempfile::TempDir, body: &str) -> std::path::PathBuf {
        let path = dir.path().join("terms.tbx");
        std::fs::write(
            &path,
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tbx type=\"TBX-Basic\">\n  <body>\n{body}\n  </body>\n</tbx>"
            ),
        )
        .unwrap();
        path
    }

    /// The import reads what the glossary holds and then writes. Another
    /// connection committing in between must make it wait, not fail: the
    /// transaction is IMMEDIATE.
    #[test]
    fn an_import_waits_for_a_concurrent_writer_instead_of_failing() {
        let dir = tempfile::tempdir().unwrap();
        let db = std::sync::Arc::new(Database::new(dir.path().join("glossary.db")).unwrap());
        let glossary = new_glossary(&db);
        let entry = |source: &str, target: &str| {
            format!(
                r#"    <termEntry><langSet xml:lang="en"><tig><term>{source}</term></tig></langSet><langSet xml:lang="ja"><tig><term>{target}</term></tig></langSet></termEntry>"#
            )
        };
        let options = TbxImportOptions { commit: Commit::Write, skip_existing: true };
        let seed = write_tbx(&dir, &entry("cat", "neko"));
        assert_eq!(import_tbx_with(&db, glossary.id, &seed, options).unwrap().imported, 1);
        let next = write_tbx(&dir, &format!("{}\n{}", entry("cat", "neko"), entry("dog", "inu")));

        let (locked, wait) = std::sync::mpsc::channel();
        let writer = {
            let db = std::sync::Arc::clone(&db);
            let glossary_id = glossary.id;
            std::thread::spawn(move || {
                let mut conn = db.get().unwrap();
                let tx = conn
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .unwrap();
                tx.execute(
                    "UPDATE glossaries SET description = 'touched' WHERE id = ?",
                    [glossary_id.to_string()],
                )
                .unwrap();
                locked.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(400));
                tx.commit().unwrap();
            })
        };
        wait.recv().unwrap();
        let report = import_tbx_with(&db, glossary.id, &next, options)
            .expect("the import waits for the other writer");
        writer.join().unwrap();
        assert_eq!((report.read, report.imported, report.skipped), (2, 1, 1));
    }

    /// A source-only term comes in pending, so the glossary still loads into
    /// the recognizer and the term with a translation is still found.
    #[test]
    fn a_term_with_no_translation_comes_in_pending_and_does_not_stop_recognition() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().join("glossary.db")).unwrap();
        let glossary = new_glossary(&db);
        let path = write_tbx(
            &dir,
            r#"    <termEntry><langSet xml:lang="en"><tig><term>Halcyon</term></tig></langSet></termEntry>
    <termEntry><langSet xml:lang="en"><tig><term>lantern</term></tig></langSet><langSet xml:lang="ja"><tig><term>提灯</term></tig></langSet></termEntry>"#,
        );
        import_tbx(&db, glossary.id, &path).unwrap();
        let entries = GlossaryRepository::new(&db).list_entries(&glossary.id).unwrap();
        let status = |term: &str| entries.iter().find(|entry| entry.source_term == term).unwrap().status;
        assert_eq!(status("Halcyon"), TermStatus::Pending);
        assert_eq!(status("lantern"), TermStatus::Approved);
        let snapshot = crate::core::terminology::GlossarySnapshot::new("test", entries).expect("the glossary loads");
        assert_eq!(snapshot.entries().len(), 1);
    }

    #[test]
    fn import_populates_entries_and_the_glossary_count() {
        let db = Database::in_memory().unwrap();
        let glossary = new_glossary(&db);
        let dir = tempfile::tempdir().unwrap();
        let path = write_tbx(
            &dir,
            r#"    <termEntry>
      <descrip type="subjectField">items</descrip>
      <langSet xml:lang="en">
        <tig>
          <term>potion</term>
          <termNote type="partOfSpeech">noun</termNote>
          <note>use the long form</note>
        </tig>
        <descrip type="definition">Restores HP</descrip>
      </langSet>
      <langSet xml:lang="ja">
        <tig><term>ポーション</term></tig>
        <descrip type="definition">HPを回復する</descrip>
      </langSet>
    </termEntry>"#,
        );

        let imported = import_tbx(&db, glossary.id, &path).unwrap();
        assert_eq!(imported, 1);

        let repo = GlossaryRepository::new(&db);
        let entries = repo.list_entries(&glossary.id).unwrap();
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(entry.source_term, "potion");
        assert_eq!(entry.target_term, "ポーション");
        assert_eq!(entry.pos, Some(PartOfSpeech::Noun));
        assert_eq!(entry.source_definition.as_deref(), Some("Restores HP"));
        assert_eq!(entry.target_definition.as_deref(), Some("HPを回復する"));
        assert_eq!(entry.subject.as_deref(), Some("items"));
        assert_eq!(entry.notes.as_deref(), Some("use the long form"));
        assert_eq!(repo.get_glossary(&glossary.id).unwrap().unwrap().entry_count, 1);
    }

    #[test]
    fn import_rejects_an_unknown_glossary_without_writes() {
        let db = Database::in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = write_tbx(&dir, "");
        let missing = Uuid::new_v4();
        assert!(matches!(
            import_tbx(&db, missing, &path),
            Err(TbxIoError::GlossaryNotFound)
        ));
    }

    #[test]
    fn export_rejects_an_unknown_glossary() {
        let db = Database::in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            export_tbx(&db, Uuid::new_v4(), &dir.path().join("out.tbx")),
            Err(TbxIoError::GlossaryNotFound)
        ));
    }

    #[test]
    fn export_then_import_reproduces_the_terms() {
        let db = Database::in_memory().unwrap();
        let repo = GlossaryRepository::new(&db);
        let glossary = new_glossary(&db);

        let mut entry = GlossaryEntry::new(glossary.id, "mana".to_string(), "マナ".to_string());
        entry.pos = Some(PartOfSpeech::Noun);
        entry.source_definition = Some("Spell resource".to_string());
        entry.target_definition = Some("呪文のリソース".to_string());
        entry.subject = Some("magic".to_string());
        entry.notes = Some("preferred spelling".to_string());
        repo.add_entry(&entry).unwrap();
        repo.add_entry(&GlossaryEntry::new(
            glossary.id,
            "scroll".to_string(),
            "巻物".to_string(),
        ))
        .unwrap();

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("export.tbx");
        export_tbx(&db, glossary.id, &path).unwrap();
        let reparsed = TbxParser::new().parse_file(&path).unwrap();
        assert_eq!(reparsed.source_lang.as_deref(), Some("en"));
        assert_eq!(reparsed.target_lang.as_deref(), Some("ja"));
        assert_eq!(reparsed.entries.len(), 2);
        let mana = reparsed
            .entries
            .iter()
            .find(|e| e.source_term == "mana")
            .expect("exported mana entry");
        assert_eq!(mana.target_term, "マナ");
        assert_eq!(mana.pos.as_deref(), Some("noun"));
        assert_eq!(mana.definition.as_deref(), Some("Spell resource"));
        assert_eq!(mana.target_definition.as_deref(), Some("呪文のリソース"));
        assert_eq!(mana.subject.as_deref(), Some("magic"));
        assert_eq!(mana.notes.as_deref(), Some("preferred spelling"));

        // And the same file feeds a second glossary losslessly.
        let other = new_glossary(&db);
        let imported = import_tbx(&db, other.id, &path).unwrap();
        assert_eq!(imported, 2);
        let entries = repo.list_entries(&other.id).unwrap();
        let mana = entries
            .iter()
            .find(|e| e.source_term == "mana")
            .expect("reimported mana entry");
        assert_eq!(mana.target_term, "マナ");
        assert_eq!(mana.pos, Some(PartOfSpeech::Noun));
        assert_eq!(mana.source_definition.as_deref(), Some("Spell resource"));
        assert_eq!(mana.target_definition.as_deref(), Some("呪文のリソース"));
    }
}
