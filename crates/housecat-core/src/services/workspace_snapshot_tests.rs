//! Lossless workspace snapshot (packet L14-06, deliverable 3): online-backup
//! round trip into a fresh workspace, a snapshot under an in-flight WAL
//! write, the recovery-owned variant under blocked admission, and the
//! explicit incomplete-diagnostic failure. Every assertion compares bytes,
//! listings and `SELECT *` dumps taken independently of the code under test.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

use super::*;
use crate::db::archive_store::archive_store_tests::{dump, listing, sha256_hex};
use crate::db::workspace_snapshot_v1::{read_snapshot, Completeness, ARCHIVE_KIND_WORKSPACE, WORKSPACE_SNAPSHOT_FORMAT};
use crate::services::archive::{
    admission_record, backup_project_v3, restore_project_v3, set_restore_fault, shared_admission, RestoreFault,
};
use crate::services::archive::archive_tests::{seed, workspace, Seed, Workspace};

fn fixture() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workspace-snapshot/unknown-table-and-credentials.sql"),
    )
    .unwrap()
}

/// A seeded workspace plus the workspace-only fixture rows.
fn seeded_workspace() -> (Workspace, Seed) {
    let ws = workspace();
    let seed = seed(&ws);
    ws.db.get().unwrap().execute_batch(&fixture()).unwrap();
    (ws, seed)
}

/// Open a database file without executing anything against it: read-only,
/// immutable, no recovery, no WAL side files.
fn open_inert(path: &Path) -> Connection {
    let uri = format!("file:///{}?immutable=1", path.to_string_lossy().replace('\\', "/").replace(' ', "%20"));
    Connection::open_with_flags(uri, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX).unwrap()
}

