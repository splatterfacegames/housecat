//! Tests for `services::project_resources`.
//!
//! Every assertion reads the `project_tm_links` rows and the settings blob
//! back out of the database after the service returns, because the point of
//! this module is what is *recorded*, not what it returns.

use super::*;

use crate::db::test_support::insert_test_project;
use crate::db::TmRepository;
use crate::models::{LanguageCode, TmType, TranslationMemory};

struct Fixture {
    db: Database,
    project_id: Uuid,
}

fn fixture() -> Fixture {
    let db = Database::in_memory().unwrap();
    let project_id = insert_test_project(&db);
    Fixture { db, project_id }
}

fn memory(fx: &Fixture, name: &str, tm_type: TmType) -> Uuid {
    let mut tm = TranslationMemory::new_master(
        name.to_string(),
        LanguageCode::new_unchecked("ja-JP"),
        LanguageCode::new_unchecked("en-US"),
    );
    tm.tm_type = tm_type;
    TmRepository::new(&fx.db).create_tm(&tm).unwrap();
    tm.id
}

/// The raw link rows, as SQLite holds them.
fn rows(fx: &Fixture) -> Vec<(String, i32, i64)> {
    let conn = fx.db.get().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT tm_id, priority, read_only FROM project_tm_links
             WHERE project_id = ? ORDER BY priority, tm_id",
        )
        .unwrap();
    let out = stmt
        .query_map([fx.project_id.to_string()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .unwrap()
        .collect::<std::result::Result<Vec<_>, rusqlite::Error>>()
        .unwrap();
    out
}

/// The mirror, as the frontend reads it.
fn mirror(fx: &Fixture) -> Vec<String> {
    let conn = fx.db.get().unwrap();
    let raw: String = conn
        .query_row(
            "SELECT settings FROM projects WHERE id = ?",
            [fx.project_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    serde_json::from_str::<serde_json::Value>(&raw)
        .unwrap()
        .get("tm_ids")
        .and_then(serde_json::Value::as_array)
        .map(|ids| {
            ids.iter()
                .map(|id| id.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// The mirror agrees with the links, in order. Asserted after every
/// operation, everywhere in this file.
fn assert_mirror_agrees(fx: &Fixture) {
    let links: Vec<String> = list_tm_links(&fx.db, &fx.project_id)
        .unwrap()
        .into_iter()
        .map(|link| link.tm_id.to_string())
        .collect();
    assert_eq!(mirror(fx), links, "settings.tm_ids disagrees with the links");
}

// ============================================================
// Linking
// ============================================================

#[test]
fn linking_without_a_priority_appends() {
    let fx = fixture();
    let first = memory(&fx, "First", TmType::Project);
    let second = memory(&fx, "Second", TmType::Project);

    link_tm(&fx.db, &fx.project_id, &first, None, false).unwrap();
    assert_mirror_agrees(&fx);
    link_tm(&fx.db, &fx.project_id, &second, None, false).unwrap();
    assert_mirror_agrees(&fx);

    assert_eq!(
        rows(&fx),
        vec![(first.to_string(), 0, 0), (second.to_string(), 1, 0)]
    );
}

#[test]
fn a_read_only_link_records_the_flag() {
    let fx = fixture();
    let tm = memory(&fx, "Client", TmType::Project);

    let links = link_tm(&fx.db, &fx.project_id, &tm, Some(3), true).unwrap();

    assert_eq!(rows(&fx), vec![(tm.to_string(), 3, 1)]);
    assert!(links[0].read_only);
    assert_eq!(links[0].tm_type, TmType::Project);
    assert_mirror_agrees(&fx);
}

#[test]
fn linking_a_memory_that_does_not_exist_fails_by_name() {
    let fx = fixture();
    let ghost = Uuid::new_v4();

    let error = link_tm(&fx.db, &fx.project_id, &ghost, None, false).unwrap_err();

    assert!(
        matches!(error, ProjectResourceError::TmNotFound(id) if id == ghost),
        "{error:?}"
    );
    assert!(rows(&fx).is_empty());
}

#[test]
fn linking_into_a_project_that_does_not_exist_fails_by_name() {
    let fx = fixture();
    let tm = memory(&fx, "TM", TmType::Project);
    let ghost = Uuid::new_v4();

    let error = link_tm(&fx.db, &ghost, &tm, None, false).unwrap_err();

    assert!(
        matches!(error, ProjectResourceError::ProjectNotFound(id) if id == ghost),
        "{error:?}"
    );
}

/// Double-linking is refused rather than replacing the row, because a
/// replace would silently discard a `read_only` flag somebody set.
#[test]
fn double_linking_fails_and_keeps_the_existing_flags() {
    let fx = fixture();
    let tm = memory(&fx, "TM", TmType::Project);
    link_tm(&fx.db, &fx.project_id, &tm, Some(2), true).unwrap();

    let error = link_tm(&fx.db, &fx.project_id, &tm, Some(0), false).unwrap_err();

    assert!(
        matches!(error, ProjectResourceError::AlreadyLinked { tm_id, .. } if tm_id == tm),
        "{error:?}"
    );
    assert_eq!(rows(&fx), vec![(tm.to_string(), 2, 1)]);
    assert_mirror_agrees(&fx);
}

// ============================================================
// Unlinking and reflagging
// ============================================================

#[test]
fn unlinking_removes_the_row_and_the_mirror_entry_but_not_the_memory() {
    let fx = fixture();
    let kept = memory(&fx, "Kept", TmType::Project);
    let dropped = memory(&fx, "Dropped", TmType::Project);
    link_tm(&fx.db, &fx.project_id, &kept, None, false).unwrap();
    link_tm(&fx.db, &fx.project_id, &dropped, None, false).unwrap();

    unlink_tm(&fx.db, &fx.project_id, &dropped).unwrap();

    assert_eq!(rows(&fx), vec![(kept.to_string(), 0, 0)]);
    assert_eq!(mirror(&fx), vec![kept.to_string()]);
    assert_mirror_agrees(&fx);
    assert!(
        TmRepository::new(&fx.db).get_tm(&dropped).unwrap().is_some(),
        "unlinking is a statement about the project, not about the corpus"
    );
}

#[test]
fn unlinking_something_that_is_not_linked_fails_by_name() {
    let fx = fixture();
    let tm = memory(&fx, "TM", TmType::Project);

    let error = unlink_tm(&fx.db, &fx.project_id, &tm).unwrap_err();

    assert!(
        matches!(error, ProjectResourceError::NotLinked { tm_id, .. } if tm_id == tm),
        "{error:?}"
    );
}

#[test]
fn reflagging_changes_only_what_it_names() {
    let fx = fixture();
    let tm = memory(&fx, "TM", TmType::Project);
    link_tm(&fx.db, &fx.project_id, &tm, Some(5), false).unwrap();

    set_tm_link(&fx.db, &fx.project_id, &tm, None, Some(true)).unwrap();
    assert_eq!(rows(&fx), vec![(tm.to_string(), 5, 1)], "priority survived");

    set_tm_link(&fx.db, &fx.project_id, &tm, Some(1), None).unwrap();
    assert_eq!(rows(&fx), vec![(tm.to_string(), 1, 1)], "read_only survived");
    assert_mirror_agrees(&fx);
}

#[test]
fn reflagging_something_that_is_not_linked_fails_by_name() {
    let fx = fixture();
    let tm = memory(&fx, "TM", TmType::Project);

    let error = set_tm_link(&fx.db, &fx.project_id, &tm, Some(0), None).unwrap_err();

    assert!(
        matches!(error, ProjectResourceError::NotLinked { tm_id, .. } if tm_id == tm),
        "{error:?}"
    );
}

// ============================================================
// The mirror
// ============================================================

/// The one rule that makes a mirror safe: when the two disagree, the links
/// win. A settings blob edited behind the service's back is overwritten by
/// the next operation, never merged into the links.
#[test]
fn when_the_mirror_disagrees_with_the_links_the_links_win() {
    let fx = fixture();
    let linked = memory(&fx, "Linked", TmType::Project);
    let stray = memory(&fx, "Stray", TmType::Project);
    link_tm(&fx.db, &fx.project_id, &linked, None, false).unwrap();

    // Somebody writes the blob directly — an old build, a hand edit.
    {
        let conn = fx.db.get().unwrap();
        conn.execute(
            "UPDATE projects SET settings = ?2 WHERE id = ?1",
            rusqlite::params![
                fx.project_id.to_string(),
                serde_json::json!({ "tm_ids": [stray.to_string()] }).to_string()
            ],
        )
        .unwrap();
    }
    assert_eq!(mirror(&fx), vec![stray.to_string()], "the blob is wrong");

    // Any operation rewrites it from the links.
    set_tm_link(&fx.db, &fx.project_id, &linked, Some(0), None).unwrap();

    assert_eq!(mirror(&fx), vec![linked.to_string()]);
    assert_mirror_agrees(&fx);
}

/// The mirror is one field of somebody else's JSON object. Everything else
/// in the settings blob survives being mirrored.
#[test]
fn syncing_the_mirror_preserves_every_other_setting() {
    let fx = fixture();
    let tm = memory(&fx, "TM", TmType::Project);
    {
        let conn = fx.db.get().unwrap();
        conn.execute(
            "UPDATE projects SET settings = ?2 WHERE id = ?1",
            rusqlite::params![
                fx.project_id.to_string(),
                serde_json::json!({
                    "tm_ids": [],
                    "glossary_ids": ["g"],
                    "match_threshold": 91,
                    "voice": { "enabled": true },
                })
                .to_string()
            ],
        )
        .unwrap();
    }

    link_tm(&fx.db, &fx.project_id, &tm, None, false).unwrap();

    let conn = fx.db.get().unwrap();
    let raw: String = conn
        .query_row(
            "SELECT settings FROM projects WHERE id = ?",
            [fx.project_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    let settings: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(settings["match_threshold"], 91);
    assert_eq!(settings["glossary_ids"], serde_json::json!(["g"]));
    assert_eq!(settings["voice"]["enabled"], true);
    assert_eq!(settings["tm_ids"], serde_json::json!([tm.to_string()]));
}

// ============================================================
// The resolver
// ============================================================

#[test]
fn the_resolver_returns_ids_in_priority_order() {
    let fx = fixture();
    let low = memory(&fx, "Low", TmType::Project);
    let high = memory(&fx, "High", TmType::Master);
    link_tm(&fx.db, &fx.project_id, &high, Some(9), true).unwrap();
    link_tm(&fx.db, &fx.project_id, &low, Some(1), false).unwrap();

    let conn = fx.db.get().unwrap();
    assert_eq!(
        project_tm_ids(&conn, &fx.project_id).unwrap(),
        vec![low, high],
        "a read-only or Master link is still searchable; it is only unwritable"
    );
}

// ============================================================
// Glossaries (L05-04)
// ============================================================

fn glossary(fx: &Fixture, name: &str) -> Uuid {
    let glossary = crate::models::Glossary::new(
        name.to_string(),
        LanguageCode::new_unchecked("ja-JP"),
        LanguageCode::new_unchecked("en-US"),
    );
    crate::db::GlossaryRepository::new(&fx.db)
        .create_glossary(&glossary)
        .unwrap();
    glossary.id
}

/// The raw glossary link rows, as SQLite holds them.
fn glossary_rows(fx: &Fixture) -> Vec<(String, i32)> {
    let conn = fx.db.get().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT glossary_id, priority FROM project_glossary_links
             WHERE project_id = ? ORDER BY priority, glossary_id",
        )
        .unwrap();
    let out = stmt
        .query_map([fx.project_id.to_string()], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap()
        .collect::<std::result::Result<Vec<_>, rusqlite::Error>>()
        .unwrap();
    out
}

/// The glossary mirror, as the frontend reads it.
fn glossary_mirror(fx: &Fixture) -> Vec<String> {
    let conn = fx.db.get().unwrap();
    let raw: String = conn
        .query_row(
            "SELECT settings FROM projects WHERE id = ?",
            [fx.project_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    serde_json::from_str::<serde_json::Value>(&raw)
        .unwrap()
        .get("glossary_ids")
        .and_then(serde_json::Value::as_array)
        .map(|ids| {
            ids.iter()
                .map(|id| id.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn assert_glossary_mirror_agrees(fx: &Fixture) {
    let links: Vec<String> = list_glossary_links(&fx.db, &fx.project_id)
        .unwrap()
        .into_iter()
        .map(|link| link.glossary_id.to_string())
        .collect();
    assert_eq!(
        glossary_mirror(fx),
        links,
        "settings.glossary_ids disagrees with the links"
    );
}

#[test]
fn linking_a_glossary_without_a_priority_appends() {
    let fx = fixture();
    let first = glossary(&fx, "First");
    let second = glossary(&fx, "Second");

    link_glossary(&fx.db, &fx.project_id, &first, None).unwrap();
    assert_glossary_mirror_agrees(&fx);
    let links = link_glossary(&fx.db, &fx.project_id, &second, None).unwrap();
    assert_glossary_mirror_agrees(&fx);

    assert_eq!(
        glossary_rows(&fx),
        vec![(first.to_string(), 0), (second.to_string(), 1)]
    );
    assert_eq!(
        links[0].name.as_deref(),
        Some("First"),
        "the link carries the glossary name"
    );
}

#[test]
fn linking_a_glossary_that_does_not_exist_fails_by_name() {
    let fx = fixture();
    let ghost = Uuid::new_v4();

    let error = link_glossary(&fx.db, &fx.project_id, &ghost, None).unwrap_err();

    assert!(
        matches!(error, ProjectResourceError::GlossaryNotFound(id) if id == ghost),
        "{error:?}"
    );
    assert!(glossary_rows(&fx).is_empty());
}

#[test]
fn linking_a_glossary_into_a_project_that_does_not_exist_fails_by_name() {
    let fx = fixture();
    let g = glossary(&fx, "G");
    let ghost = Uuid::new_v4();

    let error = link_glossary(&fx.db, &ghost, &g, None).unwrap_err();

    assert!(
        matches!(error, ProjectResourceError::ProjectNotFound(id) if id == ghost),
        "{error:?}"
    );
}

/// Double-linking is refused rather than replacing the row, because a replace
/// would silently discard a priority somebody chose.
#[test]
fn double_linking_a_glossary_fails_and_keeps_the_existing_priority() {
    let fx = fixture();
    let g = glossary(&fx, "G");
    link_glossary(&fx.db, &fx.project_id, &g, Some(2)).unwrap();

    let error = link_glossary(&fx.db, &fx.project_id, &g, Some(0)).unwrap_err();

    assert!(
        matches!(error, ProjectResourceError::GlossaryAlreadyLinked { glossary_id, .. } if glossary_id == g),
        "{error:?}"
    );
    assert_eq!(glossary_rows(&fx), vec![(g.to_string(), 2)]);
    assert_glossary_mirror_agrees(&fx);
}

#[test]
fn unlinking_a_glossary_removes_the_row_but_not_the_glossary() {
    let fx = fixture();
    let kept = glossary(&fx, "Kept");
    let dropped = glossary(&fx, "Dropped");
    link_glossary(&fx.db, &fx.project_id, &kept, None).unwrap();
    link_glossary(&fx.db, &fx.project_id, &dropped, None).unwrap();

    unlink_glossary(&fx.db, &fx.project_id, &dropped).unwrap();

    assert_eq!(glossary_rows(&fx), vec![(kept.to_string(), 0)]);
    assert_eq!(glossary_mirror(&fx), vec![kept.to_string()]);
    assert_glossary_mirror_agrees(&fx);
    assert!(
        crate::db::GlossaryRepository::new(&fx.db)
            .get_glossary(&dropped)
            .unwrap()
            .is_some(),
        "unlinking is a statement about the project, not about the terminology"
    );
}

#[test]
fn unlinking_a_glossary_that_is_not_linked_fails_by_name() {
    let fx = fixture();
    let g = glossary(&fx, "G");

    let error = unlink_glossary(&fx.db, &fx.project_id, &g).unwrap_err();

    assert!(
        matches!(error, ProjectResourceError::GlossaryNotLinked { glossary_id, .. } if glossary_id == g),
        "{error:?}"
    );
}

#[test]
fn reprioritising_reorders_the_links_and_the_mirror() {
    let fx = fixture();
    let first = glossary(&fx, "First");
    let second = glossary(&fx, "Second");
    link_glossary(&fx.db, &fx.project_id, &first, None).unwrap();
    link_glossary(&fx.db, &fx.project_id, &second, None).unwrap();
    assert_eq!(
        glossary_mirror(&fx),
        vec![first.to_string(), second.to_string()]
    );

    set_glossary_link_priority(&fx.db, &fx.project_id, &second, -1).unwrap();

    assert_eq!(
        glossary_rows(&fx),
        vec![(second.to_string(), -1), (first.to_string(), 0)]
    );
    assert_eq!(
        glossary_mirror(&fx),
        vec![second.to_string(), first.to_string()],
        "the mirror follows the links' order"
    );
    assert_glossary_mirror_agrees(&fx);
}

#[test]
fn reprioritising_something_that_is_not_linked_fails_by_name() {
    let fx = fixture();
    let g = glossary(&fx, "G");

    let error = set_glossary_link_priority(&fx.db, &fx.project_id, &g, 0).unwrap_err();

    assert!(
        matches!(error, ProjectResourceError::GlossaryNotLinked { glossary_id, .. } if glossary_id == g),
        "{error:?}"
    );
}

/// The same rule that makes the TM mirror safe: when the two disagree, the
/// links win.
#[test]
fn when_the_glossary_mirror_disagrees_with_the_links_the_links_win() {
    let fx = fixture();
    let linked = glossary(&fx, "Linked");
    let stray = glossary(&fx, "Stray");
    link_glossary(&fx.db, &fx.project_id, &linked, None).unwrap();

    {
        let conn = fx.db.get().unwrap();
        conn.execute(
            "UPDATE projects SET settings = ?2 WHERE id = ?1",
            rusqlite::params![
                fx.project_id.to_string(),
                serde_json::json!({ "glossary_ids": [stray.to_string()] }).to_string()
            ],
        )
        .unwrap();
    }
    assert_eq!(
        glossary_mirror(&fx),
        vec![stray.to_string()],
        "the blob is wrong"
    );

    set_glossary_link_priority(&fx.db, &fx.project_id, &linked, 0).unwrap();

    assert_eq!(glossary_mirror(&fx), vec![linked.to_string()]);
    assert_glossary_mirror_agrees(&fx);
}

/// Each mirror is one field. Writing one must not disturb the other, or any
/// other setting.
#[test]
fn syncing_the_glossary_mirror_preserves_every_other_setting() {
    let fx = fixture();
    let tm = memory(&fx, "TM", TmType::Project);
    let g = glossary(&fx, "G");
    link_tm(&fx.db, &fx.project_id, &tm, None, false).unwrap();

    link_glossary(&fx.db, &fx.project_id, &g, None).unwrap();

    let conn = fx.db.get().unwrap();
    let raw: String = conn
        .query_row(
            "SELECT settings FROM projects WHERE id = ?",
            [fx.project_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    let settings: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(settings["tm_ids"], serde_json::json!([tm.to_string()]));
    assert_eq!(settings["glossary_ids"], serde_json::json!([g.to_string()]));
}

#[test]
fn the_glossary_resolver_returns_ids_in_priority_order() {
    let fx = fixture();
    let low = glossary(&fx, "Low");
    let high = glossary(&fx, "High");
    link_glossary(&fx.db, &fx.project_id, &high, Some(9)).unwrap();
    link_glossary(&fx.db, &fx.project_id, &low, Some(1)).unwrap();

    let conn = fx.db.get().unwrap();
    assert_eq!(
        project_glossary_ids(&conn, &fx.project_id).unwrap(),
        vec![low, high]
    );
}

// ============================================================
// L05-04 item 4: the glossary mirror is maintained
// ============================================================

/// Every operation, in one script, with the two checked after each step.
#[test]
fn every_glossary_operation_leaves_the_mirror_agreeing_with_the_links() {
    let fx = fixture();
    let a = glossary(&fx, "A");
    let b = glossary(&fx, "B");

    link_glossary(&fx.db, &fx.project_id, &a, None).unwrap();
    assert_glossary_mirror_agrees(&fx);
    link_glossary(&fx.db, &fx.project_id, &b, Some(0)).unwrap();
    assert_glossary_mirror_agrees(&fx);
    set_glossary_link_priority(&fx.db, &fx.project_id, &a, 5).unwrap();
    assert_glossary_mirror_agrees(&fx);
    unlink_glossary(&fx.db, &fx.project_id, &b).unwrap();
    assert_glossary_mirror_agrees(&fx);

    assert_eq!(glossary_mirror(&fx), vec![a.to_string()]);
}

/// A failed operation changes neither. The link write and the mirror write
/// share one transaction, so there is no window in which one landed.
#[test]
fn a_refused_glossary_operation_leaves_both_untouched() {
    let fx = fixture();
    let a = glossary(&fx, "A");
    link_glossary(&fx.db, &fx.project_id, &a, Some(2)).unwrap();
    let before_rows = glossary_rows(&fx);
    let before_mirror = glossary_mirror(&fx);

    link_glossary(&fx.db, &fx.project_id, &a, Some(0)).unwrap_err();
    unlink_glossary(&fx.db, &fx.project_id, &glossary(&fx, "Unlinked")).unwrap_err();

    assert_eq!(glossary_rows(&fx), before_rows);
    assert_eq!(glossary_mirror(&fx), before_mirror);
    assert_glossary_mirror_agrees(&fx);
}

/// Adoption derives links *from* the mirror, so the two agree afterwards
/// except where adoption deliberately skipped an id — a glossary the database
/// does not have. The links are right and the mirror is stale, which is
/// exactly the disagreement the rule covers: the next operation rewrites the
/// mirror from the links, and the ghost is gone.
#[test]
fn adoption_leaves_a_stale_mirror_that_the_next_operation_reconciles() {
    let fx = fixture();
    let real = glossary(&fx, "Real");
    let ghost = Uuid::new_v4();
    {
        let conn = fx.db.get().unwrap();
        conn.execute(
            "UPDATE projects SET settings = ?2 WHERE id = ?1",
            rusqlite::params![
                fx.project_id.to_string(),
                serde_json::json!({ "glossary_ids": [ghost.to_string(), real.to_string()] })
                    .to_string()
            ],
        )
        .unwrap();
        crate::db::migrations::adopt_settings_glossary_links(&conn).unwrap();
    }

    assert_eq!(glossary_rows(&fx), vec![(real.to_string(), 0)]);
    assert_eq!(
        glossary_mirror(&fx),
        vec![ghost.to_string(), real.to_string()],
        "adoption does not rewrite the blob it read"
    );

    set_glossary_link_priority(&fx.db, &fx.project_id, &real, 0).unwrap();

    assert_eq!(glossary_mirror(&fx), vec![real.to_string()]);
    assert_glossary_mirror_agrees(&fx);
}
