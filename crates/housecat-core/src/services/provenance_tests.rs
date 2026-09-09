//! Provenance at first durable record (packet L00-02, item 4): every new
//! V1/V2 single edit and batch appends exactly one
//! `operation_project_provenance` decision in the transaction that inserts
//! its `operations` row; a retry appends nothing; a V2 edit on a segment
//! deleted afterwards is still attributable to its project, so the
//! successor archive no longer fails with `archive_scope_unknown`. Every
//! assertion reads the rows back.

use rusqlite::params;
use uuid::Uuid;

use crate::db::archive_store::archive_store_tests::{workspace, Workspace};
use crate::db::archive_store::{DocumentContext, Phase};
use crate::db::archive_store::OwnerTable;
use crate::models::{
    ActorId, ApplyOutcome, BatchEditIntent, BatchSegmentEditRequestV2, BatchSegmentPatchV2,
    EditSegmentRequest, EditSegmentRequestV2, FieldChange, OperationId, RevisionToken,
    SegmentPatch, SegmentPatchV2, SegmentStatus, TargetChangeV2,
};
use crate::services::assets::{AssetProducers, OwnerRef};
use crate::services::archive::backup_project_v3;
use crate::services::batch_edit::apply_segment_batch_v2;
use crate::services::docx_delivery::import_docx_preserved;
use crate::services::edit::{apply_edit, apply_edit_v2};

const DOCX: &[u8] = include_bytes!("../../../../tests/fixtures/docx-target-graph/target-graph.docx");

fn actor() -> ActorId {
    ActorId("desktop:local".into())
}

struct Plain {
    project: Uuid,
    segments: [Uuid; 2],
}

fn seed_plain(ws: &Workspace) -> Plain {
    let project = Uuid::new_v4();
    let file = Uuid::new_v4();
    let conn = ws.db.get().unwrap();
    let root = ws.dir.path().join("plain-project");
    std::fs::create_dir_all(&root).unwrap();
    conn.execute(
        "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?,'P','en','fr',?,'{}')",
        params![project.to_string(), root.to_string_lossy().to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?,?,'f.json','json','f.json')",
        params![file.to_string(), project.to_string()],
    )
    .unwrap();
    let segments = [Uuid::new_v4(), Uuid::new_v4()];
    for (idx, id) in segments.iter().enumerate() {
        conn.execute(
            "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,?,'source','',0,'draft','[]','{}',0)",
            params![id.to_string(), file.to_string(), project.to_string(), idx as i64],
        )
        .unwrap();
    }
    Plain { project, segments }
}

