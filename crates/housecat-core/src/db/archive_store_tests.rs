//! Invariant tests for the archive successor storage foundation (packet
//! L14-04), storage side: the four relations, the lease, event append with
//! witness validation, content addressing, and the DOCX retained-manifest
//! verifier. Every test compares `SELECT *` dumps and directory listings
//! taken before and after the operation under test.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, TransactionBehavior};
use sha2::{Digest, Sha256};
use tempfile::{tempdir, TempDir};
use uuid::Uuid;

use super::*;
use crate::db::schema::declared_schema;
use crate::db::Database;

pub(crate) const AVATAR_A: &[u8] =
    include_bytes!("../../../../tests/fixtures/archive-successor/avatar-a.png");
pub(crate) const AVATAR_B: &[u8] =
    include_bytes!("../../../../tests/fixtures/archive-successor/avatar-b.png");
pub(crate) const SOURCE_GRAPH_DOCX: &[u8] =
    include_bytes!("../../../../tests/fixtures/docx-source-graph/source-graph.docx");
pub(crate) const EXPECTED_SOURCE_GRAPH: &str =
    include_str!("../../../../tests/fixtures/docx-source-graph/expected-source-graph.json");
pub(crate) const SOURCE_GRAPH_SHA256: &str =
    "33802c8e168de279427fe1fe1c3f873d0de88855e3ab8424bee1b5530a6cf918";

pub(crate) const NEW_RELATIONS: [&str; 4] = [
    "preserved_documents",
    "asset_versions",
    "asset_owner_events",
    "operation_project_provenance",
];

// ---------------------------------------------------------------------------
// Shared fixtures (also used by services::assets tests)
// ---------------------------------------------------------------------------

pub(crate) struct Workspace {
    pub dir: TempDir,
    pub db: Database,
    pub store: AssetStore,
}

pub(crate) fn workspace() -> Workspace {
    let dir = tempdir().unwrap();
    let db = Database::new(dir.path().join("housecat.db")).unwrap();
    let store = AssetStore::new(dir.path());
    Workspace { dir, db, store }
}

pub(crate) fn insert_project(conn: &Connection) -> Uuid {
    let id = Uuid::new_v4();
    conn.execute(
        "INSERT INTO projects (id, name, source_lang, target_lang, path, settings)
         VALUES (?, ?, 'ja', 'en', '.', '{}')",
        rusqlite::params![id.to_string(), format!("project-{id}")],
    )
    .unwrap();
    id
}

pub(crate) fn insert_file(conn: &Connection, project_id: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    conn.execute(
        "INSERT INTO project_files (id, project_id, filename, format, relative_path)
         VALUES (?, ?, 'source.txt', 'txt', 'source.txt')",
        rusqlite::params![id.to_string(), project_id.to_string()],
    )
    .unwrap();
    id
}

