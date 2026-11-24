//! Wave B6b: the joint gate.
//!
//! Every Wave-B slice was verified on its own branch against its own packet.
//! The gate asks a different question: does the whole cutover hold together on
//! one commit? A database written by a build from before any of it must open;
//! a database this build has opened must reopen; an archive from either format
//! must round-trip; every adapter must reach the same services; and a failure
//! injected in the middle of any of it must leave the tree recoverable.
//!
//! This file is deliberately end-to-end and deliberately slow. It is the last
//! thing that runs before `integration/attack-plan` may reach `master`, and it
//! is the only place the pieces are exercised together.

use std::path::{Path, PathBuf};

use housecat_core::db::{
    archive_store::{AssetStore, OwnerTable},
    Database,
};
use housecat_core::models::operation_v2::TargetState;
use housecat_core::services::archive::{backup_project_v3, is_successor_archive, restore_project_v3};
use housecat_core::services::assets::{AssetProducers, OwnerRef};
use uuid::Uuid;

const FIXTURES: &str = "tests/fixtures/schema-convergence";

/// The bytes of the seeded project's one source file, on disk and adopted.
const SOURCE_BYTES: &[u8] = b"<xliff version=\"1.2\"><file><body/></file></xliff>";

/// Every historical lineage this product has ever written, newest last.
const LINEAGES: &[&str] = &[
    "v1.sql",
    "v2.sql",
    "v3.sql",
    "v5-burned-lineage.sql",
    "v6.sql",
    "v8.sql",
    "v9.sql",
    "v10.sql",
    "real-schema10-both-lineages.sql",
];

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURES).join(name)
}

/// Build a database file from a historical lineage fixture, without opening it
/// through `Database` — the fixture is what a previous build left behind.
fn seed_lineage(directory: &Path, name: &str) -> PathBuf {
    let path = directory.join(format!("{}.db", name.trim_end_matches(".sql")));
    let sql = std::fs::read_to_string(fixture_path(name)).expect("lineage fixture is readable");
    let conn = rusqlite::Connection::open(&path).expect("a fresh database file");
    conn.execute_batch(&sql).expect("the lineage fixture applies");
    drop(conn);
    path
}

/// The complete declared shape of a database: tables with their columns, plus
/// index and trigger names. Compared as sets, never as creation SQL text.
fn declared_shape(path: &Path) -> Vec<String> {
    let conn = rusqlite::Connection::open(path).expect("the database opens read-only");
    let mut shape = Vec::new();
    let mut tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    tables.sort();
    for table in tables {
        let mut columns: Vec<String> = conn
            .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        columns.sort();
        shape.push(format!("table {table}({})", columns.join(",")));
    }
    for kind in ["index", "trigger"] {
        let mut names: Vec<String> = conn
            .prepare(&format!(
                "SELECT name FROM sqlite_master WHERE type='{kind}' AND name NOT LIKE 'sqlite_%'"
            ))
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        names.sort();
        for name in names {
            shape.push(format!("{kind} {name}"));
        }
    }
    shape
}

fn row_counts(path: &Path, tables: &[&str]) -> Vec<(String, i64)> {
    let conn = rusqlite::Connection::open(path).expect("the database opens");
    tables
        .iter()
        .map(|table| {
            let count: i64 = conn
                .query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |row| row.get(0))
                .unwrap_or(0);
            ((*table).to_string(), count)
        })
        .collect()
}