/// `(decision_sequence, classification JSON, document_context JSON,
/// evidence_origin, decided_by)` for one operation, in sequence order.
fn trail(ws: &Workspace, operation_id: Uuid) -> Vec<(i64, String, String, String, String)> {
    let conn = ws.db.get().unwrap();
    let mut statement = conn
        .prepare(
            "SELECT decision_sequence, classification, document_context, evidence_origin, decided_by
             FROM operation_project_provenance WHERE operation_id = ? ORDER BY decision_sequence",
        )
        .unwrap();
    let rows = statement
        .query_map([operation_id.to_string()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    rows
}

fn operation_count(ws: &Workspace, operation_id: Uuid) -> i64 {
    ws.db
        .get()
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM operations WHERE id = ?",
            [operation_id.to_string()],
            |row| row.get(0),
        )
        .unwrap()
}

fn project_json(project: Uuid) -> String {
    format!("{{\"kind\":\"project\",\"project_id\":\"{project}\"}}")
}

const PLAIN: &str = "{\"kind\":\"plain\",\"references\":[]}";

#[test]
fn v1_edit_records_one_project_decision_in_its_insert_transaction_and_a_retry_adds_none() {
    let ws = workspace();
    let plain = seed_plain(&ws);
    let operation_id = OperationId(Uuid::new_v4());
    let request = EditSegmentRequest {
        operation_id,
        actor_id: actor(),
        segment_id: plain.segments[0],
        expected_revision: RevisionToken(0),
        patch: SegmentPatch {
            target: FieldChange::Set("Bonjour".into()),
            ..SegmentPatch::default()
        },
        draft_key: None,
    };
    let first = apply_edit(&ws.db, &request).unwrap();
    assert!(matches!(first, ApplyOutcome::Applied { .. }));
    let trail_after_first = trail(&ws, operation_id.0);
    assert_eq!(
        trail_after_first,
        vec![(0, project_json(plain.project), PLAIN.into(), "service".into(), "service:edit".into())]
    );
    // Retry: stored outcome, no new operation row, no new decision.
    let retry = apply_edit(&ws.db, &request).unwrap();
    assert_eq!(serde_json::to_string(&retry).unwrap(), serde_json::to_string(&first).unwrap());
    assert_eq!(operation_count(&ws, operation_id.0), 1);
    assert_eq!(trail(&ws, operation_id.0), trail_after_first);

    // A rejection and a conflict are durable records too: each has exactly
    // one decision, project-scoped, in the same transaction as its row.
    let conflict_id = OperationId(Uuid::new_v4());
    let conflict = apply_edit(
        &ws.db,
        &EditSegmentRequest {
            operation_id: conflict_id,
            expected_revision: RevisionToken(0),
            ..request.clone()
        },
    )
    .unwrap();
    assert!(matches!(conflict, ApplyOutcome::Conflict { .. }));
    assert_eq!(trail(&ws, conflict_id.0).len(), 1);
    assert_eq!(trail(&ws, conflict_id.0)[0].1, project_json(plain.project));

    // A single edit naming no live segment is recorded workspace_unscoped:
    // it touches no project, and it must not block any project's archive.
    let orphan_id = OperationId(Uuid::new_v4());
    let orphan = apply_edit(
        &ws.db,
        &EditSegmentRequest {
            operation_id: orphan_id,
            segment_id: Uuid::new_v4(),
            ..request.clone()
        },
    )
    .unwrap();
    assert!(matches!(orphan, ApplyOutcome::Rejected { ref code, .. } if code == "not_found"));
    assert_eq!(
        trail(&ws, orphan_id.0),
        vec![(0, "{\"kind\":\"workspace_unscoped\"}".into(), PLAIN.into(), "service".into(), "service:edit".into())]
    );
}

#[test]
fn v2_edit_and_v2_batch_record_one_decision_each_and_a_retry_adds_none() {
    let ws = workspace();
    let plain = seed_plain(&ws);
    let edit_id = OperationId(Uuid::new_v4());
    let edit = EditSegmentRequestV2 {
        operation_id: edit_id,
        actor_id: actor(),
        segment_id: plain.segments[0],
        expected_revision: RevisionToken(0),
        patch: SegmentPatchV2 {
            target: TargetChangeV2::Set(String::new()),
            ..SegmentPatchV2::default()
        },
        draft_key: None,
    };
    assert!(matches!(apply_edit_v2(&ws.db, &edit).unwrap(), ApplyOutcome::Applied { .. }));
    let edit_trail = trail(&ws, edit_id.0);
    assert_eq!(
        edit_trail,
        vec![(0, project_json(plain.project), PLAIN.into(), "service".into(), "service:edit".into())]
    );
    apply_edit_v2(&ws.db, &edit).unwrap();
    assert_eq!(trail(&ws, edit_id.0), edit_trail);
    assert_eq!(operation_count(&ws, edit_id.0), 1);

    // A V2 propagation batch from segment 0 (now present-empty is not a
    // donor; use segment 1 as the donor after giving it text).
    let donor_id = OperationId(Uuid::new_v4());
    apply_edit_v2(
        &ws.db,
        &EditSegmentRequestV2 {
            operation_id: donor_id,
            segment_id: plain.segments[1],
            patch: SegmentPatchV2 {
                target: TargetChangeV2::Set("Donor".into()),
                ..SegmentPatchV2::default()
            },
            ..edit.clone()
        },
    )
    .unwrap();
    let batch_id = OperationId(Uuid::new_v4());
    let batch = BatchSegmentEditRequestV2 {
        operation_id: batch_id,
        actor_id: actor(),
        intent: BatchEditIntent::Propagation {
            source_segment_id: plain.segments[1],
            source_expected_revision: RevisionToken(1),
            scope_file_id: None,
        },
        project_id: plain.project,
        changes: vec![BatchSegmentPatchV2 {
            segment_id: plain.segments[0],
            expected_revision: RevisionToken(1),
            patch: SegmentPatchV2 {
                target: TargetChangeV2::Set("Donor".into()),
                status: FieldChange::Set(SegmentStatus::Draft),
                ..SegmentPatchV2::default()
            },
        }],
    };
    let outcome = apply_segment_batch_v2(&ws.db, &batch).unwrap();
    assert!(matches!(outcome, ApplyOutcome::Applied { .. }), "{outcome:?}");
    let batch_trail = trail(&ws, batch_id.0);
    assert_eq!(
        batch_trail,
        vec![(0, project_json(plain.project), PLAIN.into(), "service".into(), "service:edit".into())]
    );
    apply_segment_batch_v2(&ws.db, &batch).unwrap();
    assert_eq!(trail(&ws, batch_id.0), batch_trail);
    assert_eq!(operation_count(&ws, batch_id.0), 1);
    // Every operation row in the workspace has exactly one decision.
    let (operations, decided): (i64, i64) = ws
        .db
        .get()
        .unwrap()
        .query_row(
            "SELECT (SELECT COUNT(*) FROM operations),
                    (SELECT COUNT(DISTINCT operation_id) FROM operation_project_provenance)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(operations, decided);
    assert_eq!(operations, 3, "edit, donor edit, batch");
}

#[test]
fn a_v2_edit_on_a_preserved_segment_records_the_epoch_reference_and_backup_survives_its_deletion() {
    let ws = workspace();
    let project = Uuid::new_v4();
    let root = ws.dir.path().join("docx-project");
    std::fs::create_dir_all(&root).unwrap();
    ws.db
        .get()
        .unwrap()
        .execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?,'P','en','ja',?,'{}')",
            params![project.to_string(), root.to_string_lossy().to_string()],
        )
        .unwrap();
    let source = root.join("target-graph.docx");
    std::fs::write(&source, DOCX).unwrap();
    let receipt = import_docx_preserved(&ws.db, &ws.store, project, &source).unwrap();
    // The successor backup requires every project file to hold an adopted
    // current source generation; no import path adopts one yet (reported
    // with this packet), so the test adopts it the way the archive seed does.
    AssetProducers::new(&ws.db, &ws.store)
        .adopt(OwnerRef { table: OwnerTable::ProjectFiles, id: receipt.file_id }, Some(DOCX))
        .unwrap();
    let segment: (String, i64) = ws
        .db
        .get()
        .unwrap()
        .query_row(
            "SELECT id, edit_revision FROM segments WHERE file_id = ? ORDER BY idx LIMIT 1",
            [receipt.file_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    let segment_id = Uuid::parse_str(&segment.0).unwrap();

    let operation_id = OperationId(Uuid::new_v4());
    let outcome = apply_edit_v2(
        &ws.db,
        &EditSegmentRequestV2 {
            operation_id,
            actor_id: actor(),
            segment_id,
            expected_revision: RevisionToken(segment.1),
            patch: SegmentPatchV2 {
                target: TargetChangeV2::Set(String::new()),
                ..SegmentPatchV2::default()
            },
            draft_key: None,
        },
    )
    .unwrap();
    assert!(matches!(outcome, ApplyOutcome::Applied { .. }), "{outcome:?}");
    let trail = trail(&ws, operation_id.0);
    assert_eq!(trail.len(), 1);
    assert_eq!(trail[0].1, project_json(project));
    // The document context names the current epoch exactly, phase before,
    // this one segment — resolved from the file's preserved row, never from
    // the target text.
    let context = DocumentContext::from_json(&trail[0].2).unwrap();
    let DocumentContext::PreservedPending { references } = context else {
        panic!("expected a preserved reference, got {context:?}");
    };
    assert_eq!(references.len(), 1);
    assert_eq!(references[0].file_id, receipt.file_id);
    assert_eq!(references[0].preserved_record_id, receipt.record_id);
    assert_eq!(references[0].original_generation, receipt.document_epoch);
    assert_eq!(references[0].original_sha256, receipt.package_sha256);
    assert_eq!(references[0].unit_manifest_sha256, receipt.unit_manifest_sha256);
    assert_eq!(references[0].phase, Phase::Before);
    assert_eq!(references[0].segment_ids, vec![segment_id]);

    // Delete the segment: before this packet the operation lost its only
    // witness (the live segment) and backup failed archive_scope_unknown.
    // The decision keeps it attributable; the backup succeeds and carries
    // the operation and its decision.
    ws.db
        .get()
        .unwrap()
        .execute("DELETE FROM segments WHERE id = ?", [segment_id.to_string()])
        .unwrap();
    let destination = ws.dir.path().join("deleted-segment.housecat");
    backup_project_v3(&ws.db, &ws.store, project, &destination).unwrap();
    let read = crate::db::project_archive_v3::read_archive(&destination, &crate::db::project_archive_v3::ARCHIVE_LIMITS).unwrap();
    assert!(read.tables["operations"]
        .iter()
        .any(|row| row["id"].as_text() == Some(operation_id.0.to_string().as_str())));
    assert!(read.tables["operation_project_provenance"]
        .iter()
        .any(|row| row["operation_id"].as_text() == Some(operation_id.0.to_string().as_str())));
}