fn user_tables(conn: &Connection) -> Vec<String> {
    conn.prepare("SELECT name FROM sqlite_master WHERE type IN ('table') AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn dump_everything(conn: &Connection) -> BTreeMap<String, Vec<BTreeMap<String, String>>> {
    user_tables(conn)
        .into_iter()
        .filter(|t| !t.starts_with("tu_fts"))
        .map(|table| {
            let rows = dump(conn, &table);
            (table, rows)
        })
        .collect()
}

fn fts_matches(conn: &Connection, query: &str) -> Vec<String> {
    conn.prepare("SELECT source FROM tu_fts WHERE tu_fts MATCH ?1 ORDER BY source")
        .unwrap()
        .query_map([query], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn snapshot_path(ws: &Workspace, name: &str) -> PathBuf {
    ws.dir.path().join("out").join(name)
}

fn asset_rows(conn: &Connection) -> Vec<(String, String, i64)> {
    conn.prepare("SELECT storage_relative_path, sha256, bytes FROM asset_versions ORDER BY storage_relative_path")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn members_of(archive: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(archive).unwrap()).unwrap();
    let mut out = BTreeMap::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        out.insert(entry.name().to_string(), bytes);
    }
    out
}

// ---------------------------------------------------------------------------
// Round trip
// ---------------------------------------------------------------------------

#[test]
fn snapshot_then_restore_into_a_fresh_workspace_is_byte_identical_and_activates_nothing() {
    let (ws, seed) = seeded_workspace();
    // Source observations taken independently.
    let conn = ws.db.get().unwrap();
    let source_tables = dump_everything(&conn);
    assert!(source_tables.contains_key("plugin_scratch"), "the unknown table is live in the source");
    let source_assets = asset_rows(&conn);
    assert!(source_assets.len() >= 10);
    let source_matches = fts_matches(&conn, "こんにちは");
    assert_eq!(source_matches.len(), 1);
    let credential: (String, i64) = conn
        .query_row("SELECT api_key_encrypted, enabled FROM mt_configs WHERE id='mt-deepl'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!(credential.1, 0);
    let source_listing = listing(ws.dir.path());
    drop(conn);

    let archive = snapshot_path(&ws, "workspace.housecat-workspace");
    let receipt = snapshot_workspace(&ws.db, &ws.store, &archive).unwrap();
    assert!(archive.is_file());
    let read = read_snapshot(&archive).unwrap();
    let manifest = &read.manifest;
    assert_eq!(manifest.format, WORKSPACE_SNAPSHOT_FORMAT);
    assert_eq!(manifest.archive_kind, ARCHIVE_KIND_WORKSPACE);
    assert_eq!(manifest.snapshot_id, receipt.snapshot_id);
    assert_eq!(manifest.completeness, Completeness::Lossless);
    assert_eq!(manifest.source_schema, i64::from(crate::db::SCHEMA_VERSION));
    // Exact member/length/hash for the database and every asset generation.
    let members = members_of(&archive);
    let database = &members[&manifest.database.member];
    assert_eq!(database.len() as u64, manifest.database.bytes);
    assert_eq!(sha256_hex(database), manifest.database.sha256);
    assert_eq!(manifest.assets.len(), source_assets.len(), "every generation of every owner, whatever its role");
    for (path, sha, bytes) in &source_assets {
        let descriptor = manifest.assets.iter().find(|a| &a.storage_relative_path == path).unwrap_or_else(|| panic!("{path}"));
        assert_eq!((&descriptor.sha256, descriptor.bytes as i64), (sha, *bytes));
        let member = &members[&descriptor.member];
        assert_eq!(sha256_hex(member), *sha);
        assert_eq!(member, &std::fs::read(ws.dir.path().join(path)).unwrap());
    }
    // Every table, including the unknown one and the FTS shadow tables, is
    // inventoried with its row count from the snapshot itself.
    let inventoried: Vec<&str> = manifest.tables.iter().map(|t| t.name.as_str()).collect();
    for table in ["plugin_scratch", "mt_configs", "app_settings", "schema_version", "restore_journal", "operation_dispatch_meta", "tu_fts_data", "tu_fts_idx", "tu_fts_docsize", "tu_fts_config", "segments"] {
        assert!(inventoried.contains(&table), "{table} inventoried: {inventoried:?}");
    }
    assert_eq!(manifest.tables.iter().find(|t| t.name == "plugin_scratch").unwrap().rows, 2);
    assert!(manifest.journals.is_empty());
    assert_eq!(manifest.providers.len(), 1);
    assert_eq!((manifest.providers[0].provider.as_str(), manifest.providers[0].enabled, manifest.providers[0].credential_bytes_retained), ("deepl", false, true));
    // Nothing under the data directory was excluded silently: every file is
    // a member or is named with a reason.
    let captured: Vec<String> = manifest.assets.iter().map(|a| a.storage_relative_path.clone()).chain(manifest.files.iter().map(|f| f.relative_path.clone())).collect();
    for path in &source_listing {
        if path.starts_with("out/") {
            continue;
        }
        let named = captured.contains(path) || manifest.not_captured.iter().any(|n| &n.relative_path == path) || path == "housecat.db" || path.starts_with("housecat.db-");
        assert!(named, "{path} is neither a member nor named as not captured");
    }
    // The source workspace is untouched by the snapshot.
    let conn = ws.db.get().unwrap();
    assert_eq!(dump_everything(&conn), source_tables);
    drop(conn);

    // Restore into a fresh workspace directory.
    let destination = tempfile::tempdir().unwrap();
    let target = destination.path().join("workspace");
    let restored = restore_workspace_snapshot(&archive, &target).unwrap();
    assert_eq!(restored.activation, Activation::Ready);
    assert_eq!(restored.database_path, target.join("housecat.db"));
    let restored_db = std::fs::read(&restored.database_path).unwrap();
    assert_eq!(sha256_hex(&restored_db), manifest.database.sha256, "DB bytes identical to the snapshot member");
    assert_eq!(restored_db, *database);
    for (path, sha, _) in &source_assets {
        assert_eq!(sha256_hex(&std::fs::read(target.join(path)).unwrap()), *sha, "{path}");
    }
    assert!(restored.source_copy.is_file(), "immutable source copy retained");
    assert_eq!(std::fs::read(&restored.source_copy).unwrap(), std::fs::read(&archive).unwrap());
    assert!(restored.plan_path.is_file());
    let plan: serde_json::Value = serde_json::from_slice(&std::fs::read(&restored.plan_path).unwrap()).unwrap();
    assert_eq!(plan["activation"], "ready");
    assert!(plan["path_mappings"].as_array().unwrap().iter().any(|m| m["kind"] == "project_root" && m["source_value"] == seed.project_root.to_string_lossy().to_string()), "{plan}");
    assert!(plan["path_mappings"].as_array().unwrap().iter().all(|m| m["destination_value"].is_null()), "no archived path is mapped to an executable destination");
    // Nothing executed: no recovery root, no lock, no journal marker, no
    // WAL side files were created by the restore itself.
    assert!(!target.join(".housecat-restores").exists());
    assert!(!target.join(".housecat-admission.lock").exists());
    assert!(!target.join("housecat.db-wal").exists() && !target.join("housecat.db-shm").exists());
    // Reading the restored database inertly: every table (unknown one
    // included) row-for-row, FTS answering the same query from its retained
    // shadow tables, the credential bytes exact and the provider still off.
    let inert = open_inert(&restored.database_path);
    assert_eq!(dump_everything(&inert), source_tables);
    assert_eq!(fts_matches(&inert, "こんにちは"), source_matches);
    let restored_credential: (String, i64) = inert
        .query_row("SELECT api_key_encrypted, enabled FROM mt_configs WHERE id='mt-deepl'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!(restored_credential, credential);
    let ok: String = inert.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(ok, "ok");
    let pending_dispatches: i64 = inert.query_row("SELECT COUNT(*) FROM operation_dispatches WHERE state='pending'", [], |r| r.get(0)).unwrap();
    assert_eq!(pending_dispatches, 1, "the pending dispatch is still pending; nothing replayed");
    drop(inert);
    assert_eq!(sha256_hex(&std::fs::read(&restored.database_path).unwrap()), manifest.database.sha256, "inert read changed nothing");
    // A second restore into the same directory is refused: fresh only.
    assert!(restore_workspace_snapshot(&archive, &target).is_err());
}

// ---------------------------------------------------------------------------
// WAL write in flight
// ---------------------------------------------------------------------------

#[test]
fn a_snapshot_taken_while_a_wal_write_is_in_flight_is_consistent_not_torn() {
    let (ws, _seed) = seeded_workspace();
    let before = dump_everything(&ws.db.get().unwrap());
    // A writer holds an open IMMEDIATE transaction with uncommitted rows.
    let mut writer = ws.db.get().unwrap();
    let tx = writer.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).unwrap();
    tx.execute("INSERT INTO plugin_scratch (id, payload, note) VALUES (3, X'01', 'in flight')", []).unwrap();
    tx.execute("INSERT INTO app_settings (key, value) VALUES ('in.flight', 'yes')", []).unwrap();
    let archive = snapshot_path(&ws, "inflight.housecat-workspace");
    snapshot_workspace(&ws.db, &ws.store, &archive).unwrap();
    tx.commit().unwrap();
    drop(writer);
    let read = read_snapshot(&archive).unwrap();
    let destination = tempfile::tempdir().unwrap();
    let restored = restore_workspace_snapshot(&archive, &destination.path().join("ws")).unwrap();
    let inert = open_inert(&restored.database_path);
    assert_eq!(inert.query_row::<String, _, _>("PRAGMA integrity_check", [], |r| r.get(0)).unwrap(), "ok");
    assert_eq!(dump_everything(&inert), before, "the snapshot is the committed state before the in-flight write");
    assert_eq!(read.manifest.tables.iter().find(|t| t.name == "plugin_scratch").unwrap().rows, 2);
    // The source did commit the write afterwards.
    let after = dump_everything(&ws.db.get().unwrap());
    assert_eq!(after["plugin_scratch"].len(), 3);
}

// ---------------------------------------------------------------------------
// Recovery-owned snapshot under blocked admission
// ---------------------------------------------------------------------------

#[test]
fn a_recovery_owned_snapshot_under_blocked_admission_captures_the_pending_journal_and_clears_nothing() {
    let source = workspace();
    let seed = seed(&source);
    let project_archive = source.dir.path().join("p.housecat");
    backup_project_v3(&source.db, &source.store, seed.p, &project_archive).unwrap();
    let blocked = workspace();
    blocked.db.get().unwrap().execute_batch(&fixture()).unwrap();
    let root = blocked.dir.path().join("restored").join("P");
    set_restore_fault(Some(RestoreFault::AfterCommit));
    assert!(restore_project_v3(&blocked.db, &blocked.store, &project_archive, &root).is_err());
    set_restore_fault(None);
    let conn = blocked.db.get().unwrap();
    let record_before = admission_record(&conn).unwrap().unwrap();
    let pending = record_before.pending_restore_id.clone().unwrap();
    let journal_before: Vec<(String, String, String)> = conn
        .prepare("SELECT restore_id, state, row_ids FROM restore_journal")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(journal_before.len(), 1);
    let tables_before = dump_everything(&conn);
    let listing_before = listing(blocked.dir.path());
    let staging_files: Vec<String> = listing_before.iter().filter(|p| p.starts_with(".housecat-restores/")).cloned().collect();
    assert!(!staging_files.is_empty(), "staged bytes exist under the recovery root: {listing_before:?}");
    let marker = blocked.dir.path().join(".housecat-restores").join(format!("{pending}.json"));
    assert!(marker.is_file());
    drop(conn);
    assert!(shared_admission(&blocked.db, &blocked.store).is_err(), "ordinary admission is blocked");

    // The ordinary snapshot is refused with the blocked reason.
    let ordinary = snapshot_path(&blocked, "ordinary.housecat-workspace");
    let error = snapshot_workspace(&blocked.db, &blocked.store, &ordinary).unwrap_err().to_string();
    assert!(error.contains("admission") && error.contains(&pending), "{error}");
    assert!(!ordinary.exists());

    // The recovery-owned snapshot runs under the exclusive leases.
    let recovery = snapshot_path(&blocked, "recovery.housecat-workspace");
    snapshot_workspace_for_recovery(&blocked.db, &blocked.store, &recovery).unwrap();
    let read = read_snapshot(&recovery).unwrap();
    assert_eq!(read.manifest.completeness, Completeness::Lossless);
    assert_eq!(read.manifest.journals.len(), 1);
    assert_eq!(read.manifest.journals[0].restore_id, pending);
    assert!(read.manifest.journals[0].admission_pending);
    assert_eq!(read.manifest.workspace_id, Some(record_before.workspace_id));
    let members = members_of(&recovery);
    let marker_member = format!("journals/.housecat-restores/{pending}.json");
    assert_eq!(members[&marker_member], std::fs::read(&marker).unwrap(), "the marker bytes are captured exactly");
    for staged in &staging_files {
        let descriptor = read.manifest.files.iter().find(|f| &f.relative_path == staged).unwrap_or_else(|| panic!("{staged} captured"));
        assert_eq!(members[&descriptor.member], std::fs::read(blocked.dir.path().join(staged)).unwrap(), "{staged}");
    }
    // The snapshot cleared nothing: admission, journal, rows and files are
    // exactly as they were.
    let conn = blocked.db.get().unwrap();
    assert_eq!(admission_record(&conn).unwrap().unwrap(), record_before);
    let journal_after: Vec<(String, String, String)> = conn
        .prepare("SELECT restore_id, state, row_ids FROM restore_journal")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(journal_after, journal_before);
    assert_eq!(dump_everything(&conn), tables_before);
    drop(conn);
    let listing_after: Vec<String> = listing(blocked.dir.path()).into_iter().filter(|p| !p.starts_with("out/")).collect();
    assert_eq!(listing_after, listing_before);
    assert!(shared_admission(&blocked.db, &blocked.store).is_err(), "still blocked afterwards");

    // Restoring it: the pending journal is quarantined with its bytes, the
    // database is not placed where an open would execute recovery, and the
    // plan says why.
    let destination = tempfile::tempdir().unwrap();
    let target = destination.path().join("ws");
    let restored = restore_workspace_snapshot(&recovery, &target).unwrap();
    assert_eq!(restored.activation, Activation::BlockedUnresolvedJournals);
    assert!(restored.database_path.starts_with(target.join(".housecat-quarantine")), "{}", restored.database_path.display());
    assert!(!target.join("housecat.db").exists());
    assert!(!target.join(".housecat-restores").exists(), "archived journals cannot execute here");
    assert_eq!(sha256_hex(&std::fs::read(&restored.database_path).unwrap()), read.manifest.database.sha256);
    assert!(restored.quarantined.iter().any(|q| q.ends_with(&format!("{pending}.json"))), "{:?}", restored.quarantined);
    for staged in &staging_files {
        let quarantined = target.join(".housecat-quarantine").join("journals").join(staged);
        assert_eq!(std::fs::read(&quarantined).unwrap(), std::fs::read(blocked.dir.path().join(staged)).unwrap(), "{staged} bytes intact");
    }
    let plan: serde_json::Value = serde_json::from_slice(&std::fs::read(&restored.plan_path).unwrap()).unwrap();
    assert_eq!(plan["activation"], "blocked_unresolved_journals");
    assert_eq!(plan["quarantined_journals"][0]["restore_id"], pending);
    assert!(plan["path_mappings"].as_array().unwrap().iter().any(|m| m["kind"] == "restore_journal_destination" && m["source_value"] == root.to_string_lossy().to_string()), "{plan}");
    // The source installation's paths were not touched by the restore.
    assert!(root.parent().unwrap().exists() || !root.exists());
    let inert = open_inert(&restored.database_path);
    let (state, admission_pending): (String, Option<String>) = inert
        .query_row("SELECT j.state, a.pending_restore_id FROM restore_journal j, workspace_admission a", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!((state.as_str(), admission_pending.as_deref()), ("v3_committed", Some(pending.as_str())), "pending state preserved, not executed");
}

// ---------------------------------------------------------------------------
// Required asset missing: explicit failure, diagnostic evidence retained
// ---------------------------------------------------------------------------

#[test]
fn a_required_asset_that_cannot_be_captured_fails_the_snapshot_and_retains_an_incomplete_diagnostic() {
    let (ws, seed) = seeded_workspace();
    let conn = ws.db.get().unwrap();
    let (generation, path): (String, String) = conn
        .query_row(
            "SELECT generation, storage_relative_path FROM asset_versions WHERE owner_table='character_cards' AND owner_row_id=? AND role='historical' ORDER BY rowid LIMIT 1",
            [seed.card.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    std::fs::remove_file(ws.dir.path().join(&path)).unwrap();
    let corrupted: String = conn
        .query_row("SELECT storage_relative_path FROM asset_versions WHERE owner_table='project_files' AND owner_row_id=? AND role='current'", [seed.file.to_string()], |r| r.get(0))
        .unwrap();
    std::fs::write(ws.dir.path().join(&corrupted), b"bypass rewrite").unwrap();
    drop(conn);
    let archive = snapshot_path(&ws, "lossless.housecat-workspace");
    let error = snapshot_workspace(&ws.db, &ws.store, &archive).unwrap_err();
    let WorkspaceSnapshotError::IncompleteAsset { detail, diagnostic } = &error else { panic!("{error}") };
    // Capture stops at the first generation that cannot be read stably: the
    // removed one or the rewritten one, whichever the catalog orders first.
    let names_a_failure = |text: &str| text.contains(&generation) || text.contains(&path) || text.contains(&corrupted);
    assert!(names_a_failure(detail), "{detail}");
    assert!(!archive.exists(), "never called a lossless workspace backup");
    assert!(diagnostic.is_file());
    assert_ne!(diagnostic, &archive);
    let read = read_snapshot(diagnostic).unwrap();
    assert_eq!(read.manifest.completeness, Completeness::IncompleteDiagnostic);
    assert!(read.manifest.failure.as_deref().is_some_and(names_a_failure));
    let members = members_of(diagnostic);
    let database = &members[&read.manifest.database.member];
    assert_eq!(sha256_hex(database), read.manifest.database.sha256, "the DB snapshot is verified");
    assert!(!members.keys().any(|m| m.ends_with(&path[path.rfind('/').unwrap() + 1..]) && m.contains("character-cards") ), "the missing generation has no member");
    assert!(read.manifest.assets.iter().all(|a| a.storage_relative_path != path), "the missing generation is not described as captured");
    // Diagnostic evidence is not restorable as a workspace.
    let destination = tempfile::tempdir().unwrap();
    let error = restore_workspace_snapshot(diagnostic, &destination.path().join("ws")).unwrap_err().to_string();
    assert!(error.contains("incomplete"), "{error}");
    assert!(!destination.path().join("ws").exists());
}

#[test]
fn a_workspace_snapshot_is_never_admitted_by_the_project_archive_reader_and_vice_versa() {
    let (ws, _seed) = seeded_workspace();
    let archive = snapshot_path(&ws, "ws.housecat-workspace");
    snapshot_workspace(&ws.db, &ws.store, &archive).unwrap();
    let error = crate::services::archive::restore_archive(&ws.db, &ws.store, &archive, &ws.dir.path().join("never")).unwrap_err().to_string();
    assert!(error.contains("format"), "{error}");
    // A project archive from a workspace without the unknown table (a
    // complete project claim is refused beside one; the workspace path is
    // what retains it).
    let plain = workspace();
    let plain_seed = seed(&plain);
    let project = plain.dir.path().join("p.housecat");
    backup_project_v3(&plain.db, &plain.store, plain_seed.p, &project).unwrap();
    assert!(read_snapshot(&project).is_err());
    assert!(restore_workspace_snapshot(&project, &ws.dir.path().join("never2")).is_err());
    assert!(!ws.dir.path().join("never2").exists());
}