pub(crate) fn insert_card(conn: &Connection, project_id: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    conn.execute(
        "INSERT INTO character_cards (id, project_id, name, data, avatar_path, revision)
         VALUES (?, ?, 'Card', '{\"name\":\"Card\"}', NULL, 1)",
        rusqlite::params![id.to_string(), project_id.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO character_card_revisions (card_id, revision, data) VALUES (?, 1, '{}')",
        [id.to_string()],
    )
    .unwrap();
    id
}

pub(crate) fn link_card(conn: &Connection, project_id: Uuid, card_id: Uuid) {
    conn.execute(
        "INSERT INTO project_character_cards (project_id, character_card_id) VALUES (?, ?)",
        rusqlite::params![project_id.to_string(), card_id.to_string()],
    )
    .unwrap();
}

/// `SELECT *` of one table, every value rendered exactly, in rowid order.
pub(crate) fn dump(conn: &Connection, table: &str) -> Vec<BTreeMap<String, String>> {
    let mut statement = conn
        .prepare(&format!("SELECT * FROM \"{table}\" ORDER BY rowid"))
        .unwrap();
    let names: Vec<String> = statement
        .column_names()
        .into_iter()
        .map(String::from)
        .collect();
    let rows = statement
        .query_map([], |row| {
            let mut out = BTreeMap::new();
            for (index, name) in names.iter().enumerate() {
                let value = match row.get_ref(index)? {
                    rusqlite::types::ValueRef::Null => "NULL".to_string(),
                    rusqlite::types::ValueRef::Integer(v) => format!("i:{v}"),
                    rusqlite::types::ValueRef::Real(v) => format!("r:{v}"),
                    rusqlite::types::ValueRef::Text(v) => {
                        format!("t:{}", String::from_utf8(v.to_vec()).unwrap())
                    }
                    rusqlite::types::ValueRef::Blob(v) => format!("b:{}", hex::encode(v)),
                };
                out.insert(name.clone(), value);
            }
            Ok(out)
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    rows
}

pub(crate) fn dump_all(conn: &Connection, tables: &[&str]) -> BTreeMap<String, Vec<BTreeMap<String, String>>> {
    tables
        .iter()
        .map(|table| (table.to_string(), dump(conn, table)))
        .collect()
}

/// Sorted relative paths of every regular file under `root`, except the
/// dot-named lease files, which are locks rather than content.
pub(crate) fn listing(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.')) {
                continue;
            } else {
                let relative = path.strip_prefix(root).unwrap();
                out.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))
        .unwrap()
}

// ---------------------------------------------------------------------------
// Convergence: fresh and historical databases carry the four relations
// ---------------------------------------------------------------------------

fn table_shape(conn: &Connection, table: &str) -> Vec<(String, String, i32, i32)> {
    conn.prepare(&format!("PRAGMA table_info(\"{table}\")"))
        .unwrap()
        .query_map([], |row| {
            Ok((row.get(1)?, row.get(2)?, row.get::<_, i32>(3)?, row.get::<_, i32>(5)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn index_definitions(conn: &Connection, table: &str) -> Vec<(String, String)> {
    conn.prepare(
        "SELECT name, sql FROM sqlite_master WHERE type = 'index' AND tbl_name = ?
         AND sql IS NOT NULL ORDER BY name",
    )
    .unwrap()
    .query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))
    .unwrap()
    .collect::<Result<_, _>>()
    .unwrap()
}

#[test]
fn fresh_and_v10_fixture_databases_converge_on_the_four_new_relations() {
    let fresh = Database::in_memory().unwrap();
    let fresh_conn = fresh.get().unwrap();

    let fixture_dir = tempdir().unwrap();
    let path = fixture_dir.path().join("v10.db");
    let sql = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/schema-convergence/v10.sql"
    ))
    .unwrap();
    {
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(&sql).unwrap();
        for table in NEW_RELATIONS {
            let exists: bool = raw
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?)",
                    [table],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(!exists, "{table} must not pre-exist in the v10 fixture");
        }
    }
    let converged = Database::new(path).unwrap();
    let converged_conn = converged.get().unwrap();
    for table in NEW_RELATIONS {
        let fresh_shape = table_shape(&fresh_conn, table);
        assert!(!fresh_shape.is_empty(), "{table} missing from a fresh database");
        assert_eq!(fresh_shape, table_shape(&converged_conn, table), "{table} shape");
        assert_eq!(
            index_definitions(&fresh_conn, table),
            index_definitions(&converged_conn, table),
            "{table} indexes"
        );
        assert_eq!(count(&converged_conn, table), 0, "{table} rows");
    }
    // The catalog carries no foreign key to `operations` (contract M1) and
    // none of the four relations cascades from a live owner.
    for table in NEW_RELATIONS {
        let fks: i64 = fresh_conn
            .query_row(
                &format!("SELECT COUNT(*) FROM pragma_foreign_key_list('{table}')"),
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(fks, 0, "{table} must not cascade from any live row");
    }
}

#[test]
fn schema_declares_exactly_the_contract_columns_for_the_new_relations() {
    let schema = declared_schema().unwrap();
    let columns = |table: &str| -> Vec<String> {
        schema
            .tables()
            .find(|(name, _, _)| *name == table)
            .map(|(_, columns, _)| columns.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_else(|| panic!("{table} not declared"))
    };
    assert_eq!(
        columns("preserved_documents"),
        [
            "record_id",
            "file_id",
            "project_id",
            "role",
            "format_profile",
            "document_epoch_kind",
            "document_epoch_value",
            "original_generation",
            "artifact_relative_path",
            "original_bytes",
            "original_sha256",
            "unit_manifest_sha256",
            "source_binding_manifest",
        ]
    );
    assert_eq!(
        columns("asset_versions"),
        [
            "owner_project_id",
            "owner_table",
            "owner_row_id",
            "kind",
            "generation",
            "role",
            "storage_relative_path",
            "bytes",
            "sha256",
        ]
    );
    assert_eq!(
        columns("asset_owner_events"),
        [
            "event_id",
            "project_id",
            "owner_table",
            "owner_row_id",
            "sequence",
            "previous_event_id",
            "action",
            "before_row",
            "after_row",
            "before_asset",
            "after_asset",
            "project_witness",
            "retained_draft_keys",
            "retention_references",
            "recorded_at",
            "evidence_origin",
            "evidence",
        ]
    );
    assert_eq!(
        columns("operation_project_provenance"),
        [
            "decision_id",
            "operation_id",
            "decision_sequence",
            "supersedes_decision_id",
            "classification",
            "kind",
            "request_schema",
            "actor_id",
            "request_sha256",
            "document_context",
            "evidence_origin",
            "evidence_references",
            "decided_by",
            "decided_at",
        ]
    );
}

// ---------------------------------------------------------------------------
// DDL constraints observed directly
// ---------------------------------------------------------------------------

fn preserved_insert(conn: &Connection, record: Uuid, file: Uuid, project: Uuid, role: &str, epoch: Uuid) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT INTO preserved_documents (record_id, file_id, project_id, role, format_profile,
            document_epoch_kind, document_epoch_value, original_generation, artifact_relative_path,
            original_bytes, original_sha256, unit_manifest_sha256, source_binding_manifest)
         VALUES (?, ?, ?, ?, 'docx_preserved_v1', 'uuid', ?, ?, ?, 1, ?, ?, '{}')",
        rusqlite::params![
            record.to_string(),
            file.to_string(),
            project.to_string(),
            role,
            epoch.to_string(),
            epoch.to_string(),
            format!(".housecat/preserved/docx/{file}/{epoch}.docx"),
            "0".repeat(64),
            "1".repeat(64),
        ],
    )
}

#[test]
fn a_second_current_epoch_for_a_file_is_rejected_by_the_partial_unique_index() {
    let db = Database::in_memory().unwrap();
    let conn = db.get().unwrap();
    let (file, project) = (Uuid::new_v4(), Uuid::new_v4());
    preserved_insert(&conn, Uuid::new_v4(), file, project, "current", Uuid::new_v4()).unwrap();
    let before = dump(&conn, "preserved_documents");
    let error = preserved_insert(&conn, Uuid::new_v4(), file, project, "current", Uuid::new_v4())
        .unwrap_err();
    assert!(error.to_string().contains("UNIQUE"), "{error}");
    assert_eq!(dump(&conn, "preserved_documents"), before);
    // A historical epoch beside the current one is allowed; the same epoch twice is not.
    let historical = Uuid::new_v4();
    preserved_insert(&conn, Uuid::new_v4(), file, project, "historical", historical).unwrap();
    let error = preserved_insert(&conn, Uuid::new_v4(), file, project, "historical", historical)
        .unwrap_err();
    assert!(error.to_string().contains("UNIQUE"), "{error}");
    assert_eq!(count(&conn, "preserved_documents"), 2);
}

#[test]
fn canonical_uuid_and_digest_checks_reject_malformed_identities() {
    let db = Database::in_memory().unwrap();
    let conn = db.get().unwrap();
    let nil = Uuid::nil();
    let error = preserved_insert(&conn, nil, Uuid::new_v4(), Uuid::new_v4(), "current", Uuid::new_v4())
        .unwrap_err();
    assert!(error.to_string().contains("CHECK"), "{error}");
    let upper = conn.execute(
        "INSERT INTO asset_versions VALUES (?, 'project_files', ?, 'project_file_source', ?, 'current', 'p', 0, ?)",
        rusqlite::params![
            Uuid::new_v4().to_string().to_uppercase(),
            Uuid::new_v4().to_string(),
            Uuid::new_v4().to_string(),
            "a".repeat(64)
        ],
    );
    assert!(upper.unwrap_err().to_string().contains("CHECK"));
    let short_digest = conn.execute(
        "INSERT INTO asset_versions VALUES (?, 'project_files', ?, 'project_file_source', ?, 'current', 'p', 0, 'abc')",
        rusqlite::params![
            Uuid::new_v4().to_string(),
            Uuid::new_v4().to_string(),
            Uuid::new_v4().to_string(),
        ],
    );
    assert!(short_digest.unwrap_err().to_string().contains("CHECK"));
    let wrong_kind_for_table = conn.execute(
        "INSERT INTO asset_versions VALUES (?, 'project_files', ?, 'character_card_avatar', ?, 'current', 'p', 0, ?)",
        rusqlite::params![
            Uuid::new_v4().to_string(),
            Uuid::new_v4().to_string(),
            Uuid::new_v4().to_string(),
            "a".repeat(64)
        ],
    );
    assert!(wrong_kind_for_table.unwrap_err().to_string().contains("CHECK"));
    assert_eq!(count(&conn, "asset_versions"), 0);
    assert_eq!(count(&conn, "preserved_documents"), 0);
}

#[test]
fn at_most_one_current_generation_per_logical_asset() {
    let db = Database::in_memory().unwrap();
    let conn = db.get().unwrap();
    let (project, owner) = (Uuid::new_v4(), Uuid::new_v4());
    let insert = |generation: Uuid, role: &str| {
        conn.execute(
            "INSERT INTO asset_versions VALUES (?, 'character_cards', ?, 'character_card_avatar', ?, ?, 'p', 0, ?)",
            rusqlite::params![project.to_string(), owner.to_string(), generation.to_string(), role, "a".repeat(64)],
        )
    };
    insert(Uuid::new_v4(), "current").unwrap();
    insert(Uuid::new_v4(), "historical").unwrap();
    let error = insert(Uuid::new_v4(), "current").unwrap_err();
    assert!(error.to_string().contains("UNIQUE"), "{error}");
    assert_eq!(count(&conn, "asset_versions"), 2);
}

// ---------------------------------------------------------------------------
// Content addressing and crash safety
// ---------------------------------------------------------------------------

#[test]
fn staged_bytes_are_content_addressed_under_the_owner_and_kind_and_verified_on_read() {
    let dir = tempdir().unwrap();
    let store = AssetStore::new(dir.path());
    let project = Uuid::new_v4();
    let before = listing(dir.path());
    assert!(before.is_empty());

    let staged = store
        .stage(project, AssetKind::CharacterCardAvatar, AVATAR_A)
        .unwrap();
    assert_eq!(staged.sha256, sha256_hex(AVATAR_A));
    assert_eq!(staged.bytes, AVATAR_A.len() as u64);
    assert_eq!(
        staged.relative_path,
        format!("assets/{project}/character_card_avatar/{}", staged.sha256)
    );
    assert_eq!(listing(dir.path()), vec![staged.relative_path.clone()]);
    assert_eq!(store.read_verified(&staged.relative_path, &staged.sha256, staged.bytes).unwrap(), AVATAR_A);

    // Same bytes again: identical path, no second file, no temp left behind.
    let again = store
        .stage(project, AssetKind::CharacterCardAvatar, AVATAR_A)
        .unwrap();
    assert_eq!(again, staged);
    assert_eq!(listing(dir.path()), vec![staged.relative_path.clone()]);

    // Tampering with the committed bytes is an integrity error on read, never
    // a silent replacement.
    let absolute = dir.path().join(&staged.relative_path);
    std::fs::write(&absolute, AVATAR_B).unwrap();
    let error = store
        .read_verified(&staged.relative_path, &staged.sha256, staged.bytes)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Integrity(_)), "{error}");
    assert_eq!(std::fs::read(&absolute).unwrap(), AVATAR_B, "read must not rewrite bytes");
    // Staging different bytes under a path already holding other bytes is refused.
    let error = store
        .stage(project, AssetKind::CharacterCardAvatar, AVATAR_A)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Integrity(_)), "{error}");
}

