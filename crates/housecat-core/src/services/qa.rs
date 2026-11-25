//! Repository-backed QA orchestration over one immutable SQLite read snapshot.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior};
use thiserror::Error;
use uuid::Uuid;

use crate::core::terminology::RecognitionError;
use crate::core::{QaEngine, QaTerminologyContext};
use crate::db::{Database, DbError, SegmentRepository};
use crate::models::{
    BatchQaResult, GlossaryEntry, MatchInfo, QaProfile, QaResult, Segment, SegmentMetadata,
    SegmentNote, VoiceScope,
};
use crate::services::terminology::{
    self, GlossarySelection, ProjectTerminology, TerminologyServiceError,
};
use crate::services::voice::{self, VoiceError};
use crate::core::terminology::GlossarySnapshot;

/// Re-exported so the QA tests keep naming the identity version they assert on;
/// `services::terminology` now owns it.
#[cfg(test)]
pub(crate) use crate::services::terminology::SNAPSHOT_ID_VERSION;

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
    #[error("voice scope resolution failed: {0}")]
    Voice(String),
}

/// Voice scope resolution reads two rows and validates nothing, so a repository
/// failure is the only error it can really produce; the second arm keeps any
/// variant added to `VoiceError` later visible with its own message instead of
/// silently swallowing it.
impl From<VoiceError> for QaServiceError {
    fn from(error: VoiceError) -> Self {
        match error {
            VoiceError::Database(error) => Self::Database(error),
            other => Self::Voice(other.to_string()),
        }
    }
}

