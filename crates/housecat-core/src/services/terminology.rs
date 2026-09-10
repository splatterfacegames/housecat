//! Project terminology: the one place a glossary snapshot is assembled, and the
//! one place text is recognized against it.
//!
//! Before this module existed the snapshot builder was private to
//! [`crate::services::qa`] and every other caller — the desktop
//! `find_matching_terms` command, the `glossary match` CLI subcommand, the
//! `glossary_match` MCP tool and the React editor — ran its own matcher. Those
//! copies disagreed. Everything now routes through
//! [`recognize_project_text`], so highlighting, autocomplete, QA and MT
//! context answer "does this term appear here?" with one implementation.
//!
//! All spans in the result are half-open UTF-8 byte offsets into the text that
//! was passed in. Converting them to any other unit is a boundary concern of
//! the adapter that renders them, and must happen exactly once.

use std::collections::{HashMap, HashSet};

use icu_locale_core::Locale;
use rusqlite::{params_from_iter, Connection, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

use crate::core::terminology::{
    GlossarySnapshot, GlossarySnapshotId, RecognitionError, SourceTermHit, TargetTermHit,
    TerminologyRecognition, TerminologyRecognitionRequest, TerminologyRecognizer,
};
use crate::db::{parse_datetime_opt, Database, DbError};
use crate::models::{GlossaryEntry, PartOfSpeech, TermStatus};
// `mt::GlossaryHint` — not `models::GlossaryHint` — is the hint type a
// `TranslationRequest` carries and every provider renders into its prompt.
use crate::mt::GlossaryHint;

/// Identity version for the content-addressed glossary snapshot.
pub const SNAPSHOT_ID_VERSION: &str = "housecat-project-terminology-v1";

#[derive(Debug, Error)]
pub enum TerminologyServiceError {
    #[error("database error: {0}")]
    Database(#[from] DbError),
    #[error("project not found: {0}")]
    MissingProject(Uuid),
    #[error("corrupt stored {entity}: {detail}")]
    CorruptStoredData {
        entity: &'static str,
        detail: String,
    },
    #[error("selected glossary not found: {0}")]
    MissingSelectedGlossary(Uuid),
    #[error(
        "selected glossary {glossary_id} has locale pair {actual_source}/{actual_target}, expected {expected_source}/{expected_target}"
    )]
    IncompatibleSelectedGlossary {
        glossary_id: Uuid,
        expected_source: String,
        expected_target: String,
        actual_source: String,
        actual_target: String,
    },
    #[error("terminology recognition failed: {0}")]
    Recognition(#[from] RecognitionError),
}

/// The project-scoped inputs a snapshot is built from.
#[derive(Clone, Debug)]
pub struct GlossarySelection {
    pub project_id: Uuid,
    /// Canonical ICU locale, as produced by [`canonical_locale`].
    pub source_locale: String,
    /// Canonical ICU locale, as produced by [`canonical_locale`].
    pub target_locale: String,
    /// The project's glossaries, in `project_glossary_links` priority order:
    /// lower priority first.
    ///
    /// Priority is **precedence, not membership**. Every linked glossary is
    /// loaded and every approved term in all of them is recognized. What the
    /// order decides is which entry the product *presents* when two
    /// glossaries define the same source term — see [`project_recognition`].
    pub glossary_ids: Vec<Uuid>,
}

/// An immutable, validated view of one project's approved terminology.
#[derive(Clone, Debug)]
pub struct ProjectTerminology {
    pub source_locale: String,
    pub target_locale: String,
    pub snapshot: GlossarySnapshot,
    /// The project's glossaries in link priority order, kept so recognition
    /// can order its entries by precedence.
    pub glossary_priority: Vec<Uuid>,
}

/// Recognition for one segment, plus the entries the source hits activated.
///
/// The hits carry span and matched-form identity; `entries` exists so a caller
/// can render a tooltip or propose a target without a second query. It is
/// never a substitute for the hits: nothing may re-match text from it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SegmentTerminology {
    pub snapshot_id: GlossarySnapshotId,
    pub comparison_profile_id: String,
    pub source_locale: String,
    pub target_locale: String,
    pub source_hits: Vec<SourceTermHit>,
    pub target_hits: Vec<TargetTermHit>,
    /// Entries with at least one source hit, ordered by `(glossary_id, id)`.
    pub entries: Vec<GlossaryEntry>,
}