#[test]
fn a_crash_between_temp_write_and_rename_leaves_no_version_and_the_temp_is_swept_on_restart() {
    let workspace = workspace();
    let project = Uuid::new_v4();
    let conn = workspace.db.get().unwrap();
    let error = workspace
        .store
        .stage_with_fault(project, AssetKind::ProjectFileSource, b"crash me", StageFault::BeforeRename)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Io(_)), "{error}");
    let listed = listing(workspace.dir.path());
    let temps: Vec<_> = listed.iter().filter(|p| p.contains(".tmp-")).collect();
    assert_eq!(temps.len(), 1, "{listed:?}");
    assert!(
        !listed.iter().any(|p| p.ends_with(&sha256_hex(b"crash me"))),
        "no committed path may appear: {listed:?}"
    );
    assert_eq!(count(&conn, "asset_versions"), 0, "no orphan is visible as a version");

    // Restart: a fresh store over the same directory removes the temp.
    let restarted = AssetStore::new(workspace.dir.path());
    let removed = restarted.sweep_orphaned_temps().unwrap();
    assert_eq!(removed.len(), 1);
    let listed = listing(workspace.dir.path());
    assert!(!listed.iter().any(|p| p.contains(".tmp-")), "{listed:?}");
    // The committed namespace is untouched by the sweep.
    let staged = restarted
        .stage(project, AssetKind::ProjectFileSource, b"crash me")
        .unwrap();
    assert!(listing(workspace.dir.path()).contains(&staged.relative_path));
    assert!(restarted.sweep_orphaned_temps().unwrap().is_empty());
    assert!(listing(workspace.dir.path()).contains(&staged.relative_path));
}

