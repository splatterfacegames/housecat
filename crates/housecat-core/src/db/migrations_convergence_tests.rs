//! Convergence invariants for the database open path (packet L00-01).
//!
//! Every fixture under `tests/fixtures/schema-convergence/` is a self-contained
//! SQL script dumped from a database that the *pre-convergence* ladder
//! produced: the real on-disk v1/v2 shapes carried forward by the numbered
//! arms exactly as they read at integration `e134fee`, plus the burned v5
//! character-card lineage and the user's real schema-10 shape reached from it.
//! Opening any of them must leave the declared schema identical to a fresh
//! database, and must not touch a row that convergence has no business with.

use super::*;
use crate::db::Database;
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use tempfile::{tempdir, TempDir};

const FIXTURE_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/schema-convergence"
);

/// (fixture file, recorded schema version, tables convergence is allowed to
/// leave beside the declared ones, row-count changes the open is expected to
/// make and why).
const FIXTURES: &[(&str, i32, &[&str], &[(&str, i64)])] = &[
    ("v1.sql", 1, &[], &[]),
    ("v2.sql", 2, &[], &[]),
    ("v3.sql", 3, &[], &[]),
    (
        "v5-burned-lineage.sql",
        5,
        &["character_cards_legacy", "project_character_cards_legacy"],
        // The legacy card repair (not convergence) adopts the unassigned card
        // into the reserved orphan project and rebuilds the relation with it.
        &[("projects", 1), ("project_character_cards", 1)],
    ),
    ("v6.sql", 6, &[], &[]),
    // Migration 9 marks the pre-v9 operation as legacy provenance.
    ("v8.sql", 8, &[], &[("operation_dispatch_legacy", 1)]),
    ("v9.sql", 9, &[], &[]),
    ("v10.sql", 10, &[], &[]),
    (
        "real-schema10-both-lineages.sql",
        10,
        &["character_cards_legacy", "project_character_cards_legacy"],
        &[],
    ),
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ColumnShape {
    name: String,
    data_type: String,
    not_null: bool,
    primary_key: bool,
}

/// The part of `sqlite_master` that convergence is responsible for, compared
/// as sets: table column shapes via `pragma_table_info`, index and trigger
/// definitions normalised through the same tokenizer migration validation
/// uses. Defaults are deliberately not compared: the historical lineages
/// spell their timestamp defaults differently and no additive step can
/// rewrite them.
#[derive(Debug, Default, PartialEq, Eq)]
struct Shape {
    tables: BTreeMap<String, BTreeSet<ColumnShape>>,
    indexes: BTreeMap<String, String>,
    triggers: BTreeMap<String, String>,
}

fn is_internal(name: &str) -> bool {
    name.starts_with("sqlite_") || name.starts_with("tu_fts_")
}

fn shape(conn: &Connection, ignored_tables: &[&str]) -> Shape {
    let mut shape = Shape::default();
    let mut stmt = conn
        .prepare("SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name")
        .unwrap();
    let objects = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    for (kind, name, sql) in objects {
        if is_internal(&name) || ignored_tables.contains(&name.as_str()) {
            continue;
        }
        match kind.as_str() {
            "table" => {
                let mut columns = conn
                    .prepare(&format!("PRAGMA table_info(\"{name}\")"))
                    .unwrap();
                let set = columns
                    .query_map([], |row| {
                        Ok(ColumnShape {
                            name: row.get(1)?,
                            data_type: normalize_schema_token(&row.get::<_, String>(2)?),
                            not_null: row.get::<_, i32>(3)? != 0,
                            primary_key: row.get::<_, i32>(5)? != 0,
                        })
                    })
                    .unwrap()
                    .collect::<Result<BTreeSet<_>, _>>()
                    .unwrap();
                shape.tables.insert(name, set);
            }
            "index" => {
                shape
                    .indexes
                    .insert(name, normalized_create_definition(&sql, "index"));
            }
            "trigger" => {
                shape
                    .triggers
                    .insert(name, normalized_create_definition(&sql, "trigger"));
            }
            _ => {}
        }
    }
    shape
}

fn user_table_names(conn: &Connection) -> Vec<String> {
    let mut stmt = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type='table'
             AND sql NOT LIKE 'CREATE VIRTUAL%' ORDER BY name",
        )
        .unwrap();
    stmt.query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
        .into_iter()
        .filter(|name| !is_internal(name))
        .collect()
}