// -- public entry points ---------------------------------------------------

/// Recognize glossary terms in one segment's text, using the project's own
/// selected glossaries and locale pair.
///
/// This is the operation every adapter calls. `target` is optional; when it is
/// present, target-side hits (preferred, admitted synonym, forbidden) are
/// reported for the entries the source activated.
pub fn recognize_project_text(
    db: &Database,
    project_id: &Uuid,
    source: &str,
    target: Option<&str>,
) -> Result<SegmentTerminology, TerminologyServiceError> {
    let terminology = load_project_terminology(db, project_id)?;
    recognize_with(&terminology, source, target)
}

/// Recognize against an already-loaded snapshot. QA uses the snapshot directly
/// through the engine; this is for callers that hold a `ProjectTerminology`
/// across several segments.
pub fn recognize_with(
    terminology: &ProjectTerminology,
    source: &str,
    target: Option<&str>,
) -> Result<SegmentTerminology, TerminologyServiceError> {
    let recognition = TerminologyRecognizer::recognize(TerminologyRecognitionRequest {
        source,
        target,
        source_locale: &terminology.source_locale,
        target_locale: &terminology.target_locale,
        snapshot: &terminology.snapshot,
    })?;
    Ok(project_recognition(terminology, recognition))
}

/// Build the MT glossary hints for one source text from the same recognition
/// the editor highlights and QA checks.
///
/// One hint per activated entry, in `(glossary_id, id)` order, carrying the
/// entry's preferred target. A caller that supplies its own hints keeps them:
/// see the adapters, which only derive hints when none were passed.
pub fn glossary_hints_for_source(
    db: &Database,
    project_id: &Uuid,
    source: &str,
) -> Result<Vec<GlossaryHint>, TerminologyServiceError> {
    let recognized = recognize_project_text(db, project_id, source, None)?;
    Ok(recognized
        .entries
        .into_iter()
        .map(|entry| GlossaryHint {
            source: entry.source_term,
            target: entry.target_term,
            notes: entry.notes,
        })
        .collect())
}

/// Load one project's immutable terminology snapshot.
pub fn load_project_terminology(
    db: &Database,
    project_id: &Uuid,
) -> Result<ProjectTerminology, TerminologyServiceError> {
    let mut conn = db.get()?;
    let tx = sql(conn.transaction_with_behavior(TransactionBehavior::Deferred))?;
    let selection = load_selection(&tx, project_id)?;
    let entries = load_selected_entries(&tx, &selection)?;
    sql(tx.commit())?;
    drop(conn);
    build_terminology(&selection, entries)
}

/// Read a project's locale pair and selected glossary IDs.
pub fn load_selection(
    conn: &Connection,
    project_id: &Uuid,
) -> Result<GlossarySelection, TerminologyServiceError> {
    let mut stmt =
        sql(conn
            .prepare("SELECT id, source_lang, target_lang, settings FROM projects WHERE id = ?1"))?;
    let mut rows = sql(stmt.query([project_id.to_string()]))?;
    let Some(row) = sql(rows.next())? else {
        return Err(TerminologyServiceError::MissingProject(*project_id));
    };
    let id = parse_uuid("project id", &stored_column::<String>(row, "id", "project")?)?;
    let source_locale = stored_column::<String>(row, "source_lang", "project")?;
    let target_locale = stored_column::<String>(row, "target_lang", "project")?;
    let settings = stored_column::<String>(row, "settings", "project settings")?;
    // The settings blob is *validated*, not read: `settings.glossary_ids` is
    // now a derived mirror of `project_glossary_links`, written only by
    // `services::project_resources`. A mirror that is not an array of distinct
    // UUIDs is corrupt stored data and has always stopped a QA run, so it
    // still does — but the selection itself comes from the links.
    let _mirror = selected_glossary_ids(&settings)?;
    let glossary_ids = linked_glossary_ids(conn, &id)?;
    Ok(GlossarySelection {
        project_id: id,
        source_locale: canonical_locale("project source locale", &source_locale)?,
        target_locale: canonical_locale("project target locale", &target_locale)?,
        glossary_ids,
    })
}

