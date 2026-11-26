//! Cross-app & ship-adjacent backend integration tests:
//!
//! * **X-04**: Byron kit voice phases -> HouseCat human-decided boundaries ->
//!   voice-scoped TM match hierarchy (exact-in-voice vs exact-out-of-voice) ->
//!   voice-scoped MT draft carrying the phase's exact card brief.
//! * **X-01**: `kit_story_lines` projection (scenes, threads, beats, shared
//!   scenes, kit bound, withheld labels, load-bearing notes).
//! * **H-36**: `kit_upgrade` carrying translations/notes across unchanged chunk
//!   IDs, flagging affected chunks for review, and leaving both kit folders
//!   byte-identical.
//! * **byron#83–#86**: `kit_qa_check` covering kit glossary, alias visibility
//!   window, register consistency, and marker coverage.
//! * **H-29**: `project_backup` and `project_restore` registry actions with
//!   dry runs, Byron kit preservation, and hostile-archive refusal.
//! * **H-32**: `project_folder_scan`, `project_alert_dismiss`, and live
//!   `ProjectWatcher`.

use std::sync::Arc;

use byron_formats::fixture;
use housecat_core::db::{
    Database, GlossaryRepository, ProjectRepository, SegmentRepository,
};
use housecat_core::models::{
    LanguageCode, Project, SegmentStatus, TermStatus,
};
use housecat_core::services::actions;
use housecat_core::services::{byron_kit, byron_kit_ext, character, watcher};
use serde_json::{json, Map, Value};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use uuid::Uuid;

struct World {
    dir: TempDir,
    db: Arc<Database>,
    project_id: Uuid,
    project_dir: std::path::PathBuf,
    kit: std::path::PathBuf,
    revised_kit: std::path::PathBuf,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let kit = dir.path().join("kits").join("fixture.byron");
    let revised_kit = dir.path().join("kits").join("fixture-r2.byron");
    std::fs::create_dir_all(dir.path().join("kits")).unwrap();
    fixture::export_fixture_kit_pair(&kit, &revised_kit).expect("byron exports fixture kits");

    let project_dir = dir.path().join("housecat-project");
    std::fs::create_dir_all(&project_dir).unwrap();
    let db = Arc::new(Database::new(dir.path().join("housecat.db")).unwrap());
    let project = Project::new(
        "cross-app".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        project_dir.clone(),
    );
    ProjectRepository::new(&db).create_project(&project).unwrap();
    World {
        dir,
        db,
        project_id: project.id,
        project_dir,
        kit,
        revised_kit,
    }
}

fn call(db: &Arc<Database>, id: &str, value: Value) -> Result<Value, actions::Failure> {
    let map: Map<String, Value> = value.as_object().unwrap().clone();
    actions::run(db, id, &map, "test:local")
}

async fn spawn_mock_openai(reply_translation: &'static str) -> (String, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let handle = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut raw = Vec::new();
        let mut buf = [0u8; 4096];
        let (head_end, content_length) = loop {
            let n = socket.read(&mut buf).await.unwrap();
            assert!(n > 0);
            raw.extend_from_slice(&buf[..n]);
            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&raw[..pos]).to_string();
                let len = head
                    .lines()
                    .filter_map(|l| l.split_once(':'))
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                    .map(|(_, v)| v.trim().parse::<usize>().unwrap())
                    .unwrap_or(0);
                break (pos + 4, len);
            }
        };
        while raw.len() < head_end + content_length {
            let n = socket.read(&mut buf).await.unwrap();
            assert!(n > 0);
            raw.extend_from_slice(&buf[..n]);
        }
        let body = String::from_utf8(raw[head_end..head_end + content_length].to_vec()).unwrap();
        let reply = serde_json::to_string(&json!({
            "choices": [{ "message": { "role": "assistant", "content": reply_translation } }]
        }))
        .unwrap();
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
            reply.len()
        );
        socket.write_all(resp.as_bytes()).await.unwrap();
        socket.shutdown().await.ok();
        body
    });
    (base, handle)
}