/// Gate 1 — migrate. Every database this product has ever written opens on this
/// build, converges to the one declared shape, and keeps every row it had.
#[test]
fn every_historical_lineage_opens_converges_and_keeps_its_rows() {
    let directory = tempfile::tempdir().unwrap();
    let counted = ["projects", "project_files", "segments", "translation_memories", "translation_units", "character_cards"];

    let reference = {
        let fresh = directory.path().join("fresh.db");
        let db = Database::new(fresh.clone()).expect("a fresh database opens");
        drop(db);
        declared_shape(&fresh)
    };

    for lineage in LINEAGES {
        let path = seed_lineage(directory.path(), lineage);
        let before = row_counts(&path, &counted);

        let db = Database::new(path.clone())
            .unwrap_or_else(|error| panic!("{lineage} must open on this build: {error}"));
        drop(db);

        // Convergence installs the whole declared shape; it never drops what a
        // previous build left behind, so a lineage may still carry relics that
        // `SCHEMA_SQL` no longer declares. Those are named, not tolerated
        // wholesale — an undeclared relic that is not on this list is a leak.
        const RELICS: &[&str] = &[
            "table character_cards_legacy",
            "table project_character_cards_legacy",
        ];
        let shape = declared_shape(&path);
        for declared in &reference {
            assert!(shape.contains(declared), "{lineage} is missing {declared} after convergence");
        }
        for present in &shape {
            assert!(
                reference.contains(present) || RELICS.iter().any(|relic| present.starts_with(relic)),
                "{lineage} kept an undeclared relation the declared shape does not name: {present}",
            );
        }
        let after = row_counts(&path, &counted);
        for ((table, was), (_, now)) in before.iter().zip(after.iter()) {
            // Convergence is additive. The one lineage that legitimately gains
            // rows is the burned card lineage, whose repair adopts orphaned
            // cards into the recovery project.
            assert!(
                now >= was,
                "{lineage} lost rows from {table}: {was} -> {now}",
            );
        }
    }
}

/// Gate 2 — reopen. A database this build has already opened opens again with
/// no further change: convergence is idempotent, and the second open is not a
/// migration.
#[test]
fn a_database_this_build_opened_reopens_unchanged() {
    let directory = tempfile::tempdir().unwrap();
    for lineage in LINEAGES {
        let path = seed_lineage(directory.path(), lineage);
        drop(Database::new(path.clone()).expect("first open"));
        let shape = declared_shape(&path);
        let counts = row_counts(&path, &["projects", "segments", "schema_version"]);

        drop(Database::new(path.clone()).expect("second open"));
        assert_eq!(declared_shape(&path), shape, "{lineage} changed shape on reopen");
        assert_eq!(row_counts(&path, &["projects", "segments", "schema_version"]), counts, "{lineage} changed rows on reopen");
    }
}

/// A project with all three presence populations, so every round trip below
/// has something that only schema 10 can represent.
struct Seeded {
    db: Database,
    store: AssetStore,
    project: Uuid,
    _directory: tempfile::TempDir,
    path: PathBuf,
}

fn seed_project() -> Seeded {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("gate.db");
    let db = Database::new(path.clone()).expect("a fresh database");
    let store = AssetStore::for_database(&db);
    let project = Uuid::new_v4();
    let file = Uuid::new_v4();
    let root = directory.path().join("project");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("gate.xlf"), SOURCE_BYTES).unwrap();
    {
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, source_lang, target_lang, path, settings, stats)
             VALUES (?, 'Gate', 'ja', 'en', ?, '{}', '{}')",
            rusqlite::params![project.to_string(), root.to_string_lossy()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id, project_id, filename, format, relative_path)
             VALUES (?, ?, 'gate.xlf', 'xliff', 'gate.xlf')",
            rusqlite::params![file.to_string(), project.to_string()],
        )
        .unwrap();
        // absent, present-empty, present-text: the three populations.
        for (index, (target, present)) in
            [("", false), ("", true), ("Bonjour", true)].into_iter().enumerate()
        {
            conn.execute(
                "INSERT INTO segments (id, file_id, project_id, idx, source, target, target_present, status, notes, metadata)
                 VALUES (?, ?, ?, ?, ?, ?, ?, 'draft', '[]', '{}')",
                rusqlite::params![
                    Uuid::new_v4().to_string(),
                    file.to_string(),
                    project.to_string(),
                    index as i64,
                    format!("Source {index}"),
                    target,
                    present as i64,
                ],
            )
            .unwrap();
        }
    }
    // The archive refuses to publish a project whose file has no adopted
    // current generation — silence there would mean an archive that quietly
    // omitted the source the translator was working from.
    AssetProducers::new(&db, &store)
        .adopt(OwnerRef { table: OwnerTable::ProjectFiles, id: file }, Some(SOURCE_BYTES))
        .expect("the project file adopts its source generation");
    Seeded { db, store, project, _directory: directory, path }
}

