//! Segment commands

use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use crate::db::SegmentRepository;
use crate::models::{
    ActorId, OperationId, RevisionToken, Segment, SegmentNote, SegmentStatus, NoteType, TargetState,
};
use housecat_core::services::confirm::{
    confirm_segment as confirm_segment_service, ConfirmReceipt, ConfirmRequest,
};
use housecat_core::services::find_replace::{
    build_pattern, replace_in_project as replace_in_project_service, ReplaceOptions,
    SkippedReplacement,
};

/// Every desktop-originated find/replace edit is attributed to this actor,
/// the same one the desktop edit commands use.
const DESKTOP_ACTOR_ID: &str = "desktop:local";

use super::AppState;

#[tauri::command]
pub async fn get_segment(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<Segment>, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    repo.get_segment(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_segments_by_file(
    state: State<'_, AppState>,
    file_id: String,
) -> Result<Vec<Segment>, String> {
    let uuid = Uuid::parse_str(&file_id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    repo.list_segments_by_file(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_segments_by_project(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<Segment>, String> {
    let uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    repo.list_segments_by_project(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_segment_target(
    state: State<'_, AppState>,
    id: String,
    target: String,
    status: String,
) -> Result<(), String> {
    update_segment_target_inner(&state.db, &id, target, &status)
}

/// The body of the V1 `update_segment_target` command, testable without a
/// Tauri `State`.
pub(crate) fn update_segment_target_inner(
    db: &housecat_core::Database,
    id: &str,
    target: String,
    status: &str,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(id).map_err(|e| e.to_string())?;
    let segment_status = match status {
        "draft" => SegmentStatus::Draft,
        "translated" => SegmentStatus::Translated,
        "reviewed" => SegmentStatus::Reviewed,
        "approved" => SegmentStatus::Approved,
        "rejected" => SegmentStatus::Rejected,
        _ => SegmentStatus::Draft,
    };

    let repo = SegmentRepository::new(db);
    let current = repo
        .get_segment(&uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Segment not found")?;
    // The V1 wire is a string, so its lift is the V1 contract's: nonempty
    // text is present, empty text is absent. The one state that lift cannot
    // express is present-empty; writing "" over it would silently turn a
    // deliberate blank into "never translated", so that write is refused by
    // name, exactly as the V1 snapshot loader refuses to read such a row.
    let next = TargetState::from_legacy(target);
    if current.target_present && current.target.is_empty() && !next.is_present() {
        return Err(
            "legacy_state_unrepresentable: the segment holds a present-empty target;              use the schema-2 edit (apply_segment_edit_v2) to change it"
                .to_string(),
        );
    }
    repo.update_segment_target_state(&uuid, &next, segment_status)
        .map_err(|e| e.to_string())
}

/// What a desktop confirm did, on the wire.
///
/// A stale revision is a *conflict*, not a failure: the editor keeps the
/// translator's draft and says the row moved, exactly as it does for an edit
/// (`apply_segment_edit_v2` returns `ApplyOutcome::Conflict`). Reporting it as
/// an opaque error string would make the frontend parse prose to tell a
/// conflict from a broken database.
#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmOutcome {
    /// The confirm happened; the receipt says what it learned.
    Confirmed(ConfirmReceipt),
    /// The row is not at the revision the caller read. Nothing was written.
    Conflict {
        /// What the caller presented.
        expected: i64,
        /// What the row actually holds.
        actual: i64,
    },
}

/// Confirm a segment: mark it reviewed **and** file what it says in the
/// project memory, in one transaction.
///
/// This used to set a status and stop, which is why the central loop of a CAT
/// tool did not close: nothing a translator confirmed ever became reusable.
/// The whole operation lives in `services::confirm`; the CLI's
/// `segment confirm` and the MCP `segment_confirm` tool call the same
/// function with the same arguments, so the three cannot drift.
///
/// The receipt tells the caller whether a unit was learned, and when none was,
/// why — so the UI can say "filed to <memory>" or "confirmed; no project
/// memory to file it in" rather than guessing.
///
/// This is what the editor's Ctrl+Enter reaches now. `api.ts` used to route it
/// to `apply_segment_edit_v2` whenever it had a revision — which under Tauri
/// is always — so the one place a translator actually confirms was the one
/// place confirm-to-TM could not be reached from.
#[tauri::command]
pub async fn confirm_segment(
    state: State<'_, AppState>,
    id: String,
    expected_revision: Option<i64>,
) -> Result<ConfirmOutcome, String> {
    confirm_segment_outcome(&state.db, &id, expected_revision)
}

/// The command body, testable without a Tauri `State`.
pub(crate) fn confirm_segment_outcome(
    db: &housecat_core::Database,
    id: &str,
    expected_revision: Option<i64>,
) -> Result<ConfirmOutcome, String> {
    let uuid = Uuid::parse_str(id).map_err(|e| e.to_string())?;
    match confirm_segment_service(
        db,
        &ConfirmRequest {
            target: None,
            segment_id: uuid,
            actor_id: ActorId(DESKTOP_ACTOR_ID.to_string()),
            operation_id: OperationId(Uuid::new_v4()),
            expected_revision: expected_revision.map(RevisionToken),
            policy: None,
        },
    ) {
        Ok(receipt) => Ok(ConfirmOutcome::Confirmed(receipt)),
        Err(housecat_core::services::confirm::ConfirmError::RevisionConflict {
            expected,
            actual,
            ..
        }) => Ok(ConfirmOutcome::Conflict { expected, actual }),
        Err(error) => Err(error.to_string()),
    }
}

/// The receipt form of the same call, for tests that want the confirm to
/// fail loudly rather than come back as a `Conflict` variant.
#[cfg(test)]
pub(crate) fn confirm_segment_inner(
    db: &housecat_core::Database,
    id: &str,
    expected_revision: Option<i64>,
) -> Result<ConfirmReceipt, String> {
    let uuid = Uuid::parse_str(id).map_err(|e| e.to_string())?;
    confirm_segment_service(
        db,
        &ConfirmRequest {
            target: None,
            segment_id: uuid,
            actor_id: ActorId(DESKTOP_ACTOR_ID.to_string()),
            operation_id: OperationId(Uuid::new_v4()),
            expected_revision: expected_revision.map(RevisionToken),
            policy: None,
        },
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn lock_segment(
    state: State<'_, AppState>,
    id: String,
    locked: bool,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    repo.set_segment_locked(&uuid, locked).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_segment_with_context(
    state: State<'_, AppState>,
    id: String,
) -> Result<SegmentWithContext, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    
    let result = repo.get_segment_with_context(&uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Segment not found")?;
    
    Ok(SegmentWithContext {
        previous: result.0,
        current: result.1,
        next: result.2,
    })
}

#[derive(serde::Serialize)]
pub struct SegmentWithContext {
    pub previous: Option<Segment>,
    pub current: Segment,
    pub next: Option<Segment>,
}

#[tauri::command]
pub async fn add_segment_note(
    state: State<'_, AppState>,
    segment_id: String,
    content: String,
    note_type: String,
) -> Result<SegmentNote, String> {
    let uuid = Uuid::parse_str(&segment_id).map_err(|e| e.to_string())?;
    
    let note_kind = match note_type.as_str() {
        "instruction" => NoteType::Instruction,
        "warning" => NoteType::Warning,
        "context" => NoteType::Context,
        _ => NoteType::Comment,
    };
    
    let note = SegmentNote::new(content, note_kind);
    let repo = SegmentRepository::new(&state.db);
    repo.add_segment_note(&uuid, &note).map_err(|e| e.to_string())?;
    
    Ok(note)
}

#[tauri::command]
pub async fn get_segment_notes(
    state: State<'_, AppState>,
    segment_id: String,
) -> Result<Vec<SegmentNote>, String> {
    let uuid = Uuid::parse_str(&segment_id).map_err(|e| e.to_string())?;
    let repo = SegmentRepository::new(&state.db);
    
    let segment = repo.get_segment(&uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Segment not found")?;
    
    Ok(segment.notes)
}

/// Find and replace settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FindReplaceSettings {
    /// Text to find
    pub find_text: String,
    /// Text to replace with
    pub replace_text: String,
    /// Use regex pattern
    pub use_regex: bool,
    /// Case sensitive search
    pub case_sensitive: bool,
    /// Search in source (false = target only)
    pub search_in_source: bool,
    /// Search in target
    pub search_in_target: bool,
    /// Only search untranslated segments
    pub only_untranslated: bool,
    /// Preview only (don't apply changes)
    pub preview_only: bool,
}

/// Result of find operation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FindMatch {
    pub segment_id: String,
    pub segment_number: u32,
    pub field: String, // "source" or "target"
    pub match_text: String,
    pub context_before: String,
    pub context_after: String,
}

/// Result of find/replace operation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FindReplaceResult {
    pub matches: Vec<FindMatch>,
    pub total_matches: u32,
    pub replaced_count: u32,
    pub segments_affected: u32,
}

#[tauri::command]
pub async fn find_in_project(
    state: State<'_, AppState>,
    project_id: String,
    settings: FindReplaceSettings,
) -> Result<FindReplaceResult, String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;
    
    let segment_repo = SegmentRepository::new(&state.db);
    let segments = segment_repo.list_segments_by_project(&project_uuid)
        .map_err(|e| e.to_string())?;
    
    let pattern = build_pattern(&settings.find_text, settings.use_regex, settings.case_sensitive)
        .map_err(|e| format!("Invalid pattern: {e}"))?;
    
    let mut matches = Vec::new();
    let mut segments_with_matches = std::collections::HashSet::new();
    
    for segment in &segments {
        // "Untranslated" is presence, not text: a present target — a
        // deliberately blanked line included — is translated.
        if settings.only_untranslated && segment.target_present {
            continue;
        }
        
        // Search in source
        if settings.search_in_source {
            for mat in pattern.find_iter(&segment.source) {
                let start = mat.start().saturating_sub(30);
                let end = (mat.end() + 30).min(segment.source.len());
                
                matches.push(FindMatch {
                    segment_id: segment.id.to_string(),
                    segment_number: segment.index,
                    field: "source".to_string(),
                    match_text: mat.as_str().to_string(),
                    context_before: segment.source[start..mat.start()].to_string(),
                    context_after: segment.source[mat.end()..end].to_string(),
                });
                segments_with_matches.insert(segment.id);
            }
        }
        
        // Search in target
        if settings.search_in_target {
            for mat in pattern.find_iter(&segment.target) {
                let start = mat.start().saturating_sub(30);
                let end = (mat.end() + 30).min(segment.target.len());
                
                matches.push(FindMatch {
                    segment_id: segment.id.to_string(),
                    segment_number: segment.index,
                    field: "target".to_string(),
                    match_text: mat.as_str().to_string(),
                    context_before: segment.target[start..mat.start()].to_string(),
                    context_after: segment.target[mat.end()..end].to_string(),
                });
                segments_with_matches.insert(segment.id);
            }
        }
    }
    
    Ok(FindReplaceResult {
        total_matches: matches.len() as u32,
        segments_affected: segments_with_matches.len() as u32,
        replaced_count: 0,
        matches,
    })
}

/// Project-wide replacement through `services::find_replace::replace_in_project`:
/// every changed segment is a journaled schema-2 edit carrying the exact
/// presence pair, so a replacement that empties a target leaves it
/// present-empty (`("", 1)`), absent targets are never touched, and nothing
/// here calls a string-only repository bridge. Source text is never modified.
#[tauri::command]
pub async fn replace_in_project(
    state: State<'_, AppState>,
    project_id: String,
    settings: FindReplaceSettings,
) -> Result<FindReplaceResult, String> {
    replace_in_project_inner(&state.db, &project_id, &settings)
}

/// The body of `replace_in_project`, testable without a Tauri `State`.
pub(crate) fn replace_in_project_inner(
    db: &housecat_core::Database,
    project_id: &str,
    settings: &FindReplaceSettings,
) -> Result<FindReplaceResult, String> {
    let project_uuid = Uuid::parse_str(project_id).map_err(|e| e.to_string())?;
    let pattern = build_pattern(&settings.find_text, settings.use_regex, settings.case_sensitive)
        .map_err(|e| format!("Invalid pattern: {e}"))?;
    if !settings.search_in_target {
        return Ok(FindReplaceResult {
            matches: vec![],
            total_matches: 0,
            replaced_count: 0,
            segments_affected: 0,
        });
    }
    let report = replace_in_project_service(
        db,
        &ActorId(DESKTOP_ACTOR_ID.to_string()),
        project_uuid,
        &pattern,
        &settings.replace_text,
        ReplaceOptions {
            only_untranslated: settings.only_untranslated,
        },
    )
    .map_err(|e| e.to_string())?;

    let mut matches: Vec<FindMatch> = report
        .applied
        .iter()
        .map(|applied| FindMatch {
            segment_id: applied.segment_id.to_string(),
            segment_number: applied.segment_index,
            field: "target".to_string(),
            match_text: settings.find_text.clone(),
            context_before: "".to_string(),
            context_after: format!("→ {}", applied.after_target),
        })
        .collect();
    for skipped in &report.skipped {
        let (segment_id, segment_number, why) = match skipped {
            SkippedReplacement::Conflict { segment_id, segment_index } => {
                (segment_id, segment_index, "conflict".to_string())
            }
            SkippedReplacement::Rejected { segment_id, segment_index, code, .. } => {
                (segment_id, segment_index, code.clone())
            }
        };
        matches.push(FindMatch {
            segment_id: segment_id.to_string(),
            segment_number: *segment_number,
            field: "target".to_string(),
            match_text: settings.find_text.clone(),
            context_before: "".to_string(),
            context_after: format!("skipped: {why}"),
        });
    }

    Ok(FindReplaceResult {
        total_matches: report.replaced_matches(),
        segments_affected: report.applied.len() as u32,
        replaced_count: report.replaced_matches(),
        matches,
    })
}

#[cfg(test)]
mod tests {
    //! Packet L00-02, item 1: the desktop find/replace and the V1 target
    //! writer persist presence honestly. Every assertion reads rows back.

    use super::*;
    use rusqlite::params;

    fn seed(db: &housecat_core::Database) -> Uuid {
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
        for (idx, target, present) in [(0, "x", true), (1, "", false), (2, "", true)] {
            conn.execute(
                "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
                 VALUES (?,?,?,?,'source',?,?,'draft','[]','{}',0)",
                params![Uuid::new_v4().to_string(), file.to_string(), project.to_string(), idx, target, present],
            )
            .unwrap();
        }
        project
    }

    fn rows(db: &housecat_core::Database, project: Uuid) -> Vec<(i64, String, i64, i64)> {
        let conn = db.get().unwrap();
        let mut statement = conn
            .prepare("SELECT idx, target, target_present, edit_revision FROM segments WHERE project_id = ? ORDER BY idx")
            .unwrap();
        let rows = statement
            .query_map([project.to_string()], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        rows
    }

    fn settings(find: &str, replace: &str) -> FindReplaceSettings {
        FindReplaceSettings {
            find_text: find.into(),
            replace_text: replace.into(),
            use_regex: false,
            case_sensitive: true,
            search_in_source: false,
            search_in_target: true,
            only_untranslated: false,
            preview_only: false,
        }
    }

    #[test]
    fn replace_in_project_persists_present_empty_and_leaves_absent_rows_alone() {
        let db = housecat_core::Database::in_memory().unwrap();
        let project = seed(&db);
        let result = replace_in_project_inner(&db, &project.to_string(), &settings("x", "")).unwrap();
        assert_eq!(result.replaced_count, 1);
        assert_eq!(result.segments_affected, 1);
        assert_eq!(
            rows(&db, project),
            vec![
                (0, String::new(), 1, 1),
                (1, String::new(), 0, 0),
                (2, String::new(), 1, 0),
            ],
            "x -> (\"\", 1) with one revision step; absent and present-empty rows untouched"
        );
        // The write is journaled: one schema-2 operation by the desktop actor.
        let conn = db.get().unwrap();
        let (count, actor, schema): (i64, String, i64) = conn
            .query_row(
                "SELECT COUNT(*), MIN(actor_id), MIN(request_schema) FROM operations",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!((count, actor.as_str(), schema), (1, "desktop:local", 2));
    }

    #[test]
    fn v1_update_target_lifts_by_the_v1_contract_and_refuses_to_reinterpret_present_empty() {
        let db = housecat_core::Database::in_memory().unwrap();
        let project = seed(&db);
        let conn = db.get().unwrap();
        let ids: Vec<String> = conn
            .prepare("SELECT id FROM segments WHERE project_id = ? ORDER BY idx")
            .unwrap()
            .query_map([project.to_string()], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        drop(conn);
        // Nonempty text is present; empty text over a nonempty target is absent.
        update_segment_target_inner(&db, &ids[1], "filled".into(), "translated").unwrap();
        update_segment_target_inner(&db, &ids[0], String::new(), "draft").unwrap();
        // "" over a present-empty row is refused by name; the row is unchanged.
        let error = update_segment_target_inner(&db, &ids[2], String::new(), "draft").unwrap_err();
        assert!(error.starts_with("legacy_state_unrepresentable"), "{error}");
        assert_eq!(
            rows(&db, project),
            vec![
                (0, String::new(), 0, 0),
                (1, "filled".into(), 1, 0),
                (2, String::new(), 1, 0),
            ]
        );
    }

    // ---------------------------------------------------------
    // L04-05 item 3: the desktop confirm reaches the confirm
    // service, and the rows say what it wrote.
    // ---------------------------------------------------------

    /// A project, a file, a linked writable project TM, and one translated
    /// segment. Returns `(segment_id, tm_id)`.
    fn seed_confirmable(db: &housecat_core::Database) -> (Uuid, Uuid) {
        let project = Uuid::new_v4();
        let file = Uuid::new_v4();
        let tm = Uuid::new_v4();
        let segment = Uuid::new_v4();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?,'JA','ja-JP','en-US','.','{}')",
            [project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?,?,'f.txt','txt','f.txt')",
            params![file.to_string(), project.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO translation_memories (id,name,tm_type,source_lang,target_lang,created_at,modified_at,entry_count)
             VALUES (?,'Project TM','project','ja-JP','en-US','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z',0)",
            [tm.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_tm_links (project_id,tm_id,priority,read_only) VALUES (?,?,0,0)",
            params![project.to_string(), tm.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
             VALUES (?,?,?,0,'きらい','I hate you.',1,'translated','[]','{}',0)",
            params![segment.to_string(), file.to_string(), project.to_string()],
        )
        .unwrap();
        (segment, tm)
    }

    /// Every column of every unit, stringified — the row dump the packet asks
    /// for, so an assertion is about what is stored rather than what was
    /// returned.
    fn unit_rows(db: &housecat_core::Database) -> Vec<std::collections::HashMap<String, String>> {
        let conn = db.get().unwrap();
        let mut stmt = conn
            .prepare("SELECT * FROM translation_units ORDER BY created_at, id")
            .unwrap();
        let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
        stmt.query_map([], |row| {
            let mut out = std::collections::HashMap::new();
            for (i, name) in names.iter().enumerate() {
                let value = match row.get_ref(i)? {
                    rusqlite::types::ValueRef::Null => "NULL".to_string(),
                    rusqlite::types::ValueRef::Integer(v) => v.to_string(),
                    rusqlite::types::ValueRef::Real(v) => v.to_string(),
                    rusqlite::types::ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned(),
                    rusqlite::types::ValueRef::Blob(b) => format!("<blob {}>", b.len()),
                };
                out.insert(name.clone(), value);
            }
            Ok(out)
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
    }

    /// The same project as `seed_confirmable`, but recorded the way every
    /// project in the wild actually is: memories named only in
    /// `settings.tm_ids`, `project_tm_links` empty. Opening the database
    /// adopts them. Returns `(segment_id, tm_id)`.
    fn seed_legacy_confirmable(db: &housecat_core::Database) -> (Uuid, Uuid) {
        let project = Uuid::new_v4();
        let file = Uuid::new_v4();
        let tm = Uuid::new_v4();
        let segment = Uuid::new_v4();
        {
            let conn = db.get().unwrap();
            conn.execute(
                "INSERT INTO translation_memories (id,name,tm_type,source_lang,target_lang,created_at,modified_at,entry_count)
                 VALUES (?,'Project TM','project','ja-JP','en-US','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z',0)",
                [tm.to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?,'JA','ja-JP','en-US','.',?)",
                params![
                    project.to_string(),
                    serde_json::json!({ "tm_ids": [tm.to_string()] }).to_string()
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?,?,'f.txt','txt','f.txt')",
                params![file.to_string(), project.to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present,status,notes,metadata,edit_revision)
                 VALUES (?,?,?,0,'きらい','I hate you.',1,'translated','[]','{}',0)",
                params![segment.to_string(), file.to_string(), project.to_string()],
            )
            .unwrap();
            let links: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM project_tm_links WHERE project_id = ?",
                    [project.to_string()],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(links, 0, "before: no link rows at all");
        }
        housecat_core::db::run_migrations(db).unwrap();
        (segment, tm)
    }

    /// The end-to-end assertion L04-05 could not make, through the desktop
    /// adapter: a project that has only ever recorded its memories in the
    /// settings blob adopts them on open, and the desktop confirm then
    /// actually learns a unit in it.
    #[test]
    fn the_desktop_confirm_learns_in_an_adopted_pre_existing_project() {
        let db = housecat_core::Database::in_memory().unwrap();
        let (segment, tm) = seed_legacy_confirmable(&db);

        let outcome = confirm_segment_outcome(&db, &segment.to_string(), Some(0)).unwrap();

        match outcome {
            ConfirmOutcome::Confirmed(receipt) => {
                assert!(receipt.learned, "{receipt:?}");
                assert_eq!(receipt.tm.as_ref().unwrap().tm_id, tm);
            }
            other => panic!("{other:?}"),
        }
        let units = unit_rows(&db);
        assert_eq!(units.len(), 1, "{units:?}");
        assert_eq!(units[0]["tm_id"], tm.to_string());
        assert_eq!(units[0]["target"], "I hate you.");
        assert_eq!(units[0]["created_by"], "desktop:local");
    }

    #[test]
    fn the_desktop_confirm_learns_one_unit_in_the_project_tm() {
        let db = housecat_core::Database::in_memory().unwrap();
        let (segment, tm) = seed_confirmable(&db);

        let receipt = confirm_segment_inner(&db, &segment.to_string(), Some(0)).unwrap();

        assert!(receipt.status_changed);
        assert!(receipt.learned);
        assert_eq!(receipt.tm.as_ref().unwrap().tm_id, tm);

        let units = unit_rows(&db);
        assert_eq!(units.len(), 1, "{units:?}");
        assert_eq!(units[0]["tm_id"], tm.to_string());
        assert_eq!(units[0]["source"], "きらい");
        assert_eq!(units[0]["target"], "I hate you.");
        assert_eq!(units[0]["origin"], "confirm");
        assert_eq!(units[0]["created_by"], "desktop:local");
        let props: std::collections::HashMap<String, String> =
            serde_json::from_value(
                serde_json::from_str::<serde_json::Value>(&units[0]["metadata"]).unwrap()
                    ["properties"]
                    .clone(),
            )
            .unwrap();
        assert_eq!(props["confirm.segment_id"], segment.to_string());
        assert_eq!(props["confirm.revision"], "1");
        assert!(props.contains_key("confirm.operation_id"));
        assert!(props.contains_key("confirm.file_id"));

        let conn = db.get().unwrap();
        let status: String = conn
            .query_row(
                "SELECT status FROM segments WHERE id = ?",
                [segment.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(status, "reviewed");
    }

    /// A stale revision is a conflict, and nothing is written — neither the
    /// status nor a unit.
    #[test]
    fn a_desktop_confirm_at_a_stale_revision_writes_nothing() {
        let db = housecat_core::Database::in_memory().unwrap();
        let (segment, _) = seed_confirmable(&db);

        let error = confirm_segment_inner(&db, &segment.to_string(), Some(9)).unwrap_err();
        assert!(error.contains("revision"), "{error}");

        // The command body reports the same thing as a structured conflict,
        // so the editor can keep the draft instead of parsing prose.
        let outcome = confirm_segment_outcome(&db, &segment.to_string(), Some(9)).unwrap();
        assert!(
            matches!(
                outcome,
                ConfirmOutcome::Conflict {
                    expected: 9,
                    actual: 0
                }
            ),
            "{outcome:?}"
        );

        assert!(unit_rows(&db).is_empty());
        let conn = db.get().unwrap();
        let status: String = conn
            .query_row(
                "SELECT status FROM segments WHERE id = ?",
                [segment.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(status, "translated");
    }
}