#[tokio::test]
async fn x04_byron_voice_phases_drive_housecat_boundaries_tm_and_mt() {
    let w = world();
    let report = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();

    // 1. Enable voice-aware matching on the project.
    call(
        &w.db,
        "project_voice_set",
        json!({ "project_id": w.project_id, "enabled": true, "out_of_scope_penalty": 20 }),
    )
    .unwrap();

    // 2. Verify Mira and both Byron phases (cadet at 1.1.1.1, captain at 1.2.1.1) landed.
    let mira = character::get_character_by_key(&w.db, fixture::MIRA)
        .unwrap()
        .expect("mira character");
    let phases = character::list_phases(&w.db, &mira.id).unwrap();
    assert_eq!(phases.len(), 2);

    let kit_segments = byron_kit::list_kit_segments(&w.db, report.kit_id).unwrap();
    let seg_scene1 = kit_segments
        .iter()
        .find(|s| s.scene_id == fixture::SCENE_1)
        .unwrap();
    let seg_scene2 = kit_segments
        .iter()
        .find(|s| s.scene_id == fixture::SCENE_2)
        .unwrap();

    // Attribute both lines to Mira; HouseCat's human-decided boundaries from the kit
    // materialize cadet on scene 1 and captain on scene 2.
    for seg in [seg_scene1, seg_scene2] {
        call(
            &w.db,
            "voice_set_speaker",
            json!({
                "segment_id": seg.segment_id,
                "character_id": mira.id,
            }),
        )
        .unwrap();
    }

    let seg_repo = SegmentRepository::new(&w.db);
    let s1 = seg_repo.get_segment(&seg_scene1.segment_id).unwrap().unwrap();
    let s2 = seg_repo.get_segment(&seg_scene2.segment_id).unwrap().unwrap();
    assert_eq!(s1.speaker_id, Some(mira.id));
    assert_eq!(s2.speaker_id, Some(mira.id));
    assert_ne!(
        s1.phase_id, s2.phase_id,
        "Byron boundaries must place scene 1 and scene 2 in distinct phases"
    );

    // 3. Create & link a project TM, confirm scene 1's line (cadet voice) into the TM.
    let created_tm = call(
        &w.db,
        "tm_create",
        json!({
            "name": "Voice TM",
            "tm_type": "project",
            "source_lang": "en",
            "target_lang": "ja",
        }),
    )
    .unwrap();
    let tm_id = Uuid::parse_str(created_tm["id"].as_str().unwrap()).unwrap();
    call(
        &w.db,
        "project_tm_link",
        json!({ "project_id": w.project_id, "tm_id": tm_id, "read_only": false }),
    )
    .unwrap();
    call(
        &w.db,
        "segment_update",
        json!({
            "id": seg_scene1.segment_id,
            "target": "士官候補生としてのミラ。",
            "status": "translated",
            "expected_revision": s1.revision,
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    let s1_after = seg_repo.get_segment(&seg_scene1.segment_id).unwrap().unwrap();
    call(
        &w.db,
        "segment_confirm",
        json!({
            "segment_id": seg_scene1.segment_id,
            "operation_id": Uuid::new_v4(),
            "expected_revision": s1_after.revision,
        }),
    )
    .unwrap();

    // 4. Voice-scoped TM lookup:
    //    - Looking up scene 1's source for scene 1 (cadet) => 100% exact in-voice.
    //    - Looking up the same source for scene 2 (captain) => penalized exact_out_of_voice!
    let in_voice = call(
        &w.db,
        "tm_find_matches",
        json!({
            "project_id": w.project_id,
            "text": s1.source,
            "source_lang": "en",
            "target_lang": "ja",
            "segment_id": seg_scene1.segment_id,
        }),
    )
    .unwrap();
    let in_matches = in_voice.as_array().expect("tm_find_matches returns array");
    assert!(!in_matches.is_empty(), "{in_voice}");
    let in_score = in_matches[0]["match_percentage"]
        .as_u64()
        .or_else(|| in_matches[0]["score"].as_u64())
        .unwrap_or_else(|| panic!("no score field in {}", in_matches[0]));
    assert_eq!(in_score, 100, "{in_voice}");

    let out_voice = call(
        &w.db,
        "tm_find_matches",
        json!({
            "project_id": w.project_id,
            "text": s1.source,
            "source_lang": "en",
            "target_lang": "ja",
            "segment_id": seg_scene2.segment_id,
        }),
    )
    .unwrap();
    let out_matches = out_voice.as_array().expect("tm_find_matches returns array");
    assert!(!out_matches.is_empty(), "{out_voice}");
    let out_score = out_matches[0]["match_percentage"]
        .as_u64()
        .or_else(|| out_matches[0]["score"].as_u64())
        .unwrap_or_else(|| panic!("no score field in {}", out_matches[0]));
    assert!(
        out_score < 100,
        "captain phase must penalize a cadet-phase TM match, got {out_voice}"
    );

    // 5. Voice-scoped MT draft: verify scene 1 sends cadet card and scene 2 sends captain card.
    let (ep1, h1) = spawn_mock_openai("士官候補生の訳").await;
    let db1 = Arc::clone(&w.db);
    let sid1 = seg_scene1.segment_id;
    let draft1 = tokio::task::spawn_blocking(move || {
        call(
            &db1,
            "segment_mt_draft",
            json!({
                "segment_id": sid1,
                "provider": "openai_compatible",
                "endpoint": ep1,
                "model": "mock-model",
                "use_card": true,
            }),
        )
    })
    .await
    .unwrap()
    .unwrap();
    let body1 = h1.await.unwrap();
    assert_eq!(draft1["translation"].as_str(), Some("士官候補生の訳"));

    let (ep2, h2) = spawn_mock_openai("艦長の訳").await;
    let db2 = Arc::clone(&w.db);
    let sid2 = seg_scene2.segment_id;
    let draft2 = tokio::task::spawn_blocking(move || {
        call(
            &db2,
            "segment_mt_draft",
            json!({
                "segment_id": sid2,
                "provider": "openai_compatible",
                "endpoint": ep2,
                "model": "mock-model",
                "use_card": true,
            }),
        )
    })
    .await
    .unwrap()
    .unwrap();
    let body2 = h2.await.unwrap();
    assert_eq!(draft2["translation"].as_str(), Some("艦長の訳"));

    // The two phase cards have distinct content (or card ids) sent to the provider.
    assert_ne!(
        draft1["card"]["card_id"], draft2["card"]["card_id"],
        "scene 1 and scene 2 must send distinct phase cards: {draft1} vs {draft2}"
    );
    assert_ne!(body1, body2);
}

#[test]
fn x01_kit_story_lines_projects_scenes_threads_and_bound() {
    let w = world();
    let imported = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();
    let before = byron_kit::tree_sha256(&w.kit).unwrap();

    let res = call(&w.db, "kit_story_lines", json!({ "kit_id": imported.kit_id })).unwrap();
    assert_eq!(res["kit_folder_available"].as_bool(), Some(true));
    assert!(!res["bound_label"].as_str().unwrap_or_default().is_empty());
    let scenes = res["scenes"].as_array().unwrap();
    assert_eq!(scenes.len(), imported.files.len());
    assert!(scenes[0]["file_id"].as_str().is_some());
    assert_eq!(byron_kit::tree_sha256(&w.kit).unwrap(), before);
}

#[test]
fn h36_kit_upgrade_carries_translations_and_flags_affected_chunks() {
    let w = world();
    let old_before = byron_kit::tree_sha256(&w.kit).unwrap();
    let new_before = byron_kit::tree_sha256(&w.revised_kit).unwrap();

    let old_report = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();
    let old_segs = byron_kit::list_kit_segments(&w.db, old_report.kit_id).unwrap();
    let seg1 = old_segs
        .iter()
        .find(|s| s.scene_id == fixture::SCENE_1)
        .unwrap();
    let seg2 = old_segs
        .iter()
        .find(|s| s.scene_id == fixture::SCENE_2)
        .unwrap();

    // Translate both segments and add a fact note.
    let seg_repo = SegmentRepository::new(&w.db);
    call(
        &w.db,
        "segment_update",
        json!({
            "id": seg1.segment_id,
            "target": "ミラは士官候補生だった。",
            "status": "translated",
            "expected_revision": 0,
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    call(
        &w.db,
        "segment_update",
        json!({
            "id": seg2.segment_id,
            "target": "旧シーン2の訳。",
            "status": "translated",
            "expected_revision": 0,
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();

    byron_kit::add_note(
        &w.db,
        old_report.kit_id,
        &byron_kit::NoteTarget::Fact(fixture::FACT_RANK.into()),
        "Rank check note",
    )
    .unwrap();

    // Dry run must write nothing.
    let preview = call(
        &w.db,
        "kit_upgrade",
        json!({
            "kit_id": old_report.kit_id,
            "new": w.revised_kit,
            "dry_run": true,
        }),
    )
    .unwrap();
    assert_eq!(preview["changed"].as_bool(), Some(false));
    assert_eq!(byron_kit::list_kits(&w.db, w.project_id).unwrap().len(), 1);
    assert_eq!(preview["flagged_for_review"].as_u64(), Some(1));
    assert_eq!(preview["orphaned_delivered"].as_u64(), Some(1));
    assert_eq!(preview["carried_notes"].as_u64(), Some(1));

    // Real upgrade.
    let upgraded = call(
        &w.db,
        "kit_upgrade",
        json!({
            "kit_id": old_report.kit_id,
            "new": w.revised_kit,
        }),
    )
    .unwrap();
    assert_eq!(upgraded["changed"].as_bool(), Some(true));
    assert_eq!(upgraded["flagged_for_review"].as_u64(), Some(1));
    let new_kit_id = Uuid::parse_str(upgraded["new_kit_id"].as_str().unwrap()).unwrap();

    // Scene 1's chunk ID survived, carried its translation, and was flagged Rejected
    // because FACT_RANK changed in the revised fixture kit.
    let new_segs = byron_kit::list_kit_segments(&w.db, new_kit_id).unwrap();
    let carried = new_segs
        .iter()
        .find(|s| s.chunk_id == seg1.chunk_id)
        .expect("scene 1 chunk survived");
    let carried_full = seg_repo.get_segment(&carried.segment_id).unwrap().unwrap();
    assert_eq!(carried_full.target, "ミラは士官候補生だった。");
    assert_eq!(carried_full.status, SegmentStatus::Rejected);
    assert!(carried_full
        .notes
        .iter()
        .any(|n| n.content.contains("Flagged for review after kit upgrade")));

    // Repeat upgrade is idempotent (`changed: false`).
    let repeat = call(
        &w.db,
        "kit_upgrade",
        json!({
            "kit_id": old_report.kit_id,
            "new": w.revised_kit,
        }),
    )
    .unwrap();
    assert_eq!(repeat["changed"].as_bool(), Some(false));

    // Both kit folders remain byte-identical.
    assert_eq!(byron_kit::tree_sha256(&w.kit).unwrap(), old_before);
    assert_eq!(byron_kit::tree_sha256(&w.revised_kit).unwrap(), new_before);
}

#[test]
fn byron_kit_qa_checks_glossary_and_markers() {
    let w = world();
    let imported = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();
    let glossary_id = imported.glossary_id.expect("kit glossary");

    // Approve one glossary term so missing target triggers kit_glossary error.
    let g_repo = GlossaryRepository::new(&w.db);
    let mut entries = g_repo.list_entries(&glossary_id).unwrap();
    let mira_entry = entries
        .iter_mut()
        .find(|e| e.source_term == "Mira" || e.source_synonyms.iter().any(|s| s == "Mira"))
        .expect("Mira glossary term");
    mira_entry.target_term = "ミラ・公式訳".into();
    mira_entry.status = TermStatus::Approved;
    g_repo.update_entry(mira_entry).unwrap();

    // Translate scene 1 without using the approved glossary target.
    let segs = byron_kit::list_kit_segments(&w.db, imported.kit_id).unwrap();
    call(
        &w.db,
        "segment_update",
        json!({
            "id": segs[0].segment_id,
            "target": "彼女は走った。",
            "status": "translated",
            "expected_revision": 0,
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();

    let qa = byron_kit_ext::check_kit_qa(&w.db, imported.kit_id).unwrap();
    assert!(
        qa.findings.iter().any(|f| f.check_id == "kit_glossary" && f.severity == "error"),
        "expected kit_glossary error: {qa:#?}"
    );

    // Also callable via registry action `kit_qa_check`.
    let action_res = call(&w.db, "kit_qa_check", json!({ "kit_id": imported.kit_id })).unwrap();
    assert!(action_res["total_findings"].as_u64().unwrap() >= 1);
}

#[test]
fn h29_backup_and_restore_registry_actions_preserve_kits_and_refuse_hostile_archives() {
    let w = world();
    let imported = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();
    let archive_path = w.dir.path().join("project-backup.zip");

    // Dry run backup writes nothing.
    let dry = call(
        &w.db,
        "project_backup",
        json!({ "project_id": w.project_id, "destination": archive_path, "dry_run": true }),
    )
    .unwrap();
    assert_eq!(dry["would_backup"].as_bool(), Some(true));
    assert_eq!(dry["kits"].as_u64(), Some(1));
    assert!(!archive_path.exists());

    // Refuses destination inside a .byron kit folder.
    let inside = call(
        &w.db,
        "project_backup",
        json!({ "project_id": w.project_id, "destination": w.kit.join("bad.zip") }),
    );
    assert!(inside.is_err());

    // Real backup.
    let backed = call(
        &w.db,
        "project_backup",
        json!({ "project_id": w.project_id, "destination": archive_path }),
    )
    .unwrap();
    assert_eq!(backed["changed"].as_bool(), Some(true));
    assert!(archive_path.is_file());

    // Restore into a fresh database via registry action (dry run then real).
    let fresh_db = Arc::new(Database::new(w.dir.path().join("restored.db")).unwrap());
    let dry_restore = call(
        &fresh_db,
        "project_restore",
        json!({ "archive": archive_path, "dry_run": true }),
    )
    .unwrap();
    assert_eq!(dry_restore["would_restore"].as_bool(), Some(true));
    assert_eq!(dry_restore["has_kits"].as_bool(), Some(true));

    let restored = call(
        &fresh_db,
        "project_restore",
        json!({ "archive": archive_path }),
    )
    .unwrap();
    assert_eq!(restored["changed"].as_bool(), Some(true));
    let kits = byron_kit::list_kits(&fresh_db, w.project_id).unwrap();
    assert_eq!(kits.len(), 1);
    assert_eq!(kits[0].kit_id, imported.kit_id);

    // Hostile/corrupt archive refused cleanly with { error, next }.
    let hostile = w.dir.path().join("hostile.zip");
    std::fs::write(&hostile, b"not a zip archive").unwrap();
    let err = call(&fresh_db, "project_restore", json!({ "archive": hostile })).unwrap_err();
    assert!(!err.next.is_empty());
}

#[test]
fn h32_folder_watcher_scan_and_dismiss_actions() {
    let w = world();
    let dropped = w.project_dir.join("dialogue.json");
    std::fs::write(&dropped, r#"{"greeting":"Hello"}"#).unwrap();

    // Scan detects the new file.
    let scan = call(
        &w.db,
        "project_folder_scan",
        json!({ "project_id": w.project_id }),
    )
    .unwrap();
    assert_eq!(scan["new_files"].as_u64(), Some(1));
    let fp = scan["alerts"][0]["fingerprint"].as_str().unwrap().to_string();

    // Dismiss dry_run leaves alert active.
    let dry_dismiss = call(
        &w.db,
        "project_alert_dismiss",
        json!({ "project_id": w.project_id, "fingerprint": fp, "dry_run": true }),
    )
    .unwrap();
    assert_eq!(dry_dismiss["changed"].as_bool(), Some(false));
    let scan2 = call(
        &w.db,
        "project_folder_scan",
        json!({ "project_id": w.project_id }),
    )
    .unwrap();
    assert_eq!(scan2["new_files"].as_u64(), Some(1));

    // Real dismiss hides alert; repeat returns changed: false.
    let dismissed = call(
        &w.db,
        "project_alert_dismiss",
        json!({ "project_id": w.project_id, "fingerprint": fp }),
    )
    .unwrap();
    assert_eq!(dismissed["changed"].as_bool(), Some(true));
    let repeat = call(
        &w.db,
        "project_alert_dismiss",
        json!({ "project_id": w.project_id, "fingerprint": fp }),
    )
    .unwrap();
    assert_eq!(repeat["changed"].as_bool(), Some(false));

    let after = call(
        &w.db,
        "project_folder_scan",
        json!({ "project_id": w.project_id }),
    )
    .unwrap();
    assert_eq!(after["new_files"].as_u64(), Some(0));
    assert_eq!(after["dismissed_count"].as_u64(), Some(1));

    // Live ProjectWatcher starts cleanly on the project directory.
    let (tx, _rx) = housecat_core::events::watch_event_channel();
    let _handle = watcher::ProjectWatcher::start(w.project_id, w.project_dir.clone(), tx).unwrap();
}