fn presence_pairs(db: &Database, project: Uuid) -> Vec<(String, bool)> {
    let conn = db.get().unwrap();
    let mut statement = conn
        .prepare("SELECT target, target_present FROM segments WHERE project_id = ? ORDER BY idx")
        .unwrap();
    let pairs = statement
        .query_map([project.to_string()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? != 0))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    pairs
}

/// Gate 3 — round-trip the successor archive, and prove the presence pairs a
/// pre-cutover build could not express survive it exactly.
#[test]
fn a_successor_archive_round_trips_every_presence_population() {
    let seeded = seed_project();
    let before = presence_pairs(&seeded.db, seeded.project);
    assert_eq!(before, vec![
        (String::new(), false),
        (String::new(), true),
        ("Bonjour".to_string(), true),
    ]);

    let archive = seeded._directory.path().join("gate.housecat");
    backup_project_v3(&seeded.db, &seeded.store, seeded.project, &archive)
        .expect("the project archives");
    assert!(is_successor_archive(&archive).expect("the manifest is readable"));

    // Restore into a database that has never seen this project.
    let destination = tempfile::tempdir().unwrap();
    let restored_path = destination.path().join("restored.db");
    let restored = Database::new(restored_path).expect("a fresh destination");
    let restored_store = AssetStore::for_database(&restored);
    let receipt =
        restore_project_v3(&restored, &restored_store, &archive, &destination.path().join("project"))
            .expect("the archive restores");
    assert_eq!(receipt.project_id, seeded.project);
    assert_eq!(
        presence_pairs(&restored, seeded.project),
        before,
        "a round trip changed a presence pair",
    );
}

/// Gate 4 — the legacy reader still serves legacy archives, and neither reader
/// will touch the other's format. A translator's backup from before any of this
/// work must still restore.
#[test]
fn each_archive_format_reaches_only_its_own_reader() {
    let seeded = seed_project();

    // Format 2, written by the reader that has always written it.
    let legacy = seeded._directory.path().join("legacy.housecat");
    housecat_core::db::backup_project(&seeded.db, seeded.project, &legacy)
        .expect("the legacy writer still writes");
    assert!(!is_successor_archive(&legacy).expect("the manifest is readable"));

    let destination = tempfile::tempdir().unwrap();
    let restored = Database::new(destination.path().join("legacy-restored.db")).unwrap();
    housecat_core::db::restore_project(&restored, &legacy).expect("a legacy archive still restores");
    assert_eq!(
        presence_pairs(&restored, seeded.project),
        presence_pairs(&seeded.db, seeded.project),
        "the legacy round trip changed a presence pair",
    );

    // Format 3 handed to the legacy reader is refused by name, not guessed at.
    let successor = seeded._directory.path().join("successor.housecat");
    backup_project_v3(&seeded.db, &seeded.store, seeded.project, &successor).unwrap();
    let refused = Database::new(destination.path().join("refusal.db")).unwrap();
    let error = housecat_core::db::restore_project(&refused, &successor)
        .expect_err("the legacy reader must refuse a format-3 archive");
    assert!(format!("{error}").contains("format 3"), "{error}");
}

