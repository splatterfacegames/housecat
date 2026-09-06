use std::sync::{Arc, Barrier};

use housecat_core::db::{run_migrations, Database};
use housecat_core::models::{
    ActorId, ApplyOutcome, AttributionSource, DraftKey, EditSegmentRequest, FieldChange, MatchInfo,
    MatchType, NewNote, NoteType, OperationId, PhaseSource, RevisionToken, SegmentNote,
    SegmentPatch, SegmentSnapshot, SegmentStatus, VoiceAssignment,
};
use housecat_core::services::edit::{apply_edit, canonical_edit_request_json};
use rusqlite::params;
use tempfile::TempDir;
use uuid::Uuid;

struct Fixture {
    _dir: TempDir,
    path: std::path::PathBuf,
    db: Database,
    project_id: Uuid,
    segment_id: Uuid,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("operations.db");
        let db = Database::new(path.clone()).unwrap();
        run_migrations(&db).unwrap();

        let project_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();
        let segment_id = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, source_lang, target_lang, path, settings)
             VALUES (?, 'Operations', 'en-US', 'fr-FR', '.', '{}')",
            [project_id.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id, project_id, filename, format, relative_path)
             VALUES (?, ?, 'sample.xlf', 'xliff', 'sample.xlf')",
            params![file_id.to_string(), project_id.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments
             (id, file_id, project_id, idx, source, target, status, notes, metadata)
             VALUES (?, ?, ?, 0, 'Hello', '', 'draft', '[]', '{}')",
            params![
                segment_id.to_string(),
                file_id.to_string(),
                project_id.to_string(),
            ],
        )
        .unwrap();
        drop(conn);

        Self {
            _dir: dir,
            path,
            db,
            project_id,
            segment_id,
        }
    }

    fn request(
        &self,
        operation_id: Uuid,
        expected_revision: i64,
        patch: SegmentPatch,
    ) -> EditSegmentRequest {
        EditSegmentRequest {
            operation_id: OperationId(operation_id),
            actor_id: ActorId("desktop:test-installation".to_string()),
            segment_id: self.segment_id,
            expected_revision: RevisionToken(expected_revision),
            patch,
            draft_key: None,
        }
    }

    fn count(&self, table: &str) -> i64 {
        self.db
            .get()
            .unwrap()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    }
}

fn target_patch(target: &str) -> SegmentPatch {
    SegmentPatch {
        target: FieldChange::Set(target.to_string()),
        ..SegmentPatch::default()
    }
}

fn applied(
    outcome: ApplyOutcome<housecat_core::models::EditReceipt>,
) -> housecat_core::models::EditReceipt {
    match outcome {
        ApplyOutcome::Applied { value, .. } => value,
        other => panic!("expected applied outcome, got {other:?}"),
    }
}

