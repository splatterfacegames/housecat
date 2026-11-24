//! The target-presence rule for find/replace (packet L08-03).
//!
//! Find/replace edits target *text*; it never decides whether a target
//! exists. The proposal's named rule:
//!
//! > find/replace skips absent targets and preserves presence when replacement
//! > turns a present nonempty target into present-empty.
//!
//! This module is that rule in one place. [`replace_in_target`] is deliberately
//! pure — it takes a segment and a compiled pattern and returns the next
//! [`TargetState`] or `None`. [`replace_in_project`] (packet L00-02, item 1)
//! is the one loop the desktop command, the CLI subcommand and the MCP tool
//! call: every replacement is persisted through the schema-2 edit service as
//! its own revision-checked, journaled operation carrying the exact pair, so
//! `"x"` → `""` lands as `("", 1)` on every surface and never through a
//! string-only repository bridge.

use regex::Regex;
use serde::Serialize;
use uuid::Uuid;

use crate::db::{Commit, Database, DbError, SegmentRepository};
use crate::models::operation_v2::TargetState;
use crate::models::{
    ActorId, ApplyOutcome, EditSegmentRequestV2, OperationId, RevisionToken, Segment,
    SegmentPatchV2, TargetChangeV2,
};
use crate::services::edit::{apply_edit_v2_with, EditServiceError};

/// Outcome of applying a replacement to one segment's target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    /// How many matches the pattern found in the target text.
    pub match_count: u32,
    /// The target after replacement. Presence is carried over from the
    /// segment unchanged: a present target that becomes `""` is present-empty.
    pub next: TargetState,
}

/// Apply `pattern` → `replacement` to a segment's target text.
///
/// Returns `None` when the segment is not a candidate: its target is absent
/// (there is no text to search, and writing `""` would silently turn "never
/// translated" into "deliberately blank"), or the pattern does not match.
/// The caller decides about locked segments and search scope; those are
/// policy, not the presence rule.
pub fn replace_in_target(
    segment: &Segment,
    pattern: &Regex,
    replacement: &str,
) -> Option<Replacement> {
    if !segment.target_present {
        return None;
    }
    let match_count = pattern.find_iter(&segment.target).count() as u32;
    if match_count == 0 {
        return None;
    }
    let text = pattern.replace_all(&segment.target, replacement).into_owned();
    Some(Replacement {
        match_count,
        next: TargetState::present(text),
    })
}

/// Build the search pattern the three adapters agree on: a literal is
/// escaped, a regex is taken verbatim, and case-insensitivity is the `(?i)`
/// flag.
pub fn build_pattern(find: &str, use_regex: bool, case_sensitive: bool) -> Result<Regex, regex::Error> {
    let body = if use_regex { find.to_owned() } else { regex::escape(find) };
    if case_sensitive {
        Regex::new(&body)
    } else {
        Regex::new(&format!("(?i){body}"))
    }
}

/// Which segments a project-wide replacement may touch. Locked segments are
/// always skipped (the edit service would refuse them anyway); a caller that
/// only wants untranslated rows gets none, because an absent target has no
/// text to replace and a present one is translated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReplaceOptions {
    /// Restrict to untranslated segments (absent targets). With the presence
    /// rule this selects nothing to replace; it is honoured, not guessed.
    pub only_untranslated: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum FindReplaceError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error(transparent)]
    Edit(#[from] EditServiceError),
}

/// One persisted replacement: the operation that wrote it and the pair it
/// left behind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppliedReplacement {
    pub operation_id: OperationId,
    pub segment_id: Uuid,
    pub segment_index: u32,
    pub match_count: u32,
    pub before_target: String,
    pub before_target_present: bool,
    pub after_target: String,
    pub after_target_present: bool,
    pub revision: i64,
}

