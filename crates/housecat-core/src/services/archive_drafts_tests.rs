//! Draft source contexts (packet L14-06, deliverable 1): the contract's
//! C/P/F/S generation-7/8 counterexample script, backup/restore of drafts
//! with their exact contexts, the acknowledgement handoff, and the
//! pre-cutover refusal that stays. Every assertion reads rows, members and
//! digests independently of the code under test.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use uuid::Uuid;

use super::archive_tests::{seed as seed_project, workspace, Seed, Workspace};
use super::*;
use crate::db::archive_store::archive_store_tests::{dump, oracle_manifest, sha256_hex, SOURCE_GRAPH_DOCX};
use crate::db::archive_store::{
    AssetRole, DocumentEpoch, DocxRetainedManifestVerifier, DraftBinding, DraftContextKey,
    DraftContextRepository, EvidenceKind, EvidenceOrigin, EvidenceReference, OwnerTable,
};
use crate::db::operation_repo::OperationRepository;
use crate::db::project_archive_v3::{read_archive, Value, ARCHIVE_LIMITS, MANIFEST_MEMBER};
use crate::models::operation::{
    ActorId, DraftKey, EditSegmentRequest, FieldChange, OperationId, RevisionToken, SegmentPatch,
};
use crate::models::operation_v2::TargetState;
use crate::services::assets::{
    AssetProducers, DraftContextOutcome, DraftContextRequest, LegacyAdoptionEvidence, OwnerRef,
    PreservedOriginalRequest,
};
use crate::services::edit::canonical_edit_request_json;

const CLIENT_C: &str = "client-C";

fn now() -> &'static str {
    "2026-09-09T00:00:00Z"
}

fn err_string<T: std::fmt::Debug>(result: Result<T, ArchiveError>) -> String {
    match result {
        Ok(value) => panic!("expected an error, got {value:?}"),
        Err(error) => error.to_string(),
    }
}

fn key(client: &str, project: Uuid, segment: Uuid, generation: i64) -> DraftContextKey {
    DraftContextKey { client_id: client.into(), project_id: project, segment_id: segment, generation }
}

fn request(client: &str, project: Uuid, segment: Uuid, generation: i64, base: i64, target: TargetState) -> DraftContextRequest {
    DraftContextRequest {
        client_id: client.into(),
        project_id: project,
        segment_id: segment,
        generation,
        base_revision: base,
        latest_target: target,
        legacy_evidence: None,
    }
}

fn capture(ws: &Workspace, request: &DraftContextRequest) -> DraftContextOutcome {
    AssetProducers::new(&ws.db, &ws.store).capture_draft_context(request).unwrap()
}

fn captured(ws: &Workspace, request: &DraftContextRequest) -> crate::db::archive_store::DraftContextRow {
    match capture(ws, request) {
        DraftContextOutcome::Captured(row) => row,
        other => panic!("expected a captured context, got {other:?}"),
    }
}

/// Insert a segment S on file F with an absent target.
fn insert_segment(conn: &Connection, project: Uuid, file: Uuid, idx: i64) -> Uuid {
    let id = Uuid::new_v4();
    conn.execute(
        "INSERT INTO segments (id, file_id, project_id, idx, source, target, target_present, status, created_at, modified_at, edit_revision)
         VALUES (?, ?, ?, ?, 'source', '', 0, 'draft', ?, ?, 0)",
        rusqlite::params![id.to_string(), file.to_string(), project.to_string(), idx, now(), now()],
    )
    .unwrap();
    id
}

fn pending_request_json(client: &str, segment: Uuid, generation: i64, base: i64, target: &str) -> (Uuid, String) {
    let operation = Uuid::new_v4();
    let request = EditSegmentRequest {
        operation_id: OperationId(operation),
        actor_id: ActorId("desktop:local".into()),
        segment_id: segment,
        expected_revision: RevisionToken(base),
        patch: SegmentPatch { target: FieldChange::Set(target.into()), ..SegmentPatch::default() },
        draft_key: Some(DraftKey { client_id: client.into(), generation }),
    };
    (operation, canonical_edit_request_json(&request).unwrap())
}

#[allow(clippy::too_many_arguments)]
fn insert_draft(
    conn: &Connection,
    client: &str,
    project: Uuid,
    segment: Uuid,
    base: i64,
    generation: i64,
    target: (&str, i64),
    pending: Option<(Uuid, i64, &str)>,
) {
    let (pending_id, pending_generation, pending_json) = match pending {
        Some((id, generation, json)) => (Some(id.to_string()), Some(generation), Some(json.to_string())),
        None => (None, None, None),
    };
    conn.execute(
        "INSERT INTO edit_drafts (client_id, project_id, segment_id, base_revision, generation, latest_target, latest_target_present,
            pending_operation_id, pending_generation, pending_request_json, state, error_code, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, ?)",
        rusqlite::params![
            client,
            project.to_string(),
            segment.to_string(),
            base,
            generation,
            target.0,
            target.1,
            pending_id,
            pending_generation,
            pending_json,
            if pending.is_some() { "pending" } else { "dirty" },
            now()
        ],
    )
    .unwrap();
}

/// Make `epoch` the file's current preserved epoch and every other epoch of
/// the file historical (the source-conversion step the product's epoch
/// switch will perform; the test performs it on rows).
fn make_current_epoch(conn: &Connection, file: Uuid, epoch: Uuid) {
    conn.execute("UPDATE preserved_documents SET role='historical' WHERE file_id=?", [file.to_string()]).unwrap();
    conn.execute(
        "UPDATE preserved_documents SET role='current' WHERE file_id=? AND document_epoch_value=?",
        rusqlite::params![file.to_string(), epoch.to_string()],
    )
    .unwrap();
}

fn context_rows(conn: &Connection, project: Uuid) -> Vec<BTreeMap<String, String>> {
    dump(conn, "draft_source_contexts")
        .into_iter()
        .filter(|r| r["project_id"] == format!("t:{project}"))
        .collect()
}