/// The project's glossaries, from `project_glossary_links`, in priority
/// order.
///
/// **This is the one resolver every terminology reader uses**, through
/// `services::project_resources::project_glossary_ids`. It is a thin wrapper
/// only to map the database error into this module's error type.
pub fn linked_glossary_ids(
    conn: &Connection,
    project_id: &Uuid,
) -> Result<Vec<Uuid>, TerminologyServiceError> {
    crate::services::project_resources::project_glossary_ids(conn, project_id)
        .map_err(TerminologyServiceError::Database)
}

/// Validate the `glossary_ids` mirror in a stored project settings blob,
/// rejecting duplicates. Sorted, because the value is only ever compared as a
/// set.
///
/// This is **not** how a project's glossaries are resolved any more —
/// [`linked_glossary_ids`] is. It survives because a malformed mirror is
/// corrupt stored data, and refusing to run QA over a corrupt settings blob is
/// behaviour the product has always had.
pub fn selected_glossary_ids(settings: &str) -> Result<Vec<Uuid>, TerminologyServiceError> {
    let value: serde_json::Value = serde_json::from_str(settings)
        .map_err(|error| corrupt("project settings", error.to_string()))?;
    let object = value
        .as_object()
        .ok_or_else(|| corrupt("project settings", "expected a JSON object"))?;
    let mut glossary_ids: Vec<Uuid> = match object.get("glossary_ids") {
        None => Vec::new(),
        Some(value) => serde_json::from_value(value.clone()).map_err(|error| {
            corrupt(
                "project settings glossary_ids",
                format!("expected an array of UUIDs: {error}"),
            )
        })?,
    };
    let mut unique = HashSet::new();
    for glossary_id in &glossary_ids {
        if !unique.insert(*glossary_id) {
            return Err(corrupt(
                "project settings glossary_ids",
                format!("duplicate selected glossary {glossary_id}"),
            ));
        }
    }
    glossary_ids.sort_unstable();
    Ok(glossary_ids)
}

/// Load every approved entry of the selected glossaries, after checking that
/// each selected glossary exists and shares the project's locale pair.
pub fn load_selected_entries(
    conn: &Connection,
    selection: &GlossarySelection,
) -> Result<Vec<GlossaryEntry>, TerminologyServiceError> {
    if selection.glossary_ids.is_empty() {
        return Ok(Vec::new());
    }

    let placeholders = std::iter::repeat_n("?", selection.glossary_ids.len())
        .collect::<Vec<_>>()
        .join(",");
    let selected = selection
        .glossary_ids
        .iter()
        .map(Uuid::to_string)
        .collect::<Vec<_>>();
    let sql_text = format!(
        "SELECT id, source_lang, target_lang FROM glossaries WHERE id IN ({placeholders}) ORDER BY id"
    );
    let mut stmt = sql(conn.prepare(&sql_text))?;
    let mut rows = sql(stmt.query(params_from_iter(selected.iter())))?;
    let mut glossaries = HashMap::new();
    while let Some(row) = sql(rows.next())? {
        let id = parse_uuid(
            "glossary id",
            &stored_column::<String>(row, "id", "glossary")?,
        )?;
        let source = stored_column::<String>(row, "source_lang", "glossary")?;
        let target = stored_column::<String>(row, "target_lang", "glossary")?;
        glossaries.insert(id, (source, target));
    }
    drop(rows);
    drop(stmt);

    for glossary_id in &selection.glossary_ids {
        let Some((source, target)) = glossaries.get(glossary_id) else {
            return Err(TerminologyServiceError::MissingSelectedGlossary(
                *glossary_id,
            ));
        };
        let source = canonical_locale("glossary source locale", source)?;
        let target = canonical_locale("glossary target locale", target)?;
        if source != selection.source_locale || target != selection.target_locale {
            return Err(TerminologyServiceError::IncompatibleSelectedGlossary {
                glossary_id: *glossary_id,
                expected_source: selection.source_locale.clone(),
                expected_target: selection.target_locale.clone(),
                actual_source: source,
                actual_target: target,
            });
        }
    }

    let sql_text = format!(
        "SELECT id, glossary_id, source_term, target_term, pos, status, source_definition, \
         target_definition, source_example, target_example, forbidden_terms, source_synonyms, \
         target_synonyms, subject, notes, case_sensitive, exact_match, created_at, modified_at \
         FROM glossary_entries WHERE glossary_id IN ({placeholders}) ORDER BY glossary_id, id"
    );
    let mut stmt = sql(conn.prepare(&sql_text))?;
    let mut rows = sql(stmt.query(params_from_iter(selected.iter())))?;
    let selected_ids = selection.glossary_ids.iter().copied().collect::<HashSet<_>>();
    let mut entries = Vec::new();
    while let Some(row) = sql(rows.next())? {
        if let Some(entry) = strict_approved_entry(row, &selected_ids)? {
            entries.push(entry);
        }
    }
    entries.sort_by_key(|entry| (entry.glossary_id, entry.id));
    Ok(entries)
}