fn row_counts(conn: &Connection) -> BTreeMap<String, i64> {
    user_table_names(conn)
        .into_iter()
        .map(|table| {
            let count: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM \"{table}\""), [], |row| {
                    row.get(0)
                })
                .unwrap();
            (table, count)
        })
        .collect()
}

fn load_fixture(name: &str) -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let path = dir.path().join(name.replace(".sql", ".db"));
    let sql = std::fs::read_to_string(PathBuf::from(FIXTURE_DIR).join(name))
        .unwrap_or_else(|error| panic!("fixture {name}: {error}"));
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(&sql).unwrap();
    let violation: Option<String> = conn
        .query_row("PRAGMA foreign_key_check", [], |row| row.get(0))
        .optional()
        .unwrap();
    assert!(violation.is_none(), "fixture {name} violates its own FKs");
    (dir, path)
}

fn reference_shape() -> Shape {
    let db = Database::in_memory().unwrap();
    let mut conn = db.get().unwrap();
    migrate(&mut conn).unwrap();
    assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
    shape(&conn, &[])
}

fn assert_same_shape(label: &str, actual: &Shape, expected: &Shape) {
    for (table, expected_columns) in &expected.tables {
        match actual.tables.get(table) {
            None => panic!("{label}: table {table} missing"),
            Some(actual_columns) => {
                let missing: Vec<_> = expected_columns.difference(actual_columns).collect();
                let extra: Vec<_> = actual_columns.difference(expected_columns).collect();
                assert!(
                    missing.is_empty() && extra.is_empty(),
                    "{label}: {table} columns diverge\n  missing: {missing:?}\n  extra: {extra:?}"
                );
            }
        }
    }
    let extra_tables: Vec<_> = actual
        .tables
        .keys()
        .filter(|name| !expected.tables.contains_key(*name))
        .collect();
    assert!(extra_tables.is_empty(), "{label}: undeclared tables {extra_tables:?}");
    assert_eq!(actual.indexes, expected.indexes, "{label}: indexes diverge");
    assert_eq!(actual.triggers, expected.triggers, "{label}: triggers diverge");
}

#[test]
fn schema_version_is_eleven_and_there_is_no_arm_twelve() {
    assert_eq!(SCHEMA_VERSION, 11);
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("CREATE TABLE schema_version(version INTEGER PRIMARY KEY);")
        .unwrap();
    let error = run_migration(&conn, SCHEMA_VERSION + 1).unwrap_err();
    assert!(error.to_string().contains("Unknown migration version"), "{error}");
}

#[test]
fn every_historical_fixture_converges_to_the_fresh_shape_without_touching_its_rows() {
    let expected = reference_shape();
    let mut report = String::new();
    for (fixture, version, archived_tables, expected_deltas) in FIXTURES {
        let (dir, path) = load_fixture(fixture);
        let before = {
            let raw = Connection::open(&path).unwrap();
            assert_eq!(get_version(&raw).unwrap(), *version, "{fixture}");
            row_counts(&raw)
        };

        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION, "{fixture}");
        let actual = shape(&conn, archived_tables);
        assert_same_shape(fixture, &actual, &expected);

        let after = row_counts(&conn);
        // The v11 step (and only it) adds a character and a phase per card
        // that had none, an alias per converted speaker link, and drops the
        // link table; its report says exactly how many.
        let v11 = v11::stored_v11_report(&conn).unwrap().expect("the v11 step ran");
        let cards = before.get("character_cards").copied().unwrap_or(0);
        assert_eq!(v11.report.sheets.len() as i64, cards, "{fixture}: one sheet per card");
        for (table, delta) in [
            ("characters", v11.report.sheets.len() as i64),
            ("character_phases", v11.report.sheets.len() as i64),
            ("character_aliases", v11.report.aliases.len() as i64),
        ] {
            assert_eq!(
                after.get(table).copied().unwrap_or(0),
                before.get(table).copied().unwrap_or(0) + delta,
                "{fixture}: {table} changed by other than the v11 report"
            );
        }
        for (table, count) in &before {
            if matches!(
                table.as_str(),
                "schema_version" | "characters" | "character_phases" | "character_aliases" | "project_characters"
            ) {
                continue;
            }
            // The one table the v11 step removes (the retired speaker links).
            if !after.contains_key(table) && v11.report.link_table_dropped {
                continue;
            }
            let expected_delta = expected_deltas
                .iter()
                .find(|(name, _)| name == table)
                .map(|(_, delta)| *delta)
                .unwrap_or(0);
            assert_eq!(
                after.get(table).copied(),
                Some(count + expected_delta),
                "{fixture}: row count of {table} changed"
            );
        }
        report.push_str(&format!("{fixture}: v{version} -> identical\n"));
        drop(conn);
        drop(db);
        drop(dir);
    }
    eprintln!("{report}");
}

