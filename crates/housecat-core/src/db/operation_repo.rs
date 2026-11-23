//! Connection-scoped persistence for atomic edit operations.

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use thiserror::Error;
use uuid::Uuid;

use super::RevisionSourceType;
use crate::models::{
    ActorId, AttributionSource, MatchInfo, OperationId, PhaseSource, RevisionToken, SegmentNote,
    SegmentSnapshot, SegmentSnapshotV2, SegmentStatus, TargetState, VoiceAssignment,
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

pub(crate) struct NewOperationChangeV2<'a> {
    pub operation_id: OperationId,
    pub ordinal: i64,
    pub entity_kind: &'a str,
    pub entity_id: Uuid,
    pub before: &'a SegmentSnapshotV2,
    pub after: &'a SegmentSnapshotV2,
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
             WHERE (d.kind = 'edit_segment_batch' AND d.request_schema IN (1, 2))
                OR (d.kind = 'edit_segment_grid_batch' AND d.request_schema IN (1, 2))
                OR (d.kind = 'undo_segment_batch' AND d.request_schema IN (1, 2))
                OR CASE WHEN json_valid(d.request_json) AND json_type(d.request_json, '$') = 'object'
                     THEN (json_extract(d.request_json, '$.kind') = 'edit_segment_batch'
                           AND json_extract(d.request_json, '$.request_schema') IN (1, 2))
                       OR (json_extract(d.request_json, '$.kind') = 'edit_segment_grid_batch'
                           AND json_extract(d.request_json, '$.request_schema') IN (1, 2))
                       OR (json_extract(d.request_json, '$.kind') = 'undo_segment_batch'
                           AND json_extract(d.request_json, '$.request_schema') IN (1, 2))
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
             WHERE (o.kind = 'edit_segment_batch' AND o.request_schema IN (1, 2))
                OR (o.kind = 'edit_segment_grid_batch' AND o.request_schema IN (1, 2))
                OR (o.kind = 'undo_segment_batch' AND o.request_schema IN (1, 2))
                OR (d.kind = 'edit_segment_batch' AND d.request_schema IN (1, 2))
                OR (d.kind = 'edit_segment_grid_batch' AND d.request_schema IN (1, 2))
                OR (d.kind = 'undo_segment_batch' AND d.request_schema IN (1, 2))
                OR CASE WHEN json_valid(o.request_json) AND json_type(o.request_json, '$') = 'object'
                     THEN (json_extract(o.request_json, '$.kind') = 'edit_segment_batch'
                           AND json_extract(o.request_json, '$.request_schema') IN (1, 2))
                       OR (json_extract(o.request_json, '$.kind') = 'edit_segment_grid_batch'
                           AND json_extract(o.request_json, '$.request_schema') IN (1, 2))
                       OR (json_extract(o.request_json, '$.kind') = 'undo_segment_batch'
                           AND json_extract(o.request_json, '$.request_schema') IN (1, 2))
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

    #[allow(dead_code)] // schema-2 service wiring follows this storage-only staging slice
    pub(crate) fn insert_segment_change_v2(
        &self,
        change: &NewOperationChangeV2<'_>,
    ) -> OperationRepoResult<()> {
        change
            .before
            .validate()
            .map_err(|error| OperationRepoError::InvalidStoredData(error.to_string()))?;
        change
            .after
            .validate()
            .map_err(|error| OperationRepoError::InvalidStoredData(error.to_string()))?;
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
        self.load_segment_snapshot_v1(segment_id)
    }

    pub(crate) fn load_segment_snapshot_v1(
        &self,
        segment_id: Uuid,
    ) -> OperationRepoResult<Option<SegmentSnapshot>> {
        self.load_segment_snapshot_v2(segment_id)?
            .map(|snapshot| {
                snapshot.project_legacy().map_err(|error| {
                    OperationRepoError::InvalidStoredData(format!(
                        "legacy_state_unrepresentable: segment {segment_id}: {error}"
                    ))
                })
            })
            .transpose()
    }

    pub(crate) fn load_segment_snapshot_v2(
        &self,
        segment_id: Uuid,
    ) -> OperationRepoResult<Option<SegmentSnapshotV2>> {
        type RawSnapshot = (
            String,
            i64,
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
                "SELECT target, target_present, edit_revision, status, notes, locked, staged, match_info,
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
                        row.get(13)?,
                    ))
                },
            )
            .optional()?;

        let Some((
            target,
            target_present,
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
        let target_present = parse_boolean(target_present, "target_present")?;

        let snapshot = SegmentSnapshotV2::try_new(
            segment_id,
            RevisionToken(revision),
            target,
            target_present,
            parse_status(&status)?,
            notes,
            parse_boolean(locked, "locked")?,
            parse_boolean(staged, "staged")?,
            match_info,
            VoiceAssignment {
                speaker_raw,
                speaker_id,
                speaker_source,
                phase_id,
                phase_source,
            },
            modified_by,
        )
        .map_err(|error| OperationRepoError::InvalidStoredData(error.to_string()))?;
        Ok(Some(snapshot))
    }

    pub(crate) fn update_segment_cas(
        &self,
        expected_revision: RevisionToken,
        after: &SegmentSnapshot,
    ) -> OperationRepoResult<bool> {
        self.update_segment_cas_v1(expected_revision, after)
    }

    pub(crate) fn update_segment_cas_v1(
        &self,
        expected_revision: RevisionToken,
        after: &SegmentSnapshot,
    ) -> OperationRepoResult<bool> {
        let target_state = TargetState::from_legacy(after.target.clone());
        let notes_json = serde_json::to_string(&after.notes)?;
        let match_info_json = serialize_optional(&after.match_info)?;
        let changed = self.conn.execute(
            "UPDATE segments
             SET target = ?, target_present = ?, status = ?, notes = ?, locked = ?, staged = ?, match_info = ?,
                 speaker_raw = ?, speaker_id = ?, speaker_source = ?, phase_id = ?,
                 phase_source = ?, modified_at = ?, modified_by = ?,
                 edit_revision = edit_revision + 1
             WHERE id = ? AND edit_revision = ?",
            params![
                target_state.target(),
                target_state.is_present(),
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

    #[allow(dead_code)] // schema-2 service wiring follows this storage-only staging slice
    pub(crate) fn update_segment_cas_v2(
        &self,
        expected_revision: RevisionToken,
        after: &SegmentSnapshotV2,
    ) -> OperationRepoResult<bool> {
        after
            .validate()
            .map_err(|error| OperationRepoError::InvalidStoredData(error.to_string()))?;
        let notes_json = serde_json::to_string(&after.notes)?;
        let match_info_json = serialize_optional(&after.match_info)?;
        let changed = self.conn.execute(
            "UPDATE segments
             SET target = ?, target_present = ?, status = ?, notes = ?, locked = ?, staged = ?, match_info = ?,
                 speaker_raw = ?, speaker_id = ?, speaker_source = ?, phase_id = ?,
                 phase_source = ?, modified_at = ?, modified_by = ?,
                 edit_revision = edit_revision + 1
             WHERE id = ? AND edit_revision = ?",
            params![
                after.target,
                after.target_present,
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
        self.insert_revision_target_state(
            operation_id,
            actor_id,
            after.segment_id,
            after.revision,
            &TargetState::from_legacy(after.target.clone()),
            source_type,
        )
    }

    #[allow(dead_code)] // schema-2 service wiring follows this storage-only staging slice
    pub(crate) fn insert_revision_v2(
        &self,
        operation_id: OperationId,
        actor_id: &ActorId,
        after: &SegmentSnapshotV2,
        source_type: RevisionSourceType,
    ) -> OperationRepoResult<()> {
        let state = after
            .target_state()
            .map_err(|error| OperationRepoError::InvalidStoredData(error.to_string()))?;
        self.insert_revision_target_state(
            operation_id,
            actor_id,
            after.segment_id,
            after.revision,
            &state,
            source_type,
        )
    }

    fn insert_revision_target_state(
        &self,
        operation_id: OperationId,
        actor_id: &ActorId,
        segment_id: Uuid,
        edit_revision: RevisionToken,
        target_state: &TargetState,
        source_type: RevisionSourceType,
    ) -> OperationRepoResult<()> {
        let current_max: Option<i64> = self.conn.query_row(
            "SELECT MAX(version) FROM segment_revisions WHERE segment_id = ?",
            [segment_id.to_string()],
            |row| row.get(0),
        )?;
        let current_max = current_max.unwrap_or(0);
        if current_max < 0 {
            return Err(OperationRepoError::InvalidStoredData(format!(
                "negative legacy revision version {current_max} for segment {}",
                segment_id
            )));
        }
        let version = current_max.checked_add(1).ok_or_else(|| {
            OperationRepoError::InvalidStoredData(format!(
                "revision version overflow for segment {}",
                segment_id
            ))
        })?;
        self.conn.execute(
            "INSERT INTO segment_revisions
             (id, segment_id, version, target_text, target_present, source_type, created_at, created_by,
              operation_id, edit_revision)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                Uuid::new_v4().to_string(),
                segment_id.to_string(),
                version,
                target_state.target(),
                target_state.is_present(),
                source_type.as_str(),
                Utc::now().to_rfc3339(),
                actor_id.0,
                operation_id.0.to_string(),
                edit_revision.0,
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
        self.acknowledge_draft_v1(
            client_id,
            segment_id,
            operation_id,
            generation,
            request_json,
            revision,
            applied_target,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn acknowledge_draft_v1(
        &self,
        client_id: &str,
        segment_id: Uuid,
        operation_id: OperationId,
        generation: i64,
        request_json: &str,
        revision: RevisionToken,
        applied_target: &str,
    ) -> OperationRepoResult<()> {
        self.acknowledge_draft_state(
            client_id,
            segment_id,
            operation_id,
            generation,
            request_json,
            revision,
            &TargetState::from_legacy(applied_target.to_owned()),
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    #[allow(dead_code)] // schema-2 draft production follows this storage-only staging slice
    pub(crate) fn acknowledge_draft_v2(
        &self,
        client_id: &str,
        segment_id: Uuid,
        operation_id: OperationId,
        generation: i64,
        request_json: &str,
        revision: RevisionToken,
        applied_target: &TargetState,
    ) -> OperationRepoResult<()> {
        self.acknowledge_draft_state(
            client_id,
            segment_id,
            operation_id,
            generation,
            request_json,
            revision,
            applied_target,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn acknowledge_draft_state(
        &self,
        client_id: &str,
        segment_id: Uuid,
        operation_id: OperationId,
        generation: i64,
        request_json: &str,
        revision: RevisionToken,
        applied_target: &TargetState,
        require_legacy_state: bool,
    ) -> OperationRepoResult<()> {
        let stored: Option<(
            i64,
            String,
            i64,
            Option<String>,
            Option<i64>,
            Option<String>,
            String,
            i64,
        )> = self
            .conn
            .query_row(
                "SELECT generation, latest_target, latest_target_present, pending_operation_id,
                        pending_generation, pending_request_json, project_id, base_revision
                 FROM edit_drafts WHERE client_id = ? AND segment_id = ?",
                params![client_id, segment_id.to_string()],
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
                    ))
                },
            )
            .optional()?;
        let Some((
            stored_generation,
            latest_target,
            latest_target_present,
            pending_operation_id,
            pending_generation,
            pending_request_json,
            project_id,
            stored_base_revision,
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

        let latest_state = TargetState::try_new(
            latest_target,
            parse_boolean(latest_target_present, "latest_target_present")?,
        )
        .map_err(|error| OperationRepoError::InvalidStoredData(error.to_string()))?;
        if require_legacy_state && latest_state.clone().try_into_legacy().is_err() {
            return Err(OperationRepoError::InvalidStoredData(
                "legacy_state_unrepresentable: edit draft contains a present empty target".into(),
            ));
        }

        // L14-06 handoff: the acknowledged generation's source context is
        // captured in this same transaction, bound from the segment's actual
        // file. A file without adoption (pre-cutover) captures nothing and
        // keeps the existing acknowledgement semantics.
        let project_id = Uuid::parse_str(&project_id).map_err(|error| {
            OperationRepoError::InvalidStoredData(format!("edit_drafts.project_id is not a UUID: {error}"))
        })?;
        self.capture_draft_context(client_id, project_id, segment_id, generation, stored_base_revision, applied_target)?;

        if stored_generation == generation && latest_state == *applied_target {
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
            // The surviving generation is rebased onto the applied revision;
            // its context is captured now if none exists. An existing
            // context is immutable and is never rewritten here.
            if !self.draft_context_exists(client_id, project_id, segment_id, stored_generation)? {
                self.capture_draft_context(client_id, project_id, segment_id, stored_generation, revision.0, &latest_state)?;
            }
        }
        Ok(())
    }

    /// L14-06 handoff to `services::assets::capture_draft_context_in_tx`.
    fn capture_draft_context(
        &self,
        client_id: &str,
        project_id: Uuid,
        segment_id: Uuid,
        generation: i64,
        base_revision: i64,
        target: &TargetState,
    ) -> OperationRepoResult<()> {
        let request = crate::services::assets::DraftContextRequest {
            client_id: client_id.to_owned(),
            project_id,
            segment_id,
            generation,
            base_revision,
            latest_target: target.clone(),
            legacy_evidence: None,
        };
        crate::services::assets::capture_draft_context_in_tx(self.conn, &request)
            .map(|_| ())
            .map_err(|error| OperationRepoError::InvalidStoredData(format!("draft_source_context: {error}")))
    }

    fn draft_context_exists(&self, client_id: &str, project_id: Uuid, segment_id: Uuid, generation: i64) -> OperationRepoResult<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM draft_source_contexts WHERE client_id = ? AND project_id = ? AND segment_id = ? AND generation = ?)",
            params![client_id, project_id.to_string(), segment_id.to_string(), generation],
            |row| row.get(0),
        )?)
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

#[cfg(test)]
mod target_presence_tests {
    use super::*;
    use crate::db::Database;

    struct Fixture {
        db: Database,
        segment_id: Uuid,
    }

    fn fixture(target: &str, target_present: bool) -> Fixture {
        let db = Database::in_memory().unwrap();
        let project_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        let segment_id = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects(id,name,source_lang,target_lang,path,settings)
             VALUES (?,'Presence fixture','en','fr','.','{}')",
            [project_id.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files(id,project_id,filename,format,relative_path)
             VALUES (?,?,'fixture.xlf','xliff','fixture.xlf')",
            params![file_id.to_string(), project_id.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata)
             VALUES (?,?,?,0,'Source',?,?,'draft','[]','{}')",
            params![
                segment_id.to_string(),
                file_id.to_string(),
                project_id.to_string(),
                target,
                target_present,
            ],
        )
        .unwrap();
        drop(conn);
        Fixture { db, segment_id }
    }

    #[test]
    fn v2_snapshot_cas_and_revision_preserve_present_empty_while_v1_fails_closed() {
        let fixture = fixture("legacy target", true);
        let conn = fixture.db.get().unwrap();
        let repo = OperationRepository::new(&conn);
        let before = repo
            .load_segment_snapshot_v2(fixture.segment_id)
            .unwrap()
            .unwrap();
        let mut present_empty = before.clone();
        present_empty.target.clear();
        present_empty.target_present = true;
        present_empty.revision = RevisionToken(1);

        let operation_id = OperationId(Uuid::new_v4());
        let actor_id = ActorId("desktop:local".into());
        repo.insert_operation(&NewOperation {
            id: operation_id,
            kind: "edit_segment_batch",
            actor_id: &actor_id,
            request_schema: 2,
            request_sha256: "v2-hash",
            request_json: "{\"request_schema\":2}",
            outcome_json: "{\"rejected\":{\"code\":\"fixture\",\"message\":\"v2\"}}",
        })
        .unwrap();
        repo.insert_segment_change_v2(&NewOperationChangeV2 {
            operation_id,
            ordinal: 0,
            entity_kind: "segment",
            entity_id: fixture.segment_id,
            before: &before,
            after: &present_empty,
        })
        .unwrap();
        let v2_history: String = conn
            .query_row(
                "SELECT after_json FROM operation_changes WHERE operation_id=?",
                [operation_id.0.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(v2_history, serde_json::to_string(&present_empty).unwrap());
        assert!(v2_history.contains("\"target_present\":true"));

        assert!(repo
            .update_segment_cas_v2(RevisionToken(0), &present_empty)
            .unwrap());
        let exact = repo
            .load_segment_snapshot_v2(fixture.segment_id)
            .unwrap()
            .unwrap();
        assert_eq!(exact.target, "");
        assert!(exact.target_present);
        let legacy_error = repo
            .load_segment_snapshot_v1(fixture.segment_id)
            .unwrap_err()
            .to_string();
        assert!(legacy_error.contains("legacy_state_unrepresentable"));

        repo.insert_revision_v2(
            operation_id,
            &ActorId("desktop:local".into()),
            &exact,
            RevisionSourceType::Human,
        )
        .unwrap();
        assert_eq!(
            conn.query_row(
                "SELECT target_text,target_present FROM segment_revisions WHERE operation_id=?",
                [operation_id.0.to_string()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )
            .unwrap(),
            (String::new(), 1)
        );

        assert_eq!(
            exact.project_legacy().unwrap_err(),
            crate::models::TargetStateError::PresentEmptyCannotProjectToLegacy
        );
        let legacy_snapshot = SegmentSnapshot {
            segment_id: fixture.segment_id,
            revision: RevisionToken(2),
            target: String::new(),
            status: SegmentStatus::Draft,
            notes: Vec::new(),
            locked: false,
            staged: false,
            match_info: None,
            voice: VoiceAssignment::default(),
            modified_by: None,
        };
        assert!(repo
            .update_segment_cas_v1(RevisionToken(1), &legacy_snapshot)
            .unwrap());
        assert_eq!(
            conn.query_row(
                "SELECT target,target_present,edit_revision FROM segments WHERE id=?",
                [fixture.segment_id.to_string()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                },
            )
            .unwrap(),
            (String::new(), 0, 2)
        );
    }

    #[test]
    fn v1_operation_change_json_remains_byte_identical_and_presence_free() {
        let fixture = fixture("before", true);
        let conn = fixture.db.get().unwrap();
        let repo = OperationRepository::new(&conn);
        let before = repo
            .load_segment_snapshot_v1(fixture.segment_id)
            .unwrap()
            .unwrap();
        let mut after = before.clone();
        after.target = "after".into();
        after.revision = RevisionToken(1);
        let operation_id = OperationId(Uuid::new_v4());
        let actor_id = ActorId("desktop:local".into());
        repo.insert_operation(&NewOperation {
            id: operation_id,
            kind: "edit_segment_batch",
            actor_id: &actor_id,
            request_schema: 1,
            request_sha256: "immutable-hash",
            request_json: "{\"immutable\":true}",
            outcome_json: "{\"rejected\":{\"code\":\"fixture\",\"message\":\"unchanged\"}}",
        })
        .unwrap();
        repo.insert_segment_change(&NewOperationChange {
            operation_id,
            ordinal: 0,
            entity_kind: "segment",
            entity_id: fixture.segment_id,
            before: &before,
            after: &after,
        })
        .unwrap();

        let stored = conn
            .query_row(
                "SELECT before_json,after_json FROM operation_changes WHERE operation_id=?",
                [operation_id.0.to_string()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .unwrap();
        assert_eq!(stored.0, serde_json::to_string(&before).unwrap());
        assert_eq!(stored.1, serde_json::to_string(&after).unwrap());
        assert!(!stored.0.contains("target_present"));
        assert!(!stored.1.contains("target_present"));
    }

    #[test]
    fn draft_acknowledgement_is_versioned_and_keeps_identity_guards() {
        let fixture = fixture("", false);
        let conn = fixture.db.get().unwrap();
        let repo = OperationRepository::new(&conn);
        let operation_id = OperationId(Uuid::new_v4());
        let request_json = "{\"request_schema\":2}";
        conn.execute(
            "INSERT INTO edit_drafts
             (client_id,project_id,segment_id,base_revision,generation,latest_target,
              latest_target_present,pending_operation_id,pending_generation,pending_request_json,
              state,updated_at)
             SELECT 'client',project_id,id,0,3,'',1,?,3,?,'pending','2026-09-09T00:00:00Z'
             FROM segments WHERE id=?",
            params![
                operation_id.0.to_string(),
                request_json,
                fixture.segment_id.to_string(),
            ],
        )
        .unwrap();

        let legacy_error = repo
            .acknowledge_draft_v1(
                "client",
                fixture.segment_id,
                operation_id,
                3,
                request_json,
                RevisionToken(1),
                "",
            )
            .unwrap_err()
            .to_string();
        assert!(legacy_error.contains("legacy_state_unrepresentable"));
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM edit_drafts", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap(),
            1
        );

        repo.acknowledge_draft_v2(
            "client",
            fixture.segment_id,
            operation_id,
            3,
            request_json,
            RevisionToken(1),
            &TargetState::present(String::new()),
        )
        .unwrap();
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM edit_drafts", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap(),
            0
        );
    }

    #[test]
    fn malformed_persisted_target_pair_is_rejected_by_snapshot_loader() {
        let fixture = fixture("", false);
        let conn = fixture.db.get().unwrap();
        // A fresh database carries the presence triggers as well as the CHECK;
        // both have to be bypassed to persist a malformed pair.
        conn.execute_batch(
            "PRAGMA ignore_check_constraints=ON;
             DROP TRIGGER validate_segments_target_presence_update;",
        )
        .unwrap();
        conn.execute(
            "UPDATE segments SET target='corrupt',target_present=0 WHERE id=?",
            [fixture.segment_id.to_string()],
        )
        .unwrap();
        let error = OperationRepository::new(&conn)
            .load_segment_snapshot_v2(fixture.segment_id)
            .unwrap_err()
            .to_string();
        assert!(error.contains("absent target must have empty text"));
    }
}