fn archive_contexts(archive: &Path) -> Vec<crate::db::project_archive_v3::Row> {
    read_archive(archive, &ARCHIVE_LIMITS).unwrap().tables["draft_source_contexts"].clone()
}

fn archive_members(archive: &Path) -> Vec<String> {
    let zip = zip::ZipArchive::new(std::fs::File::open(archive).unwrap()).unwrap();
    zip.file_names().map(String::from).collect()
}

fn backup_path(ws: &Workspace, name: &str) -> PathBuf {
    ws.dir.path().join(name)
}

/// The script's baseline: C, P, F (the seed's DOCX file), S; generation 7
/// persisted while E1 is current, then E2 made current, O7 retained as the
/// pending request, generation 8 persisted under E2. Returns S and O7.
struct Script {
    segment: Uuid,
    o7: Uuid,
    o7_json: String,
    context_7: BTreeMap<String, String>,
    context_8: BTreeMap<String, String>,
}

fn build_script(ws: &Workspace, seed: &Seed, with_pending: bool) -> Script {
    let conn = ws.db.get().unwrap();
    let segment = insert_segment(&conn, seed.p, seed.docx_file, 10);
    // Generation 7 under E1/G1.
    make_current_epoch(&conn, seed.docx_file, seed.e1);
    drop(conn);
    let row7 = captured(ws, &request(CLIENT_C, seed.p, segment, 7, 0, TargetState::absent()));
    assert!(matches!(&row7.binding, DraftBinding::Preserved { reference } if reference.original_generation == seed.e1), "{:?}", row7.binding);
    // Conversion to E2/G2; the old context is retained untouched.
    let conn = ws.db.get().unwrap();
    make_current_epoch(&conn, seed.docx_file, seed.e2);
    let (o7, o7_json) = pending_request_json(CLIENT_C, segment, 7, 0, "");
    insert_draft(&conn, CLIENT_C, seed.p, segment, 0, 8, ("", 0), with_pending.then_some((o7, 7, o7_json.as_str())));
    drop(conn);
    let row8 = captured(ws, &request(CLIENT_C, seed.p, segment, 8, 0, TargetState::absent()));
    assert!(matches!(&row8.binding, DraftBinding::Preserved { reference } if reference.original_generation == seed.e2), "{:?}", row8.binding);
    let conn = ws.db.get().unwrap();
    let rows = context_rows(&conn, seed.p);
    let context_7 = rows.iter().find(|r| r["generation"] == "i:7").unwrap().clone();
    let context_8 = rows.iter().find(|r| r["generation"] == "i:8").unwrap().clone();
    Script { segment, o7, o7_json, context_7, context_8 }
}

fn assert_script_archive(ws: &Workspace, seed: &Seed, script: &Script, archive: &Path, expected_generations: &[i64]) {
    let contexts = archive_contexts(archive);
    let generations: Vec<i64> = contexts.iter().map(|r| r["generation"].as_integer().unwrap()).collect();
    assert_eq!(generations, expected_generations, "exactly the referenced contexts are members");
    let expected_rows: Vec<&BTreeMap<String, String>> = expected_generations.iter().map(|g| if *g == 7 { &script.context_7 } else { &script.context_8 }).collect();
    for (row, expected) in contexts.iter().zip(expected_rows) {
        for (column, value) in expected {
            let archived = match &row[column] {
                Value::Text(t) => format!("t:{t}"),
                Value::Integer(i) => format!("i:{i}"),
                Value::Structured(v) => format!("t:{v}"),
                other => panic!("{column}: {other:?}"),
            };
            if column == "binding" {
                // The archive carries the binding as a JSON object; the
                // storage text is compared through the typed codec.
                let archived: serde_json::Value = serde_json::from_str(&archived[2..]).unwrap();
                let stored: serde_json::Value = serde_json::from_str(&value[2..]).unwrap();
                assert_eq!(archived, stored, "{column}");
            } else {
                assert_eq!(&archived, value, "{column}");
            }
        }
        assert_eq!(row["segment_id"].as_text(), Some(script.segment.to_string().as_str()));
    }
    let members = archive_members(archive);
    for epoch in [seed.e1, seed.e2] {
        let member = format!("assets/preserved/docx/{}/{epoch}.docx", seed.docx_file);
        assert!(members.contains(&member), "original {epoch} is archived");
    }
    let conn = ws.db.get().unwrap();
    let drafts = dump(&conn, "edit_drafts");
    let read = read_archive(archive, &ARCHIVE_LIMITS).unwrap();
    assert_eq!(read.tables["edit_drafts"].len(), drafts.len());
    let pending: Option<String> = read.tables["edit_drafts"][0]["pending_request_json"].as_text().map(String::from);
    let stored = drafts[0]["pending_request_json"].clone();
    assert_eq!(pending.map(|p| format!("t:{p}")).unwrap_or_else(|| "NULL".into()), stored, "pending request bytes are exact");
}

// ---------------------------------------------------------------------------
// The contract's counterexample script, end to end
// ---------------------------------------------------------------------------