// ---------------------------------------------------------------------------
// Lease
// ---------------------------------------------------------------------------

#[test]
fn the_lease_requires_an_open_transaction_and_excludes_a_second_holder() {
    let workspace = workspace();
    let project = Uuid::new_v4();
    let mut first = workspace.db.get().unwrap();
    let error = AssetCatalogLease::acquire(&first, &workspace.store, project).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");

    let tx = first
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    let held = AssetCatalogLease::acquire(&tx, &workspace.store, project).unwrap();
    assert_eq!(held.owner_project_id(), project);

    // A second holder on another connection, inside its own transaction,
    // fails explicitly rather than interleaving.
    let mut second = workspace.db.get().unwrap();
    let read_tx = second.transaction().unwrap();
    let error = AssetCatalogLease::acquire(&read_tx, &workspace.store, project).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::LeaseHeld { .. }), "{error}");
    // A different project's catalog is independent.
    AssetCatalogLease::acquire(&read_tx, &workspace.store, Uuid::new_v4()).unwrap();
    drop(read_tx);

    drop(held);
    tx.commit().unwrap();
    let mut third = workspace.db.get().unwrap();
    let tx = third.transaction().unwrap();
    AssetCatalogLease::acquire(&tx, &workspace.store, project).unwrap();
}

// ---------------------------------------------------------------------------
// Event append with witness validation
// ---------------------------------------------------------------------------