#[test]
fn stale_writer_conflicts_and_operation_identity_is_exactly_once() {
    let fixture = Fixture::new();
    let operation_id = Uuid::new_v4();
    let first = fixture.request(
        operation_id,
        0,
        SegmentPatch {
            target: FieldChange::Set("Bonjour".to_string()),
            status: FieldChange::Set(SegmentStatus::Translated),
            ..SegmentPatch::default()
        },
    );

    let first_outcome = apply_edit(&fixture.db, &first).unwrap();
    let replay = apply_edit(&fixture.db, &first).unwrap();
    assert_eq!(
        serde_json::to_value(&replay).unwrap(),
        serde_json::to_value(&first_outcome).unwrap(),
        "same request and operation ID must return the stored outcome byte-for-byte",
    );

    let reused = fixture.request(operation_id, 0, target_patch("Salut"));
    match apply_edit(&fixture.db, &reused).unwrap() {
        ApplyOutcome::Rejected { code, .. } => assert_eq!(code, "operation_id_reused"),
        other => panic!("reused operation ID must be rejected, got {other:?}"),
    }

    let stale = fixture.request(Uuid::new_v4(), 0, target_patch("Bonsoir"));
    match apply_edit(&fixture.db, &stale).unwrap() {
        ApplyOutcome::Conflict { entity_ids } => assert_eq!(entity_ids, vec![fixture.segment_id]),
        other => panic!("stale request must conflict, got {other:?}"),
    }

    let conn = fixture.db.get().unwrap();
    let state: (String, String, i64) = conn
        .query_row(
            "SELECT target, status, edit_revision FROM segments WHERE id = ?",
            [fixture.segment_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(state, ("Bonjour".to_string(), "translated".to_string(), 1));
    drop(conn);
    assert_eq!(
        fixture.count("operations"),
        2,
        "success and conflict are durable outcomes"
    );
    assert_eq!(fixture.count("operation_changes"), 1);
    assert_eq!(fixture.count("segment_revisions"), 1);
}

#[test]
fn lost_response_replays_after_restart_without_a_second_write() {
    let fixture = Fixture::new();
    let request = fixture.request(Uuid::new_v4(), 0, target_patch("Persisted"));
    let path = fixture.path.clone();
    let segment_id = fixture.segment_id;
    let first = apply_edit(&fixture.db, &request).unwrap();

    drop(fixture);
    let reopened = Database::new(path).unwrap();
    run_migrations(&reopened).unwrap();
    let replay = apply_edit(&reopened, &request).unwrap();
    assert_eq!(
        serde_json::to_value(first).unwrap(),
        serde_json::to_value(replay).unwrap()
    );

    let conn = reopened.get().unwrap();
    let state: (String, i64) = conn
        .query_row(
            "SELECT target, edit_revision FROM segments WHERE id = ?",
            [segment_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(state, ("Persisted".to_string(), 1));
    for table in ["operations", "operation_changes", "segment_revisions"] {
        let count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 1, "{table} must remain exactly once after replay");
    }
}

#[test]
fn injected_change_failure_rolls_back_segment_history_operation_and_draft() {
    let fixture = Fixture::new();
    let operation_id = Uuid::new_v4();
    let conn = fixture.db.get().unwrap();
    conn.execute(
        "INSERT INTO edit_drafts
         (client_id, project_id, segment_id, base_revision, generation, latest_target,
          pending_operation_id, pending_generation, pending_request_json, state, updated_at)
         VALUES ('desktop:test-installation', ?, ?, 0, 1, 'Unsaved', ?, 1, '{}', 'pending', datetime('now'))",
        params![
            fixture.project_id.to_string(),
            fixture.segment_id.to_string(),
            operation_id.to_string(),
        ],
    )
    .unwrap();
    conn.execute_batch(
        "CREATE TRIGGER inject_legacy_history_failure
         BEFORE INSERT ON segment_revisions
         BEGIN SELECT RAISE(ABORT, 'injected legacy history failure'); END;",
    )
    .unwrap();
    drop(conn);

    let mut request = fixture.request(operation_id, 0, target_patch("Unsaved"));
    request.draft_key = Some(DraftKey {
        client_id: "desktop:test-installation".to_string(),
        generation: 1,
    });
    assert!(apply_edit(&fixture.db, &request).is_err());

    let conn = fixture.db.get().unwrap();
    let state: (String, i64) = conn
        .query_row(
            "SELECT target, edit_revision FROM segments WHERE id = ?",
            [fixture.segment_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(state, (String::new(), 0));
    drop(conn);
    assert_eq!(fixture.count("operations"), 0);
    assert_eq!(fixture.count("operation_changes"), 0);
    assert_eq!(fixture.count("segment_revisions"), 0);
    assert_eq!(
        fixture.count("edit_drafts"),
        1,
        "failed acknowledgement keeps the draft"
    );
}

#[test]
fn concurrent_stale_writers_have_one_winner_and_unique_history() {
    let fixture = Fixture::new();
    let db = Arc::new(fixture.db.clone());
    let barrier = Arc::new(Barrier::new(3));
    let requests = [
        fixture.request(Uuid::new_v4(), 0, target_patch("Writer A")),
        fixture.request(Uuid::new_v4(), 0, target_patch("Writer B")),
    ];

    let handles: Vec<_> = requests
        .into_iter()
        .map(|request| {
            let db = Arc::clone(&db);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                apply_edit(&db, &request).unwrap()
            })
        })
        .collect();
    barrier.wait();
    let outcomes: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect();

    assert_eq!(
        outcomes
            .iter()
            .filter(|outcome| matches!(outcome, ApplyOutcome::Applied { .. }))
            .count(),
        1,
    );
    assert_eq!(
        outcomes
            .iter()
            .filter(|outcome| matches!(outcome, ApplyOutcome::Conflict { .. }))
            .count(),
        1,
    );
    assert_eq!(fixture.count("operations"), 2);
    assert_eq!(fixture.count("operation_changes"), 1);
    assert_eq!(fixture.count("segment_revisions"), 1);
}

#[test]
fn concurrent_note_replacements_do_not_lose_the_winning_note_array() {
    let fixture = Fixture::new();
    let first_note = SegmentNote::new("First editor".to_string(), NoteType::Comment);
    let second_note = SegmentNote::new("Second editor".to_string(), NoteType::Warning);
    let first = fixture.request(
        Uuid::new_v4(),
        0,
        SegmentPatch {
            notes: FieldChange::Set(vec![first_note.clone()]),
            ..SegmentPatch::default()
        },
    );
    let second = fixture.request(
        Uuid::new_v4(),
        0,
        SegmentPatch {
            notes: FieldChange::Set(vec![second_note]),
            ..SegmentPatch::default()
        },
    );

    applied(apply_edit(&fixture.db, &first).unwrap());
    assert!(matches!(
        apply_edit(&fixture.db, &second).unwrap(),
        ApplyOutcome::Conflict { .. }
    ));
    let notes_json: String = fixture
        .db
        .get()
        .unwrap()
        .query_row(
            "SELECT notes FROM segments WHERE id = ?",
            [fixture.segment_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    let notes: Vec<SegmentNote> = serde_json::from_str(&notes_json).unwrap();
    assert_eq!(
        serde_json::to_value(notes).unwrap(),
        serde_json::to_value(vec![first_note]).unwrap()
    );
}

#[test]
fn append_note_retry_is_stable_after_another_note_is_added() {
    let fixture = Fixture::new();
    let first = fixture.request(
        Uuid::new_v4(),
        0,
        SegmentPatch {
            append_note: Some(NewNote {
                content: "First note".to_string(),
                note_type: NoteType::Comment,
            }),
            ..SegmentPatch::default()
        },
    );
    let first_outcome = apply_edit(&fixture.db, &first).unwrap();
    let first_receipt = applied(first_outcome.clone());
    assert_eq!(first_receipt.segment.notes.len(), 1);
    assert_eq!(
        first_receipt.segment.notes[0].author.as_deref(),
        Some("desktop:test-installation"),
        "note authorship comes from the trusted operation actor",
    );

    let second = fixture.request(
        Uuid::new_v4(),
        1,
        SegmentPatch {
            append_note: Some(NewNote {
                content: "Second note".to_string(),
                note_type: NoteType::Warning,
            }),
            ..SegmentPatch::default()
        },
    );
    let second_receipt = applied(apply_edit(&fixture.db, &second).unwrap());
    assert_eq!(second_receipt.segment.revision, RevisionToken(2));

    let replay = apply_edit(&fixture.db, &first).unwrap();
    assert_eq!(
        serde_json::to_value(replay).unwrap(),
        serde_json::to_value(first_outcome).unwrap(),
        "same-ID retry returns the original receipt even after later notes",
    );
    let notes_json: String = fixture
        .db
        .get()
        .unwrap()
        .query_row(
            "SELECT notes FROM segments WHERE id = ?",
            [fixture.segment_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    let notes: Vec<SegmentNote> = serde_json::from_str(&notes_json).unwrap();
    assert_eq!(
        notes
            .iter()
            .map(|note| note.content.as_str())
            .collect::<Vec<_>>(),
        vec!["First note", "Second note"],
    );
    assert_ne!(notes[0].id, notes[1].id);
    assert_eq!(fixture.count("operations"), 2);
    assert_eq!(fixture.count("operation_changes"), 2);
    assert_eq!(fixture.count("segment_revisions"), 0);

    let ambiguous = fixture.request(
        Uuid::new_v4(),
        2,
        SegmentPatch {
            notes: FieldChange::Set(notes),
            append_note: Some(NewNote {
                content: "Ambiguous".to_string(),
                note_type: NoteType::Instruction,
            }),
            ..SegmentPatch::default()
        },
    );
    match apply_edit(&fixture.db, &ambiguous).unwrap() {
        ApplyOutcome::Rejected { code, .. } => assert_eq!(code, "ambiguous_notes_patch"),
        other => panic!("replacement plus append must be rejected, got {other:?}"),
    }
}

#[test]
fn locked_content_is_rejected_then_unlock_and_noop_have_precise_revisions() {
    let fixture = Fixture::new();
    fixture
        .db
        .get()
        .unwrap()
        .execute(
            "UPDATE segments SET locked = 1 WHERE id = ?",
            [fixture.segment_id.to_string()],
        )
        .unwrap();

    let content_edit = fixture.request(Uuid::new_v4(), 0, target_patch("Blocked"));
    match apply_edit(&fixture.db, &content_edit).unwrap() {
        ApplyOutcome::Rejected { code, .. } => assert_eq!(code, "segment_locked"),
        other => panic!("locked content edit must be rejected, got {other:?}"),
    }

    let unlock = fixture.request(
        Uuid::new_v4(),
        0,
        SegmentPatch {
            locked: FieldChange::Set(false),
            ..SegmentPatch::default()
        },
    );
    let receipt = applied(apply_edit(&fixture.db, &unlock).unwrap());
    assert!(receipt.changed);
    assert_eq!(receipt.segment.revision, RevisionToken(1));
    assert!(!receipt.segment.locked);

    let mut noop = fixture.request(
        Uuid::new_v4(),
        1,
        SegmentPatch {
            locked: FieldChange::Set(false),
            ..SegmentPatch::default()
        },
    );
    noop.actor_id = ActorId("cli:other-writer".to_string());
    let receipt = applied(apply_edit(&fixture.db, &noop).unwrap());
    assert!(!receipt.changed);
    assert_eq!(receipt.segment.revision, RevisionToken(1));
    assert_eq!(
        receipt.segment.modified_by.as_deref(),
        Some("desktop:test-installation"),
        "a no-op must not claim a new modifying actor",
    );
    assert_eq!(fixture.count("operations"), 3);
    assert_eq!(fixture.count("operation_changes"), 1);
    assert_eq!(fixture.count("segment_revisions"), 0);
}

#[test]
fn invalid_voice_assignments_are_rejected_without_partial_provenance() {
    let fixture = Fixture::new();
    let character_id = Uuid::new_v4();
    let other_character_id = Uuid::new_v4();
    let phase_id = Uuid::new_v4();
    let conn = fixture.db.get().unwrap();
    conn.execute(
        "INSERT INTO characters (id, key, name) VALUES (?, 'first', 'First')",
        [character_id.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO characters (id, key, name) VALUES (?, 'second', 'Second')",
        [other_character_id.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO character_phases (id, character_id, key, phase_index, name)
         VALUES (?, ?, 'act-1', 0, 'Act 1')",
        params![phase_id.to_string(), other_character_id.to_string()],
    )
    .unwrap();
    drop(conn);

    let missing_provenance = fixture.request(
        Uuid::new_v4(),
        0,
        SegmentPatch {
            voice: FieldChange::Set(VoiceAssignment {
                speaker_id: Some(character_id),
                ..VoiceAssignment::default()
            }),
            ..SegmentPatch::default()
        },
    );
    match apply_edit(&fixture.db, &missing_provenance).unwrap() {
        ApplyOutcome::Rejected { code, .. } => assert_eq!(code, "invalid_voice_assignment"),
        other => panic!("unpaired voice provenance must be rejected, got {other:?}"),
    }

    let wrong_character_phase = fixture.request(
        Uuid::new_v4(),
        0,
        SegmentPatch {
            voice: FieldChange::Set(VoiceAssignment {
                speaker_raw: Some("First".to_string()),
                speaker_id: Some(character_id),
                speaker_source: Some(AttributionSource::Manual),
                phase_id: Some(phase_id),
                phase_source: Some(PhaseSource::Manual),
            }),
            ..SegmentPatch::default()
        },
    );
    match apply_edit(&fixture.db, &wrong_character_phase).unwrap() {
        ApplyOutcome::Rejected { code, .. } => assert_eq!(code, "invalid_voice_assignment"),
        other => panic!("a phase from another speaker must be rejected, got {other:?}"),
    }

    let voice: (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = fixture
        .db
        .get()
        .unwrap()
        .query_row(
            "SELECT speaker_id, speaker_source, phase_id, phase_source FROM segments WHERE id = ?",
            [fixture.segment_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(voice, (None, None, None, None));
    assert_eq!(fixture.count("operations"), 2);
    assert_eq!(fixture.count("operation_changes"), 0);
}

#[test]
fn operation_change_contains_complete_exact_before_and_after_snapshots() {
    let fixture = Fixture::new();
    let character_id = Uuid::new_v4();
    let phase_id = Uuid::new_v4();
    let note = SegmentNote::new("Keep this nuance".to_string(), NoteType::Instruction);
    let match_info = MatchInfo {
        match_type: MatchType::MachineTranslation,
        score: 0,
        tm_id: Uuid::new_v4(),
        tu_id: Uuid::new_v4(),
        from_client_tm: true,
        original_source: Some("Hello".to_string()),
    };
    let conn = fixture.db.get().unwrap();
    conn.execute(
        "INSERT INTO characters (id, key, name) VALUES (?, 'miyako', 'Miyako')",
        [character_id.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO character_phases (id, character_id, key, phase_index, name)
         VALUES (?, ?, 'act-2', 1, 'Act 2')",
        params![phase_id.to_string(), character_id.to_string()],
    )
    .unwrap();
    conn.execute(
        "UPDATE segments
         SET target = 'Old', status = 'translated', notes = ?, match_info = ?,
             speaker_raw = 'Miyako', speaker_id = ?, speaker_source = 'alias',
             phase_id = ?, phase_source = 'boundary', modified_by = 'import:fixture'
         WHERE id = ?",
        params![
            serde_json::to_string(&vec![note.clone()]).unwrap(),
            serde_json::to_string(&match_info).unwrap(),
            character_id.to_string(),
            phase_id.to_string(),
            fixture.segment_id.to_string(),
        ],
    )
    .unwrap();
    drop(conn);

    let operation_id = Uuid::new_v4();
    let request = fixture.request(operation_id, 0, target_patch("New"));
    let receipt = applied(apply_edit(&fixture.db, &request).unwrap());
    assert_eq!(receipt.segment.revision, RevisionToken(1));

    let conn = fixture.db.get().unwrap();
    let (before_json, after_json): (String, String) = conn
        .query_row(
            "SELECT before_json, after_json FROM operation_changes WHERE operation_id = ?",
            [operation_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    let before: SegmentSnapshot = serde_json::from_str(&before_json).unwrap();
    let after: SegmentSnapshot = serde_json::from_str(&after_json).unwrap();
    assert_eq!(before.target, "Old");
    assert_eq!(after.target, "New");
    assert_eq!(before.status, SegmentStatus::Translated);
    assert_eq!(
        serde_json::to_value(&before.notes).unwrap(),
        serde_json::to_value(&vec![note]).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&before.match_info).unwrap(),
        serde_json::to_value(&match_info).unwrap()
    );
    let expected_voice = VoiceAssignment {
        speaker_raw: Some("Miyako".to_string()),
        speaker_id: Some(character_id),
        speaker_source: Some(AttributionSource::Alias),
        phase_id: Some(phase_id),
        phase_source: Some(PhaseSource::Boundary),
    };
    assert_eq!(
        serde_json::to_value(&before.voice).unwrap(),
        serde_json::to_value(&expected_voice).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&after.voice).unwrap(),
        serde_json::to_value(&expected_voice).unwrap()
    );
    assert_eq!(before.modified_by.as_deref(), Some("import:fixture"));
    assert_eq!(
        after.modified_by.as_deref(),
        Some("desktop:test-installation")
    );
    assert!(!before.locked && !after.locked && !before.staged && !after.staged);

    let history_link: (String, i64, String) = conn
        .query_row(
            "SELECT operation_id, edit_revision, source_type
             FROM segment_revisions WHERE segment_id = ?",
            [fixture.segment_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        history_link,
        (operation_id.to_string(), 1, "human".to_string()),
        "a manual target edit must not inherit stale MT provenance",
    );
}

#[test]
fn draft_ack_preserves_newer_typing_then_clears_only_matching_generation() {
    let fixture = Fixture::new();
    let first_operation = Uuid::new_v4();
    let mut first = fixture.request(first_operation, 0, target_patch("Older pending target"));
    first.draft_key = Some(DraftKey {
        client_id: "desktop:test-installation".to_string(),
        generation: 1,
    });
    let first_request_json = canonical_edit_request_json(&first).unwrap();
    fixture
        .db
        .get()
        .unwrap()
        .execute(
            "INSERT INTO edit_drafts
             (client_id, project_id, segment_id, base_revision, generation, latest_target,
              pending_operation_id, pending_generation, pending_request_json, state, updated_at)
             VALUES ('desktop:test-installation', ?, ?, 0, 2, 'Newer typing', ?, 1, ?, 'pending', datetime('now'))",
            params![
                fixture.project_id.to_string(),
                fixture.segment_id.to_string(),
                first_operation.to_string(),
                first_request_json,
            ],
        )
        .unwrap();

    applied(apply_edit(&fixture.db, &first).unwrap());

    let conn = fixture.db.get().unwrap();
    let draft: (i64, i64, String, String, Option<String>, Option<i64>) = conn
        .query_row(
            "SELECT base_revision, generation, latest_target, state,
                    pending_operation_id, pending_generation
             FROM edit_drafts WHERE client_id = 'desktop:test-installation' AND segment_id = ?",
            [fixture.segment_id.to_string()],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(
        draft,
        (
            1,
            2,
            "Newer typing".to_string(),
            "dirty".to_string(),
            None,
            None
        )
    );
    let second_operation = Uuid::new_v4();
    let mut second = fixture.request(second_operation, 1, target_patch("Newer typing"));
    second.draft_key = Some(DraftKey {
        client_id: "desktop:test-installation".to_string(),
        generation: 2,
    });
    let second_request_json = canonical_edit_request_json(&second).unwrap();
    conn.execute(
        "UPDATE edit_drafts
         SET pending_operation_id = ?, pending_generation = 2, pending_request_json = ?, state = 'pending'
         WHERE client_id = 'desktop:test-installation' AND segment_id = ?",
        params![
            second_operation.to_string(),
            second_request_json,
            fixture.segment_id.to_string(),
        ],
    )
    .unwrap();
    drop(conn);
    let mut unrelated_ack = fixture.request(
        Uuid::new_v4(),
        1,
        SegmentPatch {
            locked: FieldChange::Set(false),
            ..SegmentPatch::default()
        },
    );
    unrelated_ack.draft_key = Some(DraftKey {
        client_id: "desktop:test-installation".to_string(),
        generation: 2,
    });
    let receipt = applied(apply_edit(&fixture.db, &unrelated_ack).unwrap());
    assert!(!receipt.changed);
    let conn = fixture.db.get().unwrap();
    let still_pending: (String, i64, String) = conn
        .query_row(
            "SELECT state, base_revision, latest_target FROM edit_drafts WHERE segment_id = ?",
            [fixture.segment_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        still_pending,
        ("pending".to_string(), 1, "Newer typing".to_string()),
        "an acknowledgement for a different frozen operation must not touch the draft",
    );
    drop(conn);
    applied(apply_edit(&fixture.db, &second).unwrap());
    assert_eq!(fixture.count("edit_drafts"), 0);
}

#[test]
fn matching_noop_ack_preserves_a_target_that_was_never_applied() {
    let fixture = Fixture::new();
    let operation_id = Uuid::new_v4();
    let mut request = fixture.request(
        operation_id,
        0,
        SegmentPatch {
            locked: FieldChange::Set(false),
            ..SegmentPatch::default()
        },
    );
    request.draft_key = Some(DraftKey {
        client_id: "desktop:test-installation".to_string(),
        generation: 1,
    });
    let request_json = canonical_edit_request_json(&request).unwrap();
    fixture
        .db
        .get()
        .unwrap()
        .execute(
            "INSERT INTO edit_drafts
             (client_id, project_id, segment_id, base_revision, generation, latest_target,
              pending_operation_id, pending_generation, pending_request_json, state, updated_at)
             VALUES ('desktop:test-installation', ?, ?, 0, 1, 'Unsaved target', ?, 1, ?, 'pending', datetime('now'))",
            params![
                fixture.project_id.to_string(),
                fixture.segment_id.to_string(),
                operation_id.to_string(),
                request_json,
            ],
        )
        .unwrap();

    let receipt = applied(apply_edit(&fixture.db, &request).unwrap());
    assert!(!receipt.changed);
    let draft: (String, String, Option<String>, Option<i64>) = fixture
        .db
        .get()
        .unwrap()
        .query_row(
            "SELECT latest_target, state, pending_operation_id, pending_generation
             FROM edit_drafts WHERE segment_id = ?",
            [fixture.segment_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        draft,
        (
            "Unsaved target".to_string(),
            "dirty".to_string(),
            None,
            None
        ),
    );
}

#[test]
fn invalid_requests_are_durable_rejections_and_malformed_storage_is_an_error() {
    let fixture = Fixture::new();
    let mut invalid_actor = fixture.request(Uuid::new_v4(), 0, target_patch("No"));
    invalid_actor.actor_id = ActorId("  ".to_string());
    match apply_edit(&fixture.db, &invalid_actor).unwrap() {
        ApplyOutcome::Rejected { code, .. } => assert_eq!(code, "invalid_actor"),
        other => panic!("invalid actor must be rejected, got {other:?}"),
    }

    let empty_patch = fixture.request(Uuid::new_v4(), 0, SegmentPatch::default());
    match apply_edit(&fixture.db, &empty_patch).unwrap() {
        ApplyOutcome::Rejected { code, .. } => assert_eq!(code, "empty_patch"),
        other => panic!("empty patch must be rejected, got {other:?}"),
    }
    assert_eq!(fixture.count("operations"), 2);

    fixture
        .db
        .get()
        .unwrap()
        .execute(
            "UPDATE segments SET notes = '{malformed' WHERE id = ?",
            [fixture.segment_id.to_string()],
        )
        .unwrap();
    let request = fixture.request(Uuid::new_v4(), 0, target_patch("Must not apply"));
    assert!(apply_edit(&fixture.db, &request).is_err());
    assert_eq!(
        fixture.count("operations"),
        2,
        "malformed persisted JSON must not become an empty snapshot"
    );
    assert_eq!(fixture.count("operation_changes"), 0);

    let malformed_match = Fixture::new();
    malformed_match
        .db
        .get()
        .unwrap()
        .execute(
            "UPDATE segments SET match_info = '{malformed' WHERE id = ?",
            [malformed_match.segment_id.to_string()],
        )
        .unwrap();
    let request = malformed_match.request(Uuid::new_v4(), 0, target_patch("Must not apply"));
    assert!(apply_edit(&malformed_match.db, &request).is_err());
    assert_eq!(malformed_match.count("operations"), 0);

    let malformed_voice = Fixture::new();
    malformed_voice
        .db
        .get()
        .unwrap()
        .execute(
            "UPDATE segments SET speaker_source = 'guessed' WHERE id = ?",
            [malformed_voice.segment_id.to_string()],
        )
        .unwrap();
    let request = malformed_voice.request(Uuid::new_v4(), 0, target_patch("Must not apply"));
    assert!(apply_edit(&malformed_voice.db, &request).is_err());
    assert_eq!(malformed_voice.count("operations"), 0);

    let malformed_outcome = Fixture::new();
    let request = malformed_outcome.request(Uuid::new_v4(), 0, target_patch("Applied once"));
    applied(apply_edit(&malformed_outcome.db, &request).unwrap());
    let conn = malformed_outcome.db.get().unwrap();
    let original_hash: String = conn
        .query_row(
            "SELECT request_sha256 FROM operations WHERE id = ?",
            [request.operation_id.0.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    conn.execute(
        "UPDATE operations SET request_sha256 = 'corrupt' WHERE id = ?",
        [request.operation_id.0.to_string()],
    )
    .unwrap();
    drop(conn);
    assert!(apply_edit(&malformed_outcome.db, &request).is_err());
    malformed_outcome
        .db
        .get()
        .unwrap()
        .execute(
            "UPDATE operations SET request_sha256 = ?, outcome_json = '{malformed' WHERE id = ?",
            params![original_hash, request.operation_id.0.to_string()],
        )
        .unwrap();
    assert!(apply_edit(&malformed_outcome.db, &request).is_err());
    assert_eq!(malformed_outcome.count("operations"), 1);
    assert_eq!(malformed_outcome.count("operation_changes"), 1);

    let mismatched_columns = Fixture::new();
    let request = mismatched_columns.request(Uuid::new_v4(), 0, target_patch("Applied once"));
    applied(apply_edit(&mismatched_columns.db, &request).unwrap());
    mismatched_columns
        .db
        .get()
        .unwrap()
        .execute(
            "UPDATE operations SET actor_id = 'mcp:tampered' WHERE id = ?",
            [request.operation_id.0.to_string()],
        )
        .unwrap();
    assert!(apply_edit(&mismatched_columns.db, &request).is_err());
}

#[test]
fn negative_and_exhausted_revisions_are_durable_rejections() {
    let fixture = Fixture::new();
    let negative = fixture.request(Uuid::new_v4(), -1, target_patch("Invalid"));
    match apply_edit(&fixture.db, &negative).unwrap() {
        ApplyOutcome::Rejected { code, .. } => assert_eq!(code, "invalid_revision"),
        other => panic!("negative revision must be rejected, got {other:?}"),
    }

    fixture
        .db
        .get()
        .unwrap()
        .execute(
            "UPDATE segments SET edit_revision = ? WHERE id = ?",
            params![i64::MAX, fixture.segment_id.to_string()],
        )
        .unwrap();
    let exhausted = fixture.request(Uuid::new_v4(), i64::MAX, target_patch("Cannot commit"));
    match apply_edit(&fixture.db, &exhausted).unwrap() {
        ApplyOutcome::Rejected { code, .. } => assert_eq!(code, "revision_overflow"),
        other => panic!("exhausted revision must be rejected, got {other:?}"),
    }
    let state: (String, i64) = fixture
        .db
        .get()
        .unwrap()
        .query_row(
            "SELECT target, edit_revision FROM segments WHERE id = ?",
            [fixture.segment_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(state, (String::new(), i64::MAX));
    assert_eq!(fixture.count("operations"), 2);
    assert_eq!(fixture.count("operation_changes"), 0);
}

#[test]
fn request_json_rejects_unknown_fields_and_malformed_enums() {
    let fixture = Fixture::new();
    let base = serde_json::json!({
        "operation_id": Uuid::new_v4(),
        "actor_id": "desktop:test-installation",
        "segment_id": fixture.segment_id,
        "expected_revision": 0,
        "patch": {
            "target": { "set": "Bonjour" },
            "lockd": { "set": true }
        },
        "draft_key": null
    });
    assert!(serde_json::from_value::<EditSegmentRequest>(base).is_err());

    let malformed_status = serde_json::json!({
        "operation_id": Uuid::new_v4(),
        "actor_id": "desktop:test-installation",
        "segment_id": fixture.segment_id,
        "expected_revision": 0,
        "patch": { "status": { "set": "finished" } },
        "draft_key": null
    });
    assert!(serde_json::from_value::<EditSegmentRequest>(malformed_status).is_err());

    let nested_unknown = serde_json::json!({
        "operation_id": Uuid::new_v4(),
        "actor_id": "desktop:test-installation",
        "segment_id": fixture.segment_id,
        "expected_revision": 0,
        "patch": {
            "match_info": {
                "set": {
                    "match_type": "exact",
                    "score": 100,
                    "socre": 90,
                    "tm_id": Uuid::new_v4(),
                    "tu_id": Uuid::new_v4(),
                    "from_client_tm": true,
                    "original_source": null
                }
            }
        },
        "draft_key": null
    });
    assert!(serde_json::from_value::<EditSegmentRequest>(nested_unknown).is_err());
    assert_eq!(fixture.count("operations"), 0);
}