/// The glossary snapshot is assembled by `services::terminology`, the one
/// provider every adapter uses. Its failures keep the QA variant names the
/// QA wire and tests already expose.
impl From<TerminologyServiceError> for QaServiceError {
    fn from(error: TerminologyServiceError) -> Self {
        match error {
            TerminologyServiceError::Database(error) => Self::Database(error),
            TerminologyServiceError::MissingProject(id) => Self::MissingProject(id),
            TerminologyServiceError::CorruptStoredData { entity, detail } => {
                Self::CorruptStoredData { entity, detail }
            }
            TerminologyServiceError::MissingSelectedGlossary(id) => {
                Self::MissingSelectedGlossary(id)
            }
            TerminologyServiceError::IncompatibleSelectedGlossary {
                glossary_id,
                expected_source,
                expected_target,
                actual_source,
                actual_target,
            } => Self::IncompatibleSelectedGlossary {
                glossary_id,
                expected_source,
                expected_target,
                actual_source,
                actual_target,
            },
            TerminologyServiceError::Recognition(error) => Self::Recognition(error),
        }
    }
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

/// Run QA for one stored segment as if its target were `target` (present):
/// the check a confirm makes on the text it is about to store, before that
/// text is written. Everything else (project, profile, glossaries, locales)
/// is read exactly as [`run_segment_qa`] reads it.
pub fn run_segment_qa_with_target(
    db: &Database,
    segment_id: &Uuid,
    target: &str,
    profile: Option<QaProfile>,
) -> Result<QaResult, QaServiceError> {
    let mut prepared = prepare_segment_qa(db, segment_id, profile, || {})?;
    for segment in &mut prepared.segments {
        segment.target = target.to_owned();
        segment.target_present = true;
    }
    run_prepared_segment(prepared)
}

/// The QA profile a project has stored (the default when it stores none):
/// which rules run, and whether errors or warnings block a confirm.
pub fn project_profile(db: &Database, project_id: &Uuid) -> Result<QaProfile, QaServiceError> {
    let conn = db.get()?;
    let project =
        load_project(&conn, project_id)?.ok_or(QaServiceError::MissingProject(*project_id))?;
    Ok(project.stored_profile)
}

/// Run QA for every stored segment in a project using one immutable read snapshot.
pub fn run_project_qa(
    db: &Database,
    project_id: &Uuid,
    profile: Option<QaProfile>,
) -> Result<BatchQaResult, QaServiceError> {
    let prepared = prepare_project_qa(db, project_id, profile, || {})?;
    let voice_scopes = resolve_voice_scopes(db, &prepared)?;
    run_prepared_project(prepared, voice_scopes)
}

struct StoredProjectQa {
    id: Uuid,
    source_locale: String,
    target_locale: String,
    /// The project's glossaries, from `project_glossary_links` in priority
    /// order. The links are the authority; `settings.glossary_ids` is a
    /// mirror.
    glossary_ids: Vec<Uuid>,
    stored_profile: QaProfile,
    /// `ProjectSettings.voice.enabled`. While it is false, no scope is
    /// resolved and no batch rule sees a voice, which is what makes the
    /// voice-disabled path byte-identical to the pre-voice one.
    voice_enabled: bool,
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
    voice_enabled: bool,
}

/// The project-scoped inputs `services::terminology` builds a snapshot from.
fn glossary_selection(project: &StoredProjectQa) -> Result<GlossarySelection, QaServiceError> {
    Ok(GlossarySelection {
        project_id: project.id,
        source_locale: terminology::canonical_locale(
            "project source locale",
            &project.source_locale,
        )?,
        target_locale: terminology::canonical_locale(
            "project target locale",
            &project.target_locale,
        )?,
        glossary_ids: project.glossary_ids.clone(),
    })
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
        terminology::load_selected_entries(&tx, &glossary_selection(&project)?)?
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
        terminology::load_selected_entries(&tx, &glossary_selection(&project)?)?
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

fn prepare_owned(loaded: LoadedQa) -> Result<PreparedQa, QaServiceError> {
    let voice_enabled = loaded.project.voice_enabled;
    if !loaded.terminology_enabled {
        return Ok(PreparedQa {
            profile: loaded.profile,
            source_locale: loaded.project.source_locale,
            target_locale: loaded.project.target_locale,
            segments: loaded.segments,
            snapshot: None,
            voice_enabled,
        });
    }

    let selection = glossary_selection(&loaded.project)?;
    let ProjectTerminology {
        source_locale,
        target_locale,
        snapshot,
        glossary_priority: _,
    } = terminology::build_terminology(&selection, loaded.entries)?;

    Ok(PreparedQa {
        profile: loaded.profile,
        source_locale,
        target_locale,
        segments: loaded.segments,
        snapshot: Some(snapshot),
        voice_enabled,
    })
}

fn run_prepared_segment(mut prepared: PreparedQa) -> Result<QaResult, QaServiceError> {
    let segment = prepared
        .segments
        .pop()
        .ok_or_else(|| corrupt("QA preparation", "segment input is missing".to_owned()))?;
    // The locale-sensitive rules get the locales the service already resolved,
    // rather than guessing whether `,` is a decimal point.
    let engine = QaEngine::new(prepared.profile)
        .with_locales(&prepared.source_locale, &prepared.target_locale);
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

/// The voice scope of every segment in the batch, or `None` when the project
/// has voice disabled — in which case nothing is read and the batch rules
/// behave exactly as they did before the voice model existed.
///
/// Resolution happens after the QA read snapshot has been committed and its
/// connection released: `voice::scope_for_segment` takes the `Database`, and
/// the pool is one connection wide for an in-memory database, so calling it
/// while the snapshot transaction is open would deadlock. The keys it reads
/// belong to the cast, not to the segments, so reading them just after the
/// snapshot rather than inside it costs nothing QA depends on.
///
/// The cache is keyed on `(speaker_id, phase_id)` — the pair that actually
/// determines the answer — so the query count is a function of the cast, not
/// of the script length.
fn resolve_voice_scopes(
    db: &Database,
    prepared: &PreparedQa,
) -> Result<Option<HashMap<Uuid, VoiceScope>>, QaServiceError> {
    if !prepared.voice_enabled {
        return Ok(None);
    }

    let mut cache: HashMap<(Uuid, Option<Uuid>), VoiceScope> = HashMap::new();
    let mut scopes = HashMap::new();
    for segment in &prepared.segments {
        let Some(speaker_id) = segment.speaker_id else {
            continue;
        };
        let key = (speaker_id, segment.phase_id);
        let scope = match cache.get(&key) {
            Some(cached) => cached.clone(),
            None => {
                // The one definition of the rule, borrowed rather than copied.
                let scope = voice::scope_for_segment(db, segment)?;
                cache.insert(key, scope.clone());
                scope
            }
        };
        scopes.insert(segment.id, scope);
    }
    Ok(Some(scopes))
}

fn run_prepared_project(
    prepared: PreparedQa,
    voice_scopes: Option<HashMap<Uuid, VoiceScope>>,
) -> Result<BatchQaResult, QaServiceError> {
    let mut engine = QaEngine::new(prepared.profile)
        .with_locales(&prepared.source_locale, &prepared.target_locale);
    if let Some(scopes) = voice_scopes {
        engine = engine.with_voice_scopes(scopes);
    }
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
    let (stored_profile, voice_enabled) = parse_settings(&settings)?;
    // `project_glossary_links` is the authority for which glossaries a project
    // has. QA used to read `settings.glossary_ids`, which nothing but the
    // glossary UI wrote; it is now a mirror the link service maintains, and
    // the scope of every terminology rule comes from the links, in priority
    // order, exactly as the editor's recognition does.
    let glossary_ids = terminology::linked_glossary_ids(conn, &id)?;
    Ok(Some(StoredProjectQa {
        id,
        source_locale,
        target_locale,
        glossary_ids,
        stored_profile,
        voice_enabled,
    }))
}

fn parse_settings(raw: &str) -> Result<(QaProfile, bool), QaServiceError> {
    // The `glossary_ids` mirror is validated by the terminology service, so QA
    // and every other recognition caller judge a corrupt settings blob by the
    // same rules. Its *value* is not used: the selection comes from the links.
    let _mirror = terminology::selected_glossary_ids(raw)?;
    let value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|error| corrupt("project settings", error.to_string()))?;
    let object = value
        .as_object()
        .ok_or_else(|| corrupt("project settings", "expected a JSON object"))?;
    let stored_profile = match object.get("qa_profile") {
        None => QaProfile::default(),
        Some(value) => serde_json::from_value(value.clone()).map_err(|error| {
            corrupt(
                "project settings qa_profile",
                format!("expected a QA profile: {error}"),
            )
        })?,
    };
    // Voice is off unless the project says otherwise, and a settings blob that
    // predates the voice model has no `voice` key at all.
    let voice_enabled = object
        .get("voice")
        .and_then(|voice| voice.get("enabled"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    Ok((stored_profile, voice_enabled))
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