fn with_lease<T>(
    workspace: &Workspace,
    project: Uuid,
    f: impl FnOnce(&AssetCatalogLease<'_>) -> ArchiveStoreResult<T>,
) -> ArchiveStoreResult<T> {
    let mut conn = workspace.db.get().unwrap();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    let lease = AssetCatalogLease::acquire(&tx, &workspace.store, project)?;
    let result = f(&lease)?;
    drop(lease);
    tx.commit()?;
    Ok(result)
}

#[test]
fn a_forged_witness_is_rejected_with_zero_writes() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let q = insert_project(&conn);
    let p = insert_project(&conn);
    let card = insert_card(&conn, q);
    drop(conn);
    let tables = ["asset_owner_events", "asset_versions", "character_cards", "project_character_cards"];

    // Direct witness naming a project that is not the captured owner.
    let before = dump_all(&workspace.db.get().unwrap(), &tables);
    let error = with_lease(&workspace, p, |lease| {
        let events = AssetOwnerEventRepository::new(lease.connection());
        let captured = events.capture_owner_row(OwnerTable::CharacterCards, card)?;
        events.append(
            lease,
            NewOwnerEvent {
                project_id: p,
                owner_table: OwnerTable::CharacterCards,
                owner_row_id: card,
                action: EventAction::Adopt,
                before: None,
                after: Some(captured),
                before_asset: None,
                after_asset: None,
                witness: ProjectWitness::Direct { project_id: p },
                membership_before: None,
                retained_draft_keys: vec![],
                evidence_origin: EvidenceOrigin::Service,
                evidence: vec![],
            },
        )
    })
    .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::WitnessMismatch(_)), "{error}");
    assert_eq!(dump_all(&workspace.db.get().unwrap(), &tables), before);

    // Shared-card witness claiming membership that no link row supports.
    let error = with_lease(&workspace, p, |lease| {
        let events = AssetOwnerEventRepository::new(lease.connection());
        let captured = events.capture_owner_row(OwnerTable::CharacterCards, card)?;
        let membership = events.capture_membership(p, card)?;
        assert!(!membership.present());
        events.append(
            lease,
            NewOwnerEvent {
                project_id: p,
                owner_table: OwnerTable::CharacterCards,
                owner_row_id: card,
                action: EventAction::Adopt,
                before: None,
                after: Some(captured),
                before_asset: None,
                after_asset: None,
                witness: ProjectWitness::SharedCard {
                    project_id: p,
                    link: SharedCardLink { project_id: p, character_card_id: card },
                    before_present: true,
                    after_present: true,
                },
                membership_before: Some(membership),
                retained_draft_keys: vec![],
                evidence_origin: EvidenceOrigin::Service,
                evidence: vec![],
            },
        )
    })
    .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::WitnessMismatch(_)), "{error}");
    assert_eq!(dump_all(&workspace.db.get().unwrap(), &tables), before);

    // A captured after-row that no longer matches the live row.
    let error = with_lease(&workspace, q, |lease| {
        let events = AssetOwnerEventRepository::new(lease.connection());
        let stale = events.capture_owner_row(OwnerTable::CharacterCards, card)?;
        lease.connection().execute(
            "UPDATE character_cards SET name = 'renamed' WHERE id = ?",
            [card.to_string()],
        )?;
        events.append(
            lease,
            NewOwnerEvent {
                project_id: q,
                owner_table: OwnerTable::CharacterCards,
                owner_row_id: card,
                action: EventAction::Adopt,
                before: None,
                after: Some(stale),
                before_asset: None,
                after_asset: None,
                witness: ProjectWitness::Direct { project_id: q },
                membership_before: None,
                retained_draft_keys: vec![],
                evidence_origin: EvidenceOrigin::Service,
                evidence: vec![],
            },
        )
    })
    .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::WitnessMismatch(_)), "{error}");
    assert_eq!(dump_all(&workspace.db.get().unwrap(), &tables), before);

    // An asset key that names no catalog version.
    let error = with_lease(&workspace, q, |lease| {
        let events = AssetOwnerEventRepository::new(lease.connection());
        let captured = events.capture_owner_row(OwnerTable::CharacterCards, card)?;
        events.append(
            lease,
            NewOwnerEvent {
                project_id: q,
                owner_table: OwnerTable::CharacterCards,
                owner_row_id: card,
                action: EventAction::Adopt,
                before: None,
                after: Some(captured),
                before_asset: None,
                after_asset: Some(AssetKey {
                    owner_table: "character_cards".into(),
                    owner_row_id: card,
                    kind: AssetKind::CharacterCardAvatar,
                    generation: Uuid::new_v4(),
                }),
                witness: ProjectWitness::Direct { project_id: q },
                membership_before: None,
                retained_draft_keys: vec![],
                evidence_origin: EvidenceOrigin::Service,
                evidence: vec![],
            },
        )
    })
    .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    assert_eq!(dump_all(&workspace.db.get().unwrap(), &tables), before);
}

