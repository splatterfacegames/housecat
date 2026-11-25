//! Journeys H-20, H-21 and H-24 through the registry: a voice check is
//! advice and never edits; a card revision's stale lines are listed and
//! queued for rework at most once; voice-aware matching is a project switch.

use std::io::{Read, Write};
use std::net::TcpListener;

use housecat_core::db::{Database, ProjectRepository};
use housecat_core::models::{LanguageCode, Project};
use housecat_core::services::actions;
use serde_json::{json, Map, Value};
use tempfile::TempDir;
use uuid::Uuid;

const VTT: &str = "WEBVTT\n\n1\n00:00:01.000 --> 00:00:03.000\n<v Mika>遅刻だよ！\n\n2\n00:00:03.500 --> 00:00:05.000\n<v Mika>先に行くね。\n\n3\n00:00:05.500 --> 00:00:07.000\n<v Sora>待って。\n";

struct World {
    _dir: TempDir,
    db: std::sync::Arc<Database>,
    project_id: Uuid,
    segments: Vec<String>,
    card_id: String,
}

fn args(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn run(w: &World, id: &str, value: Value) -> Result<Value, actions::Failure> {
    actions::run(&w.db, id, &args(value), "test:local")
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let db = std::sync::Arc::new(Database::new(dir.path().join("housecat.db")).unwrap());
    let project_dir = dir.path().join("project");
    std::fs::create_dir_all(&project_dir).unwrap();
    let project = Project::new(
        "Lantern Street".into(),
        LanguageCode::new_unchecked("ja"),
        LanguageCode::new_unchecked("en"),
        project_dir.clone(),
    );
    ProjectRepository::new(&db).create_project(&project).unwrap();
    let file = project_dir.join("scene.vtt");
    std::fs::write(&file, VTT).unwrap();
    let mut w = World { _dir: dir, db, project_id: project.id, segments: Vec::new(), card_id: String::new() };
    run(&w, "file_import", json!({ "project_id": w.project_id, "file_path": file })).unwrap();
    let listed = run(&w, "segment_list", json!({ "project_id": w.project_id })).unwrap();
    w.segments = listed["segments"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_string()).collect();
    let card = run(&w, "card_create", json!({ "project_id": w.project_id, "name": "Mika" })).unwrap();
    w.card_id = card["id"].as_str().unwrap().to_string();
    run(&w, "card_save", json!({ "card_id": w.card_id, "personality": "Brash, quick, teases Sora.", "note": "r2" })).unwrap();
    run(&w, "speaker_map", json!({ "project_id": w.project_id, "speaker": "Mika", "card_id": w.card_id })).unwrap();
    w
}

fn translate(w: &World, index: usize, text: &str) {
    let current = run(w, "segment_get", json!({ "id": w.segments[index] })).unwrap()["current"].clone();
    run(
        w,
        "segment_edit_v2",
        json!({
            "segment_id": w.segments[index],
            "operation_id": Uuid::new_v4(),
            "expected_revision": current["revision"],
            "patch": { "target": { "set": text } },
        }),
    )
    .unwrap();
}

fn lines(db: &Database) -> Vec<String> {
    let conn = db.get().unwrap();
    let mut stmt = conn.prepare("SELECT id, target, status, modified_at FROM segments ORDER BY id").unwrap();
    stmt.query_map([], |r| {
        Ok(format!("{}|{}|{}|{}", r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

#[test]
fn a_card_revision_lists_its_stale_lines_and_queues_each_once() {
    let w = world();
    translate(&w, 0, "You're late!");
    translate(&w, 1, "I'll go first.");
    translate(&w, 2, "Wait.");
    // Lines translated, then the card changes: the two Mika lines predate it.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    run(&w, "card_save", json!({ "card_id": w.card_id, "personality": "Brash; never polite.", "note": "r3" })).unwrap();
    let before = lines(&w.db);

    let stale = run(&w, "card_stale_lines", json!({ "project_id": w.project_id, "card_id": w.card_id })).unwrap();
    assert_eq!(stale["count"], 2, "{stale}");
    assert!(stale["lines"].as_array().unwrap().iter().all(|line| line["open_rework"] == false));

    let preview = run(&w, "card_rework_queue", json!({ "project_id": w.project_id, "card_id": w.card_id, "dry_run": true })).unwrap();
    assert_eq!((preview["queued"].clone(), preview["changed"].clone()), (json!(2), json!(false)), "{preview}");
    let queued = run(&w, "card_rework_queue", json!({ "project_id": w.project_id, "card_id": w.card_id })).unwrap();
    assert_eq!((queued["queued"].clone(), queued["skipped"].clone()), (json!(2), json!(0)), "{queued}");
    let again = run(&w, "card_rework_queue", json!({ "project_id": w.project_id, "card_id": w.card_id })).unwrap();
    assert_eq!((again["queued"].clone(), again["skipped"].clone(), again["changed"].clone()), (json!(0), json!(2), json!(false)));
    assert_eq!(lines(&w.db), before, "queueing rework changed a line");
    let stale = run(&w, "card_stale_lines", json!({ "project_id": w.project_id, "card_id": w.card_id })).unwrap();
    assert!(stale["lines"].as_array().unwrap().iter().all(|line| line["open_rework"] == true));

    let wrong = run(&w, "card_rework_queue", json!({ "project_id": w.project_id, "card_id": w.card_id, "segment_ids": [w.segments[2]] })).unwrap_err();
    assert!(wrong.next.contains("card_stale_lines"), "{wrong:?}");
}

/// One HTTP reply from a stand-in Ollama, on a thread; the request body is
/// sent back over the channel.
fn ollama_once(reply: &str) -> (String, std::sync::mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let body = json!({ "model": "stub", "response": reply, "done": true }).to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut buffer = [0u8; 8192];
        loop {
            let n = stream.read(&mut buffer).unwrap();
            request.extend_from_slice(&buffer[..n]);
            let text = String::from_utf8_lossy(&request).to_string();
            if let Some(head) = text.find("\r\n\r\n") {
                let length = text[..head]
                    .lines()
                    .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                    .unwrap_or(0);
                if request.len() >= head + 4 + length {
                    let _ = tx.send(text[head + 4..].to_string());
                    break;
                }
            }
            if n == 0 {
                break;
            }
        }
        let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
        stream.write_all(response.as_bytes()).unwrap();
    });
    (endpoint, rx)
}

#[test]
fn a_voice_check_is_advice_and_never_edits_the_line() {
    let w = world();
    translate(&w, 1, "I shall proceed ahead, if you would permit me.");
    let before = lines(&w.db);
    let (endpoint, sent) = ollama_once("OFF VOICE\nToo polite for Mika.");
    let checked = run(
        &w,
        "segment_voice_check",
        json!({ "segment_id": w.segments[1], "endpoint": endpoint, "model": "stub" }),
    )
    .unwrap();
    assert_eq!(checked["verdict"], "off_voice", "{checked}");
    assert_eq!(checked["checked_by"], "ollama:stub");
    assert_eq!(checked["changed"], false);
    assert_eq!(lines(&w.db), before, "a voice check changed the line");
    let request = sent.recv().unwrap();
    assert!(request.contains("Brash"), "the card was not sent: {request}");

    let (endpoint, _) = ollama_once("Hard to say.");
    let unclear = run(&w, "segment_voice_check", json!({ "segment_id": w.segments[1], "endpoint": endpoint })).unwrap();
    assert_eq!(unclear["verdict"], "unclear");

    let untranslated = run(&w, "segment_voice_check", json!({ "segment_id": w.segments[0], "endpoint": "http://127.0.0.1:9" })).unwrap_err();
    assert!(!untranslated.next.is_empty());
    let unmapped = run(&w, "segment_voice_check", json!({ "segment_id": w.segments[2], "endpoint": "http://127.0.0.1:9" })).unwrap_err();
    assert!(unmapped.next.contains("speaker_map"), "{unmapped:?}");
}

#[test]
fn voice_aware_matching_is_a_project_switch() {
    let w = world();
    let preview = run(&w, "project_voice_set", json!({ "project_id": w.project_id, "enabled": true, "dry_run": true })).unwrap();
    assert_eq!(preview["changed"], false);
    let on = run(&w, "project_voice_set", json!({ "project_id": w.project_id, "enabled": true, "out_of_scope_penalty": 15 })).unwrap();
    assert_eq!((on["changed"].clone(), on["voice"]["enabled"].clone()), (json!(true), json!(true)), "{on}");
    let again = run(&w, "project_voice_set", json!({ "project_id": w.project_id, "enabled": true, "out_of_scope_penalty": 15 })).unwrap();
    assert_eq!(again["changed"], false);
    let project = run(&w, "project_get", json!({ "id": w.project_id })).unwrap();
    assert_eq!(project["settings"]["voice"]["enabled"], true, "{project}");
}


/// Importing a character's later phase does not move their unbounded lines
/// into it: the project's default phase for them stays where it was.
#[test]
fn a_later_phase_does_not_become_the_project_default() {
    let w = world();
    let character = run(&w, "card_get", json!({ "card_id": w.card_id })).unwrap()["character_id"].clone();
    // Resolve the tag so the lines are attributed and stamped with a phase.
    run(&w, "speaker_unmap", json!({ "project_id": w.project_id, "speaker": "Mika" })).unwrap();
    run(&w, "voice_add_alias", json!({ "project_id": w.project_id, "character_id": character, "alias": "Mika" })).unwrap();
    let first = run(&w, "segment_get", json!({ "id": w.segments[0] })).unwrap()["current"]["phase_id"].clone();
    assert!(first.is_string(), "the mapped line has a phase");
    let card = json!({ "spec": "chara_card_v2", "spec_version": "2.0", "data": { "name": "Mika", "personality": "Quiet now." } });
    run(
        &w,
        "voice_import_card",
        json!({ "project_id": w.project_id, "json": card.to_string(), "character_id": character, "phase_key": "later", "phase_name": "Later", "phase_index": 1 }),
    )
    .unwrap();
    let after = run(&w, "segment_get", json!({ "id": w.segments[0] })).unwrap()["current"]["phase_id"].clone();
    assert_eq!(after, first, "a later phase moved an unbounded line");
}

/// A stand-in OpenAI-compatible server: answers each request with the next
/// reply, and hands back each request body.
fn openai_replies(replies: Vec<&'static str>) -> (String, std::sync::mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for reply in replies {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 16384];
            loop {
                let n = stream.read(&mut buffer).unwrap();
                request.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&request).to_string();
                if let Some(head) = text.find("\r\n\r\n") {
                    let length = text[..head]
                        .lines()
                        .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    if request.len() >= head + 4 + length {
                        let _ = tx.send(text[head + 4..].to_string());
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let content = json!({ "translation": reply }).to_string();
            let body = json!({ "choices": [{ "message": { "role": "assistant", "content": content } }] }).to_string();
            let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (endpoint, rx)
}

#[test]
fn an_mt_draft_sends_the_card_only_when_asked_and_is_never_written() {
    let w = world();
    let before = lines(&w.db);
    let (endpoint, sent) = openai_replies(vec!["I'm going on ahead.", "I'm going on ahead!", "<v Mika>先に行くね。"]);
    let plain = run(&w, "segment_mt_draft", json!({ "segment_id": w.segments[1], "provider": "openai_compatible", "endpoint": endpoint })).unwrap();
    assert_eq!(plain["translation"], "I'm going on ahead.", "{plain}");
    assert!(plain["card"].is_null());
    let request = sent.recv().unwrap();
    assert!(!request.contains(r#"\"character_context\":"#) && !request.contains("Brash"), "the card was sent unasked: {request}");

    let with_card = run(&w, "segment_mt_draft", json!({ "segment_id": w.segments[1], "provider": "openai_compatible", "endpoint": endpoint, "use_card": true })).unwrap();
    assert_eq!(with_card["card"]["name"], "Mika", "{with_card}");
    let request = sent.recv().unwrap();
    assert!(request.contains(r#"\"character_context\":"#) && request.contains("Brash"), "the card was not sent: {request}");

    // A reply that echoes the source is flagged, and nothing is written.
    let echoed = run(&w, "segment_mt_draft", json!({ "segment_id": w.segments[1], "provider": "openai_compatible", "endpoint": endpoint })).unwrap();
    assert!(!echoed["flags"].as_array().unwrap().is_empty(), "{echoed}");
    assert_eq!(echoed["changed"], false);
    assert_eq!(lines(&w.db), before, "an MT draft wrote a line");
}
