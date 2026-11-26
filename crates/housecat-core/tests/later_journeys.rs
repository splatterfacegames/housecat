//! Integration tests for heavy backend "Later" journeys:
//!
//! * **H-18 (`segment_ask_llm`)**: scoped inert context (source, card, glossary,
//!   TM), preview-gated `dry_run`, advisory only (`changed: false`, never mutates
//!   the segment).
//! * **H-25 (`segment_draft_in_character`)**: character card + same-phase
//!   approved example lines, preview-gated `dry_run`, advisory only.
//! * **H-27 (`card_branch_create`, `card_branch_list`, `card_branch_diff`,
//!   `card_branch_merge`)**: alternative voice card variants with side-by-side
//!   diff and clean merge back into parent card revisions.
//! * **H-28 (`segment_review_set`, `lqa_issue_add`, `lqa_issue_resolve`,
//!   `lqa_report`, `lqa_report_export`)**: local review workflow, MQM scoring,
//!   and JSON/CSV report export.
//! * **H-34 (`segment_context_cues`, `segment_context_cue_set`)**: visual/audio/
//!   scene context cues + safe attachment resolution + path-traversal refusal.
//! * **H-41 (`sync_bundle_export`, `sync_bundle_inspect`, `sync_bundle_import`)**:
//!   deterministic SHA-256 sync bundles with conflict detection and explicit
//!   conflict policies (`flag_review`, `keep_local`, `take_incoming`).

use std::path::Path;
use std::sync::Arc;

use housecat_core::db::{
    CharacterCardRepository, Database, GlossaryRepository, ProjectRepository, SegmentRepository,
    TmRepository,
};
use housecat_core::models::{
    Glossary, GlossaryEntry, LanguageCode, Project, SegmentStatus, TermStatus, TranslationMemory,
    TranslationUnit,
};
use housecat_core::services::{actions, project_resources};
use serde_json::{json, Map, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use uuid::Uuid;

fn call(db: &Arc<Database>, id: &str, value: Value) -> Result<Value, actions::Failure> {
    let map: Map<String, Value> = value.as_object().unwrap().clone();
    actions::run(db, id, &map, "test:local")
}

fn new_project(dir: &Path, name: &str, src: &str, tgt: &str) -> (Arc<Database>, Project) {
    let project_dir = dir.join(format!("proj-{name}"));
    std::fs::create_dir_all(&project_dir).unwrap();
    let db = Arc::new(Database::new(dir.join(format!("{name}.db"))).unwrap());
    let project = Project::new(
        name.into(),
        LanguageCode::new_unchecked(src),
        LanguageCode::new_unchecked(tgt),
        project_dir,
    );
    ProjectRepository::new(&db).create_project(&project).unwrap();
    (db, project)
}

async fn spawn_mock_chat_server(reply_content: String) -> (String, tokio::task::JoinHandle<String>) {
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
                    .find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                break (pos + 4, len);
            }
        };
        while raw.len() < head_end + content_length {
            let n = socket.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            raw.extend_from_slice(&buf[..n]);
        }
        let body_str = String::from_utf8_lossy(&raw[head_end..]).to_string();
        let payload = serde_json::to_string(&json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": reply_content,
                }
            }]
        }))
        .unwrap();
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        );
        socket.write_all(resp.as_bytes()).await.unwrap();
        body_str
    });
    (base, handle)
}