#[test]
fn a_valid_direct_adopt_opens_the_chain_at_sequence_zero_with_its_after_reference() {
    let workspace = workspace();
    let conn = workspace.db.get().unwrap();
    let q = insert_project(&conn);
    let card = insert_card(&conn, q);
    drop(conn);
    let event = with_lease(&workspace, q, |lease| {
        let staged = workspace.store.stage(q, AssetKind::CharacterCardAvatar, AVATAR_A)?;
        let generation = Uuid::new_v4();
        let version = AssetVersionRow {
            owner_project_id: q,
            owner_table: "character_cards".into(),
            owner_row_id: card,
            kind: AssetKind::CharacterCardAvatar,
            generation,
            role: AssetRole::Current,
            storage_relative_path: staged.relative_path.clone(),
            bytes: staged.bytes as i64,
            sha256: staged.sha256.clone(),
        };
        AssetVersionRepository::new(lease.connection()).insert(lease, &version)?;
        let events = AssetOwnerEventRepository::new(lease.connection());
        let captured = events.capture_owner_row(OwnerTable::CharacterCards, card)?;
        events.append(
            lease,
            NewOwnerEvent {
                project_id: q,
                owner_table: OwnerTable::CharacterCards,
                owner_row_id: card,
                action: EventAction::Adopt,
                before: None,
                after: Some(captured),
                before_asset: None,
                after_asset: Some(version.key()),
                witness: ProjectWitness::Direct { project_id: q },
                membership_before: None,
                retained_draft_keys: vec![],
                evidence_origin: EvidenceOrigin::Service,
                evidence: vec![],
            },
        )
    })
    .unwrap();
    assert_eq!(event.sequence, 0);
    assert_eq!(event.previous_event_id, None);
    assert!(event.before_row.is_none());
    let after = event.after_row.as_ref().unwrap();
    assert_eq!(after.project_id().unwrap(), q);
    assert_eq!(after.0.get("data").unwrap().as_str().unwrap(), "{\"name\":\"Card\"}");
    assert_eq!(event.retention_references.len(), 1);
    let reference = &event.retention_references[0];
    assert_eq!(reference.owner_event_id, event.event_id);
    assert_eq!(reference.project_id, q);
    assert_eq!(
        reference.anchor,
        RetentionAnchor::OwnerEvent { event_id: event.event_id, phase: Phase::After }
    );
    let conn = workspace.db.get().unwrap();
    let rows = dump(&conn, "asset_owner_events");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["sequence"], "i:0");
    assert_eq!(rows[0]["previous_event_id"], "NULL");
    assert_eq!(rows[0]["action"], "t:adopt");
    assert_eq!(rows[0]["before_row"], "NULL");
    assert_eq!(rows[0]["project_witness"], format!("t:{{\"kind\":\"direct\",\"project_id\":\"{q}\"}}"));
    let chain = AssetOwnerEventRepository::new(&conn)
        .chain(q, OwnerTable::CharacterCards, card)
        .unwrap();
    assert_eq!(chain, vec![event]);
}

// ---------------------------------------------------------------------------
// Provenance decisions
// ---------------------------------------------------------------------------

fn decision(operation_id: Uuid, classification: ProvenanceClassification) -> NewProvenanceDecision {
    NewProvenanceDecision {
        operation_id,
        classification,
        kind: "edit_segment".into(),
        request_schema: 1,
        actor_id: "desktop:local".into(),
        request_sha256: "a".repeat(64),
        document_context: DocumentContext::Plain,
        evidence_origin: EvidenceOrigin::Service,
        evidence_references: vec![],
        decided_by: "services::edit".into(),
    }
}

#[test]
fn provenance_decisions_append_in_sequence_and_supersede_by_reference() {
    let workspace = workspace();
    let mut conn = workspace.db.get().unwrap();
    let operation = Uuid::new_v4();
    let p = Uuid::new_v4();

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).unwrap();
    let repo = OperationProvenanceRepository::new(&tx);
    let first = repo
        .append(decision(operation, ProvenanceClassification::Project { project_id: p }))
        .unwrap();
    assert_eq!(first.decision_sequence, 0);
    assert_eq!(first.supersedes_decision_id, None);
    // Service-generated scope is immutable: a contradicting service decision
    // is refused, and so is a bare reassignment without evidence.
    let error = repo
        .append(decision(operation, ProvenanceClassification::WorkspaceUnscoped))
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    // Identity fields must agree with the operation's earlier decisions.
    let mut mismatched = decision(operation, ProvenanceClassification::Project { project_id: p });
    mismatched.request_sha256 = "b".repeat(64);
    let error = repo.append(mismatched).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    // Legacy evidence needs at least one reference.
    let mut legacy = decision(operation, ProvenanceClassification::Project { project_id: p });
    legacy.evidence_origin = EvidenceOrigin::VerifiedLegacyEvidence;
    let error = repo.append(legacy.clone()).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    legacy.evidence_references = vec![EvidenceReference {
        evidence_id: Uuid::new_v4(),
        artifact_sha256: "c".repeat(64),
        kind: EvidenceKind::PriorWorkspaceSnapshot,
    }];
    let second = repo.append(legacy).unwrap();
    assert_eq!(second.decision_sequence, 1);
    assert_eq!(second.supersedes_decision_id, Some(first.decision_id));
    tx.commit().unwrap();

    let rows = dump(&conn, "operation_project_provenance");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["decision_sequence"], "i:0");
    assert_eq!(rows[0]["supersedes_decision_id"], "NULL");
    assert_eq!(rows[1]["decision_sequence"], "i:1");
    assert_eq!(rows[1]["supersedes_decision_id"], format!("t:{}", first.decision_id));
    assert_eq!(
        rows[0]["classification"],
        format!("t:{{\"kind\":\"project\",\"project_id\":\"{p}\"}}")
    );
    assert_eq!(rows[0]["document_context"], "t:{\"kind\":\"plain\",\"references\":[]}");
    let trail = OperationProvenanceRepository::new(&conn).trail(operation).unwrap();
    assert_eq!(trail, vec![first, second]);
    // Appending outside a transaction is refused.
    let error = OperationProvenanceRepository::new(&conn)
        .append(decision(Uuid::new_v4(), ProvenanceClassification::WorkspaceUnscoped))
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
}