/// Gate 5 — inject a failure into a backup and prove nothing was published and
/// the source database is untouched.
#[test]
fn a_failed_backup_publishes_nothing_and_leaves_the_database_intact() {
    let seeded = seed_project();
    let before = presence_pairs(&seeded.db, seeded.project);
    let counts = row_counts(&seeded.path, &["projects", "segments", "restore_journal"]);

    // A destination inside a path that cannot exist: the failure lands after
    // the leases are taken and the snapshot is read.
    let impossible = seeded._directory.path().join("no-such-directory").join("gate.housecat");
    let error = backup_project_v3(&seeded.db, &seeded.store, seeded.project, &impossible)
        .expect_err("the backup must fail");
    assert!(!impossible.exists(), "a failed backup left an artifact: {error}");

    assert_eq!(presence_pairs(&seeded.db, seeded.project), before, "a failed backup changed a segment");
    assert_eq!(row_counts(&seeded.path, &["projects", "segments", "restore_journal"]), counts);

    // And the database still works afterwards: the leases were released.
    let retry = seeded._directory.path().join("retry.housecat");
    backup_project_v3(&seeded.db, &seeded.store, seeded.project, &retry)
        .expect("a retry after a failed backup succeeds");
    assert!(retry.exists());
}

/// Gate 6 — a database that has been through the successor archive path opens
/// again cleanly. The archive must not leave the workspace in a state its own
/// product cannot reopen.
#[test]
fn a_database_that_has_archived_and_restored_reopens() {
    let seeded = seed_project();
    let archive = seeded._directory.path().join("reopen.housecat");
    backup_project_v3(&seeded.db, &seeded.store, seeded.project, &archive).unwrap();

    let destination = tempfile::tempdir().unwrap();
    let restored_path = destination.path().join("restored.db");
    {
        let restored = Database::new(restored_path.clone()).unwrap();
        let store = AssetStore::for_database(&restored);
        restore_project_v3(&restored, &store, &archive, &destination.path().join("project")).unwrap();
    }
    // Reopen: recovery runs on open, and must find nothing to do.
    let reopened = Database::new(restored_path.clone()).expect("the restored database reopens");
    assert_eq!(presence_pairs(&reopened, seeded.project), presence_pairs(&seeded.db, seeded.project));
    drop(reopened);
    drop(Database::new(restored_path).expect("and again"));
}

/// Gate 7 — every adapter reaches the same services.
///
/// The whole point of the three-crate split is that the desktop shell, the CLI
/// and the MCP server are thin. The behaviour gates above run the services
/// directly; this one asserts that each front end is wired to those same
/// entries rather than to a private copy — the duplication that had already
/// silently diverged once in this codebase.
#[test]
fn every_adapter_reaches_the_shared_archive_services() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let adapters = [
        "src-tauri/src/commands/project.rs",
        "crates/housecat-headless/src/cli/project.rs",
        "crates/housecat-headless/src/mcp/server.rs",
    ];
    let entries = [
        "backup_project_v3",
        "restore_project_v3",
        "is_successor_archive",
        "snapshot_workspace",
        "restore_workspace_snapshot",
    ];
    for adapter in adapters {
        let mut source = std::fs::read_to_string(repo.join(adapter))
            .unwrap_or_else(|error| panic!("{adapter} is readable: {error}"));
        // The MCP server's workspace snapshot tools are actions in the
        // registry; its project archive tools are still written in the
        // server. Together they are the MCP adapter.
        if adapter.ends_with("mcp/server.rs") {
            source.push_str(
                &std::fs::read_to_string(
                    repo.join("crates/housecat-core/src/services/actions/workspace.rs"),
                )
                .expect("services/actions/workspace.rs is readable"),
            );
        }
        for entry in entries {
            assert!(
                source.contains(entry),
                "{adapter} does not reach {entry}; an adapter that cannot name the service has a copy of it",
            );
        }
    }
}

/// Gate 7b — every adapter reaches the one confirm service (L04-05).
///
/// Confirming is the moment the product's central loop closes, and it is now
/// one function: a front end that cannot name it has a copy of it, which is
/// exactly how the desktop and the CLI came to confirm two different ways
/// before this slice.
#[test]
fn every_adapter_reaches_the_shared_confirm_service() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let adapters = [
        "src-tauri/src/commands/segment.rs",
        "crates/housecat-headless/src/cli/segment.rs",
        // The MCP tool `segment_confirm` is an action in the registry: the
        // server writes nothing for it, so the registry's function is the
        // adapter.
        "crates/housecat-core/src/services/actions/segment.rs",
    ];
    for adapter in adapters {
        let source = std::fs::read_to_string(repo.join(adapter))
            .unwrap_or_else(|error| panic!("{adapter} is readable: {error}"));
        assert!(
            source.contains("services::confirm"),
            "{adapter} does not reach services::confirm; an adapter that cannot name the \
             service has a copy of it",
        );
        assert!(
            source.contains("ConfirmRequest"),
            "{adapter} does not build a ConfirmRequest",
        );
    }
}