#[test]
fn h18_and_h25_advisory_llm_ask_and_draft_in_character() {
    let dir = tempfile::tempdir().unwrap();
    let (db, project) = new_project(dir.path(), "llm-assist", "en", "ja");

    // Import a small dialogue script with speaker tags.
    let script_path = project.path.join("scene.xlf");
    std::fs::write(
        &script_path,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="ja" datatype="plaintext" original="scene.txt">
    <body>
      <trans-unit id="1"><source>Hold the Aether Gate!</source></trans-unit>
      <trans-unit id="2"><source>Nobody passes without my word.</source></trans-unit>
    </body>
  </file>
</xliff>"#,
    )
    .unwrap();
    let imp = call(
        &db,
        "file_import",
        json!({ "project_id": project.id, "file_path": script_path }),
    )
    .unwrap();
    let file_id: Uuid = imp["file_id"].as_str().unwrap().parse().unwrap();
    let segs = SegmentRepository::new(&db)
        .list_segments_by_file(&file_id)
        .unwrap();
    let seg = &segs[0];

    // Add glossary term + TM match + character card + speaker attribution.
    let g = Glossary::new(
        "Terms".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
    );
    GlossaryRepository::new(&db).create_glossary(&g).unwrap();
    project_resources::link_glossary(&db, &project.id, &g.id, Some(0)).unwrap();
    let mut entry = GlossaryEntry::new(g.id, "Aether Gate".into(), "エーテル門".into());
    entry.status = TermStatus::Approved;
    GlossaryRepository::new(&db).add_entry(&entry).unwrap();

    let tm = TranslationMemory::new_master(
        "Master".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
    );
    TmRepository::new(&db).create_tm(&tm).unwrap();
    project_resources::link_tm(&db, &project.id, &tm.id, Some(0), false).unwrap();
    let tu = TranslationUnit::new(
        tm.id,
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        "Hold the Aether Gate!".into(),
        "エーテル門を守れ！".into(),
    );
    TmRepository::new(&db).add_tu(&tu).unwrap();

    let card_res = call(
        &db,
        "card_create",
        json!({ "project_id": project.id, "name": "Captain Kestrel" }),
    )
    .unwrap();
    let card_id: Uuid = card_res["id"].as_str().unwrap().parse().unwrap();
    call(
        &db,
        "card_save",
        json!({
            "card_id": card_id,
            "personality": "Clipped military commander; terse imperatives.",
            "creator_notes": "Never use polite desu/masu in combat."
        }),
    )
    .unwrap();
    let card = CharacterCardRepository::new(&db)
        .get_card(&card_id)
        .unwrap()
        .unwrap();
    let char_id = card.character_id.unwrap();
    call(
        &db,
        "voice_set_speaker",
        json!({ "segment_id": seg.id, "character_id": char_id }),
    )
    .unwrap();

    // H-18 dry_run preview: reports exact context counts without hitting network.
    let dry_ask = call(
        &db,
        "segment_ask_llm",
        json!({
            "segment_id": seg.id,
            "question": "Should 'Hold' be an imperative or defensive phrasing?",
            "provider": "openai_compatible",
            "endpoint": "http://127.0.0.1:9",
            "dry_run": true,
        }),
    )
    .unwrap();
    assert_eq!(dry_ask["advisory_only"], json!(true));
    assert_eq!(dry_ask["would_call"], json!(true));
    assert_eq!(dry_ask["changed"], json!(false));
    assert_eq!(dry_ask["glossary_count"], json!(1));
    assert_eq!(dry_ask["tm_match_count"], json!(1));
    assert_eq!(dry_ask["card"]["name"], json!("Captain Kestrel"));

    // H-18 real call against local mock server; verifies prompt contents and advisory-only invariant.
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (ask_endpoint, ask_handle) = rt.block_on(spawn_mock_chat_server(
        "Use the terse imperative 死守せよ / 守れ to match Captain Kestrel's combat register.".into(),
    ));
    let ask_res = call(
        &db,
        "segment_ask_llm",
        json!({
            "segment_id": seg.id,
            "question": "Should 'Hold' be an imperative or defensive phrasing?",
            "provider": "openai_compatible",
            "endpoint": ask_endpoint,
            "model": "mock-model",
        }),
    )
    .unwrap();
    let sent_ask_body = rt.block_on(ask_handle).unwrap();
    assert_eq!(ask_res["advisory_only"], json!(true));
    assert_eq!(ask_res["changed"], json!(false));
    assert!(ask_res["answer"].as_str().unwrap().contains("守れ"));
    assert!(sent_ask_body.contains("Captain Kestrel"));
    assert!(sent_ask_body.contains("エーテル門"));

    // Verify H-18 NEVER modified the segment target!
    let seg_after_ask = SegmentRepository::new(&db)
        .get_segment(&seg.id)
        .unwrap()
        .unwrap();
    assert!(!seg_after_ask.target_present);
    assert!(seg_after_ask.target.is_empty());

    // H-25 dry_run + real call with structured JSON drafts.
    let dry_draft = call(
        &db,
        "segment_draft_in_character",
        json!({
            "segment_id": seg.id,
            "provider": "openai_compatible",
            "endpoint": "http://127.0.0.1:9",
            "count": 2,
            "dry_run": true,
        }),
    )
    .unwrap();
    assert_eq!(dry_draft["advisory_only"], json!(true));
    assert_eq!(dry_draft["would_call"], json!(true));
    assert_eq!(dry_draft["changed"], json!(false));
    assert_eq!(dry_draft["requested_drafts"], json!(2));

    // Segment without speaker card must be refused cleanly on H-25.
    let unattributed_err = call(
        &db,
        "segment_draft_in_character",
        json!({
            "segment_id": segs[1].id,
            "provider": "openai_compatible",
            "endpoint": "http://127.0.0.1:9",
            "dry_run": true,
        }),
    )
    .unwrap_err();
    assert!(!unattributed_err.next.is_empty());

    let mock_drafts = serde_json::to_string(&json!({
        "drafts": [
            { "text": "エーテル門を死守しろ！", "rationale": "Sharp combat command" },
            { "text": "エーテル門から一歩も引くな！", "rationale": "Emphasizes holding ground" }
        ]
    }))
    .unwrap();
    let (draft_endpoint, draft_handle) = rt.block_on(spawn_mock_chat_server(mock_drafts));
    let draft_res = call(
        &db,
        "segment_draft_in_character",
        json!({
            "segment_id": seg.id,
            "provider": "openai_compatible",
            "endpoint": draft_endpoint,
            "direction": "urgent battlefield shout",
            "count": 2,
        }),
    )
    .unwrap();
    let sent_draft_body = rt.block_on(draft_handle).unwrap();
    assert_eq!(draft_res["advisory_only"], json!(true));
    assert_eq!(draft_res["changed"], json!(false));
    assert_eq!(draft_res["drafts"].as_array().unwrap().len(), 2);
    assert_eq!(draft_res["drafts"][0]["text"], json!("エーテル門を死守しろ！"));
    assert!(sent_draft_body.contains("urgent battlefield shout"));

    // Verify H-25 NEVER auto-inserted into the segment!
    let seg_after_draft = SegmentRepository::new(&db)
        .get_segment(&seg.id)
        .unwrap()
        .unwrap();
    assert!(!seg_after_draft.target_present);
}