#[test]
fn a_preserved_document_context_requires_complete_references_and_hashes() {
    let workspace = workspace();
    let mut conn = workspace.db.get().unwrap();
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).unwrap();
    let repo = OperationProvenanceRepository::new(&tx);
    let mut pending = decision(Uuid::new_v4(), ProvenanceClassification::Project { project_id: Uuid::new_v4() });
    pending.document_context = DocumentContext::PreservedPending { references: vec![] };
    let error = repo.append(pending).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");

    let reference = PreservedReference {
        project_id: Uuid::new_v4(),
        file_id: Uuid::new_v4(),
        preserved_record_id: Uuid::new_v4(),
        document_epoch: DocumentEpoch::Uuid(Uuid::new_v4()),
        original_generation: Uuid::new_v4(),
        original_sha256: "d".repeat(64),
        unit_manifest_sha256: "e".repeat(64),
        phase: Phase::Before,
        segment_ids: vec![Uuid::new_v4()],
    };
    let mut terminal = decision(Uuid::new_v4(), ProvenanceClassification::Project { project_id: Uuid::new_v4() });
    terminal.document_context = DocumentContext::Preserved {
        outcome_sha256: "f".repeat(64),
        changes_sha256: "0".repeat(64),
        references: vec![reference.clone(), reference.clone()],
    };
    let error = repo.append(terminal.clone()).unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "duplicate reference: {error}");
    terminal.document_context = DocumentContext::Preserved {
        outcome_sha256: "f".repeat(64),
        changes_sha256: "0".repeat(64),
        references: vec![reference],
    };
    let row = repo.append(terminal).unwrap();
    let json: serde_json::Value = serde_json::from_str(&row.document_context_json()).unwrap();
    assert_eq!(json["kind"], "preserved");
    assert_eq!(json["references"][0]["document_epoch"]["kind"], "uuid");
    assert_eq!(json["references"][0]["phase"], "before");
    tx.commit().unwrap();
    assert_eq!(count(&conn, "operation_project_provenance"), 1);
}

// ---------------------------------------------------------------------------
// DOCX retained-manifest verifier
// ---------------------------------------------------------------------------

/// The manifest the independent fixture oracle implies for `epoch`, built
/// from `expected-source-graph.json` rather than from the engine.
pub(crate) fn oracle_manifest(epoch: Uuid) -> String {
    let expected: serde_json::Value = serde_json::from_str(EXPECTED_SOURCE_GRAPH).unwrap();
    let units: Vec<serde_json::Value> = expected["units"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(index, unit)| {
            serde_json::json!({
                "index": index,
                "part_uri": unit["part_uri"],
                "paragraph_path": unit["paragraph_path"],
                "source_graph_sha256": unit["source_graph_sha256"],
            })
        })
        .collect();
    serde_json::to_string(&serde_json::json!({
        "profile": "docx_preserved_v1",
        "document_epoch": epoch.to_string(),
        "package_sha256": expected["package_sha256"],
        "units": units,
    }))
    .unwrap()
}