/// Assemble the immutable snapshot and its content-addressed identity.
pub fn build_terminology(
    selection: &GlossarySelection,
    mut entries: Vec<GlossaryEntry>,
) -> Result<ProjectTerminology, TerminologyServiceError> {
    entries.sort_by_key(|entry| (entry.glossary_id, entry.id));
    let identity = snapshot_identity(selection, &entries)?;
    let snapshot = GlossarySnapshot::new(identity, entries)?;
    Ok(ProjectTerminology {
        source_locale: selection.source_locale.clone(),
        target_locale: selection.target_locale.clone(),
        snapshot,
        glossary_priority: selection.glossary_ids.clone(),
    })
}

/// Canonicalize an ICU locale identifier, or report the stored value as corrupt.
pub fn canonical_locale(
    entity: &'static str,
    raw: &str,
) -> Result<String, TerminologyServiceError> {
    Locale::try_from_str(raw.trim())
        .map(|locale| locale.to_string())
        .map_err(|_| corrupt(entity, format!("invalid ICU locale {raw:?}")))
}

// -- internals -------------------------------------------------------------

fn project_recognition(
    terminology: &ProjectTerminology,
    recognition: TerminologyRecognition,
) -> SegmentTerminology {
    let active: HashSet<Uuid> = recognition
        .source_hits
        .iter()
        .map(|hit| hit.entry_id)
        .collect();
    // **The precedence rule.** When two of a project's glossaries define the
    // same source term, both entries are recognized — neither is dropped, and
    // QA still checks both — but the one from the glossary with the lower
    // `project_glossary_links.priority` is presented first. That is what the
    // caller shows the translator, and what
    // `glossary_hints_for_source` hands the MT provider, so a project can say
    // "this client's glossary overrides the house one" by ordering its links.
    // Within one glossary the order is the entry id, as it has always been.
    let rank = |glossary_id: &Uuid| {
        terminology
            .glossary_priority
            .iter()
            .position(|id| id == glossary_id)
            .unwrap_or(usize::MAX)
    };
    let mut entries: Vec<GlossaryEntry> = terminology
        .snapshot
        .entries()
        .iter()
        .filter(|entry| active.contains(&entry.id))
        .cloned()
        .collect();
    entries.sort_by_key(|entry| (rank(&entry.glossary_id), entry.id));
    SegmentTerminology {
        snapshot_id: recognition.snapshot_id,
        comparison_profile_id: recognition.comparison_profile_id,
        source_locale: terminology.source_locale.clone(),
        target_locale: terminology.target_locale.clone(),
        source_hits: recognition.source_hits,
        target_hits: recognition.target_hits,
        entries,
    }
}

#[derive(Serialize)]
struct SnapshotIdentity<'a> {
    version: &'static str,
    project_id: Uuid,
    source_locale: &'a str,
    target_locale: &'a str,
    glossary_ids: &'a [Uuid],
    entries: Vec<SnapshotIdentityEntry<'a>>,
}