#[test]
fn counterexample_script_generations_7_and_8_with_the_four_tampers_and_the_survival_case() {
    // Baseline with the pending operation O7 retained.
    let ws = workspace();
    let seed = seed_project(&ws);
    let script = build_script(&ws, &seed, true);
    let archive = backup_path(&ws, "script.housecat");
    backup_project_v3(&ws.db, &ws.store, seed.p, &archive).unwrap();
    assert_script_archive(&ws, &seed, &script, &archive, &[7, 8]);

    // Restore/reopen compares the exact contexts, pending request bytes and
    // asserts no old draft was applied to E2/E3.
    let destination = workspace();
    let root = destination.dir.path().join("restored").join("P");
    restore_project_v3(&destination.db, &destination.store, &archive, &root).unwrap();
    let conn = destination.db.get().unwrap();
    let restored = context_rows(&conn, seed.p);
    let expected: Vec<BTreeMap<String, String>> = vec![script.context_7.clone(), script.context_8.clone()];
    assert_eq!(restored, expected, "contexts restored exactly");
    let (pending_id, pending_generation, pending_json): (String, i64, String) = conn
        .query_row(
            "SELECT pending_operation_id, pending_generation, pending_request_json FROM edit_drafts WHERE client_id=? AND segment_id=?",
            rusqlite::params![CLIENT_C, script.segment.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!((pending_id.as_str(), pending_generation, pending_json.as_str()), (script.o7.to_string().as_str(), 7, script.o7_json.as_str()));
    let (target, present, revision): (String, i64, i64) = conn
        .query_row("SELECT target, target_present, edit_revision FROM segments WHERE id=?", [script.segment.to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    assert_eq!((target.as_str(), present, revision), ("", 0, 0), "no draft was applied to the segment");
    let revisions: i64 = conn.query_row("SELECT COUNT(*) FROM segment_revisions WHERE segment_id=?", [script.segment.to_string()], |r| r.get(0)).unwrap();
    assert_eq!(revisions, 0);
    drop(conn);

    // Run separately with no pending operation at all on generation 8: E2/G2
    // (context 8) remains mandatory.
    {
        let ws = workspace();
        let seed = seed_project(&ws);
        let script = build_script(&ws, &seed, false);
        let archive = backup_path(&ws, "no-pending.housecat");
        backup_project_v3(&ws.db, &ws.store, seed.p, &archive).unwrap();
        // Context 7 is unreferenced without the pending operation: retained
        // in the workspace, not a P member; context 8 is mandatory.
        assert_script_archive(&ws, &seed, &script, &archive, &[8]);
        assert_eq!(context_rows(&ws.db.get().unwrap(), seed.p).len(), 2, "the workspace still retains both");
        let conn = ws.db.get().unwrap();
        conn.execute("DELETE FROM draft_source_contexts WHERE generation=8", []).unwrap();
        drop(conn);
        let error = err_string(backup_project_v3(&ws.db, &ws.store, seed.p, &backup_path(&ws, "no-pending-2.housecat")));
        assert!(error.contains("archive_draft_context_unavailable") && error.contains("generation=8"), "{error}");
        assert!(!backup_path(&ws, "no-pending-2.housecat").exists());
    }

    // Each tamper on a fresh copy of the baseline, all target strings empty.
    type Tamper = fn(&Connection, &Seed, &Script);
    let tampers: [(&str, Tamper); 4] = [
        ("remove context 8", |conn, _, _| {
            conn.execute("DELETE FROM draft_source_contexts WHERE generation=8", []).unwrap();
        }),
        ("substitute context 7 for 8", |conn, _, script| {
            // Context 7's binding offered under generation 8's key.
            conn.execute(
                "UPDATE draft_source_contexts SET binding=(SELECT binding FROM draft_source_contexts WHERE generation=7 AND segment_id=?1) WHERE generation=8 AND segment_id=?1",
                [script.segment.to_string()],
            )
            .unwrap();
        }),
        ("change only generation 8's presence", |conn, _, script| {
            conn.execute(
                "UPDATE draft_source_contexts SET latest_target_present=1 WHERE generation=8 AND segment_id=?",
                [script.segment.to_string()],
            )
            .unwrap();
        }),
        ("replace generation 8's source reference with E3/G3", |conn, seed, script| {
            // E3 retained beside E2; context 8 rewritten to claim it.
            let e3 = Uuid::new_v4();
            let manifest = oracle_manifest(e3);
            conn.execute(
                "INSERT INTO preserved_documents (record_id, file_id, project_id, role, format_profile, document_epoch_kind, document_epoch_value, original_generation, artifact_relative_path, original_bytes, original_sha256, unit_manifest_sha256, source_binding_manifest)
                 SELECT ?1, file_id, project_id, 'historical', format_profile, 'uuid', ?2, ?2, artifact_relative_path, original_bytes, original_sha256, ?3, ?4
                 FROM preserved_documents WHERE document_epoch_value=?5",
                rusqlite::params![Uuid::new_v4().to_string(), e3.to_string(), sha256_hex(manifest.as_bytes()), manifest, seed.e2.to_string()],
            )
            .unwrap();
            let binding: String = conn
                .query_row("SELECT binding FROM draft_source_contexts WHERE generation=8 AND segment_id=?", [script.segment.to_string()], |r| r.get(0))
                .unwrap();
            let rewritten = binding.replace(&seed.e2.to_string(), &e3.to_string());
            assert_ne!(rewritten, binding);
            conn.execute(
                "UPDATE draft_source_contexts SET binding=? WHERE generation=8 AND segment_id=?",
                rusqlite::params![rewritten, script.segment.to_string()],
            )
            .unwrap();
        }),
    ];
    for (name, tamper) in tampers {
        let ws = workspace();
        let seed = seed_project(&ws);
        let script = build_script(&ws, &seed, true);
        let conn = ws.db.get().unwrap();
        tamper(&conn, &seed, &script);
        let before = dump(&conn, "draft_source_contexts");
        drop(conn);
        let destination = backup_path(&ws, "tampered.housecat");
        let error = err_string(backup_project_v3(&ws.db, &ws.store, seed.p, &destination));
        assert!(error.contains("archive_draft_context_unavailable"), "{name}: {error}");
        assert!(error.contains(CLIENT_C) && error.contains(&script.segment.to_string()), "{name} names the draft: {error}");
        assert!(!destination.exists(), "{name}: nothing published");
        assert!(std::fs::read_dir(ws.dir.path()).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains(".tmp")), "{name}");
        assert_eq!(dump(&ws.db.get().unwrap(), "draft_source_contexts"), before, "{name}: contexts untouched by the refusal");
    }

    // Convert/delete F after retaining context 7 in history: it and E1/G1
    // survive without a live F. The deletion producer records the retained
    // draft keys on the delete event before the cascade removes S.
    {
        let ws = workspace();
        let seed = seed_project(&ws);
        let script = build_script(&ws, &seed, true);
        let producers = AssetProducers::new(&ws.db, &ws.store);
        let receipt = producers.delete(OwnerRef { table: OwnerTable::ProjectFiles, id: seed.docx_file }).unwrap();
        let retained: Vec<i64> = receipt.owner_event.retained_draft_keys.iter().map(|k| k.generation).collect();
        assert_eq!(retained, vec![7, 8], "the delete event retains every context of the file");
        let conn = ws.db.get().unwrap();
        let live: i64 = conn.query_row("SELECT COUNT(*) FROM segments WHERE id=?", [script.segment.to_string()], |r| r.get(0)).unwrap();
        assert_eq!(live, 0, "S is gone with F");
        // The client lifecycle retires its own draft row; history keeps the contexts.
        conn.execute("DELETE FROM edit_drafts WHERE client_id=? AND segment_id=?", rusqlite::params![CLIENT_C, script.segment.to_string()]).unwrap();
        assert_eq!(context_rows(&conn, seed.p).len(), 2, "no cascade reaches the contexts");
        drop(conn);
        let archive = backup_path(&ws, "deleted-f.housecat");
        backup_project_v3(&ws.db, &ws.store, seed.p, &archive).unwrap();
        let contexts = archive_contexts(&archive);
        assert_eq!(contexts.iter().map(|r| r["generation"].as_integer().unwrap()).collect::<Vec<_>>(), vec![7, 8]);
        let members = archive_members(&archive);
        assert!(members.contains(&format!("assets/preserved/docx/{}/{}.docx", seed.docx_file, seed.e1)), "E1/G1 survives");
        assert!(members.contains(&format!("assets/preserved/docx/{}/{}.docx", seed.docx_file, seed.e2)));
        let read = read_archive(&archive, &ARCHIVE_LIMITS).unwrap();
        assert!(read.tables["project_files"].iter().all(|f| f["id"].as_text() != Some(seed.docx_file.to_string().as_str())), "no live F is invented");
        assert!(read.tables["edit_drafts"].is_empty());
        // Restore reproduces the retained contexts without inventing rows.
        let destination = workspace();
        let root = destination.dir.path().join("restored").join("P");
        restore_project_v3(&destination.db, &destination.store, &archive, &root).unwrap();
        let conn = destination.db.get().unwrap();
        assert_eq!(context_rows(&conn, seed.p).len(), 2);
        let segments: i64 = conn.query_row("SELECT COUNT(*) FROM segments WHERE id=?", [script.segment.to_string()], |r| r.get(0)).unwrap();
        assert_eq!(segments, 0);
        assert_eq!(conn.query_row::<i64, _, _>("SELECT COUNT(*) FROM edit_drafts", [], |r| r.get(0)).unwrap(), 0);
    }
}

// ---------------------------------------------------------------------------
// Backup with a live draft; restore reproduces the context, draft unapplied
// ---------------------------------------------------------------------------

#[test]
fn backup_with_a_live_plain_draft_succeeds_and_restore_reproduces_its_context_unapplied() {
    let ws = workspace();
    let seed = seed_project(&ws);
    let segment = seed.segments[0];
    let conn = ws.db.get().unwrap();
    insert_draft(&conn, CLIENT_C, seed.p, segment, 0, 3, ("unsaved draft text", 1), None);
    drop(conn);
    let row = captured(&ws, &request(CLIENT_C, seed.p, segment, 3, 0, TargetState::present("unsaved draft text".into())));
    let DraftBinding::Plain { source } = &row.binding else { panic!("plain file binds plain: {:?}", row.binding) };
    let conn = ws.db.get().unwrap();
    let current: String = conn
        .query_row("SELECT generation FROM asset_versions WHERE owner_table='project_files' AND owner_row_id=? AND role='current'", [seed.file.to_string()], |r| r.get(0))
        .unwrap();
    assert_eq!(source.generation.to_string(), current, "bound to the file's current source generation");
    assert_eq!(source.owner_row_id, seed.file);
    let source_contexts = context_rows(&conn, seed.p);
    let source_drafts = dump(&conn, "edit_drafts");
    drop(conn);

    let archive = backup_path(&ws, "draft.housecat");
    backup_project_v3(&ws.db, &ws.store, seed.p, &archive).unwrap();
    let read = read_archive(&archive, &ARCHIVE_LIMITS).unwrap();
    assert_eq!(read.tables["draft_source_contexts"].len(), 1);
    assert_eq!(read.tables["edit_drafts"].len(), 1);
    assert!(read.manifest.tables.iter().any(|t| t.name == "draft_source_contexts" && t.rows == 1));

    let destination = workspace();
    let root = destination.dir.path().join("restored").join("P");
    restore_project_v3(&destination.db, &destination.store, &archive, &root).unwrap();
    let conn = destination.db.get().unwrap();
    assert_eq!(context_rows(&conn, seed.p), source_contexts);
    assert_eq!(dump(&conn, "edit_drafts"), source_drafts);
    let (target, present, revision): (String, i64, i64) = conn
        .query_row("SELECT target, target_present, edit_revision FROM segments WHERE id=?", [segment.to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    assert_eq!((target.as_str(), present, revision), ("", 0, 0), "the draft text was not applied");
    assert_eq!(conn.query_row::<i64, _, _>("SELECT COUNT(*) FROM operations WHERE kind='edit_segment' AND request_json LIKE '%unsaved draft text%'", [], |r| r.get(0)).unwrap(), 0);
}

#[test]
fn a_restored_archive_whose_draft_context_was_removed_or_altered_is_refused_with_zero_published_result() {
    use std::io::Write;
    let ws = workspace();
    let seed = seed_project(&ws);
    let segment = seed.segments[1];
    let conn = ws.db.get().unwrap();
    insert_draft(&conn, CLIENT_C, seed.p, segment, 0, 2, ("", 1), None);
    drop(conn);
    captured(&ws, &request(CLIENT_C, seed.p, segment, 2, 0, TargetState::present(String::new())));
    let archive = backup_path(&ws, "draft.housecat");
    backup_project_v3(&ws.db, &ws.store, seed.p, &archive).unwrap();

    let rewrite = |edit: &dyn Fn(&mut Vec<serde_json::Value>), name: &str| -> PathBuf {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&archive).unwrap()).unwrap();
        let mut members = Vec::new();
        for index in 0..zip.len() {
            let mut entry = zip.by_index(index).unwrap();
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
            members.push((entry.name().to_string(), bytes));
        }
        let table = members.iter_mut().find(|(n, _)| n == "draft_source_contexts.json").unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&table.1).unwrap();
        edit(value["rows"].as_array_mut().unwrap());
        table.1 = serde_json::to_vec(&value).unwrap();
        let bytes = table.1.clone();
        let manifest = members.iter_mut().find(|(n, _)| n == MANIFEST_MEMBER).unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&manifest.1).unwrap();
        for entry in value["tables"].as_array_mut().unwrap() {
            if entry["name"] == "draft_source_contexts" {
                let rows: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                entry["rows"] = serde_json::json!(rows["rows"].as_array().unwrap().len());
                entry["bytes"] = serde_json::json!(bytes.len());
                entry["sha256"] = serde_json::json!(sha256_hex(&bytes));
            }
        }
        manifest.1 = serde_json::to_vec(&value).unwrap();
        let path = ws.dir.path().join(name);
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in members {
            writer.start_file(name, options).unwrap();
            writer.write_all(&bytes).unwrap();
        }
        writer.finish().unwrap().sync_all().unwrap();
        path
    };
    let removed = rewrite(&|rows| rows.clear(), "removed.housecat");
    let altered = rewrite(&|rows| rows[0]["latest_target_present"] = serde_json::json!(0), "altered.housecat");
    for (name, tampered) in [("removed", removed), ("altered", altered)] {
        let destination = workspace();
        let root = destination.dir.path().join("restored").join("P");
        let before = dump(&destination.db.get().unwrap(), "projects");
        let error = err_string(restore_project_v3(&destination.db, &destination.store, &tampered, &root));
        assert!(error.contains("archive_draft_context_unavailable") || error.contains("invalid"), "{name}: {error}");
        assert!(!root.exists(), "{name}");
        assert_eq!(dump(&destination.db.get().unwrap(), "projects"), before, "{name}: nothing inserted");
        assert_eq!(dump(&destination.db.get().unwrap(), "draft_source_contexts").len(), 0, "{name}");
    }
}

// ---------------------------------------------------------------------------
// Pre-cutover drafts: no implicit legacy_unbound, refusal stays by name
// ---------------------------------------------------------------------------

/// Packet L00-02, item 6: adoption gives a pre-cutover draft the context the
/// archive requires, so a backup stops refusing it — without inventing a
/// binding for a draft there is nothing left to witness.
#[test]
fn adopting_legacy_draft_contexts_unblocks_backup_and_reports_what_it_cannot_bind() {
    let ws = workspace();
    let seed = seed_project(&ws);
    let conn = ws.db.get().unwrap();
    let fixture = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/archive-v3/drafts/pre-cutover-draft.sql"),
    )
    .unwrap();
    conn.execute_batch(&fixture.replace("@PROJECT@", &seed.p.to_string()).replace("@SEGMENT@", &seed.segments[2].to_string())).unwrap();
    // A second draft whose segment no longer exists: nothing to witness.
    let orphan = Uuid::new_v4();
    insert_draft(&conn, "orphan-client", seed.p, orphan, 0, 3, ("lost", 1), None);
    assert_eq!(context_rows(&conn, seed.p).len(), 0);
    drop(conn);

    let report = crate::services::assets::adopt_legacy_draft_contexts(&ws.db, &ws.store, seed.p).unwrap();
    assert_eq!(report.adopted.len(), 1, "{report:?}");
    assert_eq!(report.adopted[0].segment_id, seed.segments[2]);
    assert_eq!(report.adopted[0].generation, 5);
    assert_eq!(report.unadoptable.len(), 1, "{report:?}");
    assert_eq!(report.unadoptable[0].0.segment_id, orphan);

    // The adopted draft now backs up; the orphan still refuses by name.
    let conn = ws.db.get().unwrap();
    assert_eq!(context_rows(&conn, seed.p).len(), 1);
    conn.execute("DELETE FROM edit_drafts WHERE client_id = 'orphan-client'", []).unwrap();
    drop(conn);
    let destination = backup_path(&ws, "adopted.housecat");
    backup_project_v3(&ws.db, &ws.store, seed.p, &destination).expect("the adopted draft no longer blocks backup");
    assert!(destination.exists());

    // Re-running the pass is a no-op: the context is already retained.
    let again = crate::services::assets::adopt_legacy_draft_contexts(&ws.db, &ws.store, seed.p).unwrap();
    assert!(again.adopted.is_empty() && again.unadoptable.is_empty(), "{again:?}");
    assert_eq!(context_rows(&ws.db.get().unwrap(), seed.p).len(), 1);
}