#[test]
fn the_docx_verifier_accepts_the_oracle_manifest_and_rejects_every_deviation() {
    let epoch = Uuid::parse_str("00000000-0000-4000-8000-000000000005").unwrap();
    let verifier = DocxRetainedManifestVerifier;
    assert_eq!(verifier.format_profile(), "docx_preserved_v1");
    let manifest = oracle_manifest(epoch);
    let verified = verifier
        .verify_retained_manifest(SOURCE_GRAPH_DOCX, &DocumentEpoch::Uuid(epoch), &manifest)
        .unwrap();
    assert_eq!(verified.package_sha256, SOURCE_GRAPH_SHA256);
    assert_eq!(verified.unit_count, 9);
    assert_eq!(verified.unit_manifest_sha256, sha256_hex(manifest.as_bytes()));
    // The engine-derived manifest is byte-identical to the oracle's.
    assert_eq!(
        DocxRetainedManifestVerifier::derive_manifest(SOURCE_GRAPH_DOCX, epoch).unwrap(),
        manifest
    );

    let mut value: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    let reject = |value: &serde_json::Value, what: &str| {
        let error = verifier
            .verify_retained_manifest(
                SOURCE_GRAPH_DOCX,
                &DocumentEpoch::Uuid(epoch),
                &serde_json::to_string(value).unwrap(),
            )
            .unwrap_err();
        assert!(matches!(error, ArchiveStoreError::Integrity(_) | ArchiveStoreError::Validation(_)), "{what}: {error}");
    };
    // Wrong digest on one unit.
    let mut tampered = value.clone();
    tampered["units"][3]["source_graph_sha256"] = serde_json::json!("0".repeat(64));
    reject(&tampered, "digest");
    // Reordered units.
    let mut reordered = value.clone();
    let units = reordered["units"].as_array_mut().unwrap();
    units.swap(0, 1);
    reject(&reordered, "order");
    // A missing unit.
    let mut missing = value.clone();
    missing["units"].as_array_mut().unwrap().pop();
    reject(&missing, "missing unit");
    // Epoch disagreement between record and manifest.
    let mut other_epoch = value.clone();
    other_epoch["document_epoch"] = serde_json::json!(Uuid::new_v4().to_string());
    reject(&other_epoch, "epoch");
    // Target text is never part of a source manifest; unknown fields reject.
    value["units"][0]["target"] = serde_json::json!("translated");
    reject(&value, "target text");
    // Wrong profile string, and the reserved profile.
    let mut profile = serde_json::from_str::<serde_json::Value>(&manifest).unwrap();
    profile["profile"] = serde_json::json!("sdlxliff12_preserved_v1");
    reject(&profile, "profile");
    // A revision epoch is never coerced into the DOCX UUID profile.
    let error = verifier
        .verify_retained_manifest(SOURCE_GRAPH_DOCX, &DocumentEpoch::Revision(1), &manifest)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Validation(_)), "{error}");
    // Different package bytes under the same manifest.
    let error = verifier
        .verify_retained_manifest(AVATAR_A, &DocumentEpoch::Uuid(epoch), &manifest)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Integrity(_) | ArchiveStoreError::Parser(_)), "{error}");
}

#[test]
fn document_epoch_codec_is_strictly_tagged() {
    let uuid = Uuid::new_v4();
    let encoded = serde_json::to_string(&DocumentEpoch::Uuid(uuid)).unwrap();
    assert_eq!(encoded, format!("{{\"kind\":\"uuid\",\"value\":\"{uuid}\"}}"));
    assert_eq!(
        serde_json::to_string(&DocumentEpoch::Revision(7)).unwrap(),
        "{\"kind\":\"revision\",\"value\":7}"
    );
    assert!(serde_json::from_str::<DocumentEpoch>("{\"kind\":\"revision\",\"value\":7.0}").is_err());
    assert!(serde_json::from_str::<DocumentEpoch>("{\"kind\":\"revision\",\"value\":-1}").is_err());
    assert!(serde_json::from_str::<DocumentEpoch>("{\"kind\":\"uuid\",\"value\":\"nope\"}").is_err());
    assert!(serde_json::from_str::<DocumentEpoch>("{\"kind\":\"uuid\",\"value\":null}").is_err());
    assert!(serde_json::from_str::<DocumentEpoch>("{\"kind\":\"other\",\"value\":1}").is_err());
    assert!(serde_json::from_str::<DocumentEpoch>(
        &format!("{{\"kind\":\"uuid\",\"value\":\"{uuid}\",\"extra\":1}}")
    )
    .is_err());
    assert!(serde_json::from_str::<DocumentEpoch>(
        &format!("{{\"kind\":\"uuid\",\"value\":\"{}\"}}", Uuid::nil())
    )
    .is_err());
    assert_ne!(DocumentEpoch::Revision(1), DocumentEpoch::Uuid(uuid));
    assert_eq!(DocumentEpoch::Uuid(uuid).storage_value(), uuid.to_string());
    assert_eq!(DocumentEpoch::Revision(12).storage_value(), "12");
}

#[test]
fn owner_row_capture_is_strict_about_text_encoding() {
    let db = Database::in_memory().unwrap();
    let conn = db.get().unwrap();
    let project = insert_project(&conn);
    let card = insert_card(&conn, project);
    conn.execute(
        "UPDATE character_cards SET name = CAST(X'FF' AS TEXT) WHERE id = ?",
        [card.to_string()],
    )
    .unwrap();
    let error = AssetOwnerEventRepository::new(&conn)
        .capture_owner_row(OwnerTable::CharacterCards, card)
        .unwrap_err();
    assert!(matches!(error, ArchiveStoreError::Integrity(_)), "{error}");
    let _ = PathBuf::new();
}