#[test]
fn a_fresh_in_memory_database_already_has_the_converged_shape() {
    // Nothing the ladder used to add on top of SCHEMA_SQL may be missing from
    // a database that only ever saw SCHEMA_SQL.
    let expected = reference_shape();
    let db = Database::in_memory().unwrap();
    let conn = db.get().unwrap();
    assert_same_shape("fresh in-memory", &shape(&conn, &[]), &expected);
}

#[test]
fn a_dropped_column_is_regained_with_its_declared_default_and_other_rows_are_untouched() {
    let (_dir, path) = load_fixture("v10.sql");
    let segments_before: Vec<(String, String, i64, String)> = {
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch("ALTER TABLE segments DROP COLUMN staged").unwrap();
        assert!(!column_exists(&raw, "segments", "staged").unwrap());
        assert_eq!(get_version(&raw).unwrap(), 10);
        let rows = raw
            .prepare("SELECT id, target, edit_revision, modified_at FROM segments ORDER BY id")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        rows
    };

    let db = Database::new(path.clone()).unwrap();
    let conn = db.get().unwrap();
    assert!(column_exists(&conn, "segments", "staged").unwrap());
    let (declared_type, not_null, default): (String, i32, Option<String>) = conn
        .query_row(
            "SELECT type, \"notnull\", dflt_value FROM pragma_table_info('segments') WHERE name='staged'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (declared_type.as_str(), not_null, default.as_deref()),
        ("INTEGER", 1, Some("0"))
    );
    let regained: Vec<i64> = conn
        .prepare("SELECT staged FROM segments")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(!regained.is_empty());
    assert!(regained.iter().all(|staged| *staged == 0));
    let segments_after: Vec<(String, String, i64, String)> = conn
        .prepare("SELECT id, target, edit_revision, modified_at FROM segments ORDER BY id")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(segments_after, segments_before);
    assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn a_missing_column_sqlite_cannot_add_is_reported_by_name_and_reason() {
    // clients.created_at has a parenthesised default, which ADD COLUMN
    // refuses. Convergence must say so, by name, rather than skip it quietly;
    // the open itself proceeds, as it does today for the historical lineages
    // whose partial tables carry the same gap (a rebuild is a one-off script).
    let (_dir, path) = load_fixture("real-schema10-both-lineages.sql");
    {
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch("ALTER TABLE clients DROP COLUMN created_at").unwrap();
        let report = schema_divergence(&raw).unwrap();
        assert_eq!(
            report.unconvergeable_columns,
            vec![UnconvergeableColumn {
                table: "clients".into(),
                column: "created_at".into(),
                reason: "parenthesised DEFAULT expression",
            }]
        );
        // The fixture predates the archive successor relations (L14-04), the
        // admission record (L14-05), the draft source contexts (L14-06) and
        // the editable document variants (L08-04), the Byron kit tables,
        // schema 11's migration reports and the checkpoints (H-26), so
        // convergence has exactly those tables and their indexes to create, and no
        // column to add; the unconvergeable column is still reported by name
        // rather than hidden behind that work.
        let mut created_tables = report.created_tables.clone();
        created_tables.sort();
        assert_eq!(
            created_tables,
            vec![
                "asset_owner_events".to_string(),
                "asset_versions".to_string(),
"byron_kit_records".to_string(),
"byron_kits".to_string(),
"byron_notes".to_string(),
"byron_segment_chunks".to_string(),
                "document_file_snapshots".to_string(),
                "document_units".to_string(),
                "document_variants".to_string(),
                "draft_source_contexts".to_string(),
                "operation_project_provenance".to_string(),
                "preserved_documents".to_string(),
                "project_checkpoints".to_string(),
                "qa_overrides".to_string(),
                "schema_migration_reports".to_string(),
                "workspace_admission".to_string(),
            ]
        );
        assert!(
            report.created_indexes.iter().all(|index| {
                index.starts_with("idx_byron_")
                    || index.starts_with("idx_qa_overrides_")
                    || index.starts_with("idx_project_checkpoints_")
                    || index.starts_with("idx_cards_")
                    || index.starts_with("idx_asset_owner_events_")
                    || index.starts_with("idx_asset_versions_")
                    || index.starts_with("idx_draft_source_contexts_")
                    || index.starts_with("idx_operation_project_provenance_")
                    || index.starts_with("idx_preserved_documents_")
                    || index.starts_with("idx_document_units_")
                    || index.starts_with("idx_document_variants_")
            }),
            "{:?}",
            report.created_indexes
        );
        // Schema 11's card columns are the only ones it adds.
        assert_eq!(
            report.added_columns,
            vec![
                ("character_cards".to_string(), "character_id".to_string()),
                ("character_cards".to_string(), "phase_id".to_string()),
            ]
        );
        assert!(report.created_triggers.is_empty(), "{:?}", report.created_triggers);
    }
    let db = Database::new(path.clone()).unwrap();
    let conn = db.get().unwrap();
    assert!(!column_exists(&conn, "clients", "created_at").unwrap());
    assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
}

#[test]
fn convergence_reports_exactly_what_it_added_and_is_then_a_no_op() {
    let (_dir, path) = load_fixture("v1.sql");
    let mut conn = Connection::open(&path).unwrap();
    let first = converge(&mut conn).unwrap();
    assert!(first.added_columns.contains(&("segments".into(), "staged".into())));
    assert!(first.added_columns.contains(&("segments".into(), "target_present".into())));
    assert!(first.added_columns.contains(&("project_files".into(), "metadata".into())));
    assert!(first.created_tables.contains(&"restore_journal".into()));
    assert!(first.created_indexes.contains(&"idx_seg_speaker".into()));
    assert!(first.created_triggers.contains(&"validate_segments_target_presence_insert".into()));
    assert!(first.unconvergeable_columns.is_empty(), "{:?}", first.unconvergeable_columns);
    let second = converge(&mut conn).unwrap();
    assert_eq!(second, ConvergenceReport::default());
    assert!(!schema_divergence(&conn).unwrap().requires_mutation());
}

#[test]
fn a_current_database_missing_the_presence_triggers_regains_them_on_open() {
    let (_dir, path) = load_fixture("v10.sql");
    {
        let raw = Connection::open(&path).unwrap();
        for name in TARGET_PRESENCE_TRIGGERS {
            raw.execute(&format!("DROP TRIGGER {name}"), []).unwrap();
        }
        assert!(validate_target_presence_objects(&raw).is_err());
    }

    let db = Database::new(path.clone()).unwrap();
    let conn = db.get().unwrap();
    validate_target_presence_objects(&conn).unwrap();
    for name in TARGET_PRESENCE_TRIGGERS {
        assert!(
            schema_object_exists(&conn, "trigger", name).unwrap(),
            "{name} was not regained"
        );
    }
    assert!(conn
        .execute(
            "INSERT INTO segments(id,file_id,project_id,idx,source,target)
             VALUES ('legacy-writer','file-v2','project-v2',9,'x','nonempty')",
            [],
        )
        .is_err());
}

#[test]
fn a_current_database_with_a_wrong_shaped_presence_trigger_still_fails_closed() {
    let (_dir, path) = load_fixture("v10.sql");
    {
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "DROP TRIGGER validate_edit_drafts_target_presence_update;
             CREATE TRIGGER validate_edit_drafts_target_presence_update
             BEFORE UPDATE ON edit_drafts BEGIN SELECT 1; END;",
        )
        .unwrap();
    }
    let error = match Database::new(path.clone()) {
        Ok(_) => panic!("a wrong-shaped presence trigger was admitted"),
        Err(error) => error.to_string(),
    };
    assert!(error.contains("incompatible"), "{error}");
    let raw = Connection::open(&path).unwrap();
    assert_eq!(get_version(&raw).unwrap(), 10);
}