/// A segment the pattern matched but the edit service would not change:
/// its revision moved between the read and the write (`conflict`), or the
/// service rejected the edit (`rejected` with its code).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkippedReplacement {
    Conflict { segment_id: Uuid, segment_index: u32 },
    Rejected { segment_id: Uuid, segment_index: u32, code: String, message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct ReplaceReport {
    pub applied: Vec<AppliedReplacement>,
    pub skipped: Vec<SkippedReplacement>,
}

impl ReplaceReport {
    pub fn replaced_matches(&self) -> u32 {
        self.applied.iter().map(|r| r.match_count).sum()
    }
}

/// One place `pattern` matched in a segment's target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundMatch {
    pub segment_id: Uuid,
    pub segment_index: u32,
    pub matched: String,
}

/// Every match of `pattern` in the targets of `project_id`, in segment order.
/// Reads only.
pub fn find_in_project(
    db: &Database,
    project_id: Uuid,
    pattern: &Regex,
) -> Result<Vec<FoundMatch>, DbError> {
    let segments = SegmentRepository::new(db).list_segments_by_project(&project_id)?;
    Ok(segments
        .iter()
        .flat_map(|segment| {
            pattern.find_iter(&segment.target).map(|found| FoundMatch {
                segment_id: segment.id,
                segment_index: segment.index,
                matched: found.as_str().to_string(),
            })
        })
        .collect())
}

/// Replace `pattern` with `replacement` in every eligible target of
/// `project_id`. Each changed segment is one schema-2 edit operation with a
/// fresh operation ID, attributed to `actor`, revision-checked against the
/// row as read. Absent targets are never candidates; a present target that
/// empties stays present-empty. Nothing here writes a segment directly.
pub fn replace_in_project(
    db: &Database,
    actor: &ActorId,
    project_id: Uuid,
    pattern: &Regex,
    replacement: &str,
    options: ReplaceOptions,
) -> Result<ReplaceReport, FindReplaceError> {
    replace_in_project_with(db, actor, project_id, pattern, replacement, options, Commit::Write)
}

