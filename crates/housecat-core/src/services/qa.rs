//! Repository-backed QA orchestration over one immutable SQLite read snapshot.

use std::collections::{HashMap, HashSet};

use icu_locale_core::Locale;
use rusqlite::{params_from_iter, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::Serialize;
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

use crate::core::terminology::{GlossarySnapshot, RecognitionError};
use crate::core::{QaEngine, QaTerminologyContext};
use crate::db::{parse_datetime_opt, Database, DbError, SegmentRepository};
use crate::models::{
    BatchQaResult, GlossaryEntry, MatchInfo, PartOfSpeech, QaProfile, QaResult, Segment,
    SegmentMetadata, SegmentNote, TermStatus,
};

const SNAPSHOT_ID_VERSION: &str = "housecat-project-terminology-v1";

#[derive(Debug, Error)]
pub enum QaServiceError {
    #[error("database error: {0}")]
    Database(#[from] DbError),
    #[error("project not found: {0}")]
    MissingProject(Uuid),
    #[error("segment not found: {0}")]
    MissingSegment(Uuid),
    #[error("corrupt stored {entity}: {detail}")]
    CorruptStoredData {
        entity: &'static str,
        detail: String,
    },
    #[error(
        "segment {segment_id} references file {file_id}, which does not belong to project {project_id}"
    )]
    InconsistentProjectFileScope {
        project_id: Uuid,
        file_id: Uuid,
        segment_id: Uuid,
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

/// Run QA for one stored segment using its project's immutable settings and resources.
pub fn run_segment_qa(
    db: &Database,
    segment_id: &Uuid,
    profile: Option<QaProfile>,
) -> Result<QaResult, QaServiceError> {
    let prepared = prepare_segment_qa(db, segment_id, profile, || {})?;
    run_prepared_segment(prepared)
}

/// Run QA for every stored segment in a project using one immutable read snapshot.
pub fn run_project_qa(
    db: &Database,
    project_id: &Uuid,
    profile: Option<QaProfile>,
) -> Result<BatchQaResult, QaServiceError> {
    let prepared = prepare_project_qa(db, project_id, profile, || {})?;
    run_prepared_project(prepared)
}

struct StoredProjectQa {
    id: Uuid,
    source_locale: String,
    target_locale: String,
    glossary_ids: Vec<Uuid>,
    stored_profile: QaProfile,
}

struct LoadedQa {
    project: StoredProjectQa,
    profile: QaProfile,
    segments: Vec<Segment>,
    entries: Vec<GlossaryEntry>,
    terminology_enabled: bool,
}

struct PreparedQa {
    profile: QaProfile,
    source_locale: String,
    target_locale: String,
    segments: Vec<Segment>,
    snapshot: Option<GlossarySnapshot>,
}

fn prepare_segment_qa<F>(
    db: &Database,
    segment_id: &Uuid,
    profile: Option<QaProfile>,
    after_first_read: F,
) -> Result<PreparedQa, QaServiceError>
where
    F: FnOnce(),
{
    let mut conn = db.get()?;
    let tx = sql(conn.transaction_with_behavior(TransactionBehavior::Deferred))?;

    let (project_id, _) = load_segment_identity(&tx, segment_id)?
        .ok_or(QaServiceError::MissingSegment(*segment_id))?;
    let project =
        load_project(&tx, &project_id)?.ok_or(QaServiceError::MissingProject(project_id))?;
    after_first_read();
    let effective_profile = profile.unwrap_or_else(|| project.stored_profile.clone());
    let terminology_enabled = has_enabled_terminology_rule(&effective_profile);
    let file_ids = load_project_file_ids(&tx, &project.id)?;
    let segment =
        load_segment(&tx, segment_id)?.ok_or(QaServiceError::MissingSegment(*segment_id))?;
    validate_segment_scope(&segment, &project.id, &file_ids)?;
    let entries = if terminology_enabled {
        load_selected_glossaries(&tx, &project)?
    } else {
        Vec::new()
    };

    let loaded = LoadedQa {
        project,
        profile: effective_profile,
        segments: vec![segment],
        entries,
        terminology_enabled,
    };
    sql(tx.commit())?;
    drop(conn);
    prepare_owned(loaded)
}

fn prepare_project_qa<F>(
    db: &Database,
    project_id: &Uuid,
    profile: Option<QaProfile>,
    after_first_read: F,
) -> Result<PreparedQa, QaServiceError>
where
    F: FnOnce(),
{
    let mut conn = db.get()?;
    let tx = sql(conn.transaction_with_behavior(TransactionBehavior::Deferred))?;

    let project =
        load_project(&tx, project_id)?.ok_or(QaServiceError::MissingProject(*project_id))?;
    after_first_read();
    let effective_profile = profile.unwrap_or_else(|| project.stored_profile.clone());
    let terminology_enabled = has_enabled_terminology_rule(&effective_profile);
    let file_ids = load_project_file_ids(&tx, &project.id)?;
    let segments = load_project_segments(&tx, &project.id)?;
    for segment in &segments {
        validate_segment_scope(segment, &project.id, &file_ids)?;
    }
    let entries = if terminology_enabled {
        load_selected_glossaries(&tx, &project)?
    } else {
        Vec::new()
    };

    let loaded = LoadedQa {
        project,
        profile: effective_profile,
        segments,
        entries,
        terminology_enabled,
    };
    sql(tx.commit())?;
    drop(conn);
    prepare_owned(loaded)
}

fn prepare_owned(mut loaded: LoadedQa) -> Result<PreparedQa, QaServiceError> {
    if !loaded.terminology_enabled {
        return Ok(PreparedQa {
            profile: loaded.profile,
            source_locale: loaded.project.source_locale,
            target_locale: loaded.project.target_locale,
            segments: loaded.segments,
            snapshot: None,
        });
    }

    let source_locale = canonical_locale("project source locale", &loaded.project.source_locale)?;
    let target_locale = canonical_locale("project target locale", &loaded.project.target_locale)?;
    loaded
        .entries
        .sort_by_key(|entry| (entry.glossary_id, entry.id));
    let identity = snapshot_identity(
        loaded.project.id,
        &source_locale,
        &target_locale,
        &loaded.project.glossary_ids,
        &loaded.entries,
    )?;
    let snapshot = GlossarySnapshot::new(identity, loaded.entries)?;

    Ok(PreparedQa {
        profile: loaded.profile,
        source_locale,
        target_locale,
        segments: loaded.segments,
        snapshot: Some(snapshot),
    })
}

fn run_prepared_segment(mut prepared: PreparedQa) -> Result<QaResult, QaServiceError> {
    let segment = prepared
        .segments
        .pop()
        .ok_or_else(|| corrupt("QA preparation", "segment input is missing".to_owned()))?;
    let engine = QaEngine::new(prepared.profile);
    match prepared.snapshot.as_ref() {
        Some(snapshot) => {
            let context = QaTerminologyContext {
                source_locale: &prepared.source_locale,
                target_locale: &prepared.target_locale,
                snapshot,
            };
            Ok(engine.check_segment_with_terminology(&segment, &context)?)
        }
        None => Ok(engine.check_segment(&segment)),
    }
}

fn run_prepared_project(prepared: PreparedQa) -> Result<BatchQaResult, QaServiceError> {
    let engine = QaEngine::new(prepared.profile);
    match prepared.snapshot.as_ref() {
        Some(snapshot) => {
            let context = QaTerminologyContext {
                source_locale: &prepared.source_locale,
                target_locale: &prepared.target_locale,
                snapshot,
            };
            Ok(engine.check_batch_with_terminology(&prepared.segments, &context)?)
        }
        None => Ok(engine.check_batch(&prepared.segments)),
    }
}

fn has_enabled_terminology_rule(profile: &QaProfile) -> bool {
    profile.rules.iter().any(|rule| {
        rule.enabled
            && matches!(
                rule.id.as_str(),
                "missing_terminology" | "forbidden_terminology"
            )
    })
}

fn load_project(
    conn: &Connection,
    project_id: &Uuid,
) -> Result<Option<StoredProjectQa>, QaServiceError> {
    let mut stmt =
        sql(conn
            .prepare("SELECT id, source_lang, target_lang, settings FROM projects WHERE id = ?1"))?;
    let mut rows = sql(stmt.query([project_id.to_string()]))?;
    let Some(row) = sql(rows.next())? else {
        return Ok(None);
    };
    let id = parse_uuid(
        "project id",
        &stored_column::<String>(row, "id", "project")?,
    )?;
    let source_locale = stored_column(row, "source_lang", "project")?;
    let target_locale = stored_column(row, "target_lang", "project")?;
    let settings = stored_column::<String>(row, "settings", "project settings")?;
    let (glossary_ids, stored_profile) = parse_settings(&settings)?;
    Ok(Some(StoredProjectQa {
        id,
        source_locale,
        target_locale,
        glossary_ids,
        stored_profile,
    }))
}

fn parse_settings(raw: &str) -> Result<(Vec<Uuid>, QaProfile), QaServiceError> {
    let value: serde_json::Value = serde_json::from_str(raw)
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

    let stored_profile = match object.get("qa_profile") {
        None => QaProfile::default(),
        Some(value) => serde_json::from_value(value.clone()).map_err(|error| {
            corrupt(
                "project settings qa_profile",
                format!("expected a QA profile: {error}"),
            )
        })?,
    };
    Ok((glossary_ids, stored_profile))
}

fn load_segment_identity(
    conn: &Connection,
    segment_id: &Uuid,
) -> Result<Option<(Uuid, Uuid)>, QaServiceError> {
    let row = sql(conn
        .query_row(
            "SELECT project_id, file_id FROM segments WHERE id = ?1",
            [segment_id.to_string()],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional())?;
    row.map(|(project_id, file_id)| {
        Ok((
            parse_uuid("segment project id", &project_id)?,
            parse_uuid("segment file id", &file_id)?,
        ))
    })
    .transpose()
}

fn load_project_file_ids(
    conn: &Connection,
    project_id: &Uuid,
) -> Result<HashSet<Uuid>, QaServiceError> {
    let mut stmt = sql(
        conn.prepare("SELECT id, project_id FROM project_files WHERE project_id = ?1 ORDER BY id")
    )?;
    let mut rows = sql(stmt.query([project_id.to_string()]))?;
    let mut ids = HashSet::new();
    while let Some(row) = sql(rows.next())? {
        let id = parse_uuid(
            "project file id",
            &stored_column::<String>(row, "id", "project file")?,
        )?;
        let owner = parse_uuid(
            "project file project id",
            &stored_column::<String>(row, "project_id", "project file")?,
        )?;
        if owner != *project_id {
            return Err(corrupt(
                "project file",
                format!("file {id} has unexpected owner {owner}"),
            ));
        }
        ids.insert(id);
    }
    Ok(ids)
}

fn load_segment(conn: &Connection, segment_id: &Uuid) -> Result<Option<Segment>, QaServiceError> {
    let mut stmt = sql(conn.prepare("SELECT * FROM segments WHERE id = ?1"))?;
    let mut rows = sql(stmt.query([segment_id.to_string()]))?;
    rows.next()
        .map_err(|error| QaServiceError::Database(error.into()))?
        .map(strict_segment)
        .transpose()
}

fn load_project_segments(
    conn: &Connection,
    project_id: &Uuid,
) -> Result<Vec<Segment>, QaServiceError> {
    let mut stmt = sql(
        conn.prepare("SELECT * FROM segments WHERE project_id = ?1 ORDER BY file_id, idx, id")
    )?;
    let mut rows = sql(stmt.query([project_id.to_string()]))?;
    let mut segments = Vec::new();
    while let Some(row) = sql(rows.next())? {
        segments.push(strict_segment(row)?);
    }
    Ok(segments)
}

fn strict_segment(row: &Row<'_>) -> Result<Segment, QaServiceError> {
    let id = parse_uuid(
        "segment id",
        &stored_column::<String>(row, "id", "segment")?,
    )?;
    parse_uuid(
        "segment file id",
        &stored_column::<String>(row, "file_id", "segment")?,
    )?;
    parse_uuid(
        "segment project id",
        &stored_column::<String>(row, "project_id", "segment")?,
    )?;

    let index = stored_column::<i64>(row, "idx", "segment")?;
    u32::try_from(index)
        .map_err(|_| corrupt("segment", format!("{id} has invalid index {index}")))?;
    let revision = stored_column::<i64>(row, "edit_revision", "segment")?;
    if revision < 0 {
        return Err(corrupt(
            "segment",
            format!("{id} has invalid revision {revision}"),
        ));
    }
    strict_boolean(row, "locked", id)?;
    strict_boolean(row, "staged", id)?;
    let status = stored_column::<String>(row, "status", "segment")?;
    if !matches!(
        status.as_str(),
        "draft" | "translated" | "reviewed" | "approved" | "rejected"
    ) {
        return Err(corrupt(
            "segment",
            format!("{id} has unknown status {status:?}"),
        ));
    }
    strict_optional_json::<SegmentMetadata>(row, "metadata", id)?;
    strict_optional_json::<Vec<SegmentNote>>(row, "notes", id)?;
    strict_optional_json::<MatchInfo>(row, "match_info", id)?;

    SegmentRepository::row_to_segment(row)
        .map_err(|error| corrupt("segment", format!("{id} could not be decoded: {error}")))
}

fn strict_boolean(row: &Row<'_>, column: &'static str, id: Uuid) -> Result<(), QaServiceError> {
    let value = stored_column::<i64>(row, column, "segment")?;
    if matches!(value, 0 | 1) {
        Ok(())
    } else {
        Err(corrupt(
            "segment",
            format!("{id} has invalid {column} boolean {value}"),
        ))
    }
}

fn strict_optional_json<T>(
    row: &Row<'_>,
    column: &'static str,
    id: Uuid,
) -> Result<(), QaServiceError>
where
    T: serde::de::DeserializeOwned,
{
    let raw = stored_column::<Option<String>>(row, column, "segment")?;
    if let Some(raw) = raw {
        serde_json::from_str::<T>(&raw).map_err(|error| {
            corrupt(
                "segment",
                format!("{id} has malformed {column} JSON: {error}"),
            )
        })?;
    }
    Ok(())
}

fn validate_segment_scope(
    segment: &Segment,
    project_id: &Uuid,
    file_ids: &HashSet<Uuid>,
) -> Result<(), QaServiceError> {
    if segment.project_id != *project_id || !file_ids.contains(&segment.file_id) {
        return Err(QaServiceError::InconsistentProjectFileScope {
            project_id: *project_id,
            file_id: segment.file_id,
            segment_id: segment.id,
        });
    }
    Ok(())
}

fn load_selected_glossaries(
    conn: &Connection,
    project: &StoredProjectQa,
) -> Result<Vec<GlossaryEntry>, QaServiceError> {
    let project_source = canonical_locale("project source locale", &project.source_locale)?;
    let project_target = canonical_locale("project target locale", &project.target_locale)?;
    if project.glossary_ids.is_empty() {
        return Ok(Vec::new());
    }

    let placeholders = std::iter::repeat_n("?", project.glossary_ids.len())
        .collect::<Vec<_>>()
        .join(",");
    let selected = project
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

    for glossary_id in &project.glossary_ids {
        let Some((source, target)) = glossaries.get(glossary_id) else {
            return Err(QaServiceError::MissingSelectedGlossary(*glossary_id));
        };
        let source = canonical_locale("glossary source locale", source)?;
        let target = canonical_locale("glossary target locale", target)?;
        if source != project_source || target != project_target {
            return Err(QaServiceError::IncompatibleSelectedGlossary {
                glossary_id: *glossary_id,
                expected_source: project_source.clone(),
                expected_target: project_target.clone(),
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
    let selected_ids = project.glossary_ids.iter().copied().collect::<HashSet<_>>();
    let mut entries = Vec::new();
    while let Some(row) = sql(rows.next())? {
        if let Some(entry) = strict_approved_entry(row, &selected_ids)? {
            entries.push(entry);
        }
    }
    entries.sort_by_key(|entry| (entry.glossary_id, entry.id));
    Ok(entries)
}

fn strict_approved_entry(
    row: &Row<'_>,
    selected_ids: &HashSet<Uuid>,
) -> Result<Option<GlossaryEntry>, QaServiceError> {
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

fn parse_term_status(raw: &str) -> Result<TermStatus, QaServiceError> {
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

fn parse_part_of_speech(raw: Option<String>) -> Result<Option<PartOfSpeech>, QaServiceError> {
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
) -> Result<Vec<String>, QaServiceError> {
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
) -> Result<bool, QaServiceError> {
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
) -> Result<chrono::DateTime<chrono::Utc>, QaServiceError> {
    let raw = stored_column::<String>(row, column, "glossary entry")?;
    parse_datetime_opt(Some(&raw)).ok_or_else(|| {
        corrupt(
            "glossary entry",
            format!("{id} has invalid {column} timestamp {raw:?}"),
        )
    })
}

fn canonical_locale(entity: &'static str, raw: &str) -> Result<String, QaServiceError> {
    Locale::try_from_str(raw.trim())
        .map(|locale| locale.to_string())
        .map_err(|_| corrupt(entity, format!("invalid ICU locale {raw:?}")))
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
    project_id: Uuid,
    source_locale: &str,
    target_locale: &str,
    glossary_ids: &[Uuid],
    entries: &[GlossaryEntry],
) -> Result<String, QaServiceError> {
    let identity = SnapshotIdentity {
        version: SNAPSHOT_ID_VERSION,
        project_id,
        source_locale,
        target_locale,
        glossary_ids,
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

fn parse_uuid(entity: &'static str, raw: &str) -> Result<Uuid, QaServiceError> {
    Uuid::parse_str(raw).map_err(|error| corrupt(entity, format!("{raw:?}: {error}")))
}

fn stored_column<T>(
    row: &Row<'_>,
    column: &'static str,
    entity: &'static str,
) -> Result<T, QaServiceError>
where
    T: rusqlite::types::FromSql,
{
    row.get(column)
        .map_err(|error| corrupt(entity, format!("invalid {column}: {error}")))
}

fn corrupt(entity: &'static str, detail: impl Into<String>) -> QaServiceError {
    QaServiceError::CorruptStoredData {
        entity,
        detail: detail.into(),
    }
}

fn sql<T>(result: rusqlite::Result<T>) -> Result<T, QaServiceError> {
    result.map_err(|error| QaServiceError::Database(error.into()))
}

#[cfg(test)]
#[path = "qa/qa_tests.rs"]
mod qa_tests;