#[test]
fn h27_character_card_variant_branches_diff_and_merge() {
    let dir = tempfile::tempdir().unwrap();
    let (db, project) = new_project(dir.path(), "card-branches", "en", "ja");

    let created = call(
        &db,
        "card_create",
        json!({ "project_id": project.id, "name": "Lady Sera" }),
    )
    .unwrap();
    let parent_id: Uuid = created["id"].as_str().unwrap().parse().unwrap();
    call(
        &db,
        "card_save",
        json!({
            "card_id": parent_id,
            "personality": "Polite noble speech (desu/masu).",
            "creator_notes": "Keep honorifics formal."
        }),
    )
    .unwrap();

    // Dry run branch creation writes nothing.
    let dry_branch = call(
        &db,
        "card_branch_create",
        json!({
            "card_id": parent_id,
            "branch_name": "rough-take",
            "personality": "Blunt, weary soldier voice.",
            "dry_run": true,
        }),
    )
    .unwrap();
    assert_eq!(dry_branch["changed"], json!(false));
    assert_eq!(
        call(&db, "card_branch_list", json!({ "card_id": parent_id })).unwrap()["count"],
        json!(0)
    );

    // Real branch creation + idempotent repeat.
    let branch_res = call(
        &db,
        "card_branch_create",
        json!({
            "card_id": parent_id,
            "branch_name": "rough-take",
            "personality": "Blunt, weary soldier voice.",
            "creator_notes": "Drop noble honorifics completely."
        }),
    )
    .unwrap();
    assert_eq!(branch_res["changed"], json!(true));
    let branch_id: Uuid = branch_res["branch"]["branch_card_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();

    let repeat = call(
        &db,
        "card_branch_create",
        json!({ "card_id": parent_id, "branch_name": "rough-take" }),
    )
    .unwrap();
    assert_eq!(repeat["changed"], json!(false));
    assert_eq!(repeat["branch"]["branch_card_id"], json!(branch_id));

    // List and side-by-side diff.
    let listed = call(&db, "card_branch_list", json!({ "card_id": parent_id })).unwrap();
    assert_eq!(listed["count"], json!(1));

    let diff = call(
        &db,
        "card_branch_diff",
        json!({ "branch_card_id": branch_id }),
    )
    .unwrap();
    assert_eq!(diff["parent_advanced"], json!(false));
    assert!(diff["difference_count"].as_u64().unwrap() >= 2);
    let diff_fields: Vec<&str> = diff["differences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["field"].as_str().unwrap())
        .collect();
    assert!(diff_fields.contains(&"personality"));
    assert!(diff_fields.contains(&"creator_notes"));

    // Dry run merge + selective field merge (`personality` only).
    let dry_merge = call(
        &db,
        "card_branch_merge",
        json!({
            "branch_card_id": branch_id,
            "fields": ["personality"],
            "dry_run": true,
        }),
    )
    .unwrap();
    assert_eq!(dry_merge["changed"], json!(false));
    assert_eq!(dry_merge["merged_fields"], json!(["personality"]));

    let merged = call(
        &db,
        "card_branch_merge",
        json!({
            "branch_card_id": branch_id,
            "fields": ["personality"],
            "note": "Adopt rougher personality while keeping formal notes",
        }),
    )
    .unwrap();
    assert_eq!(merged["changed"], json!(true));
    assert_eq!(merged["merged_fields"], json!(["personality"]));
    assert_eq!(merged["parent_revision_after"], json!(3));

    // Parent keeps canonical name & untouched creator_notes, adopts merged personality.
    let parent_after = CharacterCardRepository::new(&db)
        .get_card(&parent_id)
        .unwrap()
        .unwrap();
    assert_eq!(parent_after.data.name, "Lady Sera");
    assert_eq!(parent_after.data.personality, "Blunt, weary soldier voice.");
    assert_eq!(parent_after.data.creator_notes, "Keep honorifics formal.");

    // Repeating the same merge is idempotent (`changed: false`).
    let merge_again = call(
        &db,
        "card_branch_merge",
        json!({ "branch_card_id": branch_id, "fields": ["personality"] }),
    )
    .unwrap();
    assert_eq!(merge_again["changed"], json!(false));
}

#[test]
fn h28_review_lqa_scoring_and_export() {
    let dir = tempfile::tempdir().unwrap();
    let (db, project) = new_project(dir.path(), "lqa-review", "en", "fr");

    let xliff = project.path.join("chapter.xlf");
    std::fs::write(
        &xliff,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="chapter.txt">
    <body>
      <trans-unit id="1">
        <source>The ancient iron bridge spans the northern canyon under heavy snow.</source>
        <target>Le vieux pont de bois traverse le canyon.</target>
      </trans-unit>
      <trans-unit id="2">
        <source>Stay close to the lantern bearer until we reach the eastern outpost.</source>
        <target>Restez près du porteur de lanterne jusqu'à l'avant-poste oriental.</target>
      </trans-unit>
    </body>
  </file>
</xliff>"#,
    )
    .unwrap();
    let imp = call(
        &db,
        "file_import",
        json!({ "project_id": project.id, "file_path": xliff }),
    )
    .unwrap();
    let file_id: Uuid = imp["file_id"].as_str().unwrap().parse().unwrap();
    let segs = SegmentRepository::new(&db)
        .list_segments_by_file(&file_id)
        .unwrap();

    // Send back seg 0 (`rejected` + reviewer comment) and approve seg 1.
    let dry_rev = call(
        &db,
        "segment_review_set",
        json!({
            "segment_id": segs[0].id,
            "status": "rejected",
            "comment": "Mistranslated 'iron' as 'bois' (wood).",
            "dry_run": true,
        }),
    )
    .unwrap();
    assert_eq!(dry_rev["changed"], json!(false));

    let rev0 = call(
        &db,
        "segment_review_set",
        json!({
            "segment_id": segs[0].id,
            "status": "rejected",
            "comment": "Mistranslated 'iron' as 'bois' (wood).",
        }),
    )
    .unwrap();
    assert_eq!(rev0["changed"], json!(true));
    assert_eq!(rev0["status"], json!("rejected"));

    // Repeat is idempotent.
    let rev0_again = call(
        &db,
        "segment_review_set",
        json!({
            "segment_id": segs[0].id,
            "status": "rejected",
            "comment": "Mistranslated 'iron' as 'bois' (wood).",
        }),
    )
    .unwrap();
    assert_eq!(rev0_again["changed"], json!(false));

    call(
        &db,
        "segment_review_set",
        json!({ "segment_id": segs[1].id, "status": "approved" }),
    )
    .unwrap();

    // Record a major accuracy issue (5 penalty pts) + minor style issue (1 penalty pt).
    let issue1 = call(
        &db,
        "lqa_issue_add",
        json!({
            "segment_id": segs[0].id,
            "category": "accuracy",
            "severity": "major",
            "comment": "Wrong material: iron -> bois",
        }),
    )
    .unwrap();
    assert_eq!(issue1["changed"], json!(true));
    let issue1_id: Uuid = issue1["issue"]["id"].as_str().unwrap().parse().unwrap();

    // Idempotent duplicate check.
    let dup = call(
        &db,
        "lqa_issue_add",
        json!({
            "segment_id": segs[0].id,
            "category": "accuracy",
            "severity": "major",
            "comment": "Wrong material: iron -> bois",
        }),
    )
    .unwrap();
    assert_eq!(dup["changed"], json!(false));

    let report = call(&db, "lqa_report", json!({ "project_id": project.id })).unwrap();
    assert_eq!(report["open_issues"], json!(1));
    assert_eq!(report["weighted_penalty_points"], json!(5));
    assert_eq!(report["passed"], json!(false));
    assert_eq!(report["by_category"]["accuracy"], json!(1));
    assert_eq!(report["by_severity"]["major"], json!(1));

    // Export CSV and JSON reports; refuse `.byron`.
    let csv_out = dir.path().join("lqa-report.csv");
    let exp = call(
        &db,
        "lqa_report_export",
        json!({
            "project_id": project.id,
            "output_path": csv_out,
            "format": "csv",
        }),
    )
    .unwrap();
    assert_eq!(exp["changed"], json!(true));
    let csv_body = std::fs::read_to_string(&csv_out).unwrap();
    assert!(csv_body.contains("accuracy,major,5,false"));
    assert!(call(
        &db,
        "lqa_report_export",
        json!({
            "project_id": project.id,
            "output_path": dir.path().join("kit.byron").join("lqa.json"),
        }),
    )
    .is_err());

    // Resolve issue -> score rises to 100 and passes!
    let resolved = call(
        &db,
        "lqa_issue_resolve",
        json!({ "segment_id": segs[0].id, "issue_id": issue1_id }),
    )
    .unwrap();
    assert_eq!(resolved["changed"], json!(true));
    let report_after = call(&db, "lqa_report", json!({ "project_id": project.id })).unwrap();
    assert_eq!(report_after["open_issues"], json!(0));
    assert_eq!(report_after["resolved_issues"], json!(1));
    assert_eq!(report_after["mqm_score"], json!(100.0));
    assert_eq!(report_after["passed"], json!(true));
}

#[test]
fn h34_segment_context_cues_and_attachment_safety() {
    let dir = tempfile::tempdir().unwrap();
    let (db, project) = new_project(dir.path(), "context-cues", "en", "ja");

    // Create a mock in-game screenshot & voice clip inside the project folder.
    let assets_dir = project.path.join("assets").join("ch1");
    std::fs::create_dir_all(&assets_dir).unwrap();
    std::fs::write(assets_dir.join("gate.png"), b"\x89PNG-stub").unwrap();

    let xliff = project.path.join("lines.xlf");
    std::fs::write(
        &xliff,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="ja" datatype="plaintext" original="lines.txt">
    <body>
      <trans-unit id="ui_gate_01"><source>Open Gate</source></trans-unit>
    </body>
  </file>
</xliff>"#,
    )
    .unwrap();
    let imp = call(
        &db,
        "file_import",
        json!({ "project_id": project.id, "file_path": xliff }),
    )
    .unwrap();
    let file_id: Uuid = imp["file_id"].as_str().unwrap().parse().unwrap();
    let seg = &SegmentRepository::new(&db)
        .list_segments_by_file(&file_id)
        .unwrap()[0];

    // Refuse traversal path outside project root.
    assert!(call(
        &db,
        "segment_context_cue_set",
        json!({
            "segment_id": seg.id,
            "screenshot": "../../secret.png",
        }),
    )
    .is_err());

    // Dry run then real attach.
    let dry = call(
        &db,
        "segment_context_cue_set",
        json!({
            "segment_id": seg.id,
            "screenshot": "assets/ch1/gate.png",
            "audio": "assets/ch1/vo_missing.ogg",
            "scene_ref": "act1_gatehouse",
            "speaker_pose": "determined",
            "ui_region": "interaction_prompt",
            "notes": "Fits inside a 140px button",
            "dry_run": true,
        }),
    )
    .unwrap();
    assert_eq!(dry["changed"], json!(false));

    let set = call(
        &db,
        "segment_context_cue_set",
        json!({
            "segment_id": seg.id,
            "screenshot": "assets/ch1/gate.png",
            "audio": "assets/ch1/vo_missing.ogg",
            "scene_ref": "act1_gatehouse",
            "speaker_pose": "determined",
            "ui_region": "interaction_prompt",
            "notes": "Fits inside a 140px button",
        }),
    )
    .unwrap();
    assert_eq!(set["changed"], json!(true));

    // Read back cues: screenshot exists on disk, missing audio reports exists_on_disk: false.
    let cues = call(
        &db,
        "segment_context_cues",
        json!({ "segment_id": seg.id }),
    )
    .unwrap();
    assert_eq!(cues["screenshot"]["exists_on_disk"], json!(true));
    assert_eq!(cues["audio"]["exists_on_disk"], json!(false));
    assert_eq!(cues["scene_ref"], json!("act1_gatehouse"));
    assert_eq!(cues["speaker_pose"], json!("determined"));
    assert_eq!(cues["ui_region"], json!("interaction_prompt"));

    // Idempotent repeat.
    let repeat = call(
        &db,
        "segment_context_cue_set",
        json!({
            "segment_id": seg.id,
            "screenshot": "assets/ch1/gate.png",
        }),
    )
    .unwrap();
    assert_eq!(repeat["changed"], json!(false));
}

#[test]
fn h41_deterministic_sync_bundle_and_conflict_policies() {
    let dir = tempfile::tempdir().unwrap();
    let xliff_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="script.txt">
    <body>
      <trans-unit id="s1"><source>Good morning.</source></trans-unit>
      <trans-unit id="s2"><source>See you tomorrow.</source></trans-unit>
    </body>
  </file>
</xliff>"#;

    // Two teammates / devices with the same source file.
    let (db_a, proj_a) = new_project(dir.path(), "device-a", "en", "fr");
    let (db_b, proj_b) = new_project(dir.path(), "device-b", "en", "fr");

    let file_a = proj_a.path.join("script.xlf");
    let file_b = proj_b.path.join("script.xlf");
    std::fs::write(&file_a, xliff_xml).unwrap();
    std::fs::write(&file_b, xliff_xml).unwrap();

    let imp_a = call(
        &db_a,
        "file_import",
        json!({ "project_id": proj_a.id, "file_path": file_a }),
    )
    .unwrap();
    let imp_b = call(
        &db_b,
        "file_import",
        json!({ "project_id": proj_b.id, "file_path": file_b }),
    )
    .unwrap();
    let fid_a: Uuid = imp_a["file_id"].as_str().unwrap().parse().unwrap();
    let fid_b: Uuid = imp_b["file_id"].as_str().unwrap().parse().unwrap();
    let segs_a = SegmentRepository::new(&db_a)
        .list_segments_by_file(&fid_a)
        .unwrap();
    let segs_b = SegmentRepository::new(&db_b)
        .list_segments_by_file(&fid_b)
        .unwrap();

    // Device A translates both segments and creates a glossary term + character card.
    for (seg, tx) in [(&segs_a[0], "Bonjour."), (&segs_a[1], "À demain.")] {
        call(
            &db_a,
            "segment_update",
            json!({
                "id": seg.id,
                "target": tx,
                "expected_revision": seg.revision,
                "operation_id": Uuid::new_v4(),
            }),
        )
        .unwrap();
    }
    call(
        &db_a,
        "card_create",
        json!({ "project_id": proj_a.id, "name": "Herald" }),
    )
    .unwrap();

    // Device B translates segment 0 differently (conflict!) and leaves segment 1 untranslated (clean fast-forward!).
    call(
        &db_b,
        "segment_update",
        json!({
            "id": segs_b[0].id,
            "target": "Salut !",
            "expected_revision": segs_b[0].revision,
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();

    // Export deterministic sync bundle from Device A (dry_run + real + idempotent repeat).
    let bundle_path = dir.path().join("sync-a.json");
    let dry_exp = call(
        &db_a,
        "sync_bundle_export",
        json!({ "project_id": proj_a.id, "output_path": bundle_path, "dry_run": true }),
    )
    .unwrap();
    assert_eq!(dry_exp["changed"], json!(false));
    assert!(!bundle_path.exists());

    let exp = call(
        &db_a,
        "sync_bundle_export",
        json!({ "project_id": proj_a.id, "output_path": bundle_path }),
    )
    .unwrap();
    assert_eq!(exp["changed"], json!(true));
    assert_eq!(exp["segments_exported"], json!(2));
    assert_eq!(exp["cards_exported"], json!(1));
    let exp_again = call(
        &db_a,
        "sync_bundle_export",
        json!({ "project_id": proj_a.id, "output_path": bundle_path }),
    )
    .unwrap();
    assert_eq!(exp_again["changed"], json!(false));
    assert_eq!(exp_again["content_sha256"], exp["content_sha256"]);

    // Inspect on Device B: detects 1 conflict on s1 and 1 clean fast-forward on s2.
    let inspected = call(
        &db_b,
        "sync_bundle_inspect",
        json!({ "project_id": proj_b.id, "bundle_path": bundle_path }),
    )
    .unwrap();
    assert_eq!(inspected["conflict_count"], json!(1));
    assert_eq!(inspected["conflicts"][0]["local_target"], json!("Salut !"));
    assert_eq!(inspected["conflicts"][0]["incoming_target"], json!("Bonjour."));
    assert_eq!(inspected["cards_added"], json!(1));

    // Import with default `flag_review`: keeps local "Salut !", flags s1 `rejected` with warning note,
    // fast-forwards s2 to "À demain.", adds Herald card!
    let imported = call(
        &db_b,
        "sync_bundle_import",
        json!({ "project_id": proj_b.id, "bundle_path": bundle_path }),
    )
    .unwrap();
    assert_eq!(imported["changed"], json!(true));
    assert_eq!(imported["conflict_count"], json!(1));
    assert_eq!(imported["cards_added"], json!(1));

    let segs_b_after = SegmentRepository::new(&db_b)
        .list_segments_by_file(&fid_b)
        .unwrap();
    assert_eq!(segs_b_after[0].target, "Salut !");
    assert_eq!(segs_b_after[0].status, SegmentStatus::Rejected);
    assert!(segs_b_after[0]
        .notes
        .iter()
        .any(|n| n.content.contains("Bonjour.")));
    assert_eq!(segs_b_after[1].target, "À demain.");

    // Replaying the same import with `flag_review` is idempotent (`changed: false`).
    let replay = call(
        &db_b,
        "sync_bundle_import",
        json!({ "project_id": proj_b.id, "bundle_path": bundle_path }),
    )
    .unwrap();
    assert_eq!(replay["changed"], json!(false));

    // Explicit `take_incoming` resolves the conflict in favor of incoming target.
    let take_inc = call(
        &db_b,
        "sync_bundle_import",
        json!({
            "project_id": proj_b.id,
            "bundle_path": bundle_path,
            "conflict_policy": "take_incoming",
        }),
    )
    .unwrap();
    assert_eq!(take_inc["changed"], json!(true));
    let seg0_final = SegmentRepository::new(&db_b)
        .get_segment(&segs_b[0].id)
        .unwrap()
        .unwrap();
    assert_eq!(seg0_final.target, "Bonjour.");

    // Tampered bundle SHA-256 is refused cleanly.
    let tampered = dir.path().join("tampered.json");
    let raw = std::fs::read_to_string(&bundle_path).unwrap();
    std::fs::write(&tampered, raw.replace("Bonjour.", "Tampered!")).unwrap();
    assert!(call(
        &db_b,
        "sync_bundle_inspect",
        json!({ "project_id": proj_b.id, "bundle_path": tampered }),
    )
    .is_err());

    // Regression (BUG_0006): language-pair mismatch is refused.
    let (db_ja, proj_ja) = new_project(dir.path(), "device-ja", "en", "ja");
    assert!(call(
        &db_ja,
        "sync_bundle_import",
        json!({ "project_id": proj_ja.id, "bundle_path": bundle_path }),
    )
    .is_err());
}

#[test]
fn devin_review_regressions_reimport_3way_merge_csv_and_sync_ancestry() {
    let dir = tempfile::tempdir().unwrap();

    // 1. BUG_0001 + SEC_0001 + BUG_0005: reimport preserves LQA issues & context cues,
    //    CSV export neutralizes formula injection, and review advances edit_revision.
    let (db, project) = new_project(dir.path(), "reimport-lqa", "en", "fr");
    let xlf_path = project.path.join("ui.xlf");
    std::fs::write(
        &xlf_path,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="ui.txt">
    <body>
      <trans-unit id="u1"><source>=SUM(A1:A2) Press start</source><target>Appuyez</target></trans-unit>
    </body>
  </file>
</xliff>"#,
    )
    .unwrap();
    let imp = call(
        &db,
        "file_import",
        json!({ "project_id": project.id, "file_path": xlf_path }),
    )
    .unwrap();
    let file_id: Uuid = imp["file_id"].as_str().unwrap().parse().unwrap();
    let seg_before = SegmentRepository::new(&db)
        .list_segments_by_file(&file_id)
        .unwrap()
        .remove(0);
    let rev_before = seg_before.revision;

    call(
        &db,
        "lqa_issue_add",
        json!({
            "segment_id": seg_before.id,
            "category": "accuracy",
            "severity": "major",
            "comment": "=HYPERLINK(\"http://evil\") check wording",
        }),
    )
    .unwrap();
    call(
        &db,
        "segment_context_cue_set",
        json!({
            "segment_id": seg_before.id,
            "screenshot": "assets/title.png",
            "scene_ref": "title_screen",
        }),
    )
    .unwrap();
    call(
        &db,
        "segment_review_set",
        json!({ "segment_id": seg_before.id, "status": "approved" }),
    )
    .unwrap();

    // Stale edit using pre-review revision must be rejected (BUG_0005).
    assert!(call(
        &db,
        "segment_update",
        json!({
            "id": seg_before.id,
            "target": "Stale overwrite",
            "expected_revision": rev_before,
            "operation_id": Uuid::new_v4(),
        }),
    )
    .is_err());

    // CSV formula injection neutralized (SEC_0001).
    let csv_path = dir.path().join("formula-safe.csv");
    call(
        &db,
        "lqa_report_export",
        json!({ "project_id": project.id, "output_path": csv_path, "format": "csv" }),
    )
    .unwrap();
    let csv_text = std::fs::read_to_string(&csv_path).unwrap();
    assert!(csv_text.contains("'=SUM(A1:A2) Press start"), "{csv_text}");
    assert!(csv_text.contains("'=HYPERLINK("), "{csv_text}");

    // Source reimport adding a second unit preserves LQA issue & context cues on u1 (BUG_0001).
    std::fs::write(
        &xlf_path,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="ui.txt">
    <body>
      <trans-unit id="u1"><source>=SUM(A1:A2) Press start</source><target>Appuyez</target></trans-unit>
      <trans-unit id="u2"><source>Quit game</source></trans-unit>
    </body>
  </file>
</xliff>"#,
    )
    .unwrap();
    call(
        &db,
        "file_reimport",
        json!({ "file_id": file_id }),
    )
    .unwrap();
    let rep_after = call(&db, "lqa_report", json!({ "project_id": project.id })).unwrap();
    assert_eq!(rep_after["open_issues"], json!(1));
    let cues_after = call(
        &db,
        "segment_context_cues",
        json!({ "segment_id": seg_before.id }),
    )
    .unwrap();
    assert_eq!(cues_after["scene_ref"], json!("title_screen"));

    // 2. BUG_0004: 3-way card branch merge preserves parent-only edits and detects conflicts.
    let parent_id: Uuid = call(
        &db,
        "card_create",
        json!({ "project_id": project.id, "name": "Vex" }),
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    call(
        &db,
        "card_save",
        json!({
            "card_id": parent_id,
            "personality": "Base personality",
            "mes_example": "Base example",
        }),
    )
    .unwrap();
    let branch_id: Uuid = call(
        &db,
        "card_branch_create",
        json!({
            "card_id": parent_id,
            "branch_name": "snarky",
            "personality": "Snarky personality",
        }),
    )
    .unwrap()["branch"]["branch_card_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    // Parent updates `mes_example` independently after the fork.
    call(
        &db,
        "card_save",
        json!({
            "card_id": parent_id,
            "mes_example": "Updated parent example",
        }),
    )
    .unwrap();
    // Default 3-way merge adopts branch's `personality` WITHOUT reverting parent's `mes_example`!
    let merged = call(
        &db,
        "card_branch_merge",
        json!({ "branch_card_id": branch_id }),
    )
    .unwrap();
    assert_eq!(merged["merged_fields"], json!(["personality"]));
    let parent_card = CharacterCardRepository::new(&db)
        .get_card(&parent_id)
        .unwrap()
        .unwrap();
    assert_eq!(parent_card.data.personality, "Snarky personality");
    assert_eq!(parent_card.data.mes_example, "Updated parent example");

    // 3. BUG_0002 + BUG_0003 + BUG_0005 + BUG_0007 + BUG_0008:
    //    External in-place paths, multi-section duplicate unit IDs, notes merge,
    //    clean second sync fast-forward, stale replay protection, and revision bump.
    let multi_xlf = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="menu.txt">
    <body><trans-unit id="1"><source>Open</source></trans-unit></body>
  </file>
  <file source-language="en" target-language="fr" datatype="plaintext" original="chest.txt">
    <body><trans-unit id="1"><source>Open</source></trans-unit></body>
  </file>
</xliff>"#;
    let ext_a = dir.path().join("alice-downloads").join("shared.xlf");
    let ext_b = dir.path().join("bob-downloads").join("shared.xlf");
    std::fs::create_dir_all(ext_a.parent().unwrap()).unwrap();
    std::fs::create_dir_all(ext_b.parent().unwrap()).unwrap();
    std::fs::write(&ext_a, multi_xlf).unwrap();
    std::fs::write(&ext_b, multi_xlf).unwrap();

    let (db_a, proj_a) = new_project(dir.path(), "alice", "en", "fr");
    let (db_b, proj_b) = new_project(dir.path(), "bob", "en", "fr");
    let fa: Uuid = call(
        &db_a,
        "file_import",
        json!({ "project_id": proj_a.id, "file_path": ext_a }),
    )
    .unwrap()["file_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let fb: Uuid = call(
        &db_b,
        "file_import",
        json!({ "project_id": proj_b.id, "file_path": ext_b }),
    )
    .unwrap()["file_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();

    let segs_a = SegmentRepository::new(&db_a)
        .list_segments_by_file(&fa)
        .unwrap();
    let segs_b = SegmentRepository::new(&db_b)
        .list_segments_by_file(&fb)
        .unwrap();
    assert_eq!(segs_a.len(), 2);
    assert_eq!(segs_b.len(), 2);
    let bob_rev0 = segs_b[0].revision;

    // Alice translates the two distinct "Open" units differently and adds a note.
    call(
        &db_a,
        "segment_update",
        json!({
            "id": segs_a[0].id,
            "target": "Ouvrir (menu)",
            "expected_revision": segs_a[0].revision,
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    call(
        &db_a,
        "segment_update",
        json!({
            "id": segs_a[1].id,
            "target": "Ouvrir le coffre",
            "expected_revision": segs_a[1].revision,
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    call(
        &db_a,
        "segment_review_set",
        json!({
            "segment_id": segs_a[0].id,
            "status": "translated",
            "comment": "Keep menu verb short",
        }),
    )
    .unwrap();

    // First sync Alice -> Bob (different Downloads folders + duplicate unit IDs + note).
    let bundle_1 = dir.path().join("sync-1.json");
    call(
        &db_a,
        "sync_bundle_export",
        json!({ "project_id": proj_a.id, "output_path": bundle_1 }),
    )
    .unwrap();
    let imp_1 = call(
        &db_b,
        "sync_bundle_import",
        json!({ "project_id": proj_b.id, "bundle_path": bundle_1 }),
    )
    .unwrap();
    assert_eq!(imp_1["segments_updated"], json!(2));
    assert_eq!(imp_1["notes_added"], json!(1));
    assert_eq!(imp_1["conflict_count"], json!(0));

    let bob_after_1 = SegmentRepository::new(&db_b)
        .list_segments_by_file(&fb)
        .unwrap();
    assert_eq!(bob_after_1[0].target, "Ouvrir (menu)");
    assert_eq!(bob_after_1[1].target, "Ouvrir le coffre");
    assert!(bob_after_1[0]
        .notes
        .iter()
        .any(|n| n.content == "Keep menu verb short"));
    // Sync bumped Bob's edit_revision so stale edit fails (BUG_0005).
    assert!(bob_after_1[0].revision > bob_rev0);

    // Alice corrects unit 0; Bob has NOT edited unit 0 -> clean 2nd sync fast-forwards without conflict!
    let a0_cur = SegmentRepository::new(&db_a)
        .get_segment(&segs_a[0].id)
        .unwrap()
        .unwrap();
    call(
        &db_a,
        "segment_update",
        json!({
            "id": a0_cur.id,
            "target": "Ouvrir",
            "expected_revision": a0_cur.revision,
            "operation_id": Uuid::new_v4(),
        }),
    )
    .unwrap();
    // Meanwhile Bob approves unit 1; replaying older bundle_1 must NOT downgrade Bob's approval!
    call(
        &db_b,
        "segment_review_set",
        json!({ "segment_id": bob_after_1[1].id, "status": "approved" }),
    )
    .unwrap();
    let stale_replay = call(
        &db_b,
        "sync_bundle_import",
        json!({ "project_id": proj_b.id, "bundle_path": bundle_1 }),
    )
    .unwrap();
    assert_eq!(stale_replay["conflict_count"], json!(0));
    assert_eq!(
        SegmentRepository::new(&db_b)
            .get_segment(&bob_after_1[1].id)
            .unwrap()
            .unwrap()
            .status,
        SegmentStatus::Approved,
        "stale replay must not overwrite Bob's approval"
    );

    let bundle_2 = dir.path().join("sync-2.json");
    call(
        &db_a,
        "sync_bundle_export",
        json!({ "project_id": proj_a.id, "output_path": bundle_2 }),
    )
    .unwrap();
    let imp_2 = call(
        &db_b,
        "sync_bundle_import",
        json!({ "project_id": proj_b.id, "bundle_path": bundle_2 }),
    )
    .unwrap();
    assert_eq!(imp_2["conflict_count"], json!(0));
    assert_eq!(
        SegmentRepository::new(&db_b)
            .get_segment(&bob_after_1[0].id)
            .unwrap()
            .unwrap()
            .target,
        "Ouvrir",
        "clean second sync must fast-forward Alice's correction when Bob did not edit"
    );
}