#[test]
fn a_pre_cutover_draft_without_a_context_still_fails_backup_naming_it() {
    let ws = workspace();
    let seed = seed_project(&ws);
    let conn = ws.db.get().unwrap();
    let fixture = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/archive-v3/drafts/pre-cutover-draft.sql"),
    )
    .unwrap();
    conn.execute_batch(&fixture.replace("@PROJECT@", &seed.p.to_string()).replace("@SEGMENT@", &seed.segments[2].to_string())).unwrap();
    assert_eq!(context_rows(&conn, seed.p).len(), 0);
    drop(conn);
    let destination = backup_path(&ws, "pre-cutover.housecat");
    let error = err_string(backup_project_v3(&ws.db, &ws.store, seed.p, &destination));
    assert!(error.contains("archive_draft_context_unavailable"), "{error}");
    assert!(error.contains("pre-cutover-client") && error.contains(&seed.segments[2].to_string()) && error.contains("generation=5"), "{error}");
    assert!(!destination.exists());
}

#[test]
fn a_draft_on_a_file_without_adoption_evidence_is_unbindable_and_never_defaults_to_legacy_unbound() {
    let ws = workspace();
    let seed = seed_project(&ws);
    let conn = ws.db.get().unwrap();
    let unadopted = Uuid::new_v4();
    conn.execute(
        "INSERT INTO project_files (id, project_id, filename, format, relative_path) VALUES (?, ?, 'legacy.txt', 'txt', 'legacy.txt')",
        rusqlite::params![unadopted.to_string(), seed.p.to_string()],
    )
    .unwrap();
    let segment = insert_segment(&conn, seed.p, unadopted, 20);
    drop(conn);
    let outcome = capture(&ws, &request(CLIENT_C, seed.p, segment, 1, 0, TargetState::absent()));
    assert!(matches!(outcome, DraftContextOutcome::Unbindable { .. }), "{outcome:?}");
    assert_eq!(context_rows(&ws.db.get().unwrap(), seed.p).len(), 0, "nothing was written");
    // Verified adoption evidence binds it legacy_unbound; service origin
    // without evidence does not.
    let mut with_service = request(CLIENT_C, seed.p, segment, 1, 0, TargetState::absent());
    with_service.legacy_evidence = Some(LegacyAdoptionEvidence { origin: EvidenceOrigin::Service, references: vec![] });
    assert!(AssetProducers::new(&ws.db, &ws.store).capture_draft_context(&with_service).is_err());
    let mut with_evidence = request(CLIENT_C, seed.p, segment, 1, 0, TargetState::absent());
    with_evidence.legacy_evidence = Some(LegacyAdoptionEvidence {
        origin: EvidenceOrigin::VerifiedLegacyEvidence,
        references: vec![EvidenceReference { evidence_id: Uuid::new_v4(), artifact_sha256: sha256_hex(b"prior"), kind: EvidenceKind::PriorWorkspaceSnapshot }],
    });
    let row = captured(&ws, &with_evidence);
    assert!(matches!(row.binding, DraftBinding::LegacyUnbound { ref evidence } if evidence.len() == 1));
}

