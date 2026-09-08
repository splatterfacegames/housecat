//! Connection-scoped persistence for atomic edit operations.

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use thiserror::Error;
use uuid::Uuid;

use super::RevisionSourceType;
use crate::models::{
    ActorId, AttributionSource, MatchInfo, OperationId, PhaseSource, RevisionToken, SegmentNote,
    SegmentSnapshot, SegmentStatus, VoiceAssignment,
};

#[derive(Debug, Error)]
pub enum OperationRepoError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("stored JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("stored operation data is invalid: {0}")]
    InvalidStoredData(String),
}

pub(crate) type OperationRepoResult<T> = Result<T, OperationRepoError>;

#[derive(Debug, Clone)]
pub(crate) struct StoredOperation {
    pub kind: String,
    pub actor_id: String,
    pub request_schema: i64,
    pub request_sha256: String,
    pub request_json: String,
    pub outcome_json: String,
}

pub(crate) struct NewOperation<'a> {
    pub id: OperationId,
    pub kind: &'a str,
    pub actor_id: &'a ActorId,
    pub request_schema: i64,
    pub request_sha256: &'a str,
    pub request_json: &'a str,
    pub outcome_json: &'a str,
}

pub(crate) struct NewOperationChange<'a> {
    pub operation_id: OperationId,
    pub ordinal: i64,
    pub entity_kind: &'a str,
    pub entity_id: Uuid,
    pub before: &'a SegmentSnapshot,
    pub after: &'a SegmentSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredOperationDispatch {
    pub operation_id: OperationId,
    pub project_id: String,
    pub kind: String,
    pub actor_id: String,
    pub request_schema: i64,
    pub request_sha256: String,
    pub request_json: String,
    pub state: String,
    pub created_at: String,
    pub completed_at: Option<String>,
    pub acknowledged_at: Option<String>,
}

pub(crate) struct NewOperationDispatch<'a> {
    pub operation_id: OperationId,
    pub project_id: Uuid,
    pub kind: &'a str,
    pub actor_id: &'a ActorId,
    pub request_schema: i64,
    pub request_sha256: &'a str,
    pub request_json: &'a str,
}

#[derive(Debug, Clone)]
pub(crate) struct StoredOperationRecord {
    pub operation_id: OperationId,
    pub operation: StoredOperation,
}

/// This repository deliberately borrows one connection. A transaction can be
/// passed through `Transaction`'s `Deref<Connection>` implementation, keeping
/// every operation write on the same SQLite transaction.
pub(crate) struct OperationRepository<'a> {
    conn: &'a Connection,
}

impl<'a> OperationRepository<'a> {
    pub(crate) fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    pub(crate) fn find_operation(
        &self,
        id: OperationId,
    ) -> OperationRepoResult<Option<StoredOperation>> {
        Ok(self
            .conn
            .query_row(
                "SELECT kind, actor_id, request_schema, request_sha256, request_json, outcome_json
                 FROM operations WHERE id = ?",
                [id.0.to_string()],
                |row| {
                    Ok(StoredOperation {
                        kind: row.get(0)?,
                        actor_id: row.get(1)?,
                        request_schema: row.get(2)?,
                        request_sha256: row.get(3)?,
                        request_json: row.get(4)?,
                        outcome_json: row.get(5)?,
                    })
                },
            )
            .optional()?)
    }

