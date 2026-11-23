//! The Byron <-> HouseCat round trip, HouseCat's half (GOAL step 4; Byron
//! TDD section 9.1).
//!
//! Byron's own fixture store is exported as a Translator kit by Byron's own
//! exporter, so the kit under test is a real one, not a hand-written folder.
//! From there this file checks, in order:
//!
//! 1. import builds glossary, voice phases, boundaries and chunk-id segments;
//! 2. the kit folder is byte-identical afterwards (HouseCat never writes it);
//! 3. "re-export": what HouseCat's database reports equals what `read_kit`
//!    yields, and `diff_kits(original, kit after the session)` is empty;
//! 4. kit diff on the revised fixture names the delivered segments;
//! 5. translator returns come out in v1 form and Byron's own parser accepts
//!    them, with fingerprints that match Byron's.

use std::path::Path;

use byron_formats::fixture;
use byron_formats::kit::read_kit;
use byron_formats::returns::{fact_fingerprint_from_wire, parse_translator_notes};
use housecat_core::db::{Database, ProjectRepository, SegmentRepository};
use housecat_core::models::{LanguageCode, Project, SegmentStatus};
use housecat_core::services::byron_kit::{self, ByronKitError, NoteTarget};
use tempfile::TempDir;
use uuid::Uuid;

struct World {
    _dir: TempDir,
    db: Database,
    project_id: Uuid,
    kit: std::path::PathBuf,
    revised_kit: std::path::PathBuf,
    out: std::path::PathBuf,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let kit = dir.path().join("kits").join("fixture.byron");
    let revised_kit = dir.path().join("kits").join("fixture-r2.byron");
    std::fs::create_dir_all(dir.path().join("kits")).unwrap();
    fixture::export_fixture_kit_pair(&kit, &revised_kit).expect("byron exports its fixture kits");

    let project_dir = dir.path().join("housecat-project");
    std::fs::create_dir_all(&project_dir).unwrap();
    let db = Database::new(dir.path().join("housecat.db")).unwrap();
    let project = Project::new(
        "byron round trip".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        project_dir,
    );
    ProjectRepository::new(&db).create_project(&project).unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    World {
        db,
        project_id: project.id,
        kit,
        revised_kit,
        out,
        _dir: dir,
    }
}

fn confirm(db: &Database, segment_id: Uuid, _target: &str) {
    SegmentRepository::new(db)
        .update_segment_status(&segment_id, SegmentStatus::Translated)
        .unwrap();
}

