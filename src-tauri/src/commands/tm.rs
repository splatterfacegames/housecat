//! Translation Memory commands

use serde::Deserialize;
use tauri::State;
use uuid::Uuid;

use crate::db::TmRepository;
use crate::models::{LanguageCode, TmMatch, TmType, TranslationMemory, TranslationUnit};
use housecat_core::db::tm_repo::ProjectTmLink;
use housecat_core::services::project_resources;
use housecat_core::services::tm_match::{self, ConcordanceQuery, TmMatchQuery};

use super::AppState;

/// The desktop wire shape for a TM lookup.
///
/// It stays camelCase and separate from [`TmMatchQuery`] because the frontend
/// has always sent camelCase here — the core query type has no `rename_all` —
/// so this is a translation of one wire into the other, not a second
/// definition of what a lookup means.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindTmMatchesRequest {
    source_text: String,
    source_lang: String,
    target_lang: String,
    tm_ids: Vec<String>,
    project_id: String,
    preceding_source: Option<String>,
    following_source: Option<String>,
    fuzzy_threshold: Option<u8>,
    /// The segment being looked up. Present, and with `voice.enabled` set on
    /// the project, the lookup becomes voice-aware; absent, or with voice off,
    /// `services::tm_match` short-circuits before touching the database and
    /// the lookup issues exactly the queries it issued before.
    #[serde(default)]
    segment_id: Option<String>,
}