    pub(crate) fn find_dispatch(
        &self,
        id: OperationId,
    ) -> OperationRepoResult<Option<StoredOperationDispatch>> {
        let row = self
            .conn
            .query_row(
                "SELECT project_id, kind, actor_id, request_schema, request_sha256,
                        request_json, state, created_at, completed_at, acknowledged_at
                 FROM operation_dispatches WHERE operation_id = ?",
                [id.0.to_string()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, String>(7)?,
                        row.get::<_, Option<String>>(8)?,
                        row.get::<_, Option<String>>(9)?,
                    ))
                },
            )
            .optional()?;
        Ok(row.map(
            |(
                project_id,
                kind,
                actor_id,
                request_schema,
                request_sha256,
                request_json,
                state,
                created_at,
                completed_at,
                acknowledged_at,
            )| StoredOperationDispatch {
                operation_id: id,
                project_id,
                kind,
                actor_id,
                request_schema,
                request_sha256,
                request_json,
                state,
                created_at,
                completed_at,
                acknowledged_at,
            },
        ))
    }

    pub(crate) fn insert_dispatch(
        &self,
        dispatch: &NewOperationDispatch<'_>,
    ) -> OperationRepoResult<()> {
        self.conn.execute(
            "INSERT INTO operation_dispatches
             (operation_id, project_id, kind, actor_id, request_schema,
              request_sha256, request_json, state, created_at, completed_at, acknowledged_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, 'pending', ?, NULL, NULL)",
            params![
                dispatch.operation_id.0.to_string(),
                dispatch.project_id.to_string(),
                dispatch.kind,
                dispatch.actor_id.0,
                dispatch.request_schema,
                dispatch.request_sha256,
                dispatch.request_json,
                Utc::now().to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub(crate) fn complete_dispatch(
        &self,
        dispatch: &NewOperationDispatch<'_>,
    ) -> OperationRepoResult<()> {
        let changed = self.conn.execute(
            "UPDATE operation_dispatches
             SET state = 'completed', completed_at = ?
             WHERE operation_id = ? AND project_id = ? AND kind = ? AND actor_id = ?
               AND request_schema = ? AND request_sha256 = ? AND request_json = ?
               AND state = 'pending' AND completed_at IS NULL AND acknowledged_at IS NULL
               AND EXISTS (
                   SELECT 1 FROM operations o
                   WHERE o.id = operation_dispatches.operation_id
                     AND o.kind = operation_dispatches.kind
                     AND o.actor_id = operation_dispatches.actor_id
                     AND o.request_schema = operation_dispatches.request_schema
                     AND o.request_sha256 = operation_dispatches.request_sha256
                     AND o.request_json = operation_dispatches.request_json
               )",
            params![
                Utc::now().to_rfc3339(),
                dispatch.operation_id.0.to_string(),
                dispatch.project_id.to_string(),
                dispatch.kind,
                dispatch.actor_id.0,
                dispatch.request_schema,
                dispatch.request_sha256,
                dispatch.request_json,
            ],
        )?;
        if changed != 1 {
            return Err(OperationRepoError::InvalidStoredData(format!(
                "dispatch {} did not complete exactly one matching pending row",
                dispatch.operation_id.0
            )));
        }
        Ok(())
    }

    pub(crate) fn acknowledge_dispatch(
        &self,
        dispatch: &NewOperationDispatch<'_>,
    ) -> OperationRepoResult<String> {
        let now = Utc::now().to_rfc3339();
        let changed = self.conn.execute(
            "UPDATE operation_dispatches
             SET acknowledged_at = COALESCE(acknowledged_at, ?)
             WHERE operation_id = ? AND project_id = ? AND kind = ? AND actor_id = ?
               AND request_schema = ? AND request_sha256 = ? AND request_json = ?
               AND state = 'completed' AND completed_at IS NOT NULL",
            params![
                now,
                dispatch.operation_id.0.to_string(),
                dispatch.project_id.to_string(),
                dispatch.kind,
                dispatch.actor_id.0,
                dispatch.request_schema,
                dispatch.request_sha256,
                dispatch.request_json,
            ],
        )?;
        if changed != 1 {
            return Err(OperationRepoError::InvalidStoredData(format!(
                "dispatch {} did not acknowledge exactly one matching completed row",
                dispatch.operation_id.0
            )));
        }
        self.conn
            .query_row(
                "SELECT acknowledged_at FROM operation_dispatches WHERE operation_id = ?",
                [dispatch.operation_id.0.to_string()],
                |row| row.get::<_, String>(0),
            )
            .map_err(Into::into)
    }

    pub(crate) fn is_legacy_operation(&self, id: OperationId) -> OperationRepoResult<bool> {
        self.conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM operation_dispatch_legacy WHERE operation_id = ?)",
                [id.0.to_string()],
                |row| row.get(0),
            )
            .map_err(Into::into)
    }

    pub(crate) fn list_unacknowledged_dispatches(
        &self,
        project_id: Uuid,
        actor_id: &ActorId,
    ) -> OperationRepoResult<Vec<StoredOperationDispatch>> {
        let mut statement = self.conn.prepare(
            "SELECT operation_id, project_id, kind, actor_id, request_schema,
                    request_sha256, request_json, state, created_at, completed_at, acknowledged_at
             FROM operation_dispatches
             WHERE project_id = ? AND actor_id = ? AND acknowledged_at IS NULL
             ORDER BY created_at, operation_id",
        )?;
        let rows = statement.query_map(params![project_id.to_string(), actor_id.0], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<String>>(10)?,
            ))
        })?;
        let mut dispatches = Vec::new();
        for row in rows {
            let (
                operation_id,
                project_id,
                kind,
                actor_id,
                request_schema,
                request_sha256,
                request_json,
                state,
                created_at,
                completed_at,
                acknowledged_at,
            ) = row?;
            dispatches.push(StoredOperationDispatch {
                operation_id: OperationId(parse_uuid(&operation_id, "dispatch operation_id")?),
                project_id,
                kind,
                actor_id,
                request_schema,
                request_sha256,
                request_json,
                state,
                created_at,
                completed_at,
                acknowledged_at,
            });
        }
        Ok(dispatches)
    }

    pub(crate) fn list_batch_dispatch_candidates(
        &self,
    ) -> OperationRepoResult<Vec<StoredOperationDispatch>> {
        let mut statement = self.conn.prepare(
            "SELECT operation_id, project_id, kind, actor_id, request_schema,
                    request_sha256, request_json, state, created_at, completed_at, acknowledged_at
             FROM operation_dispatches d
             WHERE (d.kind = 'edit_segment_batch' AND d.request_schema = 1)
                OR (d.kind = 'edit_segment_grid_batch' AND d.request_schema = 1)
                OR (d.kind = 'undo_segment_batch' AND d.request_schema = 1)
                OR CASE WHEN json_valid(d.request_json) AND json_type(d.request_json, '$') = 'object'
                     THEN (json_extract(d.request_json, '$.kind') = 'edit_segment_batch'
                           AND json_extract(d.request_json, '$.request_schema') = 1)
                       OR (json_extract(d.request_json, '$.kind') = 'edit_segment_grid_batch'
                           AND json_extract(d.request_json, '$.request_schema') = 1)
                       OR (json_extract(d.request_json, '$.kind') = 'undo_segment_batch'
                           AND json_extract(d.request_json, '$.request_schema') = 1)
                     ELSE 0 END
             ORDER BY created_at, operation_id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<String>>(10)?,
            ))
        })?;
        let mut dispatches = Vec::new();
        for row in rows {
            let (
                operation_id,
                project_id,
                kind,
                actor_id,
                request_schema,
                request_sha256,
                request_json,
                state,
                created_at,
                completed_at,
                acknowledged_at,
            ) = row?;
            dispatches.push(StoredOperationDispatch {
                operation_id: OperationId(parse_uuid(&operation_id, "dispatch operation_id")?),
                project_id,
                kind,
                actor_id,
                request_schema,
                request_sha256,
                request_json,
                state,
                created_at,
                completed_at,
                acknowledged_at,
            });
        }
        Ok(dispatches)
    }

    pub(crate) fn list_known_batch_operations(
        &self,
    ) -> OperationRepoResult<Vec<StoredOperationRecord>> {
        let mut statement = self.conn.prepare(
            "SELECT o.id, o.kind, o.actor_id, o.request_schema, o.request_sha256,
                    o.request_json, o.outcome_json
             FROM operations o
             LEFT JOIN operation_dispatches d ON d.operation_id = o.id
             WHERE (o.kind = 'edit_segment_batch' AND o.request_schema = 1)
                OR (o.kind = 'edit_segment_grid_batch' AND o.request_schema = 1)
                OR (o.kind = 'undo_segment_batch' AND o.request_schema = 1)
                OR (d.kind = 'edit_segment_batch' AND d.request_schema = 1)
                OR (d.kind = 'edit_segment_grid_batch' AND d.request_schema = 1)
                OR (d.kind = 'undo_segment_batch' AND d.request_schema = 1)
                OR CASE WHEN json_valid(o.request_json) AND json_type(o.request_json, '$') = 'object'
                     THEN (json_extract(o.request_json, '$.kind') = 'edit_segment_batch'
                           AND json_extract(o.request_json, '$.request_schema') = 1)
                       OR (json_extract(o.request_json, '$.kind') = 'edit_segment_grid_batch'
                           AND json_extract(o.request_json, '$.request_schema') = 1)
                       OR (json_extract(o.request_json, '$.kind') = 'undo_segment_batch'
                           AND json_extract(o.request_json, '$.request_schema') = 1)
                     ELSE 0 END
             ORDER BY o.committed_at DESC, o.id DESC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        })?;
        let mut operations = Vec::new();
        for row in rows {
            let (id, kind, actor_id, request_schema, request_sha256, request_json, outcome_json) =
                row?;
            operations.push(StoredOperationRecord {
                operation_id: OperationId(parse_uuid(&id, "operation id")?),
                operation: StoredOperation {
                    kind,
                    actor_id,
                    request_schema,
                    request_sha256,
                    request_json,
                    outcome_json,
                },
            });
        }
        Ok(operations)
    }

    pub(crate) fn insert_operation(&self, operation: &NewOperation<'_>) -> OperationRepoResult<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO operations
             (id, kind, actor_id, request_schema, request_sha256, request_json,
              outcome_json, created_at, committed_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                operation.id.0.to_string(),
                operation.kind,
                operation.actor_id.0,
                operation.request_schema,
                operation.request_sha256,
                operation.request_json,
                operation.outcome_json,
                now,
                now,
            ],
        )?;
        Ok(())
    }

    pub(crate) fn insert_segment_change(
        &self,
        change: &NewOperationChange<'_>,
    ) -> OperationRepoResult<()> {
        let before_json = serde_json::to_string(change.before)?;
        let after_json = serde_json::to_string(change.after)?;
        self.conn.execute(
            "INSERT INTO operation_changes
             (operation_id, ordinal, entity_kind, entity_id, before_revision,
              after_revision, before_json, after_json)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                change.operation_id.0.to_string(),
                change.ordinal,
                change.entity_kind,
                change.entity_id.to_string(),
                change.before.revision.0,
                change.after.revision.0,
                before_json,
                after_json,
            ],
        )?;
        Ok(())
    }

    pub(crate) fn load_segment_snapshot(
        &self,
        segment_id: Uuid,
    ) -> OperationRepoResult<Option<SegmentSnapshot>> {
        type RawSnapshot = (
            String,
            i64,
            String,
            Option<String>,
            i64,
            i64,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        );

        let raw: Option<RawSnapshot> = self
            .conn
            .query_row(
                "SELECT target, edit_revision, status, notes, locked, staged, match_info,
                        speaker_raw, speaker_id, speaker_source, phase_id, phase_source,
                        modified_by
                 FROM segments WHERE id = ?",
                [segment_id.to_string()],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                        row.get(12)?,
                    ))
                },
            )
            .optional()?;

        let Some((
            target,
            revision,
            status,
            notes,
            locked,
            staged,
            match_info,
            speaker_raw,
            speaker_id,
            speaker_source,
            phase_id,
            phase_source,
            modified_by,
        )) = raw
        else {
            return Ok(None);
        };

        if revision < 0 {
            return Err(OperationRepoError::InvalidStoredData(format!(
                "segment {segment_id} has negative edit revision {revision}"
            )));
        }

        let notes = match notes {
            Some(json) => deserialize_exact::<Vec<SegmentNote>>(&json, "notes")?,
            None => Vec::new(),
        };
        let match_info = match match_info {
            Some(json) => Some(deserialize_exact::<MatchInfo>(&json, "match_info")?),
            None => None,
        };
        let speaker_id = parse_optional_uuid(speaker_id, "speaker_id")?;
        let phase_id = parse_optional_uuid(phase_id, "phase_id")?;
        let speaker_source = parse_attribution_source(speaker_source)?;
        let phase_source = parse_phase_source(phase_source)?;

        Ok(Some(SegmentSnapshot {
            segment_id,
            revision: RevisionToken(revision),
            target,
            status: parse_status(&status)?,
            notes,
            locked: parse_boolean(locked, "locked")?,
            staged: parse_boolean(staged, "staged")?,
            match_info,
            voice: VoiceAssignment {
                speaker_raw,
                speaker_id,
                speaker_source,
                phase_id,
                phase_source,
            },
            modified_by,
        }))
    }

    pub(crate) fn update_segment_cas(
        &self,
        expected_revision: RevisionToken,
        after: &SegmentSnapshot,
    ) -> OperationRepoResult<bool> {
        let notes_json = serde_json::to_string(&after.notes)?;
        let match_info_json = serialize_optional(&after.match_info)?;
        let changed = self.conn.execute(
            "UPDATE segments
             SET target = ?, status = ?, notes = ?, locked = ?, staged = ?, match_info = ?,
                 speaker_raw = ?, speaker_id = ?, speaker_source = ?, phase_id = ?,
                 phase_source = ?, modified_at = ?, modified_by = ?,
                 edit_revision = edit_revision + 1
             WHERE id = ? AND edit_revision = ?",
            params![
                after.target,
                status_to_db(after.status),
                notes_json,
                after.locked,
                after.staged,
                match_info_json,
                after.voice.speaker_raw,
                after.voice.speaker_id.map(|id| id.to_string()),
                after.voice.speaker_source.map(|source| source.as_str()),
                after.voice.phase_id.map(|id| id.to_string()),
                after.voice.phase_source.map(|source| source.as_str()),
                Utc::now().to_rfc3339(),
                after.modified_by,
                after.segment_id.to_string(),
                expected_revision.0,
            ],
        )?;
        Ok(changed == 1)
    }

    pub(crate) fn insert_legacy_revision(
        &self,
        operation_id: OperationId,
        actor_id: &ActorId,
        after: &SegmentSnapshot,
        source_type: RevisionSourceType,
    ) -> OperationRepoResult<()> {
        let current_max: Option<i64> = self.conn.query_row(
            "SELECT MAX(version) FROM segment_revisions WHERE segment_id = ?",
            [after.segment_id.to_string()],
            |row| row.get(0),
        )?;
        let current_max = current_max.unwrap_or(0);
        if current_max < 0 {
            return Err(OperationRepoError::InvalidStoredData(format!(
                "negative legacy revision version {current_max} for segment {}",
                after.segment_id
            )));
        }
        let version = current_max.checked_add(1).ok_or_else(|| {
            OperationRepoError::InvalidStoredData(format!(
                "revision version overflow for segment {}",
                after.segment_id
            ))
        })?;
        self.conn.execute(
            "INSERT INTO segment_revisions
             (id, segment_id, version, target_text, source_type, created_at, created_by,
              operation_id, edit_revision)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                Uuid::new_v4().to_string(),
                after.segment_id.to_string(),
                version,
                after.target,
                source_type.as_str(),
                Utc::now().to_rfc3339(),
                actor_id.0,
                operation_id.0.to_string(),
                after.revision.0,
            ],
        )?;
        Ok(())
    }

    /// A receipt acknowledges only the draft generation that produced it.
    /// Newer typing keeps its text and becomes dirty on the new base revision.
    pub(crate) fn acknowledge_draft(
        &self,
        client_id: &str,
        segment_id: Uuid,
        operation_id: OperationId,
        generation: i64,
        request_json: &str,
        revision: RevisionToken,
        applied_target: &str,
    ) -> OperationRepoResult<()> {
        let stored: Option<(i64, String, Option<String>, Option<i64>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT generation, latest_target, pending_operation_id,
                        pending_generation, pending_request_json
                 FROM edit_drafts WHERE client_id = ? AND segment_id = ?",
                params![client_id, segment_id.to_string()],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .optional()?;
        let Some((
            stored_generation,
            latest_target,
            pending_operation_id,
            pending_generation,
            pending_request_json,
        )) = stored
        else {
            return Ok(());
        };
        let operation_id_text = operation_id.0.to_string();
        if pending_operation_id.as_deref() != Some(operation_id_text.as_str())
            || pending_generation != Some(generation)
            || pending_request_json.as_deref() != Some(request_json)
        {
            return Ok(());
        }

        if stored_generation == generation && latest_target == applied_target {
            self.conn.execute(
                "DELETE FROM edit_drafts
                 WHERE client_id = ? AND segment_id = ? AND generation = ?
                   AND pending_operation_id = ? AND pending_generation = ?",
                params![
                    client_id,
                    segment_id.to_string(),
                    generation,
                    operation_id_text,
                    generation,
                ],
            )?;
        } else {
            self.conn.execute(
                "UPDATE edit_drafts
                 SET base_revision = ?, pending_operation_id = NULL,
                     pending_generation = NULL, pending_request_json = NULL,
                     state = 'dirty', error_code = NULL, updated_at = ?
                 WHERE client_id = ? AND segment_id = ?
                   AND pending_operation_id = ? AND pending_generation = ?",
                params![
                    revision.0,
                    Utc::now().to_rfc3339(),
                    client_id,
                    segment_id.to_string(),
                    operation_id_text,
                    generation,
                ],
            )?;
        }
        Ok(())
    }
}