/// Gate 7c — every adapter reaches the one bilingual import (L04-05).
///
/// Bilingual import was desktop-only and reimplemented inline, chunked so a
/// mid-import failure left a partially populated memory. There is one service
/// now, and all three front ends must reach it.
#[test]
fn every_adapter_reaches_the_shared_bilingual_import() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let adapters = [
        "src-tauri/src/commands/file.rs",
        "crates/housecat-headless/src/cli/tm.rs",
        // The MCP tool `tm_import_bilingual` is an action in the registry.
        "crates/housecat-core/src/services/actions/tm.rs",
    ];
    for adapter in adapters {
        let source = std::fs::read_to_string(repo.join(adapter))
            .unwrap_or_else(|error| panic!("{adapter} is readable: {error}"));
        assert!(
            source.contains("bilingual_import"),
            "{adapter} does not reach services::bilingual_import",
        );
    }

    // The desktop shell is where the private copy lived; it must not contain
    // an insert loop of its own any more. (The MCP crate is excluded because
    // its *tests* seed memories directly, which is not an adapter path.)
    let desktop = std::fs::read_to_string(repo.join("src-tauri/src/commands/file.rs"))
        .expect("the desktop file commands are readable");
    assert!(
        !desktop.contains("bulk_insert_tus"),
        "the desktop shell still inserts units itself; the import loop belongs to the service",
    );
}

/// Gate 7d — every adapter reaches the one reconciliation service (L02-11).
///
/// Reimport was desktop-only and destructive: it deleted every segment in the
/// file and inserted freshly minted ones, taking targets, presence, notes,
/// locks, statuses, speakers, phases and — through the `segment_revisions`
/// cascade — the whole version history with them. Neither headless surface
/// could reimport at all. There is one service now, and all three front ends
/// must reach it.
#[test]
fn every_adapter_reaches_the_shared_reconciliation_service() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let adapters = [
        "src-tauri/src/commands/file.rs",
        "crates/housecat-headless/src/cli/file.rs",
        // The MCP tool `file_reimport` is an action in the registry.
        "crates/housecat-core/src/services/actions/file.rs",
    ];
    for adapter in adapters {
        let source = std::fs::read_to_string(repo.join(adapter))
            .unwrap_or_else(|error| panic!("{adapter} is readable: {error}"));
        assert!(
            source.contains("services::reconcile"),
            "{adapter} does not reach services::reconcile; an adapter that cannot name the \
             service has a copy of it",
        );
    }

    // The desktop shell is where the destructive copy lived. It must not
    // delete a file's segments any more: reconciliation updates rows in
    // place, which is the only reason a surviving segment keeps its history.
    let desktop = std::fs::read_to_string(repo.join("src-tauri/src/commands/file.rs"))
        .expect("the desktop file commands are readable");
    assert!(
        !desktop.contains("delete_segments_by_file"),
        "the desktop shell still deletes a file's segments; reimport belongs to the service",
    );
    // And the message that named reconciliation as a path which does not
    // exist must be gone, because it does exist.
    assert!(
        !desktop.contains("does not exist yet"),
        "the DOCX refusal still names reconciliation as nonexistent",
    );
}