#[derive(Serialize)]
struct SnapshotIdentityEntry<'a> {
    id: Uuid,
    glossary_id: Uuid,
    source_term: &'a str,
    target_term: &'a str,
    source_synonyms: &'a [String],
    target_synonyms: &'a [String],
    forbidden_terms: &'a [String],
    case_sensitive: bool,
    exact_match: bool,
}

fn snapshot_identity(
    selection: &GlossarySelection,
    entries: &[GlossaryEntry],
) -> Result<String, TerminologyServiceError> {
    // Sorted, not in priority order: the snapshot identifies *what* QA checks,
    // and reordering the links changes which entry is presented first, not
    // which terms exist. Hashing the priority order would invalidate a
    // perfectly good snapshot every time somebody reordered a list.
    let mut glossary_ids = selection.glossary_ids.clone();
    glossary_ids.sort_unstable();
    let identity = SnapshotIdentity {
        version: SNAPSHOT_ID_VERSION,
        project_id: selection.project_id,
        source_locale: &selection.source_locale,
        target_locale: &selection.target_locale,
        glossary_ids: &glossary_ids,
        entries: entries
            .iter()
            .map(|entry| SnapshotIdentityEntry {
                id: entry.id,
                glossary_id: entry.glossary_id,
                source_term: &entry.source_term,
                target_term: &entry.target_term,
                source_synonyms: &entry.source_synonyms,
                target_synonyms: &entry.target_synonyms,
                forbidden_terms: &entry.forbidden_terms,
                case_sensitive: entry.case_sensitive,
                exact_match: entry.exact_match,
            })
            .collect(),
    };
    let canonical = serde_json::to_vec(&identity)
        .map_err(|error| corrupt("terminology snapshot", error.to_string()))?;
    let digest = Sha256::digest(canonical);
    Ok(format!("{SNAPSHOT_ID_VERSION}:{}", hex::encode(digest)))
}

fn strict_approved_entry(
    row: &Row<'_>,
    selected_ids: &HashSet<Uuid>,
) -> Result<Option<GlossaryEntry>, TerminologyServiceError> {
    let status = stored_column::<String>(row, "status", "glossary entry")?;
    let status = parse_term_status(&status)?;
    if status != TermStatus::Approved {
        return Ok(None);
    }

    let id = parse_uuid(
        "glossary entry id",
        &stored_column::<String>(row, "id", "glossary entry")?,
    )?;
    let glossary_id = parse_uuid(
        "glossary entry parent id",
        &stored_column::<String>(row, "glossary_id", "glossary entry")?,
    )?;
    if !selected_ids.contains(&glossary_id) {
        return Err(corrupt(
            "glossary entry",
            format!("{id} references unselected parent {glossary_id}"),
        ));
    }
    let pos = parse_part_of_speech(stored_column(row, "pos", "glossary entry")?)?;
    let forbidden_terms = strict_string_list(row, "forbidden_terms", id)?;
    let source_synonyms = strict_string_list(row, "source_synonyms", id)?;
    let target_synonyms = strict_string_list(row, "target_synonyms", id)?;
    let case_sensitive = strict_entry_boolean(row, "case_sensitive", id)?;
    let exact_match = strict_entry_boolean(row, "exact_match", id)?;
    let created_at = strict_timestamp(row, "created_at", id)?;
    let modified_at = strict_timestamp(row, "modified_at", id)?;

    Ok(Some(GlossaryEntry {
        id,
        glossary_id,
        source_term: stored_column(row, "source_term", "glossary entry")?,
        target_term: stored_column(row, "target_term", "glossary entry")?,
        pos,
        status,
        source_definition: stored_column(row, "source_definition", "glossary entry")?,
        target_definition: stored_column(row, "target_definition", "glossary entry")?,
        source_example: stored_column(row, "source_example", "glossary entry")?,
        target_example: stored_column(row, "target_example", "glossary entry")?,
        forbidden_terms,
        source_synonyms,
        target_synonyms,
        subject: stored_column(row, "subject", "glossary entry")?,
        notes: stored_column(row, "notes", "glossary entry")?,
        case_sensitive,
        exact_match,
        created_at,
        modified_at,
    }))
}