fn serialize_optional<T: Serialize>(value: &Option<T>) -> OperationRepoResult<Option<String>> {
    value
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(Into::into)
}

fn deserialize_exact<T>(json: &str, field: &str) -> OperationRepoResult<T>
where
    T: serde::de::DeserializeOwned + Serialize,
{
    let raw: serde_json::Value = serde_json::from_str(json)?;
    let decoded: T = serde_json::from_value(raw.clone())?;
    if serde_json::to_value(&decoded)? != raw {
        return Err(OperationRepoError::InvalidStoredData(format!(
            "{field} contains unsupported fields or non-canonical values"
        )));
    }
    Ok(decoded)
}

fn parse_optional_uuid(value: Option<String>, field: &str) -> OperationRepoResult<Option<Uuid>> {
    value
        .map(|value| {
            Uuid::parse_str(&value).map_err(|error| {
                OperationRepoError::InvalidStoredData(format!(
                    "invalid {field} UUID {value:?}: {error}"
                ))
            })
        })
        .transpose()
}

fn parse_uuid(value: &str, field: &str) -> OperationRepoResult<Uuid> {
    Uuid::parse_str(value).map_err(|error| {
        OperationRepoError::InvalidStoredData(format!("invalid {field} UUID {value:?}: {error}"))
    })
}