/// Gate 7e — every adapter reaches the one variant service (L08-04).
///
/// A PO plural form beyond zero used to live in `SegmentMetadata.properties`,
/// which nothing in the repository writes: an English→Arabic project has six
/// forms and five of them were frozen at their imported values for the life
/// of the project. `services::variant` is the only thing that may write one
/// now, and all three front ends must reach it — both to edit a form and to
/// render the forms on export, which is where the hidden metadata used to be
/// the authority.
#[test]
fn every_adapter_reaches_the_shared_variant_service() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    // The edit and the listing.
    let editors = [
        "src-tauri/src/commands/variant.rs",
        "crates/housecat-headless/src/cli/segment.rs",
        // The MCP tools `segment_variants` and `segment_variant_edit` are
        // actions in the registry.
        "crates/housecat-core/src/services/actions/segment.rs",
    ];
    for adapter in editors {
        let source = std::fs::read_to_string(repo.join(adapter))
            .unwrap_or_else(|error| panic!("{adapter} is readable: {error}"));
        assert!(
            source.contains("services::variant"),
            "{adapter} does not reach services::variant; an adapter that cannot name the \
             service has a copy of it",
        );
        assert!(
            source.contains("EditDocumentVariantRequest"),
            "{adapter} does not build an EditDocumentVariantRequest",
        );
        assert!(
            source.contains("read_unit_variants"),
            "{adapter} cannot list the variants a translator would select between",
        );
    }

    // Import must make the forms real, and export must render what the rows
    // say. A file adapter that does neither still hides a form as metadata.
    let file_adapters = [
        "src-tauri/src/commands/file.rs",
        "crates/housecat-headless/src/cli/file.rs",
        "crates/housecat-headless/src/mcp/server.rs",
    ];
    for adapter in file_adapters {
        let source = std::fs::read_to_string(repo.join(adapter))
            .unwrap_or_else(|error| panic!("{adapter} is readable: {error}"));
        // An adapter either does it itself or, since import and export moved
        // into `services::file_io`, calls the one service that does.
        // The MCP server's `file_import` and `file_export` are actions in
        // the registry (`services::actions`), which every registry front end
        // dispatches to; the registry's own calls are checked below.
        // ...which holds only if the registry really has the action: a name
        // the server merely does not dispatch proves nothing.
        let registry_tool = |name: &str| {
            adapter.ends_with("mcp/server.rs")
                && source.contains("services::actions::find(")
                && !source.contains(&format!("\"{name}\" =>"))
                && housecat_core::services::actions::find(name).is_some()
        };
        assert!(!registry_tool("no_such_action"), "a tool nobody defines is not a registry tool");
        assert!(
            source.contains("index_po_file_variants")
                || source.contains("file_io::import_file(")
                || registry_tool("file_import"),
            "{adapter} imports without making plural forms editable",
        );
        let through_registry = registry_tool("file_export");
        assert!(
            source.contains("project_file_variants")
                || source.contains("file_io::export_file(")
                || through_registry,
            "{adapter} exports without reading the variant rows",
        );
    }
    let registry =
        std::fs::read_to_string(repo.join("crates/housecat-core/src/services/actions/file.rs"))
            .expect("services/actions/file.rs is readable");
    assert!(
        registry.contains("file_io::import_file_with("),
        "the registry's file_import does not call the shared import service",
    );
    assert!(
        registry.contains("id: \"file_export\"") && registry.contains("file_io::export_file("),
        "the registry's file_export does not call the shared export",
    );
    let service = std::fs::read_to_string(repo.join("crates/housecat-core/src/services/file_io.rs"))
        .expect("services/file_io.rs is readable");
    assert!(
        service.contains("variant::index_po_file_variants("),
        "the shared import does not make plural forms editable",
    );
    assert!(
        service.contains("variant::project_file_variants("),
        "the shared export does not read the variant rows",
    );
}

/// Gate 8 — the presence pair is representable end to end through the model
/// that every adapter shares. A pair the model refuses cannot reach storage,
/// and the three legitimate populations all survive it.
#[test]
fn the_shared_target_state_admits_exactly_the_legitimate_populations() {
    assert!(TargetState::try_new(String::new(), false).is_ok(), "absent");
    assert!(TargetState::try_new(String::new(), true).is_ok(), "present-empty");
    assert!(TargetState::try_new("x".into(), true).is_ok(), "present-text");
    assert!(
        TargetState::try_new("x".into(), false).is_err(),
        "absent-with-text is not a state the product may hold",
    );
}