fn parse_term_status(raw: &str) -> Result<TermStatus, TerminologyServiceError> {
    match raw {
        "approved" => Ok(TermStatus::Approved),
        "pending" => Ok(TermStatus::Pending),
        "deprecated" => Ok(TermStatus::Deprecated),
        "forbidden" => Ok(TermStatus::Forbidden),
        _ => Err(corrupt(
            "glossary entry status",
            format!("unknown status {raw:?}"),
        )),
    }
}

fn parse_part_of_speech(
    raw: Option<String>,
) -> Result<Option<PartOfSpeech>, TerminologyServiceError> {
    raw.map(|raw| match raw.as_str() {
        "noun" => Ok(PartOfSpeech::Noun),
        "verb" => Ok(PartOfSpeech::Verb),
        "adjective" => Ok(PartOfSpeech::Adjective),
        "adverb" => Ok(PartOfSpeech::Adverb),
        "pronoun" => Ok(PartOfSpeech::Pronoun),
        "preposition" => Ok(PartOfSpeech::Preposition),
        "conjunction" => Ok(PartOfSpeech::Conjunction),
        "interjection" => Ok(PartOfSpeech::Interjection),
        "article" => Ok(PartOfSpeech::Article),
        "determiner" => Ok(PartOfSpeech::Determiner),
        "abbreviation" => Ok(PartOfSpeech::Abbreviation),
        "phrase" => Ok(PartOfSpeech::Phrase),
        "other" => Ok(PartOfSpeech::Other),
        _ => Err(corrupt(
            "glossary entry part of speech",
            format!("unknown value {raw:?}"),
        )),
    })
    .transpose()
}

fn strict_string_list(
    row: &Row<'_>,
    column: &'static str,
    id: Uuid,
) -> Result<Vec<String>, TerminologyServiceError> {
    let raw = stored_column::<Option<String>>(row, column, "glossary entry")?;
    raw.map(|raw| {
        serde_json::from_str(&raw).map_err(|error| {
            corrupt(
                "glossary entry",
                format!("{id} has malformed {column} JSON: {error}"),
            )
        })
    })
    .transpose()
    .map(Option::unwrap_or_default)
}

fn strict_entry_boolean(
    row: &Row<'_>,
    column: &'static str,
    id: Uuid,
) -> Result<bool, TerminologyServiceError> {
    let value = stored_column::<i64>(row, column, "glossary entry")?;
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(corrupt(
            "glossary entry",
            format!("{id} has invalid {column} boolean {value}"),
        )),
    }
}

fn strict_timestamp(
    row: &Row<'_>,
    column: &'static str,
    id: Uuid,
) -> Result<chrono::DateTime<chrono::Utc>, TerminologyServiceError> {
    let raw = stored_column::<String>(row, column, "glossary entry")?;
    parse_datetime_opt(Some(&raw)).ok_or_else(|| {
        corrupt(
            "glossary entry",
            format!("{id} has invalid {column} timestamp {raw:?}"),
        )
    })
}

fn parse_uuid(entity: &'static str, raw: &str) -> Result<Uuid, TerminologyServiceError> {
    Uuid::parse_str(raw).map_err(|error| corrupt(entity, format!("{raw:?}: {error}")))
}

fn stored_column<T>(
    row: &Row<'_>,
    column: &'static str,
    entity: &'static str,
) -> Result<T, TerminologyServiceError>
where
    T: rusqlite::types::FromSql,
{
    row.get(column)
        .map_err(|error| corrupt(entity, format!("invalid {column}: {error}")))
}

fn corrupt(entity: &'static str, detail: impl Into<String>) -> TerminologyServiceError {
    TerminologyServiceError::CorruptStoredData {
        entity,
        detail: detail.into(),
    }
}

fn sql<T>(result: rusqlite::Result<T>) -> Result<T, TerminologyServiceError> {
    result.map_err(|error| TerminologyServiceError::Database(error.into()))
}

#[cfg(test)]
#[path = "terminology/terminology_tests.rs"]
mod terminology_tests;
