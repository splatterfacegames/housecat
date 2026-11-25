//! Invariant tests for the successor project archive (packet L14-05):
//! backup closure, strict restore, cross-process admission and crash
//! recovery. Every assertion is against `SELECT *` dumps, member listings
//! and digests taken independently of the code under test.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use tempfile::{tempdir, TempDir};
use uuid::Uuid;

use super::*;
use crate::db::archive_store::archive_store_tests::{
    dump, insert_project, listing, oracle_manifest, sha256_hex, AVATAR_A, AVATAR_B,
    SOURCE_GRAPH_DOCX,
};
use crate::db::archive_store::{
    AssetRole, AssetStore, DocumentContext, DocumentEpoch, DocxRetainedManifestVerifier,
    EvidenceOrigin, NewProvenanceDecision, OwnerTable, ProvenanceClassification,
};
use crate::db::project_archive_v3::{
    peek_format, read_archive, Value, ARCHIVE_LIMITS, MANIFEST_MEMBER, TABLE_ORDER,
};
use crate::db::{CharacterCardRepository, Database};
use crate::services::assets::{AssetProducers, OwnerRef, PreservedOriginalRequest};

// ---------------------------------------------------------------------------
// Fixture: a project with every kind of history the contract lists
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

impl Workspace {
    fn reopen(&self) -> Database {
        Database::new(self.dir.path().join("housecat.db")).unwrap()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Seed {
    pub p: Uuid,
    pub q: Uuid,
    pub project_root: PathBuf,
    pub file: Uuid,
    pub docx_file: Uuid,
    pub segments: [Uuid; 3],
    pub card: Uuid,
    pub shared_card: Uuid,
    pub tm: Uuid,
    pub e1: Uuid,
    pub e2: Uuid,
    pub single_operation: Uuid,
    pub batch_operation: Uuid,
    pub pending_operation: Uuid,
}

fn now() -> &'static str {
    "2026-09-09T00:00:00Z"
}

fn avatar_generation_bytes() -> [Vec<u8>; 4] {
    let mut a2 = AVATAR_A.to_vec();
    a2.push(0x01);
    let mut b2 = AVATAR_B.to_vec();
    b2.push(0x02);
    [AVATAR_A.to_vec(), AVATAR_B.to_vec(), a2, b2]
}

/// Builds P with: a plain source file (two generations, current = second),
/// three segments carrying the three presence pairs, revisions and a prompt,
/// a card with four avatar generations, Q's card shared → revoked → re-granted,
/// a DOCX file with a historical epoch E1 and a current epoch E2, a project
/// TM with two units (FTS), a glossary, a client, a character with a phase,
/// an alias and a phase boundary, a V1 single edit (legacy marker), a
/// completed V1 batch dispatch with a `project` → `project_deleted`
/// provenance trail, and a pending dispatch.
pub(crate) fn seed(workspace: &Workspace) -> Seed {
    let conn = workspace.db.get().unwrap();
    let p = Uuid::new_v4();
    let q = insert_project(&conn);
    let project_root = workspace.dir.path().join("projects").join(p.to_string());
    std::fs::create_dir_all(&project_root).unwrap();
    let client = Uuid::new_v4();
    conn.execute(
        "INSERT INTO clients (id, name, email, created_at, rate_per_word, currency) VALUES (?, 'Client', 'c@example.com', ?, 0.12, 'JPY')",
        rusqlite::params![client.to_string(), now()],
    )
    .unwrap();
    let tm = Uuid::new_v4();
    let glossary = Uuid::new_v4();
    let voice_profile = Uuid::new_v4();
    let settings = serde_json::json!({
        "tm_ids": [tm.to_string()],
        "glossary_ids": [glossary.to_string()],
        "voice_profiles": [{"id": voice_profile.to_string(), "name": "Narrator"}],
        "keep": {"unknown": true}
    });
    conn.execute(
        "INSERT INTO projects (id, name, source_lang, target_lang, created_at, modified_at, path, settings, stats, client_id)
         VALUES (?, 'P', 'ja', 'en', ?, ?, ?, ?, '{\"words\":3}', ?)",
        rusqlite::params![p.to_string(), now(), now(), project_root.to_string_lossy().to_string(), settings.to_string(), client.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO voice_profiles (id, name, formality, created_at, modified_at) VALUES (?, 'Narrator', 2, ?, ?)",
        rusqlite::params![voice_profile.to_string(), now(), now()],
    )
    .unwrap();
    // Translation memory (project type) with two units; FTS is derived.
    conn.execute(
        "INSERT INTO translation_memories (id, name, tm_type, source_lang, target_lang, created_at, modified_at, entry_count, client_id)
         VALUES (?, 'Project TM', 'project', 'ja', 'en', ?, ?, 2, ?)",
        rusqlite::params![tm.to_string(), now(), now(), client.to_string()],
    )
    .unwrap();
    for (source, target) in [("こんにちは", "hello"), ("さようなら", "goodbye")] {
        conn.execute(
            "INSERT INTO translation_units (id, tm_id, source_lang, target_lang, source, target, source_normalized, source_hash, created_at, modified_at, metadata)
             VALUES (?, ?, 'ja', 'en', ?, ?, ?, 7, ?, ?, '{\"k\": [1, 2]}')",
            rusqlite::params![Uuid::new_v4().to_string(), tm.to_string(), source, target, source, now(), now()],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO project_tm_links (project_id, tm_id, priority, read_only) VALUES (?, ?, 1, 0)",
        rusqlite::params![p.to_string(), tm.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO glossaries (id, name, source_lang, target_lang, created_at, modified_at, entry_count, client_id) VALUES (?, 'G', 'ja', 'en', ?, ?, 1, ?)",
        rusqlite::params![glossary.to_string(), now(), now(), client.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO glossary_entries (id, glossary_id, source_term, target_term, status, created_at, modified_at, forbidden_terms) VALUES (?, ?, '猫', 'cat', 'deprecated', ?, ?, '[\"kitty\"]')",
        rusqlite::params![Uuid::new_v4().to_string(), glossary.to_string(), now(), now()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO project_glossary_links (project_id, glossary_id, priority) VALUES (?, ?, 0)",
        rusqlite::params![p.to_string(), glossary.to_string()],
    )
    .unwrap();
    // Plain source file with bytes on disk.
    let file = Uuid::new_v4();
    std::fs::write(project_root.join("source.txt"), b"new source").unwrap();
    conn.execute(
        "INSERT INTO project_files (id, project_id, filename, format, relative_path, imported_at, modified_at, stats, metadata)
         VALUES (?, ?, 'source.txt', 'txt', 'source.txt', ?, ?, '{}', '{\"parser\":\"txt\"}')",
        rusqlite::params![file.to_string(), p.to_string(), now(), now()],
    )
    .unwrap();
    // DOCX file for the preserved epochs.
    let docx_file = Uuid::new_v4();
    std::fs::write(project_root.join("doc.docx"), SOURCE_GRAPH_DOCX).unwrap();
    conn.execute(
        "INSERT INTO project_files (id, project_id, filename, format, relative_path, imported_at, modified_at)
         VALUES (?, ?, 'doc.docx', 'docx', 'doc.docx', ?, ?)",
        rusqlite::params![docx_file.to_string(), p.to_string(), now(), now()],
    )
    .unwrap();
    // Character, phase, alias, boundary.
    let character = Uuid::new_v4();
    let phase = Uuid::new_v4();
    conn.execute(
        "INSERT INTO characters (id, key, name, series, is_placeholder, default_phase_id, created_at, updated_at) VALUES (?, 'series/miyako', 'Miyako', 'series', 0, ?, ?, ?)",
        rusqlite::params![character.to_string(), phase.to_string(), now(), now()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO character_phases (id, character_id, key, phase_index, name, example_segment_ids, created_at, updated_at) VALUES (?, ?, 'p1', 0, 'Phase 1', '[]', ?, ?)",
        rusqlite::params![phase.to_string(), character.to_string(), now(), now()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO project_characters (project_id, character_id, default_phase_id) VALUES (?, ?, ?)",
        rusqlite::params![p.to_string(), character.to_string(), phase.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO character_aliases (id, character_id, project_id, alias, alias_normalized, created_at) VALUES (?, ?, ?, 'Miya', 'miya', ?)",
        rusqlite::params![Uuid::new_v4().to_string(), character.to_string(), p.to_string(), now()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO character_aliases (id, character_id, project_id, alias, alias_normalized, created_at) VALUES (?, ?, NULL, 'MIYAKO', 'miyako', ?)",
        rusqlite::params![Uuid::new_v4().to_string(), character.to_string(), now()],
    )
    .unwrap();
    // Segments with the three presence pairs.
    let segments = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    for (index, (id, target, present)) in [
        (segments[0], "", 0),
        (segments[1], "", 1),
        (segments[2], "x", 1),
    ]
    .into_iter()
    .enumerate()
    {
        conn.execute(
            "INSERT INTO segments (id, file_id, project_id, idx, source, target, target_present, status, created_at, modified_at, speaker_raw, speaker_id, speaker_source, phase_id, phase_source, edit_revision, notes)
             VALUES (?, ?, ?, ?, ?, ?, ?, 'draft', ?, ?, 'Miyako', ?, 'alias', ?, 'boundary', ?, NULL)",
            rusqlite::params![id.to_string(), file.to_string(), p.to_string(), index as i64, format!("src {index}"), target, present, now(), now(), character.to_string(), phase.to_string(), index as i64],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO character_phase_boundaries (id, project_id, file_id, character_id, phase_id, from_idx, from_segment_id, note, decided_by, created_at) VALUES (?, ?, ?, ?, ?, 0, ?, 'start', 'human', ?)",
        rusqlite::params![Uuid::new_v4().to_string(), p.to_string(), file.to_string(), character.to_string(), phase.to_string(), segments[0].to_string(), now()],
    )
    .unwrap();
    // Prompt chain (parent + child) referenced from a revision.
    let parent_prompt = Uuid::new_v4();
    let prompt = Uuid::new_v4();
    conn.execute(
        "INSERT INTO translation_prompts (id, name, version, system_prompt, user_template, character_card_ids, parent_id, is_deleted, created_at, updated_at) VALUES (?, 'base', 1, 'sys', '{source}', '[]', NULL, 1, ?, ?)",
        rusqlite::params![parent_prompt.to_string(), now(), now()],
    )
    .unwrap();
    drop(conn);

    // Cards: P's own card with four avatar generations; Q's shared card.
    let producers = AssetProducers::new(&workspace.db, &workspace.store);
    let cards = CharacterCardRepository::new(&workspace.db);
    let card = Uuid::new_v4();
    let shared_card = Uuid::new_v4();
    {
        let conn = workspace.db.get().unwrap();
        conn.execute(
            "INSERT INTO character_cards (id, project_id, name, data, avatar_path, revision, created_at, modified_at) VALUES (?, ?, 'K', '{\"name\":\"K\",\"x\":[1]}', ?, 2, ?, ?)",
            rusqlite::params![card.to_string(), p.to_string(), project_root.join("k.png").to_string_lossy().to_string(), now(), now()],
        )
        .unwrap();
        for revision in 1..=2 {
            conn.execute(
                "INSERT INTO character_card_revisions (card_id, revision, data, note, created_at) VALUES (?, ?, '{\"r\":1}', 'rev', ?)",
                rusqlite::params![card.to_string(), revision, now()],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO character_cards (id, project_id, name, data, avatar_path, revision, created_at, modified_at) VALUES (?, ?, 'S', '{\"name\":\"S\"}', ?, 1, ?, ?)",
            rusqlite::params![shared_card.to_string(), q.to_string(), workspace.dir.path().join("s.png").to_string_lossy().to_string(), now(), now()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO character_card_revisions (card_id, revision, data, created_at) VALUES (?, 1, '{}', ?)",
            rusqlite::params![shared_card.to_string(), now()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO translation_prompts (id, name, version, system_prompt, user_template, character_card_ids, parent_id, is_deleted, created_at, updated_at) VALUES (?, 'base', 2, 'sys2', '{source}', ?, ?, 0, ?, ?)",
            rusqlite::params![prompt.to_string(), serde_json::json!([card.to_string()]).to_string(), parent_prompt.to_string(), now(), now()],
        )
        .unwrap();
        // Schema 11: the speaker is mapped through an alias of the card's
        // narrative character.
        crate::db::CharacterCardRepository::set_speaker_link_on(&conn, &p, "Miyako", Some(&card)).unwrap();
        conn.execute(
            "INSERT INTO rework_requests (id, project_id, segment_id, card_id, card_revision, status, assignee, note, created_at) VALUES (?, ?, ?, ?, 2, 'pending', 'human', 'fix', ?)",
            rusqlite::params![Uuid::new_v4().to_string(), p.to_string(), segments[2].to_string(), card.to_string(), now()],
        )
        .unwrap();
    }
    let generations = avatar_generation_bytes();
    producers.adopt(OwnerRef { table: OwnerTable::CharacterCards, id: card }, Some(&generations[0])).unwrap();
    for bytes in &generations[1..] {
        producers.replace(OwnerRef { table: OwnerTable::CharacterCards, id: card }, bytes).unwrap();
    }
    producers.adopt(OwnerRef { table: OwnerTable::ProjectFiles, id: file }, Some(b"old source")).unwrap();
    producers.replace(OwnerRef { table: OwnerTable::ProjectFiles, id: file }, b"new source").unwrap();
    producers.adopt(OwnerRef { table: OwnerTable::ProjectFiles, id: docx_file }, Some(SOURCE_GRAPH_DOCX)).unwrap();
    // Q's card: adopt, share to P, Q-private change, revoke, Q-private change, re-grant.
    producers.adopt(OwnerRef { table: OwnerTable::CharacterCards, id: shared_card }, Some(AVATAR_A)).unwrap();
    cards.link_card_to_project(&p, &shared_card).unwrap();
    producers.replace(OwnerRef { table: OwnerTable::CharacterCards, id: shared_card }, AVATAR_B).unwrap();
    cards.unlink_card_from_project(&p, &shared_card).unwrap();
    producers.replace(OwnerRef { table: OwnerTable::CharacterCards, id: shared_card }, &generations[2]).unwrap();
    cards.link_card_to_project(&p, &shared_card).unwrap();

    // Preserved epochs: E1 historical, E2 current, both on the same package.
    let e1 = Uuid::new_v4();
    let e2 = Uuid::new_v4();
    for (epoch, role) in [(e1, AssetRole::Historical), (e2, AssetRole::Current)] {
        producers
            .register_preserved_original(
                PreservedOriginalRequest {
                    project_id: p,
                    file_id: docx_file,
                    role,
                    format_profile: "docx_preserved_v1".into(),
                    document_epoch: DocumentEpoch::Uuid(epoch),
                    original_generation: epoch,
                    original_bytes: SOURCE_GRAPH_DOCX.to_vec(),
                    source_binding_manifest: oracle_manifest(epoch),
                },
                &DocxRetainedManifestVerifier,
            )
            .unwrap();
    }

    // Operations: V1 single edit (legacy marker), completed V1 batch
    // dispatch with a provenance trail, pending dispatch.
    let single_operation = Uuid::new_v4();
    let batch_operation = Uuid::new_v4();
    let pending_operation = Uuid::new_v4();
    {
        let conn = workspace.db.get().unwrap();
        let single_request = format!(
            r#"{{"request_schema":1,"kind":"edit_segment","actor_id":"desktop:local","segment_id":"{}","target":"x"}}"#,
            segments[2]
        );
        conn.execute(
            "INSERT INTO operations (id, kind, actor_id, request_schema, request_sha256, request_json, outcome_json, created_at, committed_at)
             VALUES (?, 'edit_segment', 'desktop:local', 1, ?, ?, '{\"applied\":true}', ?, ?)",
            rusqlite::params![single_operation.to_string(), sha256_hex(single_request.as_bytes()), single_request, now(), now()],
        )
        .unwrap();
        for ordinal in 0..2 {
            conn.execute(
                "INSERT INTO operation_changes (operation_id, ordinal, entity_kind, entity_id, before_revision, after_revision, before_json, after_json)
                 VALUES (?, ?, 'segment', ?, ?, ?, '{\"t\":\"\"}', '{\"t\":\"x\"}')",
                rusqlite::params![single_operation.to_string(), ordinal, segments[2].to_string(), ordinal, ordinal + 1],
            )
            .unwrap();
        }
        conn.execute("INSERT INTO operation_dispatch_legacy (operation_id) VALUES (?)", [single_operation.to_string()]).unwrap();
        conn.execute(
            "INSERT INTO segment_revisions (id, segment_id, version, target_text, target_present, source_type, character_card_id, prompt_id, created_at, created_by, operation_id, edit_revision)
             VALUES (?, ?, 1, 'x', 1, 'human', ?, ?, ?, 'me', ?, 1)",
            rusqlite::params![Uuid::new_v4().to_string(), segments[2].to_string(), card.to_string(), prompt.to_string(), now(), single_operation.to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segment_revisions (id, segment_id, version, target_text, target_present, source_type, created_at) VALUES (?, ?, 1, '', 1, 'import', ?)",
            rusqlite::params![Uuid::new_v4().to_string(), segments[1].to_string(), now()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO segment_revisions (id, segment_id, version, target_text, target_present, source_type, created_at) VALUES (?, ?, 1, '', 0, 'import', ?)",
            rusqlite::params![Uuid::new_v4().to_string(), segments[0].to_string(), now()],
        )
        .unwrap();
        let batch_request = format!(
            r#"{{"request_schema":1,"kind":"edit_segment_batch","actor_id":"desktop:local","project_id":"{p}","edits":[]}}"#
        );
        let batch_sha = sha256_hex(batch_request.as_bytes());
        conn.execute(
            "INSERT INTO operations (id, kind, actor_id, request_schema, request_sha256, request_json, outcome_json, created_at, committed_at)
             VALUES (?, 'edit_segment_batch', 'desktop:local', 1, ?, ?, '{\"applied\":[]}', ?, ?)",
            rusqlite::params![batch_operation.to_string(), batch_sha, batch_request, now(), now()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO operation_dispatches (operation_id, project_id, kind, actor_id, request_schema, request_sha256, request_json, state, created_at, completed_at, acknowledged_at)
             VALUES (?, ?, 'edit_segment_batch', 'desktop:local', 1, ?, ?, 'completed', ?, ?, ?)",
            rusqlite::params![batch_operation.to_string(), p.to_string(), batch_sha, batch_request, now(), now(), now()],
        )
        .unwrap();
        let pending_request = format!(
            r#"{{"request_schema":1,"kind":"edit_segment_grid_batch","actor_id":"desktop:local","project_id":"{p}","edits":[]}}"#
        );
        conn.execute(
            "INSERT INTO operation_dispatches (operation_id, project_id, kind, actor_id, request_schema, request_sha256, request_json, state, created_at)
             VALUES (?, ?, 'edit_segment_grid_batch', 'desktop:local', 1, ?, ?, 'pending', ?)",
            rusqlite::params![pending_operation.to_string(), p.to_string(), sha256_hex(pending_request.as_bytes()), pending_request, now()],
        )
        .unwrap();
        for classification in [
            ProvenanceClassification::Project { project_id: p },
            ProvenanceClassification::ProjectDeleted { project_id: p },
        ] {
            producers
                .append_provenance_decision(NewProvenanceDecision {
                    operation_id: batch_operation,
                    classification,
                    kind: "edit_segment_batch".into(),
                    request_schema: 1,
                    actor_id: "desktop:local".into(),
                    request_sha256: batch_sha.clone(),
                    document_context: DocumentContext::Plain,
                    evidence_origin: EvidenceOrigin::Service,
                    evidence_references: vec![],
                    decided_by: "test".into(),
                })
                .unwrap();
        }
    }
    Seed {
        p,
        q,
        project_root,
        file,
        docx_file,
        segments,
        card,
        shared_card,
        tm,
        e1,
        e2,
        single_operation,
        batch_operation,
        pending_operation,
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

type Dump = Vec<BTreeMap<String, String>>;

fn dump_all_tables(conn: &Connection) -> BTreeMap<String, Dump> {
    TABLE_ORDER
        .iter()
        .filter(|t| !matches!(**t, "draft_source_contexts" | "asset_retention_references"))
        .map(|table| (table.to_string(), dump(conn, table)))
        .collect()
}

/// Rows of `table` in `source` whose key appears in the archive's rows.
fn archived_rows_of(source: &Dump, archived: &[crate::db::project_archive_v3::Row], key: &[&str]) -> Dump {
    let key_of = |values: Vec<String>| values.join("\u{1f}");
    let archived_keys: BTreeSet<String> = archived
        .iter()
        .map(|row| {
            key_of(
                key.iter()
                    .map(|k| match &row[*k] {
                        Value::Text(t) => format!("t:{t}"),
                        Value::Integer(i) => format!("i:{i}"),
                        other => panic!("key {k} is {other:?}"),
                    })
                    .collect(),
            )
        })
        .collect();
    source
        .iter()
        .filter(|row| archived_keys.contains(&key_of(key.iter().map(|k| row[*k].clone()).collect())))
        .cloned()
        .collect()
}

fn sorted(mut dump: Dump) -> Dump {
    dump.sort();
    dump
}

fn fresh_destination() -> Workspace {
    workspace()
}

fn restore_root(workspace: &Workspace) -> PathBuf {
    workspace.dir.path().join("restored").join("P")
}

fn journal_rows(conn: &Connection) -> Vec<(String, String)> {
    conn.prepare("SELECT restore_id, state FROM restore_journal ORDER BY restore_id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn recovery_root(workspace: &Workspace) -> PathBuf {
    workspace.dir.path().join(".housecat-restores")
}

fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
}

fn fts_integrity_ok(conn: &Connection) -> bool {
    conn.execute("INSERT INTO tu_fts(tu_fts) VALUES ('integrity-check')", []).is_ok()
}

pub(crate) fn raw_members(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut out = Vec::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        out.push((entry.name().to_string(), bytes));
    }
    out
}

/// Rewrite an archive with edited members, refreshing the manifest's table
/// inventories so the tamper hits the restore rule under test.
pub(crate) fn tamper(source: &Path, destination: &Path, edit: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) {
    use std::io::Write;
    let mut members = raw_members(source);
    edit(&mut members);
    let index = members.iter().position(|(n, _)| n == MANIFEST_MEMBER).unwrap();
    let mut manifest: serde_json::Value = serde_json::from_slice(&members[index].1).unwrap();
    for entry in manifest["tables"].as_array_mut().unwrap() {
        let member = entry["member"].as_str().unwrap().to_string();
        if let Some((_, bytes)) = members.iter().find(|(n, _)| *n == member) {
            let rows = serde_json::from_slice::<serde_json::Value>(bytes)
                .ok()
                .and_then(|v| v["rows"].as_array().map(|r| r.len()))
                .unwrap_or(0);
            entry["rows"] = serde_json::json!(rows);
            entry["bytes"] = serde_json::json!(bytes.len());
            entry["sha256"] = serde_json::json!(sha256_hex(bytes));
        }
    }
    members[index].1 = serde_json::to_vec(&manifest).unwrap();
    let file = std::fs::File::create(destination).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in members {
        zip.start_file(name, options).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap().sync_all().unwrap();
}

pub(crate) fn edit_table_rows(members: &mut [(String, Vec<u8>)], table: &str, edit: impl FnOnce(&mut Vec<serde_json::Value>)) {
    let entry = members.iter_mut().find(|(n, _)| *n == format!("{table}.json")).unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&entry.1).unwrap();
    edit(value["rows"].as_array_mut().unwrap());
    entry.1 = serde_json::to_vec(&value).unwrap();
}

/// A destination that must be observed unchanged by a refused restore.
struct Sentinels {
    tables: BTreeMap<String, Dump>,
    listing: Vec<String>,
    journal: Vec<(String, String)>,
    admission: Option<AdmissionRecord>,
}

fn sentinels(workspace: &Workspace) -> Sentinels {
    let conn = workspace.db.get().unwrap();
    Sentinels {
        tables: dump_all_tables(&conn),
        listing: listing(workspace.dir.path()),
        journal: journal_rows(&conn),
        admission: admission_record(&conn).unwrap(),
    }
}

fn assert_unchanged(workspace: &Workspace, before: &Sentinels, root: &Path) {
    let after = sentinels(workspace);
    assert_eq!(after.tables, before.tables, "rows changed");
    assert_eq!(after.listing, before.listing, "files changed");
    assert_eq!(after.journal, before.journal, "journal changed");
    assert_eq!(after.admission.as_ref().map(|a| a.pending_restore_id.clone()), before.admission.as_ref().map(|a| a.pending_restore_id.clone()));
    assert!(!root.exists(), "destination root was created");
}

fn backup(workspace: &Workspace, project: Uuid, name: &str) -> PathBuf {
    let path = workspace.dir.path().join(name);
    backup_project_v3(&workspace.db, &workspace.store, project, &path).unwrap();
    path
}

pub(crate) fn err_string<T: std::fmt::Debug>(result: Result<T, ArchiveError>) -> String {
    match result {
        Ok(value) => panic!("expected an error, got {value:?}"),
        Err(error) => error.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Round trip
// ---------------------------------------------------------------------------

#[test]
fn backup_then_restore_into_a_fresh_database_is_row_for_row_and_member_for_member_equal() {
    let source = workspace();
    let seed = seed(&source);
    let archive = backup(&source, seed.p, "p.housecat");
    assert_eq!(peek_format(&archive).unwrap(), 3);
    let read = read_archive(&archive, &ARCHIVE_LIMITS).unwrap();
    assert_eq!(read.manifest.project_id, seed.p);
    assert_eq!(read.manifest.source_database_schema, 11);
    assert_eq!(read.manifest.dispatch_lineage.installed_schema, 9);

    // Member listing, computed independently from the seed.
    let generations = |conn: &Connection, table: &str, owner: Uuid| -> Vec<(Uuid, String, i64)> {
        conn.prepare("SELECT generation, sha256, bytes FROM asset_versions WHERE owner_table=? AND owner_row_id=? ORDER BY rowid")
            .unwrap()
            .query_map(rusqlite::params![table, owner.to_string()], |r| Ok((Uuid::parse_str(&r.get::<_, String>(0)?).unwrap(), r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let conn = source.db.get().unwrap();
    let mut expected_members: BTreeSet<String> = TABLE_ORDER.iter().map(|t| format!("{t}.json")).collect();
    expected_members.insert(MANIFEST_MEMBER.into());
    let card_generations = generations(&conn, "character_cards", seed.card);
    assert_eq!(card_generations.len(), 4, "four avatar generations");
    for (generation, _, _) in &card_generations {
        expected_members.insert(format!("assets/character-cards/{}/{generation}/avatar", seed.card));
    }
    let file_generations = generations(&conn, "project_files", seed.file);
    assert_eq!(file_generations.len(), 2);
    for (generation, _, _) in &file_generations {
        expected_members.insert(format!("assets/project-files/{}/{generation}/source", seed.file));
    }
    for (generation, _, _) in generations(&conn, "project_files", seed.docx_file) {
        expected_members.insert(format!("assets/project-files/{}/{generation}/source", seed.docx_file));
    }
    // Shared card: the generations P's chain witnessed — the grant at A,
    // the replace to B while linked, and the re-grant recording C. Q's own
    // chain (its adopt and both replaces under a direct witness) is not a
    // P member; only the P-witnessed events are.
    let shared_generations = generations(&conn, "character_cards", seed.shared_card);
    assert_eq!(shared_generations.len(), 3);
    for (generation, _, _) in &shared_generations {
        expected_members.insert(format!("assets/character-cards/{}/{generation}/avatar", seed.shared_card));
    }
    expected_members.insert(format!("assets/preserved/docx/{}/{}.docx", seed.docx_file, seed.e1));
    expected_members.insert(format!("assets/preserved/docx/{}/{}.docx", seed.docx_file, seed.e2));
    let actual_members: BTreeSet<String> = raw_members(&archive).into_iter().map(|(n, _)| n).collect();
    assert_eq!(actual_members, expected_members);
    // Every asset member's bytes hash to the catalog digest.
    let members = raw_members(&archive);
    for asset in &read.manifest.assets {
        let (_, bytes) = members.iter().find(|(n, _)| *n == asset.member).unwrap();
        assert_eq!(sha256_hex(bytes), asset.sha256, "{}", asset.member);
        assert_eq!(bytes.len() as u64, asset.bytes);
        let catalog: String = conn
            .query_row(
                "SELECT sha256 FROM asset_versions WHERE owner_table=? AND owner_row_id=? AND generation=?",
                rusqlite::params![asset.owner_table, asset.owner_row_id.to_string(), asset.generation.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(catalog, asset.sha256);
    }
    let source_dump = dump_all_tables(&conn);
    drop(conn);

    // Restore into a fresh workspace.
    let destination = fresh_destination();
    let root = restore_root(&destination);
    let receipt = restore_project_v3(&destination.db, &destination.store, &archive, &root).unwrap();
    assert_eq!(receipt.project_id, seed.p);
    let conn = destination.db.get().unwrap();
    assert!(fts_integrity_ok(&conn));
    assert!(journal_rows(&conn).is_empty(), "journal retired after activation");
    let admission = admission_record(&conn).unwrap().unwrap();
    assert!(admission.pending_restore_id.is_none());
    let restored = dump_all_tables(&conn);

    // Row-for-row equality for every relation, modulo the five allowed
    // projections, each of which is recorded in the manifest.
    let projected: BTreeSet<(String, String)> = read
        .manifest
        .projections
        .iter()
        .map(|p| (p.table.clone(), p.field.clone()))
        .collect();
    assert_eq!(
        projected,
        [
            ("projects", "path"),
            ("project_files", "relative_path"),
            ("character_cards", "avatar_path"),
            ("character_cards", "project_id"),
        ]
        .into_iter()
        .map(|(t, f)| (t.to_string(), f.to_string()))
        .collect()
    );
    for table in TABLE_ORDER {
        if matches!(table, "draft_source_contexts" | "asset_retention_references") {
            continue;
        }
        let key = crate::db::project_archive_v3::table_codec(table).unwrap().key;
        let expected = archived_rows_of(&source_dump[table], &read.tables[table], key);
        let actual = restored[table].clone();
        let strip = |mut dump: Dump| -> Dump {
            for row in &mut dump {
                for (t, f) in &projected {
                    if t == table {
                        row.remove(f);
                    }
                }
            }
            sorted(dump)
        };
        assert_eq!(strip(actual.clone()), strip(expected.clone()), "{table}");
        assert_eq!(actual.len(), read.manifest.tables.iter().find(|t| t.name == table).unwrap().rows as usize, "{table} inventory rows");
    }
    // The projections carry exact source and archive values.
    for projection in &read.manifest.projections {
        assert_ne!(projection.source_value, projection.archive_value, "{projection:?}");
    }
    let root_projection = read.manifest.projections.iter().find(|p| p.table == "projects").unwrap();
    assert_eq!(root_projection.source_value, serde_json::json!(seed.project_root.to_string_lossy()));
    assert_eq!(root_projection.archive_value, serde_json::json!(""));
    // The V1 single edit keeps its legacy marker and every change ordinal.
    let legacy: i64 = conn.query_row("SELECT COUNT(*) FROM operation_dispatch_legacy WHERE operation_id=?", [seed.single_operation.to_string()], |r| r.get(0)).unwrap();
    assert_eq!(legacy, 1);
    let ordinals: i64 = conn.query_row("SELECT COUNT(*) FROM operation_changes WHERE operation_id=?", [seed.single_operation.to_string()], |r| r.get(0)).unwrap();
    assert_eq!(ordinals, 2);
    // Presence pairs restored exactly.
    let pairs: Vec<(String, i64)> = conn
        .prepare("SELECT target, target_present FROM segments WHERE project_id=? ORDER BY idx")
        .unwrap()
        .query_map([seed.p.to_string()], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(pairs, vec![("".into(), 0), ("".into(), 1), ("x".into(), 1)]);
    // Shared card projected to P under the sharing proof; Q not imported.
    let owner: String = conn.query_row("SELECT project_id FROM character_cards WHERE id=?", [seed.shared_card.to_string()], |r| r.get(0)).unwrap();
    assert_eq!(owner, seed.p.to_string());
    assert_eq!(count(&conn, "projects"), 1);
    // Q's chain for the shared card is not a P member; P's chain is complete.
    let chains: Vec<(String, i64, String)> = conn
        .prepare("SELECT project_id, sequence, action FROM asset_owner_events WHERE owner_row_id=? ORDER BY sequence")
        .unwrap()
        .query_map([seed.shared_card.to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(chains.iter().all(|(project, _, _)| *project == seed.p.to_string()), "{chains:?}");
    assert_eq!(chains.iter().map(|(_, _, a)| a.as_str()).collect::<Vec<_>>(), ["share", "replace", "share", "share"]);
    let q_events: i64 = conn.query_row("SELECT COUNT(*) FROM asset_owner_events WHERE project_id=?", [seed.q.to_string()], |r| r.get(0)).unwrap();
    assert_eq!(q_events, 0, "Q's chain is never imported");
    // Historical epoch and provenance trail (including project_deleted) survive.
    assert_eq!(count(&conn, "preserved_documents"), 2);
    let classifications: Vec<String> = conn
        .prepare("SELECT classification FROM operation_project_provenance WHERE operation_id=? ORDER BY decision_sequence")
        .unwrap()
        .query_map([seed.batch_operation.to_string()], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(classifications.len(), 2);
    assert!(classifications[1].contains("project_deleted"));
    // Pending dispatch remains pending and unacknowledged; timestamps exact.
    let (state, completed, acked): (String, Option<String>, Option<String>) = conn
        .query_row("SELECT state, completed_at, acknowledged_at FROM operation_dispatches WHERE operation_id=?", [seed.pending_operation.to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    assert_eq!((state.as_str(), completed, acked), ("pending", None, None));
    // Installation singleton untouched.
    let installed: i64 = conn.query_row("SELECT installed_schema FROM operation_dispatch_meta", [], |r| r.get(0)).unwrap();
    assert_eq!(installed, 9);
    // Every restored asset generation is on disk at its catalog path with
    // the catalog digest; current file and avatar are under the root.
    for asset in &read.manifest.assets {
        let (path, sha, bytes): (String, String, i64) = conn
            .query_row(
                "SELECT storage_relative_path, sha256, bytes FROM asset_versions WHERE owner_table=? AND owner_row_id=? AND generation=?",
                rusqlite::params![asset.owner_table, asset.owner_row_id.to_string(), asset.generation.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        let on_disk = std::fs::read(destination.dir.path().join(&path)).unwrap();
        assert_eq!(sha256_hex(&on_disk), sha);
        assert_eq!(on_disk.len() as i64, bytes);
        assert_eq!(sha, asset.sha256);
        if asset.role == AssetRole::Current && asset.owner_table != "preserved_documents" {
            let restored = root.join(&asset.restored_path);
            assert_eq!(sha256_hex(&std::fs::read(&restored).unwrap()), asset.sha256, "{}", restored.display());
        }
    }
    let relative: String = conn.query_row("SELECT relative_path FROM project_files WHERE id=?", [seed.file.to_string()], |r| r.get(0)).unwrap();
    assert!(relative.starts_with(&format!("files/by-id/{}/", seed.file)) && relative.ends_with("/source.txt"), "{relative}");
    let avatar: String = conn.query_row("SELECT avatar_path FROM character_cards WHERE id=?", [seed.card.to_string()], |r| r.get(0)).unwrap();
    assert!(avatar.starts_with(&root.to_string_lossy().to_string()) && avatar.ends_with("avatar.png"), "{avatar}");
    let path: String = conn.query_row("SELECT path FROM projects WHERE id=?", [seed.p.to_string()], |r| r.get(0)).unwrap();
    assert_eq!(path, root.to_string_lossy());
    // The restored project backs up again with the same table row counts.
    drop(conn);
    let again = backup(&destination, seed.p, "again.housecat");
    let read_again = read_archive(&again, &ARCHIVE_LIMITS).unwrap();
    for (a, b) in read.manifest.tables.iter().zip(&read_again.manifest.tables) {
        assert_eq!((&a.name, a.rows), (&b.name, b.rows));
    }
    assert_eq!(read.manifest.assets.len(), read_again.manifest.assets.len());
}

// ---------------------------------------------------------------------------
// History closure: explicit failure naming the unattributable row
// ---------------------------------------------------------------------------

#[test]
fn a_required_generation_that_is_missing_fails_the_backup_naming_it_and_publishes_nothing() {
    let source = workspace();
    let seed = seed(&source);
    let conn = source.db.get().unwrap();
    let (generation, path): (String, String) = conn
        .query_row(
            "SELECT generation, storage_relative_path FROM asset_versions WHERE owner_table='character_cards' AND owner_row_id=? AND role='historical' ORDER BY rowid LIMIT 1",
            [seed.card.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    // Remove the historical bytes while an equal-hash generation may remain:
    // no content substitution repairs it.
    std::fs::remove_file(source.dir.path().join(&path)).unwrap();
    drop(conn);
    let destination = source.dir.path().join("missing.housecat");
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("archive_history_asset_unavailable"), "{error}");
    assert!(error.contains(&generation), "names the generation: {error}");
    assert!(!destination.exists());
    assert!(std::fs::read_dir(source.dir.path()).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains(".tmp")));
}

#[test]
fn a_reference_without_its_owner_event_or_with_changed_bytes_fails_closed() {
    let source = workspace();
    let seed = seed(&source);
    let conn = source.db.get().unwrap();
    // Drop a predecessor event: the chain gaps and every later reference is
    // unattributable.
    let removed: String = conn
        .query_row(
            "SELECT event_id FROM asset_owner_events WHERE project_id=? AND owner_row_id=? AND sequence=1",
            rusqlite::params![seed.p.to_string(), seed.card.to_string()],
            |r| r.get(0),
        )
        .unwrap();
    let saved = dump(&conn, "asset_owner_events");
    conn.execute("DELETE FROM asset_owner_events WHERE event_id=?", [&removed]).unwrap();
    let destination = source.dir.path().join("gap.housecat");
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("archive_history_asset_unavailable"), "{error}");
    assert!(!destination.exists());
    // Restore the chain by re-inserting the row verbatim, then corrupt bytes.
    let row = saved.iter().find(|r| r["event_id"] == format!("t:{removed}")).unwrap();
    let columns: Vec<&String> = row.keys().collect();
    let placeholders: Vec<String> = (1..=columns.len()).map(|i| format!("?{i}")).collect();
    let values: Vec<rusqlite::types::Value> = columns
        .iter()
        .map(|c| match row[*c].as_str() {
            "NULL" => rusqlite::types::Value::Null,
            v if v.starts_with("i:") => rusqlite::types::Value::Integer(v[2..].parse().unwrap()),
            v => rusqlite::types::Value::Text(v[2..].to_string()),
        })
        .collect();
    conn.execute(
        &format!("INSERT INTO asset_owner_events ({}) VALUES ({})", columns.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(","), placeholders.join(",")),
        rusqlite::params_from_iter(values),
    )
    .unwrap();
    assert!(backup_project_v3(&source.db, &source.store, seed.p, &destination).is_ok());
    std::fs::remove_file(&destination).unwrap();
    let path: String = conn
        .query_row("SELECT storage_relative_path FROM asset_versions WHERE owner_table='character_cards' AND owner_row_id=? AND role='current'", [seed.card.to_string()], |r| r.get(0))
        .unwrap();
    std::fs::write(source.dir.path().join(&path), b"bypass rewrite").unwrap();
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("integrity") || error.contains("archive_history_asset_unavailable"), "{error}");
    assert!(!destination.exists());
}

#[test]
fn a_live_file_without_an_adopted_current_generation_is_asset_snapshot_unavailable() {
    let source = workspace();
    let seed = seed(&source);
    let conn = source.db.get().unwrap();
    let orphan = Uuid::new_v4();
    conn.execute(
        "INSERT INTO project_files (id, project_id, filename, format, relative_path) VALUES (?, ?, 'o.txt', 'txt', 'o.txt')",
        rusqlite::params![orphan.to_string(), seed.p.to_string()],
    )
    .unwrap();
    drop(conn);
    let destination = source.dir.path().join("orphan.housecat");
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("asset_snapshot_unavailable") && error.contains(&orphan.to_string()), "{error}");
    assert!(!destination.exists());
}

#[test]
fn a_draft_without_a_retained_source_context_fails_naming_the_draft() {
    let source = workspace();
    let seed = seed(&source);
    let conn = source.db.get().unwrap();
    conn.execute(
        "INSERT INTO edit_drafts (client_id, project_id, segment_id, base_revision, generation, latest_target, latest_target_present, state, updated_at)
         VALUES ('client-1', ?, ?, 0, 8, '', 0, 'dirty', ?)",
        rusqlite::params![seed.p.to_string(), seed.segments[0].to_string(), now()],
    )
    .unwrap();
    drop(conn);
    let destination = source.dir.path().join("draft.housecat");
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("archive_draft_context_unavailable"), "{error}");
    assert!(error.contains("client-1") && error.contains(&seed.segments[0].to_string()) && error.contains('8'), "{error}");
    assert!(!destination.exists());
}

#[test]
fn history_scope_failures_are_explicit_and_never_assign_q_history_to_p() {
    let source = workspace();
    let seed = seed(&source);
    let conn = source.db.get().unwrap();
    // An otherwise valid V1 single edit whose segment no longer exists:
    // genuinely unscoped, fails complete export.
    let orphan = Uuid::new_v4();
    let request = format!(r#"{{"request_schema":1,"kind":"edit_segment","actor_id":"desktop:local","segment_id":"{}"}}"#, Uuid::new_v4());
    conn.execute(
        "INSERT INTO operations (id, kind, actor_id, request_schema, request_sha256, request_json, outcome_json, created_at, committed_at) VALUES (?, 'edit_segment', 'desktop:local', 1, ?, ?, '{}', ?, ?)",
        rusqlite::params![orphan.to_string(), sha256_hex(request.as_bytes()), request, now(), now()],
    )
    .unwrap();
    conn.execute("INSERT INTO operation_dispatch_legacy (operation_id) VALUES (?)", [orphan.to_string()]).unwrap();
    let destination = source.dir.path().join("scope.housecat");
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("archive_scope_unknown") && error.contains(&orphan.to_string()), "{error}");
    assert!(!destination.exists());
    // An explicit workspace_unscoped decision keeps it out of every project.
    drop(conn);
    AssetProducers::new(&source.db, &source.store)
        .append_provenance_decision(NewProvenanceDecision {
            operation_id: orphan,
            classification: ProvenanceClassification::WorkspaceUnscoped,
            kind: "edit_segment".into(),
            request_schema: 1,
            actor_id: "desktop:local".into(),
            request_sha256: sha256_hex(request.as_bytes()),
            document_context: DocumentContext::LegacyUnbound,
            evidence_origin: EvidenceOrigin::OperatorAttestation,
            evidence_references: vec![crate::db::archive_store::EvidenceReference {
                evidence_id: Uuid::new_v4(),
                artifact_sha256: "0".repeat(64),
                kind: crate::db::archive_store::EvidenceKind::OperatorReport,
            }],
            decided_by: "operator".into(),
        })
        .unwrap();
    backup_project_v3(&source.db, &source.store, seed.p, &destination).unwrap();
    let read = read_archive(&destination, &ARCHIVE_LIMITS).unwrap();
    assert!(!read.tables["operations"].iter().any(|r| r["id"] == Value::Text(orphan.to_string())));
    assert!(!read.tables["operation_project_provenance"].iter().any(|r| r["operation_id"] == Value::Text(orphan.to_string())));
    std::fs::remove_file(&destination).unwrap();
    // Q's history: a Q batch dispatch is absent from P's archive; a conflict
    // between a dispatch column naming Q and a canonical envelope naming P
    // fails explicitly.
    let conn = source.db.get().unwrap();
    let q_batch = Uuid::new_v4();
    let q_request = format!(r#"{{"request_schema":1,"kind":"edit_segment_batch","actor_id":"desktop:local","project_id":"{}"}}"#, seed.q);
    conn.execute(
        "INSERT INTO operations (id, kind, actor_id, request_schema, request_sha256, request_json, outcome_json, created_at, committed_at) VALUES (?, 'edit_segment_batch', 'desktop:local', 1, ?, ?, '{}', ?, ?)",
        rusqlite::params![q_batch.to_string(), sha256_hex(q_request.as_bytes()), q_request, now(), now()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO operation_dispatches (operation_id, project_id, kind, actor_id, request_schema, request_sha256, request_json, state, created_at, completed_at) VALUES (?, ?, 'edit_segment_batch', 'desktop:local', 1, ?, ?, 'completed', ?, ?)",
        rusqlite::params![q_batch.to_string(), seed.q.to_string(), sha256_hex(q_request.as_bytes()), q_request, now(), now()],
    )
    .unwrap();
    backup_project_v3(&source.db, &source.store, seed.p, &destination).unwrap();
    let read = read_archive(&destination, &ARCHIVE_LIMITS).unwrap();
    assert!(!read.tables["operations"].iter().any(|r| r["id"] == Value::Text(q_batch.to_string())));
    assert!(!read.tables["operation_dispatches"].iter().any(|r| r["operation_id"] == Value::Text(q_batch.to_string())));
    std::fs::remove_file(&destination).unwrap();
    let conflict = Uuid::new_v4();
    let p_request = format!(r#"{{"request_schema":1,"kind":"edit_segment_batch","actor_id":"desktop:local","project_id":"{}"}}"#, seed.p);
    conn.execute(
        "INSERT INTO operations (id, kind, actor_id, request_schema, request_sha256, request_json, outcome_json, created_at, committed_at) VALUES (?, 'edit_segment_batch', 'desktop:local', 1, ?, ?, '{}', ?, ?)",
        rusqlite::params![conflict.to_string(), sha256_hex(p_request.as_bytes()), p_request, now(), now()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO operation_dispatches (operation_id, project_id, kind, actor_id, request_schema, request_sha256, request_json, state, created_at, completed_at) VALUES (?, ?, 'edit_segment_batch', 'desktop:local', 1, ?, ?, 'completed', ?, ?)",
        rusqlite::params![conflict.to_string(), seed.q.to_string(), sha256_hex(p_request.as_bytes()), p_request, now(), now()],
    )
    .unwrap();
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("archive_scope_conflict") && error.contains(&conflict.to_string()), "{error}");
    assert!(!destination.exists());
}

#[test]
fn a_master_tm_or_foreign_style_dependency_is_archive_dependency_unavailable() {
    let source = workspace();
    let seed = seed(&source);
    let conn = source.db.get().unwrap();
    let master = Uuid::new_v4();
    conn.execute(
        "INSERT INTO translation_memories (id, name, tm_type, source_lang, target_lang, entry_count) VALUES (?, 'Master', 'master', 'ja', 'en', 0)",
        [master.to_string()],
    )
    .unwrap();
    conn.execute("INSERT INTO project_tm_links (project_id, tm_id, priority, read_only) VALUES (?, ?, 0, 1)", rusqlite::params![seed.p.to_string(), master.to_string()]).unwrap();
    let settings_before: String = conn.query_row("SELECT settings FROM projects WHERE id=?", [seed.p.to_string()], |r| r.get(0)).unwrap();
    let destination = source.dir.path().join("master.housecat");
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("archive_dependency_unavailable") && error.contains(&master.to_string()), "{error}");
    assert!(!destination.exists());
    let settings_after: String = conn.query_row("SELECT settings FROM projects WHERE id=?", [seed.p.to_string()], |r| r.get(0)).unwrap();
    assert_eq!(settings_before, settings_after, "no settings ID is erased to make backup succeed");
    conn.execute("DELETE FROM project_tm_links WHERE tm_id=?", [master.to_string()]).unwrap();
    // A style reference spanning P and Q is a live foreign semantic dependency.
    let style = Uuid::new_v4();
    conn.execute(
        "INSERT INTO style_references (id, name, project_ids, tm_ids, max_examples) VALUES (?, 'mixed', ?, '[]', 5)",
        rusqlite::params![style.to_string(), serde_json::json!([seed.p.to_string(), seed.q.to_string()]).to_string()],
    )
    .unwrap();
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("archive_dependency_unavailable") && error.contains(&style.to_string()), "{error}");
    assert!(!destination.exists());
    conn.execute("DELETE FROM style_references WHERE id=?", [style.to_string()]).unwrap();
    // A foreign-owned card named by P history with no live P link.
    conn.execute("DELETE FROM project_character_cards WHERE project_id=? AND character_card_id=?", rusqlite::params![seed.p.to_string(), seed.shared_card.to_string()]).unwrap();
    conn.execute(
        "INSERT INTO rework_requests (id, project_id, segment_id, card_id, card_revision) VALUES (?, ?, (SELECT id FROM segments WHERE project_id = ? ORDER BY id LIMIT 1), ?, 1)",
        rusqlite::params![Uuid::new_v4().to_string(), seed.p.to_string(), seed.p.to_string(), seed.shared_card.to_string()],
    )
    .unwrap();
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("archive_dependency_unavailable") && error.contains(&seed.shared_card.to_string()), "{error}");
    assert!(!destination.exists());
}

#[test]
fn a_provenance_hash_or_request_mismatch_fails_before_asset_selection() {
    let source = workspace();
    let seed = seed(&source);
    let conn = source.db.get().unwrap();
    conn.execute("UPDATE operations SET request_json = request_json || ' ' WHERE id=?", [seed.batch_operation.to_string()]).unwrap();
    conn.execute("UPDATE operation_dispatches SET request_json = request_json || ' ' WHERE operation_id=?", [seed.batch_operation.to_string()]).unwrap();
    let destination = source.dir.path().join("hash.housecat");
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains(&seed.batch_operation.to_string()) && error.to_lowercase().contains("sha"), "{error}");
    assert!(!destination.exists());
}

// ---------------------------------------------------------------------------
// Restore: strict validation, zero published result on refusal
// ---------------------------------------------------------------------------

#[test]
fn a_successor_row_with_bad_presence_is_refused_with_zero_published_result() {
    let source = workspace();
    let seed = seed(&source);
    let archive = backup(&source, seed.p, "p.housecat");
    let destination = fresh_destination();
    let root = restore_root(&destination);
    let before = sentinels(&destination);
    for (index, (label, present)) in [
        ("missing", None),
        ("true", Some(serde_json::json!(true))),
        ("string one", Some(serde_json::json!("1"))),
        ("float one", Some(serde_json::json!(1.0))),
        ("null", Some(serde_json::Value::Null)),
    ]
    .into_iter()
    .enumerate()
    {
        let bad = source.dir.path().join(format!("presence-{index}.housecat"));
        tamper(&archive, &bad, |members| {
            edit_table_rows(members, "segments", |rows| {
                let row = rows.iter_mut().find(|r| r["id"] == seed.segments[0].to_string()).unwrap();
                match &present {
                    None => {
                        row.as_object_mut().unwrap().remove("target_present");
                    }
                    Some(value) => row["target_present"] = value.clone(),
                }
            });
        });
        let error = err_string(restore_project_v3(&destination.db, &destination.store, &bad, &root));
        assert!(error.contains("target_present") || error.contains("segments"), "{label}: {error}");
        assert_unchanged(&destination, &before, &root);
    }
    // Absent with nonempty text.
    let bad = source.dir.path().join("presence-absent-text.housecat");
    tamper(&archive, &bad, |members| {
        edit_table_rows(members, "segments", |rows| {
            let row = rows.iter_mut().find(|r| r["id"] == seed.segments[0].to_string()).unwrap();
            row["target"] = serde_json::json!("text");
        });
    });
    err_string(restore_project_v3(&destination.db, &destination.store, &bad, &root));
    assert_unchanged(&destination, &before, &root);
    // Same for revisions and drafts.
    let bad = source.dir.path().join("presence-revision.housecat");
    tamper(&archive, &bad, |members| {
        edit_table_rows(members, "segment_revisions", |rows| rows[0]["target_present"] = serde_json::json!("1"));
    });
    err_string(restore_project_v3(&destination.db, &destination.store, &bad, &root));
    assert_unchanged(&destination, &before, &root);
}

#[test]
fn structural_and_scope_tampers_are_refused_with_zero_published_result() {
    let source = workspace();
    let seed = seed(&source);
    let archive = backup(&source, seed.p, "p.housecat");
    let destination = fresh_destination();
    let root = restore_root(&destination);
    let before = sentinels(&destination);
    let cases: Vec<(&str, Box<dyn Fn(&mut Vec<(String, Vec<u8>)>)>)> = vec![
        ("segment referencing a foreign file", Box::new(|m| edit_table_rows(m, "segments", |rows| rows[0]["file_id"] = serde_json::json!(Uuid::new_v4().to_string())))),
        ("row outside the project", Box::new(|m| edit_table_rows(m, "project_files", |rows| rows[0]["project_id"] = serde_json::json!(Uuid::new_v4().to_string())))),
        ("acknowledged terminal deleted", Box::new(|m| edit_table_rows(m, "operations", |rows| rows.retain(|r| r["kind"] != "edit_segment_batch")))),
        ("dispatch identity altered", Box::new(|m| edit_table_rows(m, "operation_dispatches", |rows| rows.iter_mut().for_each(|r| r["actor_id"] = serde_json::json!("someone-else"))))),
        ("legacy/dispatch overlap", Box::new(|m| {
            let batch = seed.batch_operation.to_string();
            edit_table_rows(m, "operation_dispatch_legacy", |rows| rows.push(serde_json::json!({"operation_id": batch})));
        })),
        ("request hash mismatch", Box::new(|m| edit_table_rows(m, "operations", |rows| rows[0]["request_sha256"] = serde_json::json!("0".repeat(64))))),
        ("changes ordinal gap", Box::new(|m| edit_table_rows(m, "operation_changes", |rows| rows.retain(|r| r["ordinal"] != 0)))),
        ("revision naming an unselected operation", Box::new(|m| edit_table_rows(m, "segment_revisions", |rows| rows[0]["operation_id"] = serde_json::json!(Uuid::new_v4().to_string())))),
        ("historical epoch without its asset", Box::new(|m| {
            let e1 = seed.e1.to_string();
            let index = m.iter().position(|(n, _)| n == MANIFEST_MEMBER).unwrap();
            let mut manifest: serde_json::Value = serde_json::from_slice(&m[index].1).unwrap();
            let assets = manifest["assets"].as_array_mut().unwrap();
            let removed = assets.iter().find(|a| a["generation"] == e1).unwrap()["member"].as_str().unwrap().to_string();
            assets.retain(|a| a["generation"] != e1);
            m[index].1 = serde_json::to_vec(&manifest).unwrap();
            m.retain(|(n, _)| *n != removed);
        })),
        ("asset_versions row without its event", Box::new(|m| edit_table_rows(m, "asset_owner_events", |rows| { rows.pop(); }))),
        ("retention reference disagreeing with its event", Box::new(|m| edit_table_rows(m, "asset_retention_references", |rows| { rows.pop(); }))),
        ("draft context member non-empty", Box::new(|m| edit_table_rows(m, "draft_source_contexts", |rows| rows.push(serde_json::json!({
            "client_id": "c", "project_id": seed.p.to_string(), "segment_id": seed.segments[0].to_string(), "generation": 1,
            "file_id": seed.file.to_string(), "base_revision": 0, "latest_target": "", "latest_target_present": 0,
            "binding": {"kind": "plain", "source": {"owner_table": "project_files", "owner_row_id": seed.file.to_string(), "kind": "project_file_source", "generation": Uuid::new_v4().to_string()}},
            "captured_at": "2026-09-09T00:00:00Z"
        }))))),
        ("epoch kind changed under the profile", Box::new(|m| edit_table_rows(m, "preserved_documents", |rows| rows[0]["document_epoch"] = serde_json::json!({"kind": "revision", "value": 1})))),
        ("same generation with changed bytes", Box::new(|m| {
            let index = m.iter().position(|(n, _)| n == MANIFEST_MEMBER).unwrap();
            let manifest: serde_json::Value = serde_json::from_slice(&m[index].1).unwrap();
            let member = manifest["assets"][0]["member"].as_str().unwrap().to_string();
            let entry = m.iter_mut().find(|(n, _)| *n == member).unwrap();
            entry.1.push(b'!');
        })),
        ("unknown source schema", Box::new(|m| {
            let index = m.iter().position(|(n, _)| n == MANIFEST_MEMBER).unwrap();
            let mut manifest: serde_json::Value = serde_json::from_slice(&m[index].1).unwrap();
            manifest["source_database_schema"] = serde_json::json!(42);
            m[index].1 = serde_json::to_vec(&manifest).unwrap();
        })),
        ("project id disagreeing with the manifest", Box::new(|m| edit_table_rows(m, "projects", |rows| rows[0]["id"] = serde_json::json!(Uuid::new_v4().to_string())))),
        ("master TM", Box::new(|m| edit_table_rows(m, "translation_memories", |rows| rows[0]["tm_type"] = serde_json::json!("master")))),
        ("shared card without its sharing proof", Box::new(|m| {
            let shared = seed.shared_card.to_string();
            edit_table_rows(m, "project_character_cards", |rows| rows.retain(|r| r["character_card_id"] != shared));
        })),
    ];
    for (index, (label, edit)) in cases.iter().enumerate() {
        let bad = source.dir.path().join(format!("tamper-{index}.housecat"));
        tamper(&archive, &bad, |members| edit(members));
        let error = err_string(restore_project_v3(&destination.db, &destination.store, &bad, &root));
        assert!(!error.is_empty(), "{label}");
        assert_unchanged(&destination, &before, &root);
        eprintln!("{label}: {error}");
    }
}

#[test]
fn collisions_and_alternate_keys_never_change_a_live_shared_row() {
    let source = workspace();
    let seed = seed(&source);
    let archive = backup(&source, seed.p, "p.housecat");
    let destination = fresh_destination();
    let root = restore_root(&destination);
    // Alternate key: a character with the same `key` but a different id.
    {
        let conn = destination.db.get().unwrap();
        conn.execute(
            "INSERT INTO characters (id, key, name, is_placeholder) VALUES (?, 'series/miyako', 'Other', 0)",
            [Uuid::new_v4().to_string()],
        )
        .unwrap();
    }
    let before = sentinels(&destination);
    let error = err_string(restore_project_v3(&destination.db, &destination.store, &archive, &root));
    assert!(error.contains("characters") && error.contains("series/miyako"), "{error}");
    assert_unchanged(&destination, &before, &root);
    {
        let conn = destination.db.get().unwrap();
        conn.execute("DELETE FROM characters", []).unwrap();
        // Shared TM present with an identical row: reconciled, not owned.
        let (name, created, modified, client): (String, String, String, String) = source
            .db
            .get()
            .unwrap()
            .query_row("SELECT name, created_at, modified_at, client_id FROM translation_memories WHERE id=?", [seed.tm.to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap();
        let (cname, cemail, ccreated, crate_, ccur): (String, String, String, f64, String) = source
            .db
            .get()
            .unwrap()
            .query_row("SELECT name, email, created_at, rate_per_word, currency FROM clients WHERE id=?", [&client], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .unwrap();
        conn.execute(
            "INSERT INTO clients (id, name, email, created_at, rate_per_word, currency) VALUES (?, ?, ?, ?, ?, ?)",
            rusqlite::params![client, cname, cemail, ccreated, crate_, ccur],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO translation_memories (id, name, tm_type, source_lang, target_lang, created_at, modified_at, entry_count, client_id) VALUES (?, ?, 'project', 'ja', 'en', ?, ?, 2, ?)",
            rusqlite::params![seed.tm.to_string(), name, created, modified, client],
        )
        .unwrap();
    }
    // Conflicting payload for the same TM id: refused.
    {
        let conn = destination.db.get().unwrap();
        conn.execute("UPDATE translation_memories SET name='Changed' WHERE id=?", [seed.tm.to_string()]).unwrap();
    }
    let before = sentinels(&destination);
    let error = err_string(restore_project_v3(&destination.db, &destination.store, &archive, &root));
    assert!(error.contains("translation_memories"), "{error}");
    assert_unchanged(&destination, &before, &root);
    {
        let conn = destination.db.get().unwrap();
        conn.execute("UPDATE translation_memories SET name=? WHERE id=?", rusqlite::params![before.tables["translation_memories"][0]["name"].trim_start_matches("t:").replace("Changed", "Project TM"), seed.tm.to_string()]).unwrap();
        let name: String = conn.query_row("SELECT name FROM translation_memories WHERE id=?", [seed.tm.to_string()], |r| r.get(0)).unwrap();
        assert_eq!(name, "Project TM");
    }
    // Identical: reconciled; the live row is untouched and not journal-owned.
    restore_project_v3(&destination.db, &destination.store, &archive, &root).unwrap();
    let conn = destination.db.get().unwrap();
    assert_eq!(count(&conn, "translation_memories"), 1);
    assert_eq!(count(&conn, "translation_units"), 2);
    assert!(fts_integrity_ok(&conn));
    // A second restore of the same project collides on the project id.
    drop(conn);
    let other = fresh_destination();
    restore_project_v3(&other.db, &other.store, &archive, &restore_root(&other)).unwrap();
    let before = sentinels(&other);
    let error = err_string(restore_project_v3(&other.db, &other.store, &archive, &other.dir.path().join("elsewhere")));
    assert!(error.contains("collision"), "{error}");
    assert_unchanged(&other, &before, &other.dir.path().join("elsewhere"));
}

#[test]
fn restore_requires_the_exact_fts_triggers_and_never_writes_fts_directly() {
    let source = workspace();
    let seed = seed(&source);
    let archive = backup(&source, seed.p, "p.housecat");
    let destination = fresh_destination();
    let root = restore_root(&destination);
    {
        let conn = destination.db.get().unwrap();
        conn.execute_batch(
            "DROP TRIGGER tu_fts_insert;
             CREATE TRIGGER tu_fts_insert AFTER INSERT ON translation_units BEGIN SELECT 1; END;",
        )
        .unwrap();
    }
    let before = sentinels(&destination);
    let error = err_string(restore_project_v3(&destination.db, &destination.store, &archive, &root));
    assert!(error.contains("tu_fts_insert"), "{error}");
    assert_unchanged(&destination, &before, &root);
    {
        let conn = destination.db.get().unwrap();
        conn.execute_batch("DROP TRIGGER tu_fts_insert").unwrap();
        crate::db::migrations::converge(&mut destination.db.get().unwrap()).unwrap();
        // An unknown trigger on a registered table is not a registered effect.
        conn.execute_batch("CREATE TRIGGER stray AFTER INSERT ON segments BEGIN SELECT 1; END;").unwrap();
    }
    let error = err_string(restore_project_v3(&destination.db, &destination.store, &archive, &root));
    assert!(error.contains("stray"), "{error}");
    assert_unchanged(&destination, &before, &root);
    {
        let conn = destination.db.get().unwrap();
        conn.execute_batch("DROP TRIGGER stray").unwrap();
    }
    restore_project_v3(&destination.db, &destination.store, &archive, &root).unwrap();
    let conn = destination.db.get().unwrap();
    assert!(fts_integrity_ok(&conn));
    let hits: i64 = conn.query_row("SELECT COUNT(*) FROM tu_fts WHERE tu_fts MATCH 'hello'", [], |r| r.get(0)).unwrap();
    assert_eq!(hits, 1, "FTS content came through the registered trigger");
}

// ---------------------------------------------------------------------------
// Format 2 unchanged; format 3 to the old reader is unsupported
// ---------------------------------------------------------------------------

#[test]
fn format_2_restores_through_the_old_path_and_format_3_is_unsupported_there() {
    let dir = tempdir().unwrap();
    let source = Database::in_memory().unwrap();
    let project_id = Uuid::new_v4();
    let file_id = Uuid::new_v4();
    let root = dir.path().join("src");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("a.txt"), b"a").unwrap();
    {
        let conn = source.get().unwrap();
        conn.execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'F2','en','ja',?2,'{}')",
            rusqlite::params![project_id.to_string(), root.to_string_lossy().to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_files (id,project_id,filename,format,relative_path) VALUES (?1,?2,'a.txt','txt','a.txt')",
            rusqlite::params![file_id.to_string(), project_id.to_string()],
        )
        .unwrap();
        // A present-empty segment written at schema 10 restores as ("",1).
        conn.execute(
            "INSERT INTO segments (id,file_id,project_id,idx,source,target,target_present) VALUES (?1,?2,?3,0,'S','',1)",
            rusqlite::params![Uuid::new_v4().to_string(), file_id.to_string(), project_id.to_string()],
        )
        .unwrap();
    }
    let archive = dir.path().join("f2.housecat");
    crate::db::project_backup::backup_project(&source, project_id, &archive).unwrap();
    assert_eq!(peek_format(&archive).unwrap(), 2);
    let destination = workspace();
    let restored_root = destination.dir.path().join("f2-restored");
    let id = restore_archive(&destination.db, &destination.store, &archive, &restored_root).unwrap();
    assert_eq!(id, project_id);
    let conn = destination.db.get().unwrap();
    let (target, present): (String, i64) = conn.query_row("SELECT target, target_present FROM segments", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((target.as_str(), present), ("", 1));
    assert!(admission_record(&conn).unwrap().is_none(), "the format-2 path writes no admission record");
    drop(conn);

    // A mixed-presence format-2 segments table rejects on the old path.
    let mixed = dir.path().join("f2-mixed.housecat");
    {
        use std::io::Write;
        let mut members = raw_members(&archive);
        let entry = members.iter_mut().find(|(n, _)| n == "segments.json").unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&entry.1).unwrap();
        let mut second = value["rows"][0].clone();
        second["id"] = serde_json::json!(Uuid::new_v4().to_string());
        second["idx"] = serde_json::json!(1);
        second.as_object_mut().unwrap().remove("target_present");
        value["rows"].as_array_mut().unwrap().push(second);
        entry.1 = serde_json::to_vec(&value).unwrap();
        let file = std::fs::File::create(&mixed).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in members {
            zip.start_file(name, options).unwrap();
            zip.write_all(&bytes).unwrap();
        }
        zip.finish().unwrap();
    }
    let other = workspace();
    assert!(crate::db::project_backup::restore_project_to(&other.db, &mixed, Some(&other.dir.path().join("mixed"))).is_err());
    assert_eq!(count(&other.db.get().unwrap(), "projects"), 0);

    // A format-3 archive handed to the old reader is an explicit unsupported error.
    let v3_source = workspace();
    let seed = seed(&v3_source);
    let v3 = backup(&v3_source, seed.p, "p.housecat");
    let third = workspace();
    let error = crate::db::project_backup::restore_project_to(&third.db, &v3, Some(&third.dir.path().join("v3"))).unwrap_err();
    assert!(error.to_string().contains("format 3"), "{error}");
    assert_eq!(count(&third.db.get().unwrap(), "projects"), 0);
    assert!(!third.dir.path().join("v3").exists());
}

// ---------------------------------------------------------------------------
// Cross-process admission
// ---------------------------------------------------------------------------

#[test]
fn two_concurrent_restores_to_one_destination_never_interleave() {
    let source = workspace();
    let seed = seed(&source);
    let archive = backup(&source, seed.p, "p.housecat");
    let destination = fresh_destination();
    let root = restore_root(&destination);
    let db = &destination.db;
    let store = &destination.store;
    let results: Vec<Result<RestoreReceipt, ArchiveError>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2)
            .map(|_| scope.spawn(|| restore_project_v3(db, store, &archive, &root)))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let admitted = results.iter().filter(|r| r.is_ok()).count();
    assert_eq!(admitted, 1, "{results:?}");
    let refused = results.iter().find(|r| r.is_err()).unwrap().as_ref().unwrap_err().to_string();
    assert!(refused.contains("admission") || refused.contains("collision"), "{refused}");
    let conn = db.get().unwrap();
    assert_eq!(count(&conn, "projects"), 1);
    assert_eq!(count(&conn, "segments"), 3);
    assert!(journal_rows(&conn).is_empty());
    assert!(admission_record(&conn).unwrap().unwrap().pending_restore_id.is_none());
    assert!(fts_integrity_ok(&conn));
}

#[test]
fn a_pending_admission_blocks_ordinary_work_and_backup_until_recovery() {
    let source = workspace();
    let seed = seed(&source);
    let archive = backup(&source, seed.p, "p.housecat");
    let destination = fresh_destination();
    let root = restore_root(&destination);
    set_restore_fault(Some(RestoreFault::AfterCommit));
    let error = err_string(restore_project_v3(&destination.db, &destination.store, &archive, &root));
    assert!(error.contains("injected"), "{error}");
    set_restore_fault(None);
    let conn = destination.db.get().unwrap();
    let record = admission_record(&conn).unwrap().unwrap();
    let pending = record.pending_restore_id.clone().expect("pending restore id is durable");
    assert_eq!(journal_rows(&conn).len(), 1);
    // Ordinary work is refused with the explicit blocked reason; no row is
    // returned through it.
    let blocked = shared_admission(&destination.db, &destination.store).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(blocked.contains("admission") && blocked.contains(&pending), "{blocked}");
    let error = err_string(backup_project_v3(&destination.db, &destination.store, seed.p, &destination.dir.path().join("blocked.housecat")));
    assert!(error.contains(&pending), "{error}");
    // Dispatch timestamps unchanged while blocked.
    let (completed, acked): (Option<String>, Option<String>) = conn
        .query_row("SELECT completed_at, acknowledged_at FROM operation_dispatches WHERE operation_id=?", [seed.pending_operation.to_string()], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!((completed, acked), (None, None));
    drop(conn);
    // Recovery (a new process opening the database) completes publication.
    let reopened = destination.reopen();
    let conn = reopened.get().unwrap();
    assert!(journal_rows(&conn).is_empty());
    let record = admission_record(&conn).unwrap().unwrap();
    assert!(record.pending_restore_id.is_none());
    assert!(shared_admission(&reopened, &destination.store).is_ok());
}

#[test]
fn crash_at_each_step_recovers_to_the_same_final_state() {
    let source = workspace();
    let seed = seed(&source);
    let archive = backup(&source, seed.p, "p.housecat");
    // Reference: a restore with no fault.
    let reference = fresh_destination();
    restore_project_v3(&reference.db, &reference.store, &archive, &restore_root(&reference)).unwrap();
    let reference_tables = dump_all_tables(&reference.db.get().unwrap());
    let reference_listing: Vec<String> = listing(reference.dir.path())
        .into_iter()
        .filter(|p| !p.starts_with("housecat.db") && !p.starts_with(".housecat-restores"))
        .collect();
    let reference_epoch = admission_record(&reference.db.get().unwrap()).unwrap().unwrap().ready_epoch;

    for fault in [RestoreFault::AfterCommit, RestoreFault::AfterPromotion, RestoreFault::AfterDurability] {
        let destination = fresh_destination();
        let root = restore_root(&destination);
        set_restore_fault(Some(fault));
        let error = err_string(restore_project_v3(&destination.db, &destination.store, &archive, &root));
        set_restore_fault(None);
        assert!(error.contains("injected"), "{fault:?}: {error}");
        {
            let conn = destination.db.get().unwrap();
            let pending = admission_record(&conn).unwrap().unwrap().pending_restore_id;
            assert!(pending.is_some(), "{fault:?}: pending state is durable");
            let journal = journal_rows(&conn);
            assert_eq!(journal.len(), 1, "{fault:?}");
            assert_eq!(count(&conn, "projects"), 1, "{fault:?}: rows are committed but not activated");
        }
        // A second process recovers under exclusive admission.
        let reopened = destination.reopen();
        let conn = reopened.get().unwrap();
        assert!(journal_rows(&conn).is_empty(), "{fault:?}");
        let record = admission_record(&conn).unwrap().unwrap();
        assert!(record.pending_restore_id.is_none(), "{fault:?}");
        assert_ne!(record.ready_epoch, reference_epoch);
        let tables = dump_all_tables(&conn);
        for table in tables.keys() {
            let normalise = |dump: &Dump, root: &Path| -> Dump {
                dump.iter()
                    .map(|row| {
                        row.iter()
                            .map(|(k, v)| (k.clone(), v.replace(&root.to_string_lossy().to_string(), "<root>")))
                            .collect()
                    })
                    .collect()
            };
            assert_eq!(
                sorted(normalise(&tables[table], destination.dir.path())),
                sorted(normalise(&reference_tables[table], reference.dir.path())),
                "{fault:?}: {table}"
            );
        }
        let actual_listing: Vec<String> = listing(destination.dir.path())
            .into_iter()
            .filter(|p| !p.starts_with("housecat.db") && !p.starts_with(".housecat-restores"))
            .collect();
        assert_eq!(actual_listing, reference_listing, "{fault:?}");
        assert!(!recovery_root(&destination).join(format!("{}", journal_rows(&conn).len())).exists());
        assert!(std::fs::read_dir(recovery_root(&destination)).unwrap().all(|e| {
            let name = e.unwrap().file_name().to_string_lossy().to_string();
            !name.ends_with(".json")
        }), "{fault:?}: markers retired");
        assert!(fts_integrity_ok(&conn), "{fault:?}");
    }
}

#[test]
fn recovery_of_a_successor_journal_that_cannot_complete_rolls_back_the_whole_graph_or_conflicts() {
    let source = workspace();
    let seed = seed(&source);
    let archive = backup(&source, seed.p, "p.housecat");

    // Clean rollback: staging lost after commit, nothing changed externally.
    let destination = fresh_destination();
    let root = restore_root(&destination);
    let before = sentinels(&destination);
    set_restore_fault(Some(RestoreFault::AfterCommit));
    err_string(restore_project_v3(&destination.db, &destination.store, &archive, &root));
    set_restore_fault(None);
    let staging: Vec<PathBuf> = std::fs::read_dir(recovery_root(&destination))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    assert_eq!(staging.len(), 1);
    std::fs::remove_dir_all(&staging[0]).unwrap();
    let outcome = recover_admission(&destination.db, &destination.store).unwrap();
    assert!(matches!(outcome, RecoveryOutcome::RolledBack { .. }), "{outcome:?}");
    let conn = destination.db.get().unwrap();
    assert_eq!(dump_all_tables(&conn), before.tables, "the complete inserted graph is gone");
    assert!(journal_rows(&conn).is_empty());
    assert!(admission_record(&conn).unwrap().unwrap().pending_restore_id.is_none());
    assert!(fts_integrity_ok(&conn), "tu_fts_delete fired as a registered effect");
    assert!(!root.exists());
    drop(conn);

    // Conflict: a bypass write changed a segment child while the file parent
    // is byte-identical. The full cascade graph detects it before any delete.
    let destination = fresh_destination();
    let root = restore_root(&destination);
    set_restore_fault(Some(RestoreFault::AfterCommit));
    err_string(restore_project_v3(&destination.db, &destination.store, &archive, &root));
    set_restore_fault(None);
    let staging: Vec<PathBuf> = std::fs::read_dir(recovery_root(&destination))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    std::fs::remove_dir_all(&staging[0]).unwrap();
    {
        let conn = destination.db.get().unwrap();
        conn.execute("UPDATE segments SET target='bypass', target_present=1 WHERE id=?", [seed.segments[0].to_string()]).unwrap();
    }
    let frozen = sentinels(&destination);
    let outcome = recover_admission(&destination.db, &destination.store).unwrap();
    assert!(matches!(outcome, RecoveryOutcome::Conflict { .. }), "{outcome:?}");
    let conn = destination.db.get().unwrap();
    assert_eq!(dump_all_tables(&conn), frozen.tables, "no partial cleanup");
    assert_eq!(listing(destination.dir.path()), frozen.listing, "assets retained");
    let journal = journal_rows(&conn);
    assert_eq!(journal.len(), 1);
    assert!(journal[0].1.contains("conflict"), "{journal:?}");
    assert!(admission_record(&conn).unwrap().unwrap().pending_restore_id.is_some(), "admission stays closed for explicit repair");
    let blocked = shared_admission(&destination.db, &destination.store).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(blocked.contains("restore_rollback_conflict") || blocked.contains("admission"), "{blocked}");
    // A second pass changes nothing.
    drop(conn);
    let outcome = recover_admission(&destination.db, &destination.store).unwrap();
    assert!(matches!(outcome, RecoveryOutcome::Conflict { .. }));
    assert_eq!(dump_all_tables(&destination.db.get().unwrap()), frozen.tables);
    assert!(fts_integrity_ok(&destination.db.get().unwrap()));

    // A new child of the file inserted by a bypass writer is also a conflict.
    let destination = fresh_destination();
    let root = restore_root(&destination);
    set_restore_fault(Some(RestoreFault::AfterCommit));
    err_string(restore_project_v3(&destination.db, &destination.store, &archive, &root));
    set_restore_fault(None);
    let staging: Vec<PathBuf> = std::fs::read_dir(recovery_root(&destination))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    std::fs::remove_dir_all(&staging[0]).unwrap();
    {
        let conn = destination.db.get().unwrap();
        conn.execute(
            "INSERT INTO segments (id, file_id, project_id, idx, source, target, target_present) VALUES (?, ?, ?, 9, 'new', '', 0)",
            rusqlite::params![Uuid::new_v4().to_string(), seed.file.to_string(), seed.p.to_string()],
        )
        .unwrap();
    }
    let frozen = sentinels(&destination);
    let outcome = recover_admission(&destination.db, &destination.store).unwrap();
    assert!(matches!(outcome, RecoveryOutcome::Conflict { .. }), "{outcome:?}");
    assert_eq!(dump_all_tables(&destination.db.get().unwrap()), frozen.tables);
}

#[test]
fn a_pre_gate_journal_without_an_admission_record_keeps_the_survivor_preserving_path() {
    // A format-2 restore interrupted during publication: recovered by
    // L14-03's path, untouched by the successor's retain-all rule.
    let dir = tempdir().unwrap();
    let source = Database::in_memory().unwrap();
    let project_id = Uuid::new_v4();
    let root = dir.path().join("src");
    std::fs::create_dir(&root).unwrap();
    source
        .get()
        .unwrap()
        .execute(
            "INSERT INTO projects (id,name,source_lang,target_lang,path,settings) VALUES (?1,'F2','en','ja',?2,'{}')",
            rusqlite::params![project_id.to_string(), root.to_string_lossy().to_string()],
        )
        .unwrap();
    let archive = dir.path().join("f2.housecat");
    crate::db::project_backup::backup_project(&source, project_id, &archive).unwrap();
    let destination = workspace();
    let restored_root = destination.dir.path().join("f2");
    restore_archive(&destination.db, &destination.store, &archive, &restored_root).unwrap();
    // Simulate an interrupted publication: a journal row in 'publishing'
    // state with an owned destination and no admission record.
    let conn = destination.db.get().unwrap();
    let token = "tok";
    std::fs::write(restored_root.join(".housecat-restore-owner"), token).unwrap();
    conn.execute(
        "INSERT INTO restore_journal (restore_id, token, project_id, destination, row_ids, state, publish_state) VALUES ('legacy-1', ?, ?, ?, '[]', 'publishing', 'copying')",
        rusqlite::params![token, project_id.to_string(), restored_root.to_string_lossy().to_string()],
    )
    .unwrap();
    assert!(admission_record(&conn).unwrap().is_none());
    drop(conn);
    let reopened = destination.reopen();
    let conn = reopened.get().unwrap();
    assert!(journal_rows(&conn).is_empty(), "L14-03's recovery retired the legacy journal");
    assert_eq!(count(&conn, "projects"), 1);
    assert!(admission_record(&conn).unwrap().is_none(), "no admission record was invented");
    assert!(matches!(recover_admission(&reopened, &destination.store).unwrap(), RecoveryOutcome::Idle));
}

#[test]
fn a_journal_with_an_admission_record_never_takes_the_survivor_preserving_path() {
    let source = workspace();
    let seed = seed(&source);
    let archive = backup(&source, seed.p, "p.housecat");
    let destination = fresh_destination();
    let root = restore_root(&destination);
    set_restore_fault(Some(RestoreFault::AfterPromotion));
    err_string(restore_project_v3(&destination.db, &destination.store, &archive, &root));
    set_restore_fault(None);
    // The marker that the old path would act on exists and the row is
    // journaled; the hook must route it to successor recovery, which
    // completes publication rather than rolling anything back.
    let conn = destination.db.get().unwrap();
    let journal = journal_rows(&conn);
    assert_eq!(journal.len(), 1);
    let marker = recovery_root(&destination).join(format!("{}.json", journal[0].0));
    assert!(marker.exists());
    drop(conn);
    crate::db::project_backup::recover_pending_restore(&destination.db, &marker).unwrap();
    let conn = destination.db.get().unwrap();
    assert!(journal_rows(&conn).is_empty());
    assert_eq!(count(&conn, "projects"), 1);
    assert_eq!(count(&conn, "segments"), 3);
    assert!(!marker.exists());
    assert!(admission_record(&conn).unwrap().unwrap().pending_restore_id.is_none());
}

#[test]
fn backup_takes_the_leases_in_the_contract_order_and_refuses_a_held_catalog() {
    let source = workspace();
    let seed = seed(&source);
    // A producer holding P's catalog lease makes backup refuse, not wait
    // indefinitely or read a half-switched generation.
    let mut conn = source.db.get().unwrap();
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).unwrap();
    let _lease = crate::db::archive_store::AssetCatalogLease::acquire(&tx, &source.store, seed.p).unwrap();
    let destination = source.dir.path().join("held.housecat");
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("lease"), "{error}");
    assert!(!destination.exists());
    drop(_lease);
    drop(tx);
    drop(conn);
    backup_project_v3(&source.db, &source.store, seed.p, &destination).unwrap();
    assert!(destination.exists());
    // Publication never replaces an existing archive.
    let error = err_string(backup_project_v3(&source.db, &source.store, seed.p, &destination));
    assert!(error.contains("exist"), "{error}");
}
