//! L04-06 item 6: the participant seam, and the pin that it changed nothing.
//!
//! `apply_edit_v2` **is** `apply_edit_v2_with_participant(.., None)`, so the
//! way to prove no existing caller moved is to run both against identical
//! databases and compare `SELECT *` dumps of every durable table, the way
//! `tm_engine.rs` pins voice-disabled matching against voice-enabled matching.

use std::cell::RefCell;
use std::collections::BTreeMap;

use rusqlite::params;
use uuid::Uuid;

use super::{apply_edit_v2, apply_edit_v2_with_participant, EditServiceError};
use crate::db::Database;
use crate::models::{
    ActorId, ApplyOutcome, EditSegmentRequestV2, FieldChange, OperationId, RevisionToken,
    SegmentPatchV2, SegmentStatus, TargetChangeV2,
};

type Row = BTreeMap<String, String>;
type Dump = BTreeMap<&'static str, Vec<Row>>;

const TABLES: &[&str] = &[
    "segments",
    "operations",
    "operation_changes",
    "segment_revisions",
    "edit_drafts",
    "operation_project_provenance",
];

fn dump(db: &Database) -> Dump {
    let conn = db.get().unwrap();
    let mut out = Dump::new();
    for table in TABLES {
        let mut stmt = conn
            .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
            .unwrap();
        let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
        let rows = stmt
            .query_map([], |row| {
                let mut record = Row::new();
                for (index, name) in names.iter().enumerate() {
                    let value = match row.get_ref(index)? {
                        rusqlite::types::ValueRef::Null => "NULL".to_string(),
                        rusqlite::types::ValueRef::Integer(v) => v.to_string(),
                        rusqlite::types::ValueRef::Real(v) => v.to_string(),
                        rusqlite::types::ValueRef::Text(t) => {
                            String::from_utf8_lossy(t).into_owned()
                        }
                        rusqlite::types::ValueRef::Blob(b) => format!("<blob {}>", b.len()),
                    };
                    record.insert(name.clone(), value);
                }
                Ok(record)
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        out.insert(table, rows);
    }
    out
}

/// Clocks and freshly minted surrogate ids move between two runs of the same
/// edit; nothing else may. Everything load-bearing — the request bytes, their
/// hash, the outcome JSON, the before/after snapshots, the segment row — is
/// kept and compared.
fn without_clocks(mut dump: Dump) -> Dump {
    for rows in dump.values_mut() {
        for row in rows.iter_mut() {
            for key in [
                "modified_at",
                "created_at",
                "recorded_at",
                "updated_at",
                "committed_at",
                "decided_at",
                "decision_id",
                "id",
            ] {
                row.remove(key);
            }
        }
    }
    dump
}

struct Fixture {
    db: Database,
    segment: Uuid,
}

fn seed() -> Fixture {
    seed_with(Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4())
}

/// The same rows under the same ids, so two fixtures are byte-comparable.
fn seed_with(project: Uuid, file: Uuid, segment: Uuid) -> Fixture {
    let db = Database::in_memory().unwrap();
    let conn = db.get().unwrap();
    conn.execute(
        "INSERT INTO projects (id,name,source_lang,target_lang,path,settings)
         VALUES (?,'Participant','ja-JP','en-US','.','{}')",
        [project.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO project_files (id,project_id,filename,format,relative_path)
         VALUES (?,?,'f.xlf','xliff','f.xlf')",
        params![file.to_string(), project.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO segments
         (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
         VALUES (?,?,?,0,'kirai','',0,'draft','[]','{}',0)",
        params![segment.to_string(), file.to_string(), project.to_string()],
    )
    .unwrap();
    drop(conn);
    Fixture { db, segment }
}

fn request(
    fx: &Fixture,
    operation_id: OperationId,
    target: TargetChangeV2,
) -> EditSegmentRequestV2 {
    EditSegmentRequestV2 {
        operation_id,
        actor_id: ActorId("desktop:local".to_string()),
        segment_id: fx.segment,
        expected_revision: RevisionToken(0),
        patch: SegmentPatchV2 {
            target,
            status: FieldChange::Set(SegmentStatus::Translated),
            ..SegmentPatchV2::default()
        },
        draft_key: None,
    }
}

/// The pin. Two identical fixtures, the same request under the same operation
/// id: one through `apply_edit_v2`, one through the participant entry with
/// `None`. Every durable row must agree.
#[test]
fn apply_edit_v2_with_no_participant_is_the_same_edit() {
    let operation_id = OperationId(Uuid::new_v4());
    let (project, file, segment) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());

    let plain = seed_with(project, file, segment);
    let plain_outcome = apply_edit_v2(
        &plain.db,
        &request(&plain, operation_id, TargetChangeV2::Set("I hate you.".into())),
    )
    .unwrap();

    let seamed = seed_with(project, file, segment);
    let seamed_outcome = apply_edit_v2_with_participant(
        &seamed.db,
        &request(&seamed, operation_id, TargetChangeV2::Set("I hate you.".into())),
        None,
    )
    .unwrap();

    assert_eq!(
        serde_json::to_value(&plain_outcome).unwrap(),
        serde_json::to_value(&seamed_outcome).unwrap()
    );
    // Same ids, same request, same operation id: every durable row must match
    // exactly, clocks aside.
    let (a, b) = (
        without_clocks(dump(&plain.db)),
        without_clocks(dump(&seamed.db)),
    );
    assert_eq!(a, b, "the seam moved a durable row");
    // The identity that matters is not stripped: the operation id, the
    // canonical request bytes and their hash are compared above.
    assert_eq!(
        a["operations"][0]["request_sha256"],
        b["operations"][0]["request_sha256"]
    );
    assert_eq!(a["operations"].len(), 1);
    assert_eq!(a["segment_revisions"].len(), 1, "history was written once");
}

/// The seam's whole point: the participant's write and the edit's journal row
/// commit together.
#[test]
fn a_participant_write_commits_with_the_edit() {
    let fx = seed();
    let marker = Uuid::new_v4();
    let participant =
        |tx: &rusqlite::Transaction<'_>, _snapshot: &_| -> Result<(), EditServiceError> {
            tx.execute(
                "INSERT INTO app_settings (key, value) VALUES ('participant', ?)",
                [marker.to_string()],
            )?;
            Ok(())
        };

    let outcome = apply_edit_v2_with_participant(
        &fx.db,
        &request(
            &fx,
            OperationId(Uuid::new_v4()),
            TargetChangeV2::Set("x".into()),
        ),
        Some(&participant),
    )
    .unwrap();

    assert!(matches!(outcome, ApplyOutcome::Applied { .. }), "{outcome:?}");
    let stored: String = fx
        .db
        .get()
        .unwrap()
        .query_row(
            "SELECT value FROM app_settings WHERE key='participant'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, marker.to_string());
    assert_eq!(dump(&fx.db)["operations"].len(), 1);
}

/// And in the other direction: a participant that refuses takes the edit and
/// its journal row with it.
#[test]
fn a_refusing_participant_leaves_neither_the_edit_nor_its_journal_row() {
    let fx = seed();
    let before = without_clocks(dump(&fx.db));
    let participant =
        |_tx: &rusqlite::Transaction<'_>, _snapshot: &_| -> Result<(), EditServiceError> {
            Err(EditServiceError::Participant("no".to_string()))
        };

    let error = apply_edit_v2_with_participant(
        &fx.db,
        &request(
            &fx,
            OperationId(Uuid::new_v4()),
            TargetChangeV2::Set("x".into()),
        ),
        Some(&participant),
    )
    .unwrap_err();

    assert!(matches!(error, EditServiceError::Participant(_)), "{error:?}");
    assert_eq!(without_clocks(dump(&fx.db)), before, "nothing survived");
}

/// An edit that changes nothing is still an applied edit, and the participant
/// still gets its turn — otherwise a confirm of an already-reviewed segment
/// would silently stop learning.
#[test]
fn an_unchanged_edit_still_runs_its_participant() {
    let fx = seed();
    apply_edit_v2(
        &fx.db,
        &request(
            &fx,
            OperationId(Uuid::new_v4()),
            TargetChangeV2::Set("x".into()),
        ),
    )
    .unwrap();

    let ran = RefCell::new(false);
    let participant =
        |_tx: &rusqlite::Transaction<'_>, _snapshot: &_| -> Result<(), EditServiceError> {
            *ran.borrow_mut() = true;
            Ok(())
        };
    let repeat = EditSegmentRequestV2 {
        expected_revision: RevisionToken(1),
        ..request(
            &fx,
            OperationId(Uuid::new_v4()),
            TargetChangeV2::Set("x".into()),
        )
    };

    let outcome = apply_edit_v2_with_participant(&fx.db, &repeat, Some(&participant)).unwrap();

    match outcome {
        ApplyOutcome::Applied { value, .. } => assert!(!value.changed, "nothing moved"),
        other => panic!("{other:?}"),
    }
    assert!(*ran.borrow(), "the participant was skipped");
}