fn parse_boolean(value: i64, field: &str) -> OperationRepoResult<bool> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(OperationRepoError::InvalidStoredData(format!(
            "invalid {field} boolean {other}"
        ))),
    }
}

fn parse_status(value: &str) -> OperationRepoResult<SegmentStatus> {
    match value {
        "draft" => Ok(SegmentStatus::Draft),
        "translated" => Ok(SegmentStatus::Translated),
        "reviewed" => Ok(SegmentStatus::Reviewed),
        "approved" => Ok(SegmentStatus::Approved),
        "rejected" => Ok(SegmentStatus::Rejected),
        other => Err(OperationRepoError::InvalidStoredData(format!(
            "invalid segment status {other:?}"
        ))),
    }
}

pub(crate) fn status_to_db(status: SegmentStatus) -> &'static str {
    match status {
        SegmentStatus::Draft => "draft",
        SegmentStatus::Translated => "translated",
        SegmentStatus::Reviewed => "reviewed",
        SegmentStatus::Approved => "approved",
        SegmentStatus::Rejected => "rejected",
    }
}

fn parse_attribution_source(
    value: Option<String>,
) -> OperationRepoResult<Option<AttributionSource>> {
    value
        .map(|value| {
            AttributionSource::from_db_str(&value).ok_or_else(|| {
                OperationRepoError::InvalidStoredData(format!("invalid speaker_source {value:?}"))
            })
        })
        .transpose()
}

fn parse_phase_source(value: Option<String>) -> OperationRepoResult<Option<PhaseSource>> {
    value
        .map(|value| {
            PhaseSource::from_db_str(&value).ok_or_else(|| {
                OperationRepoError::InvalidStoredData(format!("invalid phase_source {value:?}"))
            })
        })
        .transpose()
}