#[test]
fn contexts_are_immutable_idempotent_on_exact_replay_and_never_recycle_a_generation() {
    let ws = workspace();
    let seed = seed_project(&ws);
    let segment = seed.segments[0];
    let first = captured(&ws, &request(CLIENT_C, seed.p, segment, 4, 0, TargetState::absent()));
    // Exact replay: accepted, nothing rewritten.
    let replay = captured(&ws, &request(CLIENT_C, seed.p, segment, 4, 0, TargetState::absent()));
    assert_eq!(replay.captured_at, first.captured_at);
    let conn = ws.db.get().unwrap();
    assert_eq!(context_rows(&conn, seed.p).len(), 1);
    drop(conn);
    // Same key, different presence: refused, old context intact.
    let producers = AssetProducers::new(&ws.db, &ws.store);
    let error = producers.capture_draft_context(&request(CLIENT_C, seed.p, segment, 4, 0, TargetState::present(String::new()))).unwrap_err().to_string();
    assert!(error.contains("immutable"), "{error}");
    // A reset generation counter cannot reuse a retained key's predecessor.
    let error = producers.capture_draft_context(&request(CLIENT_C, seed.p, segment, 2, 0, TargetState::absent())).unwrap_err().to_string();
    assert!(error.contains("recycle") || error.contains("greater"), "{error}");
    let conn = ws.db.get().unwrap();
    let rows = context_rows(&conn, seed.p);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["generation"], "i:4");
    assert_eq!(rows[0]["latest_target_present"], "i:0");
    // A wrong project or a missing segment is refused before any write.
    drop(conn);
    assert!(producers.capture_draft_context(&request(CLIENT_C, seed.q, segment, 5, 0, TargetState::absent())).is_err());
    assert!(producers.capture_draft_context(&request(CLIENT_C, seed.p, Uuid::new_v4(), 5, 0, TargetState::absent())).is_err());
    let repository_rows = DraftContextRepository::new(&ws.db.get().unwrap()).list_for_draft(CLIENT_C, seed.p, segment).unwrap();
    assert_eq!(repository_rows.len(), 1);
    assert_eq!(repository_rows[0].key, key(CLIENT_C, seed.p, segment, 4));
}