#[test]
fn import_builds_glossary_voice_boundaries_and_chunk_segments() {
    let w = world();
    let kit = read_kit(&w.kit).unwrap();
    let report = byron_kit::import_kit(&w.db, w.project_id, &w.kit).expect("import");

    // Segments: one per Byron chunk, same order, same ids, same text.
    let expected_chunks: Vec<(String, String, String)> = kit
        .scenes
        .iter()
        .flat_map(|scene| scene.chunks.iter())
        .map(|chunk| (chunk.id.clone(), chunk.position.to_string(), chunk.text.clone()))
        .collect();
    assert!(!expected_chunks.is_empty());
    let segments = byron_kit::list_kit_segments(&w.db, report.kit_id).unwrap();
    let repo = SegmentRepository::new(&w.db);
    let actual_chunks: Vec<(String, String, String)> = segments
        .iter()
        .map(|segment| {
            let stored = repo.get_segment(&segment.segment_id).unwrap().unwrap();
            (segment.chunk_id.clone(), segment.position.clone(), stored.source)
        })
        .collect();
    assert_eq!(actual_chunks, expected_chunks);
    assert_eq!(report.segments, expected_chunks.len());
    assert_eq!(report.files.len(), kit.scenes.len());

    // The scene beyond the kit's bound was never in the kit, so it is not here.
    assert!(report
        .files
        .iter()
        .all(|file| file.scene_id != fixture::SCENE_3));
    assert!(actual_chunks
        .iter()
        .all(|(_, _, text)| !fixture::SCENE_3_TEXT.contains(text.as_str()) || text.is_empty()));

    // Glossary: the kit's TBX, through HouseCat's TBX importer.
    let snapshot = byron_kit::kit_snapshot(&w.db, report.kit_id).unwrap();
    assert!(report.glossary_id.is_some());
    let mut expected_terms: Vec<String> = kit
        .entities
        .iter()
        .flat_map(|entity| kit.surface_forms(entity.id.as_str()))
        .collect();
    expected_terms.sort();
    expected_terms.dedup();
    // The glossary's source forms are exactly the kit's surface forms.
    assert_eq!(snapshot.glossary_terms, expected_terms);
    assert!(snapshot.glossary_terms.contains(&"ミラ".to_string()));

    // Voice: both of Mira's phases, in narrative order, cards byte for byte.
    let phases: Vec<(&str, &str)> = snapshot
        .phases
        .iter()
        .map(|phase| (phase.entity_id.as_str(), phase.phase_id.as_str()))
        .collect();
    assert_eq!(
        phases,
        vec![
            (fixture::MIRA, fixture::PHASE_CADET),
            (fixture::MIRA, fixture::PHASE_CAPTAIN)
        ]
    );
    let mira = housecat_core::services::character::get_character_by_key(&w.db, fixture::MIRA)
        .unwrap()
        .unwrap();
    let stored_phases = housecat_core::services::character::list_phases(&w.db, &mira.id).unwrap();
    for kit_phase in &kit.phases {
        let stored = stored_phases
            .iter()
            .find(|phase| phase.key == kit_phase.phase.id)
            .unwrap();
        assert_eq!(stored.card_json.as_deref(), Some(kit_phase.raw.as_str()));
        assert_eq!(stored.name, kit_phase.phase.label);
    }

    // Boundaries: cadet from the first chunk of scene 1, captain from the
    // first chunk of scene 2 (the phase starts at 1.2.1), both human-decided.
    let boundary = |phase: &str| {
        report
            .boundaries
            .iter()
            .filter(|boundary| boundary.phase_id == phase)
            .collect::<Vec<_>>()
    };
    let cadet = boundary(fixture::PHASE_CADET);
    let captain = boundary(fixture::PHASE_CAPTAIN);
    assert_eq!(cadet.len(), 1, "{:?}", report.boundaries);
    assert_eq!(captain.len(), 1, "{:?}", report.boundaries);
    assert_eq!(cadet[0].anchor_position, "1.1.1.1");
    assert_eq!(captain[0].anchor_position, "1.2.1.1");
    assert_ne!(cadet[0].file_id, captain[0].file_id);
    for reported in &report.boundaries {
        let stored = housecat_core::services::voice::list_phase_boundaries_for_file(
            &w.db,
            &reported.file_id,
        )
        .unwrap();
        let row = stored
            .iter()
            .find(|row| row.boundary.id == reported.boundary_id)
            .expect("boundary row");
        assert_eq!(
            row.boundary.decided_by,
            housecat_core::models::DecidedBy::Human
        );
        assert_eq!(row.boundary.from_segment_id, Some(reported.anchor_segment_id));
    }

    // Reference panel: the facts the kit delivered, and not the hidden one.
    assert!(snapshot.fact_ids.contains(&fixture::FACT_RANK.to_string()));
    assert!(!snapshot.fact_ids.contains(&fixture::FACT_HIDDEN.to_string()));
    assert_eq!(snapshot.fact_ids.len(), kit.facts.len());
}

#[test]
fn the_kit_folder_is_byte_identical_after_a_whole_session() {
    let w = world();
    let before = byron_kit::tree_sha256(&w.kit).unwrap();
    let pristine = w.out.join("pristine.byron");
    copy_tree(&w.kit, &pristine);

    // A whole session: import, translate, note, diff, export returns.
    let report = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();
    let segments = byron_kit::list_kit_segments(&w.db, report.kit_id).unwrap();
    for segment in &segments {
        confirm(&w.db, segment.segment_id, "訳文");
    }
    byron_kit::add_note(
        &w.db,
        report.kit_id,
        &NoteTarget::Fact(fixture::FACT_RANK.into()),
        "Is this rank formal?",
    )
    .unwrap();
    byron_kit::diff_kit(&w.db, report.kit_id, &w.revised_kit).unwrap();
    byron_kit::export_translator_returns(&w.db, report.kit_id, &w.out.join("returns.jsonl"))
        .unwrap();

    assert_eq!(byron_kit::tree_sha256(&w.kit).unwrap(), before);
    assert_eq!(report.tree_sha256, before);

    // "Re-export, structural equality": Byron's own diff of the original
    // against the kit as it stands after the session is empty, and what the
    // database reports equals what read_kit yields.
    let changes = byron_formats::diff_kits(&pristine, &w.kit).unwrap();
    assert!(changes.is_empty(), "{}", byron_formats::format_diff(&changes));

    let kit = read_kit(&w.kit).unwrap();
    let snapshot = byron_kit::kit_snapshot(&w.db, report.kit_id).unwrap();
    let kit_chunk_ids: Vec<String> = kit
        .scenes
        .iter()
        .flat_map(|scene| scene.chunks.iter().map(|chunk| chunk.id.clone()))
        .collect();
    assert_eq!(snapshot.chunk_ids, kit_chunk_ids);
    let kit_phases: Vec<(String, String, String)> = kit
        .phases
        .iter()
        .map(|phase| {
            (
                phase.phase.entity.clone(),
                phase.phase.id.clone(),
                phase.phase.label.clone(),
            )
        })
        .collect();
    let db_phases: Vec<(String, String, String)> = snapshot
        .phases
        .iter()
        .map(|phase| {
            (
                phase.entity_id.clone(),
                phase.phase_id.clone(),
                phase.label.clone(),
            )
        })
        .collect();
    assert_eq!(db_phases, kit_phases);
    let mut kit_fact_ids: Vec<String> = kit.facts.iter().map(|fact| fact.id.clone()).collect();
    kit_fact_ids.sort();
    assert_eq!(snapshot.fact_ids, kit_fact_ids);
}