impl From<FindTmMatchesRequest> for TmMatchQuery {
    fn from(request: FindTmMatchesRequest) -> Self {
        TmMatchQuery {
            source_text: request.source_text,
            source_lang: request.source_lang,
            target_lang: request.target_lang,
            tm_ids: request.tm_ids,
            project_id: request.project_id,
            preceding_source: request.preceding_source,
            following_source: request.following_source,
            fuzzy_threshold: request.fuzzy_threshold,
            segment_id: request.segment_id,
            // The desktop never states a scope outright; it names the segment
            // and lets the service resolve one.
            voice_scope: None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddTuToTmRequest {
    tm_id: String,
    source: String,
    target: String,
    source_lang: String,
    target_lang: String,
    context_prev: Option<String>,
    context_next: Option<String>,
    source_file: Option<String>,
}

#[tauri::command]
pub async fn create_tm(
    state: State<'_, AppState>,
    name: String,
    source_lang: String,
    target_lang: String,
    tm_type: String,
) -> Result<TranslationMemory, String> {
    let source = LanguageCode::new(&source_lang).map_err(|e| e.to_string())?;
    let target = LanguageCode::new(&target_lang).map_err(|e| e.to_string())?;
    
    let tm = match tm_type.as_str() {
        "master" => TranslationMemory::new_master(name, source, target),
        "project" => {
            // For project TM, we'd need a client_id - simplified here
            let mut tm = TranslationMemory::new_master(name, source, target);
            tm.tm_type = TmType::Project;
            tm
        }
        "client" => {
            // Quarantined: never confirmed into, merged or exported with the master.
            let mut tm = TranslationMemory::new_master(name, source, target);
            tm.tm_type = TmType::Client;
            tm
        }
        _ => TranslationMemory::new_master(name, source, target),
    };
    
    let repo = TmRepository::new(&state.db);
    repo.create_tm(&tm).map_err(|e| e.to_string())?;
    
    Ok(tm)
}

#[tauri::command]
pub async fn get_tm(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<TranslationMemory>, String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = TmRepository::new(&state.db);
    repo.get_tm(&uuid).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_tms(
    state: State<'_, AppState>,
) -> Result<Vec<TranslationMemory>, String> {
    let repo = TmRepository::new(&state.db);
    repo.list_tms().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_tm(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let repo = TmRepository::new(&state.db);
    repo.delete_tm(&uuid).map_err(|e| e.to_string())
}

/// Find TM matches for a segment.
///
/// This used to build a `TmEngine` and a `TmContext` by hand with
/// `voice: None` hardcoded, while the CLI and the MCP server went through
/// `services::tm_match`. Two match paths meant voice-aware matching — the
/// feature this product describes at length — was unreachable from its own
/// editor. There is one path now.
#[tauri::command]
pub async fn find_tm_matches(
    state: State<'_, AppState>,
    request: FindTmMatchesRequest,
) -> Result<Vec<TmMatch>, String> {
    let query: TmMatchQuery = request.into();
    tm_match::find_matches(&state.db, &query).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_tu_to_tm(
    state: State<'_, AppState>,
    request: AddTuToTmRequest,
) -> Result<TranslationUnit, String> {
    let tm_uuid = Uuid::parse_str(&request.tm_id).map_err(|e| e.to_string())?;
    let src_lang = LanguageCode::new(&request.source_lang).map_err(|e| e.to_string())?;
    let tgt_lang = LanguageCode::new(&request.target_lang).map_err(|e| e.to_string())?;

    let mut tu = TranslationUnit::with_context(
        tm_uuid, src_lang, tgt_lang, request.source, request.target, request.context_prev, request.context_next
    );

    // Set the source filename in metadata
    if request.source_file.is_some() {
        tu.metadata.filename = request.source_file;
    }

    let repo = TmRepository::new(&state.db);
    repo.add_tu(&tu).map_err(|e| e.to_string())?;

    Ok(tu)
}

#[tauri::command]
pub async fn concordance_search(
    state: State<'_, AppState>,
    query: String,
    source_lang: String,
    target_lang: String,
    tm_ids: Vec<String>,
    limit: Option<usize>,
) -> Result<Vec<TranslationUnit>, String> {
    // The same service the CLI and the MCP server call: one definition of
    // what a concordance search means, including its default limit.
    tm_match::concordance_search(
        &state.db,
        &ConcordanceQuery {
            query,
            source_lang,
            target_lang,
            tm_ids,
            limit,
        },
    )
    .map_err(|e| e.to_string())
}

// ============================================================
// Which memories a project has (L04-06 item 2)
// ============================================================

/// List a project's memories, in priority order, with `read_only`.
///
/// `project_tm_links` is the authority; `ProjectSettings.tm_ids` is a mirror
/// the same service rewrites. The CLI's `tm links` and the MCP
/// `project_tm_links` tool call exactly this.
#[tauri::command]
pub async fn list_project_tm_links(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<ProjectTmLink>, String> {
    list_project_tm_links_inner(&state.db, &project_id)
}

/// Link a memory to a project. Returns the project's links afterwards.
#[tauri::command]
pub async fn link_project_tm(
    state: State<'_, AppState>,
    project_id: String,
    tm_id: String,
    priority: Option<i32>,
    read_only: Option<bool>,
) -> Result<Vec<ProjectTmLink>, String> {
    link_project_tm_inner(&state.db, &project_id, &tm_id, priority, read_only)
}

/// Unlink a memory from a project. Returns the project's links afterwards.
#[tauri::command]
pub async fn unlink_project_tm(
    state: State<'_, AppState>,
    project_id: String,
    tm_id: String,
) -> Result<Vec<ProjectTmLink>, String> {
    unlink_project_tm_inner(&state.db, &project_id, &tm_id)
}

/// Change a link's priority or its read-only flag. An omitted field is left
/// as it is.
#[tauri::command]
pub async fn set_project_tm_link(
    state: State<'_, AppState>,
    project_id: String,
    tm_id: String,
    priority: Option<i32>,
    read_only: Option<bool>,
) -> Result<Vec<ProjectTmLink>, String> {
    set_project_tm_link_inner(&state.db, &project_id, &tm_id, priority, read_only)
}

// The command bodies, testable without a Tauri `State`. Each is a wire
// translation and nothing more: the operation itself lives in
// `services::project_resources`, which the CLI and MCP call identically.

pub(crate) fn list_project_tm_links_inner(
    db: &housecat_core::Database,
    project_id: &str,
) -> Result<Vec<ProjectTmLink>, String> {
    let project = Uuid::parse_str(project_id).map_err(|e| e.to_string())?;
    project_resources::list_tm_links(db, &project).map_err(|e| e.to_string())
}

pub(crate) fn link_project_tm_inner(
    db: &housecat_core::Database,
    project_id: &str,
    tm_id: &str,
    priority: Option<i32>,
    read_only: Option<bool>,
) -> Result<Vec<ProjectTmLink>, String> {
    let project = Uuid::parse_str(project_id).map_err(|e| e.to_string())?;
    let tm = Uuid::parse_str(tm_id).map_err(|e| e.to_string())?;
    project_resources::link_tm(db, &project, &tm, priority, read_only.unwrap_or(false))
        .map_err(|e| e.to_string())
}

pub(crate) fn unlink_project_tm_inner(
    db: &housecat_core::Database,
    project_id: &str,
    tm_id: &str,
) -> Result<Vec<ProjectTmLink>, String> {
    let project = Uuid::parse_str(project_id).map_err(|e| e.to_string())?;
    let tm = Uuid::parse_str(tm_id).map_err(|e| e.to_string())?;
    project_resources::unlink_tm(db, &project, &tm).map_err(|e| e.to_string())
}

pub(crate) fn set_project_tm_link_inner(
    db: &housecat_core::Database,
    project_id: &str,
    tm_id: &str,
    priority: Option<i32>,
    read_only: Option<bool>,
) -> Result<Vec<ProjectTmLink>, String> {
    let project = Uuid::parse_str(project_id).map_err(|e| e.to_string())?;
    let tm = Uuid::parse_str(tm_id).map_err(|e| e.to_string())?;
    project_resources::set_tm_link(db, &project, &tm, priority, read_only)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    //! L04-05 item 4: there is one match path.
    //!
    //! The desktop command is now a wire translation in front of
    //! `services::tm_match::find_matches`, the same entry the CLI and the MCP
    //! server call. These tests pin the translation — including that a
    //! frontend that says nothing about voice still deserializes and still
    //! matches exactly as it did — and that the desktop and MCP queries
    //! produce identical results for the same segment, voice on and off.

    use super::*;

    use std::sync::Arc;

    use housecat_core::db::{
        CharacterRepository, Database, ProjectRepository, SegmentRepository, TmRepository,
    };
    use housecat_core::models::{
        Character, CharacterPhase, Project, ProjectSettings, Segment, TranslationUnit, VoiceSettings,
    };

    fn request_json(value: serde_json::Value) -> FindTmMatchesRequest {
        serde_json::from_value(value).expect("the desktop wire deserializes")
    }

    /// The payload a frontend that predates voice sends: no `segmentId`, and
    /// the query it becomes carries neither voice field, which is what makes
    /// `services::tm_match` short-circuit before touching the database.
    #[test]
    fn a_request_without_a_segment_id_still_deserializes_and_asks_for_no_voice() {
        let request = request_json(serde_json::json!({
            "sourceText": "Hello",
            "sourceLang": "en",
            "targetLang": "ja",
            "tmIds": [],
            "projectId": Uuid::nil().to_string(),
        }));
        let query: TmMatchQuery = request.into();
        assert_eq!(query.segment_id, None);
        assert!(query.voice_scope.is_none());
        assert_eq!(query.source_text, "Hello");
    }

    /// Every field the frontend sends survives the translation, camelCase in,
    /// snake_case out.
    #[test]
    fn the_desktop_wire_translates_losslessly() {
        let segment = Uuid::new_v4();
        let project = Uuid::new_v4();
        let tm = Uuid::new_v4();
        let request = request_json(serde_json::json!({
            "sourceText": "Hello",
            "sourceLang": "en",
            "targetLang": "ja",
            "tmIds": [tm.to_string()],
            "projectId": project.to_string(),
            "precedingSource": "before",
            "followingSource": "after",
            "fuzzyThreshold": 90,
            "segmentId": segment.to_string(),
        }));
        let query: TmMatchQuery = request.into();
        assert_eq!(query.tm_ids, vec![tm.to_string()]);
        assert_eq!(query.project_id, project.to_string());
        assert_eq!(query.preceding_source.as_deref(), Some("before"));
        assert_eq!(query.following_source.as_deref(), Some("after"));
        assert_eq!(query.fuzzy_threshold, Some(90));
        assert_eq!(query.segment_id, Some(segment.to_string()));
        assert_eq!(query.effective_threshold(), 90);
    }

    /// A project, a Miyako-scoped unit and a neutral one, and a segment
    /// attributed to Miyako. Returns `(db, project, tm, segment)`.
    fn voice_fixture(voice_enabled: bool) -> (Arc<Database>, Uuid, Uuid, Uuid) {
        use housecat_core::models::{LanguageCode, TmType, TranslationMemory};
        use std::collections::HashMap;
        use std::path::PathBuf;

        let db = Arc::new(Database::in_memory().unwrap());
        let mut project = Project::new(
            "Voice".into(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            PathBuf::from("."),
        );
        project.settings = ProjectSettings {
            voice: VoiceSettings {
                enabled: voice_enabled,
                ..VoiceSettings::default()
            },
            ..ProjectSettings::default()
        };
        let project_repo = ProjectRepository::new(&db);
        project_repo.create_project(&project).unwrap();

        let now = chrono::Utc::now();
        let file = housecat_core::models::ProjectFile {
            id: Uuid::new_v4(),
            project_id: project.id,
            filename: "f.txt".into(),
            format: housecat_core::models::FileFormat::Txt,
            relative_path: PathBuf::from("f.txt"),
            imported_at: now,
            modified_at: now,
            stats: housecat_core::models::FileStats::default(),
            metadata: HashMap::new(),
        };
        project_repo.add_file(&file).unwrap();

        let char_repo = CharacterRepository::new(&db);
        let miyako = Character::new("miyako".into(), "Miyako".into());
        char_repo.create_character(&miyako).unwrap();
        let phase = CharacterPhase::new(miyako.id, "p3".into(), "Act 3".into(), 2);
        char_repo.create_phase(&phase).unwrap();

        let mut tm = TranslationMemory::new_master(
            "Project TM".into(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        tm.tm_type = TmType::Project;
        let tm_repo = TmRepository::new(&db);
        tm_repo.create_tm(&tm).unwrap();
        project_repo.link_tm(&project.id, &tm.id, 0, false).unwrap();

        // A unit with the same source from a different character. With voice
        // on it is demoted rather than dropped; with voice off it is an
        // ordinary exact match.
        let mut foreign = TranslationUnit::new(
            tm.id,
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            "きらい".into(),
            "I dislike this.".into(),
        );
        foreign.voice_character_key = Some("other".into());
        tm_repo.add_tu(&foreign).unwrap();

        let mut segment = Segment::new(file.id, project.id, 0, "きらい".into());
        segment.speaker_raw = Some("Miyako".into());
        segment.speaker_id = Some(miyako.id);
        segment.phase_id = Some(phase.id);
        SegmentRepository::new(&db)
            .bulk_insert_segments(std::slice::from_ref(&segment))
            .unwrap();

        (db, project.id, tm.id, segment.id)
    }

    fn desktop_query(project: Uuid, tm: Uuid, segment: Option<Uuid>) -> TmMatchQuery {
        let mut wire = serde_json::json!({
            "sourceText": "きらい",
            "sourceLang": "ja-JP",
            "targetLang": "en-US",
            "tmIds": [tm.to_string()],
            "projectId": project.to_string(),
        });
        if let Some(segment) = segment {
            wire["segmentId"] = serde_json::json!(segment.to_string());
        }
        request_json(wire).into()
    }

    /// The MCP tool builds a `TmMatchQuery` directly from its arguments
    /// (`server.rs::tm_find_matches`); this is that query for the same lookup.
    fn mcp_query(project: Uuid, tm: Uuid, segment: Option<Uuid>) -> TmMatchQuery {
        TmMatchQuery {
            source_text: "きらい".into(),
            source_lang: "ja-JP".into(),
            target_lang: "en-US".into(),
            tm_ids: vec![tm.to_string()],
            project_id: project.to_string(),
            preceding_source: None,
            following_source: None,
            fuzzy_threshold: None,
            segment_id: segment.map(|id| id.to_string()),
            voice_scope: None,
        }
    }

    #[test]
    fn desktop_and_mcp_agree_with_voice_disabled() {
        let (db, project, tm, segment) = voice_fixture(false);
        let desktop =
            tm_match::find_matches(&db, &desktop_query(project, tm, Some(segment))).unwrap();
        let mcp = tm_match::find_matches(&db, &mcp_query(project, tm, Some(segment))).unwrap();
        assert_eq!(
            serde_json::to_value(&desktop).unwrap(),
            serde_json::to_value(&mcp).unwrap()
        );

        // And with voice off nothing is demoted, exactly as before this slice.
        assert!(!desktop.is_empty());
        assert!(desktop
            .iter()
            .all(|m| m.match_type != housecat_core::models::TmMatchType::ExactOutOfVoice));
    }

    #[test]
    fn desktop_and_mcp_agree_with_voice_enabled() {
        let (db, project, tm, segment) = voice_fixture(true);
        let desktop =
            tm_match::find_matches(&db, &desktop_query(project, tm, Some(segment))).unwrap();
        let mcp = tm_match::find_matches(&db, &mcp_query(project, tm, Some(segment))).unwrap();
        assert_eq!(
            serde_json::to_value(&desktop).unwrap(),
            serde_json::to_value(&mcp).unwrap()
        );

        // The unit from another character is demoted rather than dropped —
        // which is the behaviour the desktop could not reach at all before.
        assert!(
            desktop
                .iter()
                .any(|m| m.match_type == housecat_core::models::TmMatchType::ExactOutOfVoice),
            "{desktop:?}"
        );
    }

    /// The pin the packet asks for: a frontend that sends no `segmentId`
    /// matches identically whether or not the project has voice on.
    #[test]
    fn a_voiceless_request_is_unaffected_by_the_project_voice_setting() {
        let (off_db, off_project, off_tm, _) = voice_fixture(false);
        let (on_db, on_project, on_tm, _) = voice_fixture(true);

        let off =
            tm_match::find_matches(&off_db, &desktop_query(off_project, off_tm, None)).unwrap();
        let on = tm_match::find_matches(&on_db, &desktop_query(on_project, on_tm, None)).unwrap();

        let strip = |matches: &[TmMatch]| -> Vec<(String, u8, String)> {
            matches
                .iter()
                .map(|m| (m.tu.target.clone(), m.score, format!("{:?}", m.match_type)))
                .collect()
        };
        assert_eq!(strip(&off), strip(&on));
        assert!(!off.is_empty());
    }
}

#[cfg(test)]
mod link_tests {
    //! L04-06 item 2: link, unlink and reflag through the desktop command.
    //!
    //! The shared script — link A appended, link B read-only at priority 0,
    //! move A to priority 5, unlink B — is run identically in
    //! `crates/housecat-headless/src/cli/tm.rs` and in `mcp/server.rs`. All
    //! three assert these same rows and this same mirror.

    use super::*;

    use housecat_core::db::{Database, ProjectRepository, TmRepository};
    use housecat_core::models::{LanguageCode, Project, TmType, TranslationMemory};

    fn project(db: &Database) -> Uuid {
        let project = Project::new(
            "Links".to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            ".".into(),
        );
        ProjectRepository::new(db).create_project(&project).unwrap();
        project.id
    }

    fn memory(db: &Database, name: &str) -> Uuid {
        let mut tm = TranslationMemory::new_master(
            name.to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        tm.tm_type = TmType::Project;
        TmRepository::new(db).create_tm(&tm).unwrap();
        tm.id
    }

    fn rows(db: &Database, project: &Uuid) -> Vec<(String, i32, i64)> {
        let conn = db.get().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT tm_id, priority, read_only FROM project_tm_links
                 WHERE project_id = ? ORDER BY priority, tm_id",
            )
            .unwrap();
        let out = stmt
            .query_map([project.to_string()], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        out
    }

    fn mirror(db: &Database, project: &Uuid) -> Vec<String> {
        let conn = db.get().unwrap();
        let raw: String = conn
            .query_row(
                "SELECT settings FROM projects WHERE id = ?",
                [project.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        serde_json::from_str::<serde_json::Value>(&raw).unwrap()["tm_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn desktop_link_unlink_and_relink_write_the_links_and_the_mirror() {
        let db = Database::in_memory().unwrap();
        let p = project(&db);
        let a = memory(&db, "A");
        let b = memory(&db, "B");

        link_project_tm_inner(&db, &p.to_string(), &a.to_string(), None, None).unwrap();
        link_project_tm_inner(&db, &p.to_string(), &b.to_string(), Some(0), Some(true)).unwrap();
        set_project_tm_link_inner(&db, &p.to_string(), &a.to_string(), Some(5), None).unwrap();
        unlink_project_tm_inner(&db, &p.to_string(), &b.to_string()).unwrap();

        assert_eq!(rows(&db, &p), vec![(a.to_string(), 5, 0)]);
        assert_eq!(mirror(&db, &p), vec![a.to_string()]);

        let listed = list_project_tm_links_inner(&db, &p.to_string()).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].tm_id, a);
        assert_eq!(listed[0].priority, 5);
        assert!(!listed[0].read_only);
    }

    #[test]
    fn desktop_double_linking_and_unknown_memories_fail_by_name() {
        let db = Database::in_memory().unwrap();
        let p = project(&db);
        let a = memory(&db, "A");
        link_project_tm_inner(&db, &p.to_string(), &a.to_string(), None, None).unwrap();

        let repeat =
            link_project_tm_inner(&db, &p.to_string(), &a.to_string(), None, None).unwrap_err();
        assert!(repeat.contains("already linked"), "{repeat}");

        let ghost = link_project_tm_inner(
            &db,
            &p.to_string(),
            &Uuid::new_v4().to_string(),
            None,
            None,
        )
        .unwrap_err();
        assert!(ghost.contains("not found"), "{ghost}");
    }
}