/// [`replace_in_project`], kept or rolled back. With [`Commit::RollBack`]
/// every edit runs through the edit service and is rolled back, so the report
/// lists exactly the replacements and skips a real run would produce.
pub fn replace_in_project_with(
    db: &Database,
    actor: &ActorId,
    project_id: Uuid,
    pattern: &Regex,
    replacement: &str,
    options: ReplaceOptions,
    commit: Commit,
) -> Result<ReplaceReport, FindReplaceError> {
    let segments = SegmentRepository::new(db).list_segments_by_project(&project_id)?;
    let mut report = ReplaceReport::default();
    for segment in &segments {
        if segment.locked {
            continue;
        }
        if options.only_untranslated && segment.target_present {
            continue;
        }
        let Some(next) = replace_in_target(segment, pattern, replacement) else {
            continue;
        };
        let operation_id = OperationId(Uuid::new_v4());
        let outcome = apply_edit_v2_with(
            db,
            &EditSegmentRequestV2 {
                operation_id,
                actor_id: actor.clone(),
                segment_id: segment.id,
                expected_revision: RevisionToken(segment.revision),
                patch: SegmentPatchV2 {
                    target: TargetChangeV2::Set(next.next.target().to_owned()),
                    ..SegmentPatchV2::default()
                },
                draft_key: None,
            },
            None,
            commit,
        )?;
        match outcome {
            ApplyOutcome::Applied { value, .. } => report.applied.push(AppliedReplacement {
                operation_id,
                segment_id: segment.id,
                segment_index: segment.index,
                match_count: next.match_count,
                before_target: segment.target.clone(),
                before_target_present: segment.target_present,
                after_target: value.segment.target.clone(),
                after_target_present: value.segment.target_present,
                revision: value.segment.revision.0,
            }),
            ApplyOutcome::Conflict { .. } => report.skipped.push(SkippedReplacement::Conflict {
                segment_id: segment.id,
                segment_index: segment.index,
            }),
            ApplyOutcome::Rejected { code, message } => {
                report.skipped.push(SkippedReplacement::Rejected {
                    segment_id: segment.id,
                    segment_index: segment.index,
                    code,
                    message,
                })
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn segment(state: TargetState) -> Segment {
        let mut segment = Segment::new(Uuid::new_v4(), Uuid::new_v4(), 0, "x".into());
        segment.set_target_state(state);
        segment
    }

    #[test]
    fn replacement_that_empties_a_present_target_keeps_it_present() {
        let segment = segment(TargetState::present("x".into()));
        let pattern = Regex::new("x").unwrap();
        let outcome = replace_in_target(&segment, &pattern, "").unwrap();
        assert_eq!(outcome.match_count, 1);
        assert_eq!(outcome.next, TargetState::present(String::new()), "(\"\", 1) not (\"\", 0)");
    }

    #[test]
    fn absent_targets_are_skipped_even_when_the_pattern_matches_empty() {
        let segment = segment(TargetState::absent());
        let pattern = Regex::new("^$").unwrap();
        assert!(pattern.is_match(""), "the pattern would match an empty string");
        assert!(replace_in_target(&segment, &pattern, "filled").is_none());
    }

    #[test]
    fn present_empty_targets_stay_present_empty() {
        let segment = segment(TargetState::present(String::new()));
        let pattern = Regex::new("^$").unwrap();
        let outcome = replace_in_target(&segment, &pattern, "").unwrap();
        assert_eq!(outcome.next, TargetState::present(String::new()));
    }

    #[test]
    fn nonmatching_targets_are_untouched() {
        let segment = segment(TargetState::present("hello".into()));
        let pattern = Regex::new("zzz").unwrap();
        assert!(replace_in_target(&segment, &pattern, "").is_none());
    }

    #[test]
    fn ordinary_replacement_counts_matches_and_keeps_presence() {
        let segment = segment(TargetState::present("a-b-c".into()));
        let pattern = Regex::new("-").unwrap();
        let outcome = replace_in_target(&segment, &pattern, "+").unwrap();
        assert_eq!(outcome.match_count, 2);
        assert_eq!(outcome.next, TargetState::present("a+b+c".into()));
    }
}

#[cfg(test)]
mod project_tests {
    //! `replace_in_project` (packet L00-02, item 1): every assertion reads
    //! the `segments` and `operations` rows back, never the report alone.

    use rusqlite::params;
    use uuid::Uuid;

    use super::*;
    use crate::db::Database;
    use crate::services::edit::apply_edit_v2;

    fn seed(db: &Database) -> (Uuid, Uuid) {
        let project = Uuid::new_v4();
        let file = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?,'FR','en','fr','.','{}')",
            [project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?,?,'f.json','json','f.json')",
            params![file.to_string(), project.to_string()],
        )
        .unwrap();
        (project, file)
    }

    fn insert(db: &Database, project: Uuid, file: Uuid, idx: u32, target: &str, present: bool, locked: bool) -> Uuid {
        let id = Uuid::new_v4();
        db.get()
            .unwrap()
            .execute(
                "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present,status,locked,notes,metadata,edit_revision)
                 VALUES (?,?,?,?,'source',?,?,'draft',?,'[]','{}',0)",
                params![id.to_string(), file.to_string(), project.to_string(), idx, target, present, locked],
            )
            .unwrap();
        id
    }

    fn pair(db: &Database, id: Uuid) -> (String, i64, i64) {
        db.get()
            .unwrap()
            .query_row(
                "SELECT target, target_present, edit_revision FROM segments WHERE id = ?",
                [id.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap()
    }

    fn operations(db: &Database) -> Vec<(String, String, i64)> {
        let conn = db.get().unwrap();
        let mut statement = conn
            .prepare("SELECT id, kind, request_schema FROM operations ORDER BY created_at, id")
            .unwrap();
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        rows
    }

    #[test]
    fn emptying_a_present_target_persists_present_empty_through_a_journaled_v2_edit() {
        let db = Database::in_memory().unwrap();
        let (project, file) = seed(&db);
        let x = insert(&db, project, file, 0, "x", true, false);
        let absent = insert(&db, project, file, 1, "", false, false);
        let locked = insert(&db, project, file, 2, "x", true, true);
        let untouched = insert(&db, project, file, 3, "hello", true, false);
        let pattern = build_pattern("x", false, true).unwrap();
        let report = replace_in_project(
            &db,
            &ActorId("test:find-replace".into()),
            project,
            &pattern,
            "",
            ReplaceOptions::default(),
        )
        .unwrap();

        assert_eq!(report.applied.len(), 1);
        assert!(report.skipped.is_empty());
        assert_eq!(report.applied[0].segment_id, x);
        assert_eq!(report.applied[0].match_count, 1);
        assert_eq!(
            (report.applied[0].after_target.as_str(), report.applied[0].after_target_present),
            ("", true)
        );
        // The row: ("", 1), revision moved by exactly the one edit.
        assert_eq!(pair(&db, x), (String::new(), 1, 1));
        // Absent, locked and non-matching rows are byte-unchanged.
        assert_eq!(pair(&db, absent), (String::new(), 0, 0));
        assert_eq!(pair(&db, locked), ("x".into(), 1, 0));
        assert_eq!(pair(&db, untouched), ("hello".into(), 1, 0));
        // Exactly one operation, schema 2, and it is the report's.
        let operations = operations(&db);
        assert_eq!(operations.len(), 1);
        assert_eq!(operations[0].0, report.applied[0].operation_id.0.to_string());
        assert_eq!(operations[0].1, "edit_segment");
        assert_eq!(operations[0].2, 2);
    }

    #[test]
    fn an_absent_target_is_never_a_candidate_even_when_the_pattern_matches_empty() {
        let db = Database::in_memory().unwrap();
        let (project, file) = seed(&db);
        let absent = insert(&db, project, file, 0, "", false, false);
        let pattern = build_pattern("^$", true, true).unwrap();
        let report = replace_in_project(
            &db,
            &ActorId("test:find-replace".into()),
            project,
            &pattern,
            "filled",
            ReplaceOptions::default(),
        )
        .unwrap();
        assert!(report.applied.is_empty() && report.skipped.is_empty());
        assert_eq!(pair(&db, absent), (String::new(), 0, 0));
        assert!(operations(&db).is_empty(), "no operation for a non-candidate");
    }

    #[test]
    fn only_untranslated_selects_nothing_because_absent_targets_have_no_text() {
        let db = Database::in_memory().unwrap();
        let (project, file) = seed(&db);
        let x = insert(&db, project, file, 0, "x", true, false);
        let pattern = build_pattern("x", false, false).unwrap();
        let report = replace_in_project(
            &db,
            &ActorId("test:find-replace".into()),
            project,
            &pattern,
            "y",
            ReplaceOptions { only_untranslated: true },
        )
        .unwrap();
        assert!(report.applied.is_empty());
        assert_eq!(pair(&db, x), ("x".into(), 1, 0));
    }

    #[test]
    fn a_stale_revision_conflicts_and_writes_nothing_while_the_loop_reads_live_revisions() {
        let db = Database::in_memory().unwrap();
        let (project, file) = seed(&db);
        let x = insert(&db, project, file, 0, "x", true, false);
        // Move the revision under the loop: list, then bump, then replace.
        // `replace_in_project` lists first, so bump before calling it with a
        // pattern that still matches the listed text.
        db.get()
            .unwrap()
            .execute("UPDATE segments SET edit_revision = 5 WHERE id = ?", [x.to_string()])
            .unwrap();
        // The listed revision is now 5 as well, so this replacement applies;
        // the conflict path is exercised by a stale expected revision below.
        let pattern = build_pattern("x", false, true).unwrap();
        let outcome = apply_edit_v2(
            &db,
            &EditSegmentRequestV2 {
                operation_id: OperationId(Uuid::new_v4()),
                actor_id: ActorId("test:find-replace".into()),
                segment_id: x,
                expected_revision: RevisionToken(4),
                patch: SegmentPatchV2 {
                    target: TargetChangeV2::Set(String::new()),
                    ..SegmentPatchV2::default()
                },
                draft_key: None,
            },
        )
        .unwrap();
        assert!(matches!(outcome, ApplyOutcome::Conflict { .. }));
        assert_eq!(pair(&db, x), ("x".into(), 1, 5), "a conflict writes nothing");
        let report = replace_in_project(
            &db,
            &ActorId("test:find-replace".into()),
            project,
            &pattern,
            "",
            ReplaceOptions::default(),
        )
        .unwrap();
        assert_eq!(report.applied.len(), 1);
        assert_eq!(pair(&db, x), (String::new(), 1, 6));
    }
}