#[test]
fn importing_the_same_kit_twice_is_refused_and_changes_nothing() {
    let w = world();
    let first = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();
    let error = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap_err();
    assert!(
        matches!(error, ByronKitError::AlreadyImported(id) if id == first.kit_id),
        "{error}"
    );
    assert_eq!(byron_kit::list_kits(&w.db, w.project_id).unwrap().len(), 1);
}

#[test]
fn an_author_archive_is_refused_with_byrons_own_words() {
    let w = world();
    // A kit with its kit.json removed is, to a reader, an Author archive.
    let archive = w.out.join("archive.byron");
    copy_tree(&w.kit, &archive);
    std::fs::remove_file(archive.join("kit.json")).unwrap();
    let error = byron_kit::import_kit(&w.db, w.project_id, &archive).unwrap_err();
    let text = error.to_string();
    assert!(text.contains("has no kit.json: not a kit"), "{text}");

    // And one that carries a private lane is refused too.
    let leaky = w.out.join("leaky.byron");
    copy_tree(&w.kit, &leaky);
    std::fs::create_dir_all(leaky.join("notebook")).unwrap();
    std::fs::write(leaky.join("notebook").join("captures.jsonl"), "").unwrap();
    let error = byron_kit::import_kit(&w.db, w.project_id, &leaky).unwrap_err();
    assert!(error.to_string().contains("refusing to open"), "{error}");

    // Neither refusal left anything behind.
    assert!(byron_kit::list_kits(&w.db, w.project_id).unwrap().is_empty());
    assert!(ProjectRepository::new(&w.db)
        .list_files(&w.project_id)
        .unwrap()
        .is_empty());
}

#[test]
fn kit_diff_maps_changed_facts_and_prose_to_delivered_segments() {
    let w = world();
    let report = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();
    let segments = byron_kit::list_kit_segments(&w.db, report.kit_id).unwrap();
    let scene_1: Vec<_> = segments
        .iter()
        .filter(|segment| segment.scene_id == fixture::SCENE_1)
        .collect();
    let scene_2: Vec<_> = segments
        .iter()
        .filter(|segment| segment.scene_id == fixture::SCENE_2)
        .collect();
    assert_eq!(scene_1.len(), 1);
    assert_eq!(scene_2.len(), 1);

    // Nothing delivered yet: the changes are reported, none as delivered.
    let diff = byron_kit::diff_kit(&w.db, report.kit_id, &w.revised_kit).unwrap();
    assert!(diff.affected_delivered.is_empty());
    assert_eq!(diff.affected.len(), 2, "{:#?}", diff.affected);

    // Deliver scene 1 only.
    confirm(&w.db, scene_1[0].segment_id, "ミラは士官候補生だった。");
    let diff = byron_kit::diff_kit(&w.db, report.kit_id, &w.revised_kit).unwrap();
    assert_eq!(diff.affected_delivered, vec![scene_1[0].segment_id]);

    let first = diff
        .affected
        .iter()
        .find(|segment| segment.segment_id == scene_1[0].segment_id)
        .unwrap();
    assert!(first.in_new_kit);
    assert!(first.delivered);
    assert_eq!(first.reasons, vec![format!("~ facts {}", fixture::FACT_RANK)]);

    // Scene 2 was rewritten: its old chunk is gone from the new kit, so the
    // segment is orphaned; the replacement chunk has no segment here yet.
    let second = diff
        .affected
        .iter()
        .find(|segment| segment.segment_id == scene_2[0].segment_id)
        .unwrap();
    assert!(!second.in_new_kit);
    assert!(!second.delivered);
    assert_eq!(
        second.reasons,
        vec!["~ prose prose/book-01/ch-000002/scene-0001.md".to_string()]
    );
    assert_eq!(diff.new_chunks_without_segment.len(), 1);
    assert!(diff
        .changes
        .contains(&format!("~ facts {}", fixture::FACT_RANK)));

    // A diff reads; it does not change the project.
    let after = byron_kit::list_kit_segments(&w.db, report.kit_id).unwrap();
    assert_eq!(after.len(), segments.len());

    // The same kit against itself has nothing to say.
    let same = byron_kit::diff_kit(&w.db, report.kit_id, &w.kit).unwrap();
    assert!(same.changes.is_empty());
    assert!(same.affected.is_empty());
}