// ---------------------------------------------------------------------------
// The acknowledgement handoff
// ---------------------------------------------------------------------------

#[test]
fn draft_acknowledgement_captures_the_pending_and_surviving_generations_in_its_transaction() {
    let ws = workspace();
    let seed = seed_project(&ws);
    let segment = seed.segments[0];
    let (o7, o7_json) = pending_request_json(CLIENT_C, segment, 7, 0, "seven");
    {
        let conn = ws.db.get().unwrap();
        // Generation 8 typed after O7 was staged: the receipt rebases 8.
        insert_draft(&conn, CLIENT_C, seed.p, segment, 0, 8, ("eight", 1), Some((o7, 7, o7_json.as_str())));
        // The terminal operation the receipt belongs to, as the edit service
        // records it; its request names the draft key, which keeps context 7
        // referenced by retained history after the acknowledgement.
        conn.execute(
            "INSERT INTO operations (id, kind, actor_id, request_schema, request_sha256, request_json, outcome_json, created_at, committed_at) VALUES (?, 'edit_segment', 'desktop:local', 1, ?, ?, '{\"applied\":true}', ?, ?)",
            rusqlite::params![o7.to_string(), sha256_hex(o7_json.as_bytes()), o7_json, now(), now()],
        )
        .unwrap();
    }
    let mut conn = ws.db.get().unwrap();
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).unwrap();
    OperationRepository::new(&tx)
        .acknowledge_draft_v1(CLIENT_C, segment, OperationId(o7), 7, &o7_json, RevisionToken(1), "seven")
        .unwrap();
    // Both contexts exist inside the transaction, before commit.
    let inside: i64 = tx.query_row("SELECT COUNT(*) FROM draft_source_contexts WHERE client_id=?", [CLIENT_C], |r| r.get(0)).unwrap();
    assert_eq!(inside, 2);
    tx.commit().unwrap();
    drop(conn);
    let conn = ws.db.get().unwrap();
    let rows = context_rows(&conn, seed.p);
    let row7 = rows.iter().find(|r| r["generation"] == "i:7").unwrap();
    assert_eq!((row7["latest_target"].as_str(), row7["latest_target_present"].as_str(), row7["base_revision"].as_str()), ("t:seven", "i:1", "i:0"));
    let row8 = rows.iter().find(|r| r["generation"] == "i:8").unwrap();
    assert_eq!((row8["latest_target"].as_str(), row8["latest_target_present"].as_str(), row8["base_revision"].as_str()), ("t:eight", "i:1", "i:1"));
    for row in [row7, row8] {
        let binding: serde_json::Value = serde_json::from_str(&row["binding"][2..]).unwrap();
        assert_eq!(binding["kind"], "plain");
        assert_eq!(binding["source"]["owner_row_id"], seed.file.to_string());
        assert_eq!(row["file_id"], format!("t:{}", seed.file));
    }
    let (generation, base, pending): (i64, i64, Option<String>) = conn
        .query_row("SELECT generation, base_revision, pending_operation_id FROM edit_drafts WHERE client_id=? AND segment_id=?", rusqlite::params![CLIENT_C, segment.to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    assert_eq!((generation, base, pending), (8, 1, None), "existing acknowledgement semantics unchanged");
    drop(conn);
    // The live draft now backs up (was: refused).
    let archive = backup_path(&ws, "acked.housecat");
    backup_project_v3(&ws.db, &ws.store, seed.p, &archive).unwrap();
    assert_eq!(archive_contexts(&archive).len(), 2);
    // Acknowledging the same generation again is an exact replay: no new
    // context, no error.
    let (o8, o8_json) = pending_request_json(CLIENT_C, segment, 8, 1, "eight");
    let conn = ws.db.get().unwrap();
    conn.execute(
        "UPDATE edit_drafts SET pending_operation_id=?, pending_generation=8, pending_request_json=?, state='pending' WHERE client_id=? AND segment_id=?",
        rusqlite::params![o8.to_string(), o8_json, CLIENT_C, segment.to_string()],
    )
    .unwrap();
    OperationRepository::new(&conn)
        .acknowledge_draft_v1(CLIENT_C, segment, OperationId(o8), 8, &o8_json, RevisionToken(2), "eight")
        .unwrap();
    assert_eq!(context_rows(&conn, seed.p).len(), 2);
    assert_eq!(conn.query_row::<i64, _, _>("SELECT COUNT(*) FROM edit_drafts", [], |r| r.get(0)).unwrap(), 0, "applied draft deleted as before");
}

#[test]
fn draft_acknowledgement_on_an_unadopted_file_keeps_its_existing_semantics_and_writes_no_context() {
    let ws = workspace();
    let conn = ws.db.get().unwrap();
    let project = crate::db::archive_store::archive_store_tests::insert_project(&conn);
    let file = Uuid::new_v4();
    conn.execute(
        "INSERT INTO project_files (id, project_id, filename, format, relative_path) VALUES (?, ?, 'plain.txt', 'txt', 'plain.txt')",
        rusqlite::params![file.to_string(), project.to_string()],
    )
    .unwrap();
    let segment = insert_segment(&conn, project, file, 0);
    let (o1, o1_json) = pending_request_json(CLIENT_C, segment, 1, 0, "one");
    insert_draft(&conn, CLIENT_C, project, segment, 0, 1, ("one", 1), Some((o1, 1, o1_json.as_str())));
    OperationRepository::new(&conn)
        .acknowledge_draft_v1(CLIENT_C, segment, OperationId(o1), 1, &o1_json, RevisionToken(1), "one")
        .unwrap();
    assert_eq!(conn.query_row::<i64, _, _>("SELECT COUNT(*) FROM edit_drafts", [], |r| r.get(0)).unwrap(), 0);
    assert_eq!(dump(&conn, "draft_source_contexts").len(), 0, "no implicit legacy_unbound");
}

// ---------------------------------------------------------------------------
// Pending request witnesses and mixed bindings
// ---------------------------------------------------------------------------

#[test]
fn a_pending_generation_context_is_checked_against_the_decoded_pending_request() {
    let ws = workspace();
    let seed = seed_project(&ws);
    let segment = seed.segments[2];
    let (o5, o5_json) = pending_request_json(CLIENT_C, segment, 5, 1, "five");
    {
        let conn = ws.db.get().unwrap();
        insert_draft(&conn, CLIENT_C, seed.p, segment, 1, 6, ("six", 1), Some((o5, 5, o5_json.as_str())));
    }
    captured(&ws, &request(CLIENT_C, seed.p, segment, 5, 1, TargetState::present("five".into())));
    captured(&ws, &request(CLIENT_C, seed.p, segment, 6, 1, TargetState::present("six".into())));
    backup_project_v3(&ws.db, &ws.store, seed.p, &backup_path(&ws, "ok.housecat")).unwrap();
    // The pending request's target witness disagrees with context 5.
    let conn = ws.db.get().unwrap();
    let (_, other_json) = pending_request_json(CLIENT_C, segment, 5, 1, "not five");
    conn.execute("UPDATE edit_drafts SET pending_request_json=? WHERE client_id=?", rusqlite::params![other_json, CLIENT_C]).unwrap();
    drop(conn);
    let error = err_string(backup_project_v3(&ws.db, &ws.store, seed.p, &backup_path(&ws, "witness.housecat")));
    assert!(error.contains("archive_draft_context_unavailable") && error.contains("generation=5"), "{error}");
    // A pending generation with no context of its own is missing, never
    // satisfied by the latest generation's context.
    let conn = ws.db.get().unwrap();
    conn.execute("UPDATE edit_drafts SET pending_request_json=? WHERE client_id=?", rusqlite::params![o5_json, CLIENT_C]).unwrap();
    conn.execute("DELETE FROM draft_source_contexts WHERE generation=5", []).unwrap();
    drop(conn);
    let error = err_string(backup_project_v3(&ws.db, &ws.store, seed.p, &backup_path(&ws, "missing-pending.housecat")));
    assert!(error.contains("generation=5"), "{error}");
}

#[test]
fn a_plain_binding_retains_its_historical_source_generation_after_replacement() {
    let ws = workspace();
    let seed = seed_project(&ws);
    let producers = AssetProducers::new(&ws.db, &ws.store);
    let conn = ws.db.get().unwrap();
    let file = Uuid::new_v4();
    conn.execute(
        "INSERT INTO project_files (id, project_id, filename, format, relative_path, imported_at, modified_at) VALUES (?, ?, 'g.txt', 'txt', 'g.txt', ?, ?)",
        rusqlite::params![file.to_string(), seed.p.to_string(), now(), now()],
    )
    .unwrap();
    let segment = insert_segment(&conn, seed.p, file, 30);
    drop(conn);
    let g1 = producers.adopt(OwnerRef { table: OwnerTable::ProjectFiles, id: file }, Some(b"generation one")).unwrap().version.unwrap();
    let row7 = captured(&ws, &request(CLIENT_C, seed.p, segment, 7, 0, TargetState::absent()));
    assert!(matches!(&row7.binding, DraftBinding::Plain { source } if source.generation == g1.generation));
    let g2 = producers.replace(OwnerRef { table: OwnerTable::ProjectFiles, id: file }, b"generation two").unwrap().version.unwrap();
    let conn = ws.db.get().unwrap();
    // Generation 7 stays referenced as the pending generation of the draft.
    let (o7, o7_json) = pending_request_json(CLIENT_C, segment, 7, 0, "");
    insert_draft(&conn, CLIENT_C, seed.p, segment, 0, 8, ("", 0), Some((o7, 7, o7_json.as_str())));
    drop(conn);
    let row8 = captured(&ws, &request(CLIENT_C, seed.p, segment, 8, 0, TargetState::absent()));
    assert!(matches!(&row8.binding, DraftBinding::Plain { source } if source.generation == g2.generation));
    let archive = backup_path(&ws, "plain.housecat");
    backup_project_v3(&ws.db, &ws.store, seed.p, &archive).unwrap();
    let members = archive_members(&archive);
    for generation in [g1.generation, g2.generation] {
        assert!(members.contains(&format!("assets/project-files/{file}/{generation}/source")), "{generation}");
    }
    let read = read_archive(&archive, &ARCHIVE_LIMITS).unwrap();
    let asset = read.manifest.assets.iter().find(|a| a.generation == g1.generation).unwrap();
    assert_eq!(asset.role, AssetRole::Historical);
    assert_eq!(asset.sha256, sha256_hex(b"generation one"));
    // Restore keeps both generations and the exact contexts.
    let destination = workspace();
    let root = destination.dir.path().join("restored").join("P");
    restore_project_v3(&destination.db, &destination.store, &archive, &root).unwrap();
    let conn = destination.db.get().unwrap();
    let generations: Vec<String> = conn
        .prepare("SELECT generation FROM asset_versions WHERE owner_table='project_files' AND owner_row_id=? ORDER BY role")
        .unwrap()
        .query_map([file.to_string()], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(generations.len(), 2);
    assert_eq!(context_rows(&conn, seed.p).len(), 2);
}

#[test]
fn a_preserved_binding_is_registered_from_the_current_epoch_with_the_before_phase_and_one_segment() {
    let ws = workspace();
    let seed = seed_project(&ws);
    let conn = ws.db.get().unwrap();
    let segment = insert_segment(&conn, seed.p, seed.docx_file, 40);
    drop(conn);
    let row = captured(&ws, &request(CLIENT_C, seed.p, segment, 1, 0, TargetState::absent()));
    let DraftBinding::Preserved { reference } = &row.binding else { panic!("{:?}", row.binding) };
    assert_eq!(reference.project_id, seed.p);
    assert_eq!(reference.file_id, seed.docx_file);
    assert_eq!(reference.document_epoch, DocumentEpoch::Uuid(seed.e2));
    assert_eq!(reference.original_generation, seed.e2);
    assert_eq!(reference.original_sha256, sha256_hex(SOURCE_GRAPH_DOCX));
    assert_eq!(reference.phase, crate::db::archive_store::Phase::Before);
    assert_eq!(reference.segment_ids, vec![segment]);
    // A freshly registered E3 replacing E2 does not rebind the old context.
    let e3 = Uuid::new_v4();
    let conn = ws.db.get().unwrap();
    conn.execute("UPDATE preserved_documents SET role='historical' WHERE document_epoch_value=?", [seed.e2.to_string()]).unwrap();
    drop(conn);
    AssetProducers::new(&ws.db, &ws.store)
        .register_preserved_original(
            PreservedOriginalRequest {
                project_id: seed.p,
                file_id: seed.docx_file,
                role: AssetRole::Current,
                format_profile: "docx_preserved_v1".into(),
                document_epoch: DocumentEpoch::Uuid(e3),
                original_generation: e3,
                original_bytes: SOURCE_GRAPH_DOCX.to_vec(),
                source_binding_manifest: oracle_manifest(e3),
            },
            &DocxRetainedManifestVerifier,
        )
        .unwrap();
    let again = DraftContextRepository::new(&ws.db.get().unwrap()).find(&key(CLIENT_C, seed.p, segment, 1)).unwrap().unwrap();
    assert_eq!(again.binding, row.binding, "never rebound silently");
}