#[test]
fn translator_returns_are_v1_and_byrons_parser_accepts_them() {
    let w = world();
    let report = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();
    let kit = read_kit(&w.kit).unwrap();
    let segments = byron_kit::list_kit_segments(&w.db, report.kit_id).unwrap();
    let japanese = segments
        .iter()
        .find(|segment| segment.scene_id == fixture::SCENE_2)
        .unwrap();

    let fact_note = byron_kit::add_note(
        &w.db,
        report.kit_id,
        &NoteTarget::Fact(fixture::FACT_RANK.into()),
        "「士官候補生」でよいですか。\nLine two stays.",
    )
    .unwrap();
    let chunk_note = byron_kit::add_note(
        &w.db,
        report.kit_id,
        &NoteTarget::Segment(japanese.segment_id),
        "Who is speaking here?",
    )
    .unwrap();
    assert!(fact_note.id.starts_with("hc-"));
    assert_ne!(fact_note.id, chunk_note.id);

    // Unknown targets are refused when the note is taken, not at export.
    assert!(matches!(
        byron_kit::add_note(
            &w.db,
            report.kit_id,
            &NoteTarget::Fact(fixture::FACT_HIDDEN.into()),
            "x"
        ),
        Err(ByronKitError::UnknownTarget { kind: "fact", .. })
    ));
    assert!(matches!(
        byron_kit::add_note(&w.db, report.kit_id, &NoteTarget::Chunk("ch_nope".into()), "x"),
        Err(ByronKitError::UnknownTarget { kind: "chunk", .. })
    ));
    assert!(matches!(
        byron_kit::add_note(&w.db, report.kit_id, &NoteTarget::Chunk(japanese.chunk_id.clone()), ""),
        Err(ByronKitError::NoteLength { .. })
    ));

    let path = w.out.join("returns.jsonl");
    let exported = byron_kit::export_translator_returns(&w.db, report.kit_id, &path).unwrap();
    assert_eq!(
        (exported.notes, exported.fact_notes, exported.chunk_notes),
        (2, 1, 1)
    );

    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "no BOM");
    assert!(!bytes.contains(&b'\r'), "LF only");
    let rows = parse_translator_notes(&bytes).expect("Byron's parser accepts the file");
    assert_eq!(rows.len(), 2);

    let text = String::from_utf8(bytes.clone()).unwrap();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let fact_line = lines.iter().find(|line| line["id"] == fact_note.id.as_str()).unwrap();
    assert_eq!(fact_line["v"], 1);
    assert_eq!(fact_line["target"]["kind"], "fact");
    assert_eq!(fact_line["target"]["id"], fixture::FACT_RANK);
    assert_eq!(fact_line["note"], "「士官候補生」でよいですか。\nLine two stays.");
    assert_eq!(
        fact_line["expect"]["fact_fingerprint"].as_str().unwrap(),
        fact_fingerprint_from_wire(kit.fact(fixture::FACT_RANK).unwrap())
    );
    assert_eq!(fact_line["source"]["tool"], "housecat");
    assert_eq!(fact_line["source"]["kit"], "fixture.byron");

    let chunk_line = lines.iter().find(|line| line["id"] == chunk_note.id.as_str()).unwrap();
    assert_eq!(chunk_line["target"]["kind"], "chunk");
    assert_eq!(chunk_line["target"]["id"], japanese.chunk_id.as_str());
    assert!(chunk_line.get("expect").is_none(), "chunk notes carry no evidence");
    assert_eq!(chunk_line["source"]["position"], japanese.position.as_str());

    // Exporting again writes the same bytes: same ids, so Byron's re-import
    // is a no-op rather than a conflict.
    let again = w.out.join("returns-again.jsonl");
    byron_kit::export_translator_returns(&w.db, report.kit_id, &again).unwrap();
    assert_eq!(std::fs::read(&again).unwrap(), bytes);

    // A deleted note leaves the file.
    byron_kit::delete_note(&w.db, &chunk_note.id).unwrap();
    byron_kit::export_translator_returns(&w.db, report.kit_id, &again).unwrap();
    assert_eq!(
        parse_translator_notes(&std::fs::read(&again).unwrap())
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn returns_are_never_written_into_a_byron_folder() {
    let w = world();
    let report = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();
    byron_kit::add_note(
        &w.db,
        report.kit_id,
        &NoteTarget::Fact(fixture::FACT_RANK.into()),
        "note",
    )
    .unwrap();
    let before = byron_kit::tree_sha256(&w.kit).unwrap();
    for destination in [
        w.kit.join("returns.jsonl"),
        w.kit.join("review").join("returns.jsonl"),
        w.revised_kit.join("returns.jsonl"),
    ] {
        let error =
            byron_kit::export_translator_returns(&w.db, report.kit_id, &destination).unwrap_err();
        assert!(
            matches!(error, ByronKitError::DestinationInsideByron(_)),
            "{error}"
        );
        assert!(!destination.exists());
    }
    assert!(!w.kit.join("review").exists());
    assert_eq!(byron_kit::tree_sha256(&w.kit).unwrap(), before);
}

#[test]
fn an_existing_database_gains_the_kit_tables_on_open() {
    // The tables arrive through SCHEMA_SQL alone; reopening a database file
    // must find them and keep what was stored.
    let w = world();
    let report = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();
    let path = w._dir.path().join("housecat.db");
    drop(w.db);
    let reopened = Database::new(path).unwrap();
    let kits = byron_kit::list_kits(&reopened, w.project_id).unwrap();
    assert_eq!(kits.len(), 1);
    assert_eq!(kits[0].kit_id, report.kit_id);
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

const RETURNS_ARTIFACT: &str = "tests/fixtures/byron/housecat-returns-v1.jsonl";

/// A returns file HouseCat produced from Byron's fixture kit is committed so
/// Byron can run its importer over HouseCat's real output. This checks the
/// committed file still parses with the pinned Byron parser and still points
/// at fixture ids. Set `HOUSECAT_WRITE_RETURNS_ARTIFACT=1` to regenerate it.
#[test]
fn the_committed_returns_artifact_is_valid_for_the_fixture_kit() {
    let artifact = Path::new(env!("CARGO_MANIFEST_DIR")).join(RETURNS_ARTIFACT);
    let w = world();
    let kit = read_kit(&w.kit).unwrap();

    if std::env::var_os("HOUSECAT_WRITE_RETURNS_ARTIFACT").is_some() {
        let report = byron_kit::import_kit(&w.db, w.project_id, &w.kit).unwrap();
        let segments = byron_kit::list_kit_segments(&w.db, report.kit_id).unwrap();
        byron_kit::add_note(
            &w.db,
            report.kit_id,
            &NoteTarget::Fact(fixture::FACT_RANK.into()),
            "Is \"cadet\" a formal rank here? 「士官候補生」と訳しました。",
        )
        .unwrap();
        byron_kit::add_note(
            &w.db,
            report.kit_id,
            &NoteTarget::Fact(fixture::FACT_SHIP.into()),
            "Halcyon: keep in Latin letters or ハルシオン?",
        )
        .unwrap();
        byron_kit::add_note(
            &w.db,
            report.kit_id,
            &NoteTarget::Segment(segments[1].segment_id),
            "Who is on the comm here?
Second line of the note.",
        )
        .unwrap();
        byron_kit::export_translator_returns(&w.db, report.kit_id, &artifact).unwrap();
    }

    let bytes = std::fs::read(&artifact).expect("committed returns artifact");
    assert!(!bytes.contains(&b'\r'), "artifact must stay LF (see .gitattributes)");
    let rows = parse_translator_notes(&bytes).unwrap();
    assert_eq!(rows.len(), 3);
    let text = String::from_utf8(bytes).unwrap();
    for line in text.lines().filter(|line| !line.is_empty()) {
        let row: serde_json::Value = serde_json::from_str(line).unwrap();
        let id = row["target"]["id"].as_str().unwrap();
        match row["target"]["kind"].as_str().unwrap() {
            "fact" => {
                let fact = kit.fact(id).expect("fact is in the fixture kit");
                assert_eq!(
                    row["expect"]["fact_fingerprint"].as_str().unwrap(),
                    fact_fingerprint_from_wire(fact)
                );
            }
            "chunk" => assert!(kit.chunks().any(|chunk| chunk.id == id)),
            other => panic!("unexpected target kind {other}"),
        }
    }
}
