//! Integration tests for:
//!
//! * **Obsidian Interop (#7)**: `obsidian_export` (`Characters/`, `Glossary/`,
//!   `Notes/`, YAML frontmatter, `[[wikilinks]]`, never Master TM, never
//!   `.byron`), `obsidian_import` (frontmatter -> glossary + character cards),
//!   and Obsidian Markdown safety through `file_import` / `file_export`.
//! * **H-38**: `kit_deliver_byron` — clean, fresh Byron-shaped manuscript
//!   delivery that never touches any `.byron` or source kit folder.
//! * **H-07**: `package_import` & `package_export` — `.sdlppx`, `.mqxlz`,
//!   `.wsxz`, and `.zip` agency packages with lossless non-bilingual member
//!   preservation and zip-slip refusal.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;

use byron_formats::fixture;
use housecat_core::db::{
    Database, GlossaryRepository, ProjectRepository, SegmentRepository, TmRepository,
};
use housecat_core::models::{
    Glossary, GlossaryEntry, LanguageCode, Project, SegmentNote, NoteType, TermStatus,
    TranslationMemory, TranslationUnit,
};
use housecat_core::services::actions;
use housecat_core::services::byron_kit;
use serde_json::{json, Map, Value};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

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

fn build_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let file = std::fs::File::create(path).unwrap();
    let mut writer = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in entries {
        writer.start_file(*name, opts).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap();
}

fn read_zip_entries(path: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let file = std::fs::File::open(path).unwrap();
    let mut archive = ZipArchive::new(file).unwrap();
    let mut out = std::collections::BTreeMap::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).unwrap();
        out.insert(entry.name().to_string(), buf);
    }
    out
}

#[test]
fn obsidian_export_and_import_roundtrip_and_guards() {
    let dir = tempfile::tempdir().unwrap();
    let kit_dir = dir.path().join("kits").join("fixture.byron");
    let revised_kit = dir.path().join("kits").join("fixture-r2.byron");
    std::fs::create_dir_all(dir.path().join("kits")).unwrap();
    fixture::export_fixture_kit_pair(&kit_dir, &revised_kit).unwrap();

    let (db, project) = new_project(dir.path(), "obsidian-src", "en", "ja");

    // Import Byron kit (populates characters, glossary, segments).
    let imported = call(
        &db,
        "kit_import",
        json!({ "project_id": project.id, "path": kit_dir }),
    )
    .unwrap();
    let kit_id: Uuid = imported["kit_id"].as_str().unwrap().parse().unwrap();

    // Add a glossary term with an approved translation.
    let glossary = Glossary::new(
        "Lore Terms".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
    );
    let g_repo = GlossaryRepository::new(&db);
    g_repo.create_glossary(&glossary).unwrap();
    housecat_core::services::project_resources::link_glossary(&db, &project.id, &glossary.id, Some(0))
        .unwrap();
    let mut term = GlossaryEntry::new(glossary.id, "Aether Blade".into(), "エーテルの刃".into());
    term.status = TermStatus::Approved;
    term.notes = Some("Keep capitalized in UI.".into());
    g_repo.add_entry(&term).unwrap();

    // Add a Master TM with a secret phrase that must NEVER appear in the Obsidian vault.
    let tm = TranslationMemory::new_master(
        "Master TM".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
    );
    let tm_repo = TmRepository::new(&db);
    tm_repo.create_tm(&tm).unwrap();
    housecat_core::services::project_resources::link_tm(&db, &project.id, &tm.id, Some(0), false)
        .unwrap();
    let tu = TranslationUnit::new(
        tm.id,
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        "MASTER_TM_SECRET_SOURCE_999".into(),
        "MASTER_TM_SECRET_TARGET_999".into(),
    );
    tm_repo.add_tu(&tu).unwrap();

    // Add a Byron translator note and a segment note.
    let kit_segs = byron_kit::list_kit_segments(&db, kit_id).unwrap();
    call(
        &db,
        "kit_note_add",
        json!({
            "kit_id": kit_id,
            "chunk": kit_segs[0].chunk_id,
            "text": "Should we keep the formal honorific here?"
        }),
    )
    .unwrap();
    let seg_note = SegmentNote {
        id: Uuid::new_v4(),
        author: Some("translator".into()),
        content: "Segment-level tone reminder.".into(),
        created_at: chrono::Utc::now(),
        note_type: NoteType::Comment,
    };
    SegmentRepository::new(&db)
        .add_segment_note(&kit_segs[0].segment_id, &seg_note)
        .unwrap();

    // Guard: refuse exporting into a `.byron` directory.
    let bad_out = dir.path().join("something.byron").join("vault");
    let err = call(
        &db,
        "obsidian_export",
        json!({ "project_id": project.id, "output_dir": bad_out }),
    )
    .unwrap_err();
    assert!(!err.next.is_empty());

    // Dry run writes nothing.
    let vault_dir = dir.path().join("obsidian-vault");
    let dry = call(
        &db,
        "obsidian_export",
        json!({ "project_id": project.id, "output_dir": vault_dir, "dry_run": true }),
    )
    .unwrap();
    assert_eq!(dry["dry_run"], json!(true));
    assert_eq!(dry["changed"], json!(false));
    assert!(!vault_dir.exists());

    // Real export creates Characters/, Glossary/, Notes/, README.md.
    let res = call(
        &db,
        "obsidian_export",
        json!({ "project_id": project.id, "output_dir": vault_dir }),
    )
    .unwrap();
    assert_eq!(res["changed"], json!(true));
    assert!(vault_dir.join("README.md").is_file());
    assert!(vault_dir.join("Characters").is_dir());
    assert!(vault_dir.join("Glossary").is_dir());
    assert!(vault_dir.join("Notes").is_dir());
    assert!(res["glossary_terms_exported"].as_u64().unwrap() >= 1);
    assert!(res["notes_exported"].as_u64().unwrap() >= 2);

    // Verify no Master TM content leaked anywhere in the vault, and verify frontmatter + wikilinks.
    let mut saw_frontmatter = false;
    let mut saw_wikilink = false;
    fn walk_md(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                walk_md(&p, out);
            } else if p.extension().and_then(|e| e.to_str()) == Some("md") {
                out.push(p);
            }
        }
    }
    let mut md_files = Vec::new();
    walk_md(&vault_dir, &mut md_files);
    assert!(md_files.len() >= 4);
    for f in &md_files {
        let body = std::fs::read_to_string(f).unwrap();
        assert!(
            !body.contains("MASTER_TM_SECRET"),
            "Master TM leaked into {}",
            f.display()
        );
        if body.starts_with("---\n") {
            saw_frontmatter = true;
        }
        if body.contains("[[") && body.contains("]]") {
            saw_wikilink = true;
        }
    }
    assert!(saw_frontmatter, "expected YAML frontmatter in exported notes");
    assert!(saw_wikilink, "expected [[wikilinks]] in exported notes");

    // Repeat export is idempotent (`changed: false`).
    let again = call(
        &db,
        "obsidian_export",
        json!({ "project_id": project.id, "output_dir": vault_dir }),
    )
    .unwrap();
    assert_eq!(again["changed"], json!(false));

    // Import exported vault into a fresh project.
    let (db2, project2) = new_project(dir.path(), "obsidian-dst", "en", "ja");

    // Add a standalone custom character note in the vault to prove card import too.
    std::fs::write(
        vault_dir.join("Characters").join("Captain-Aldric.md"),
        "---\ntype: character_card\nname: Captain Aldric\nrole: Guard Captain\nregister: clipped formal\n---\n\n# Captain Aldric\n\nSpeaks in short tactical commands.\n",
    )
    .unwrap();

    let dry_imp = call(
        &db2,
        "obsidian_import",
        json!({ "project_id": project2.id, "vault_dir": vault_dir, "dry_run": true }),
    )
    .unwrap();
    assert_eq!(dry_imp["changed"], json!(false));
    assert!(dry_imp["terms_imported"].as_u64().unwrap() >= 1);
    assert!(dry_imp["cards_imported"].as_u64().unwrap() >= 1);

    let imp = call(
        &db2,
        "obsidian_import",
        json!({ "project_id": project2.id, "vault_dir": vault_dir }),
    )
    .unwrap();
    assert_eq!(imp["changed"], json!(true));
    assert!(imp["terms_imported"].as_u64().unwrap() >= 1);
    assert!(imp["cards_imported"].as_u64().unwrap() >= 1);

    // Verify glossary entry & character card landed in fresh project.
    let links = housecat_core::services::project_resources::list_glossary_links(&db2, &project2.id)
        .unwrap();
    assert!(!links.is_empty());
    let imported_terms = GlossaryRepository::new(&db2)
        .list_entries(&links[0].glossary_id)
        .unwrap();
    assert!(imported_terms
        .iter()
        .any(|e| e.source_term == "Aether Blade" && e.target_term == "エーテルの刃"));
    let cards = housecat_core::services::cards::list_cards(&db2, &project2.id).unwrap();
    assert!(cards.iter().any(|c| c.data.name == "Captain Aldric"));

    // Repeat import is idempotent (`changed: false`).
    let imp_again = call(
        &db2,
        "obsidian_import",
        json!({ "project_id": project2.id, "vault_dir": vault_dir }),
    )
    .unwrap();
    assert_eq!(imp_again["changed"], json!(false));
}

#[test]
fn obsidian_markdown_file_io_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let (db, project) = new_project(dir.path(), "md-obsidian", "en", "fr");

    let src_md = dir.path().join("scene-note.md");
    let content = "\
---
title: Gatehouse
tags: [act-1, obsidian]
---

# Gatehouse

%% hidden translator note %%

![[sketches/gate.png|300]]

Meet [[Aldric|Captain Aldric]] at dawn.

> [!tip] Sneak Route
> Follow [[Sewer Entrance]] behind the well.
";
    std::fs::write(&src_md, content).unwrap();

    let imported = call(
        &db,
        "file_import",
        json!({ "project_id": project.id, "file_path": src_md }),
    )
    .unwrap();
    let file_id: Uuid = imported["file_id"].as_str().unwrap().parse().unwrap();

    // Untouched export must be byte-identical.
    let out_untouched = dir.path().join("untouched.md");
    call(
        &db,
        "file_export",
        json!({ "file_id": file_id, "output_path": out_untouched }),
    )
    .unwrap();
    assert_eq!(std::fs::read_to_string(&out_untouched).unwrap(), content);

    // Translate the wikilink paragraph and the callout.
    let segs = SegmentRepository::new(&db)
        .list_segments_by_file(&file_id)
        .unwrap();
    for seg in segs {
        if seg.source.contains("Captain Aldric") {
            call(
                &db,
                "segment_update",
                json!({
                    "id": seg.id,
                    "target": "Retrouvez [[Aldric|Capitaine Aldric]] à l'aube.",
                    "expected_revision": seg.revision,
                    "operation_id": Uuid::new_v4(),
                }),
            )
            .unwrap();
        } else if seg.source.contains("Sneak Route") {
            call(
                &db,
                "segment_update",
                json!({
                    "id": seg.id,
                    "target": "Passage discret\nSuivez [[Sewer Entrance|Entrée des égouts]] derrière le puits.",
                    "expected_revision": seg.revision,
                    "operation_id": Uuid::new_v4(),
                }),
            )
            .unwrap();
        }
    }

    let out_tx = dir.path().join("translated.md");
    call(
        &db,
        "file_export",
        json!({ "file_id": file_id, "output_path": out_tx }),
    )
    .unwrap();
    let exported = std::fs::read_to_string(&out_tx).unwrap();
    assert!(exported.starts_with("---\ntitle: Gatehouse\ntags: [act-1, obsidian]\n---"));
    assert!(exported.contains("%% hidden translator note %%"));
    assert!(exported.contains("![[sketches/gate.png|300]]"));
    assert!(exported.contains("Retrouvez [[Aldric|Capitaine Aldric]] à l'aube."));
    assert!(exported.contains("> [!tip] Passage discret\n> Suivez [[Sewer Entrance|Entrée des égouts]] derrière le puits."));
}

#[test]
fn byron_delivery_exports_fresh_manuscript_layout_and_never_touches_kit() {
    let dir = tempfile::tempdir().unwrap();
    let kit_dir = dir.path().join("kits").join("fixture.byron");
    let revised_kit = dir.path().join("kits").join("fixture-r2.byron");
    std::fs::create_dir_all(dir.path().join("kits")).unwrap();
    fixture::export_fixture_kit_pair(&kit_dir, &revised_kit).unwrap();
    let hash_before = byron_kit::tree_sha256(&kit_dir).unwrap();

    let (db, project) = new_project(dir.path(), "byron-delivery", "en", "ja");
    let imported = call(
        &db,
        "kit_import",
        json!({ "project_id": project.id, "path": kit_dir }),
    )
    .unwrap();
    let kit_id: Uuid = imported["kit_id"].as_str().unwrap().parse().unwrap();

    // Translate the first two segments.
    let kit_segs = byron_kit::list_kit_segments(&db, kit_id).unwrap();
    assert!(kit_segs.len() >= 2);
    for (idx, ks) in kit_segs.iter().take(2).enumerate() {
        let seg = SegmentRepository::new(&db)
            .get_segment(&ks.segment_id)
            .unwrap()
            .unwrap();
        call(
            &db,
            "segment_update",
            json!({
                "id": seg.id,
                "target": format!("翻訳済みテキスト #{idx}"),
                "expected_revision": seg.revision,
                "operation_id": Uuid::new_v4(),
            }),
        )
        .unwrap();
    }

    // Guard: refuse delivering into `.byron` or inside the kit folder.
    assert!(call(
        &db,
        "kit_deliver_byron",
        json!({ "kit_id": kit_id, "output_dir": kit_dir.join("out") }),
    )
    .is_err());
    assert!(call(
        &db,
        "kit_deliver_byron",
        json!({ "kit_id": kit_id, "output_dir": dir.path().join("author.byron").join("prose") }),
    )
    .is_err());

    // Dry run writes nothing.
    let out_dir = dir.path().join("delivered-manuscript");
    let dry = call(
        &db,
        "kit_deliver_byron",
        json!({ "kit_id": kit_id, "output_dir": out_dir, "dry_run": true }),
    )
    .unwrap();
    assert_eq!(dry["changed"], json!(false));
    assert_eq!(dry["translated_segments"], json!(2));
    assert!(!out_dir.exists());

    // Real delivery writes fresh Byron-shaped scene files + manifest.
    let delivered = call(
        &db,
        "kit_deliver_byron",
        json!({ "kit_id": kit_id, "output_dir": out_dir }),
    )
    .unwrap();
    assert_eq!(delivered["changed"], json!(true));
    assert_eq!(delivered["translated_segments"], json!(2));
    assert!(out_dir.join("delivery-manifest.json").is_file());

    let first_rel = delivered["scenes"][0]["rel_path"].as_str().unwrap();
    let scene_text = std::fs::read_to_string(out_dir.join(first_rel)).unwrap();
    assert!(scene_text.contains("翻訳済みテキスト #0"));
    assert!(scene_text.contains("\"target_lang\":\"ja\""));

    // Repeat delivery is idempotent (`changed: false`).
    let again = call(
        &db,
        "kit_deliver_byron",
        json!({ "kit_id": kit_id, "output_dir": out_dir }),
    )
    .unwrap();
    assert_eq!(again["changed"], json!(false));

    // Source kit folder is byte-identical.
    let hash_after = byron_kit::tree_sha256(&kit_dir).unwrap();
    assert_eq!(hash_before, hash_after);
}

#[test]
fn agency_packages_roundtrip_sdlppx_mqxlz_wsxz_zip_and_refuse_zip_slip() {
    let dir = tempfile::tempdir().unwrap();

    let xliff_sample = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="dialogue.txt">
    <body>
      <trans-unit id="u1">
        <source>Open the iron gate.</source>
        <target></target>
      </trans-unit>
      <trans-unit id="u2">
        <source>Hold your position!</source>
        <target></target>
      </trans-unit>
    </body>
  </file>
</xliff>
"#;

    let sdlxliff_sample = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0">
  <file source-language="en" target-language="fr" datatype="plaintext" original="dialogue.txt">
    <body>
      <trans-unit id="u1">
        <source>Open the iron gate.</source>
        <target></target>
      </trans-unit>
      <trans-unit id="u2">
        <source>Hold your position!</source>
        <target></target>
      </trans-unit>
    </body>
  </file>
</xliff>
"#;

    struct PkgCase<'a> {
        filename: &'a str,
        expected_kind: &'a str,
        bilingual_entry: &'a str,
        bilingual_bytes: &'a [u8],
        meta_entry: &'a str,
        meta_bytes: &'a [u8],
    }

    let cases = [
        PkgCase {
            filename: "studio.sdlppx",
            expected_kind: "sdlppx",
            bilingual_entry: "fr-FR/dialogue.txt.sdlxliff",
            bilingual_bytes: sdlxliff_sample.as_bytes(),
            meta_entry: "project.sdlproj",
            meta_bytes: b"<Project Guid=\"11111111-2222-3333-4444-555555555555\"><Settings Exact=\"true\"/></Project>",
        },
        PkgCase {
            filename: "memoq.mqxlz",
            expected_kind: "mqxlz",
            bilingual_entry: "document.mqxliff",
            bilingual_bytes: xliff_sample.as_bytes(),
            meta_entry: "skeleton.xml",
            meta_bytes: b"<mq:skeleton xmlns:mq=\"urn:memoq:skeleton\" version=\"9.8\">RAW-BYTES-0123456789</mq:skeleton>",
        },
        PkgCase {
            filename: "worldserver.wsxz",
            expected_kind: "wsxz",
            bilingual_entry: "tasks/01/dialogue.xlf",
            bilingual_bytes: xliff_sample.as_bytes(),
            meta_entry: "desc.xml",
            meta_bytes: b"<task-desc id=\"ws-42\" preserve=\"byte-exact\"/>",
        },
        PkgCase {
            filename: "bundle.zip",
            expected_kind: "zip",
            bilingual_entry: "loc/chapter1.xliff",
            bilingual_bytes: xliff_sample.as_bytes(),
            meta_entry: "manifest.json",
            meta_bytes: b"{\"bundle\":\"v1\",\"checksum\":\"deadbeef\"}\n",
        },
    ];

    for PkgCase {
        filename,
        expected_kind,
        bilingual_entry,
        bilingual_bytes,
        meta_entry,
        meta_bytes,
    } in cases
    {
        let (db, project) = new_project(dir.path(), expected_kind, "en", "fr");
        let pkg_path = dir.path().join(filename);
        build_zip(
            &pkg_path,
            &[
                (bilingual_entry, bilingual_bytes),
                (meta_entry, meta_bytes),
            ],
        );

        // Dry run writes nothing to DB.
        let dry = call(
            &db,
            "package_import",
            json!({ "project_id": project.id, "package_path": pkg_path, "dry_run": true }),
        )
        .unwrap();
        assert_eq!(dry["kind"], json!(expected_kind));
        assert_eq!(dry["changed"], json!(false));
        assert!(ProjectRepository::new(&db)
            .list_files(&project.id)
            .unwrap()
            .is_empty());

        // Real import.
        let imp = call(
            &db,
            "package_import",
            json!({ "project_id": project.id, "package_path": pkg_path }),
        )
        .unwrap();
        assert_eq!(imp["kind"], json!(expected_kind));
        assert_eq!(imp["changed"], json!(true));
        assert_eq!(imp["total_segments"], json!(2));
        let pkg_id = imp["package_id"].as_str().unwrap().to_string();

        // Repeat import is idempotent (`changed: false`).
        let imp_again = call(
            &db,
            "package_import",
            json!({ "project_id": project.id, "package_path": pkg_path }),
        )
        .unwrap();
        assert_eq!(imp_again["changed"], json!(false));
        assert_eq!(imp_again["package_id"], json!(pkg_id));

        // Translate both segments.
        let file_id: Uuid = imp["bilingual_members"][0]["file_id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        let segs = SegmentRepository::new(&db)
        .list_segments_by_file(&file_id)
        .unwrap();
        assert_eq!(segs.len(), 2);
        for (i, seg) in segs.iter().enumerate() {
            let tx = if i == 0 {
                "Ouvrez la porte de fer."
            } else {
                "Tenez votre position !"
            };
            call(
                &db,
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

        // Guard: refuse exporting return package into a `.byron` directory.
        let byron_dest = dir.path().join("forbidden.byron").join("return.zip");
        assert!(call(
            &db,
            "package_export",
            json!({ "project_id": project.id, "package_id": pkg_id, "output_path": byron_dest }),
        )
        .is_err());

        // Dry run export writes nothing.
        let ret_path = dir.path().join(format!("return-{filename}"));
        let dry_exp = call(
            &db,
            "package_export",
            json!({
                "project_id": project.id,
                "package_id": pkg_id,
                "output_path": ret_path,
                "dry_run": true,
            }),
        )
        .unwrap();
        assert_eq!(dry_exp["changed"], json!(false));
        assert!(!ret_path.exists());

        // Real return package export.
        let exp = call(
            &db,
            "package_export",
            json!({
                "project_id": project.id,
                "package_id": pkg_id,
                "output_path": ret_path,
            }),
        )
        .unwrap();
        assert_eq!(exp["changed"], json!(true));
        assert_eq!(exp["updated_members"], json!(1));
        assert_eq!(exp["preserved_members"], json!(1));
        assert!(ret_path.is_file());

        // Inspect returned archive: bilingual member translated, metadata member byte-for-byte identical!
        let entries = read_zip_entries(&ret_path);
        assert_eq!(
            entries.get(meta_entry).map(Vec::as_slice),
            Some(meta_bytes),
            "non-bilingual member {meta_entry} in {filename} must be byte-identical"
        );
        let updated_xml = String::from_utf8(entries[bilingual_entry].clone()).unwrap();
        assert!(
            updated_xml.contains("Ouvrez la porte de fer."),
            "missing first translation in {filename}: {updated_xml}"
        );
        assert!(
            updated_xml.contains("Tenez votre position !"),
            "missing second translation in {filename}: {updated_xml}"
        );

        // Repeat export reports `changed: false`.
        let exp_again = call(
            &db,
            "package_export",
            json!({
                "project_id": project.id,
                "package_id": pkg_id,
                "output_path": ret_path,
            }),
        )
        .unwrap();
        assert_eq!(exp_again["changed"], json!(false));
    }

    // Hostile zip-slip package must be refused.
    let (db_bad, project_bad) = new_project(dir.path(), "zipslip", "en", "fr");
    let hostile = dir.path().join("hostile.zip");
    build_zip(&hostile, &[("../escape.xliff", xliff_sample.as_bytes())]);
    let err = call(
        &db_bad,
        "package_import",
        json!({ "project_id": project_bad.id, "package_path": hostile }),
    )
    .unwrap_err();
    assert!(
        err.error.contains("unsafe") || err.error.contains("hostile") || err.error.contains("invalid"),
        "unexpected error: {}",
        err.error
    );

    // Regression: corrupt second member fails both dry_run and real import atomically
    // without leaving partial project files committed.
    let (db_corrupt, project_corrupt) = new_project(dir.path(), "corrupt-pkg", "en", "fr");
    let corrupt_pkg = dir.path().join("partial-corrupt.zip");
    build_zip(
        &corrupt_pkg,
        &[
            ("a.xlf", xliff_sample.as_bytes()),
            ("b.xlf", b"<xliff><broken-xml"),
        ],
    );
    assert!(call(
        &db_corrupt,
        "package_import",
        json!({ "project_id": project_corrupt.id, "package_path": corrupt_pkg, "dry_run": true }),
    )
    .is_err());
    assert!(call(
        &db_corrupt,
        "package_import",
        json!({ "project_id": project_corrupt.id, "package_path": corrupt_pkg }),
    )
    .is_err());
    assert!(
        ProjectRepository::new(&db_corrupt)
            .list_files(&project_corrupt.id)
            .unwrap()
            .is_empty(),
        "failed package import must not leave partial files committed"
    );

    // Regression: same-stem `chapter.mqxliff` and `chapter.xlf` do not collide.
    let (db_stem, project_stem) = new_project(dir.path(), "same-stem", "en", "fr");
    let stem_pkg = dir.path().join("same-stem.zip");
    build_zip(
        &stem_pkg,
        &[
            ("chapter.mqxliff", xliff_sample.as_bytes()),
            ("chapter.xlf", xliff_sample.as_bytes()),
        ],
    );
    let stem_imp = call(
        &db_stem,
        "package_import",
        json!({ "project_id": project_stem.id, "package_path": stem_pkg }),
    )
    .unwrap();
    assert_eq!(stem_imp["bilingual_members"].as_array().unwrap().len(), 2);
    assert_eq!(
        ProjectRepository::new(&db_stem)
            .list_files(&project_stem.id)
            .unwrap()
            .len(),
        2
    );

    // Regression: overwrite protection on existing non-HouseCat notes in Obsidian export.
    let user_vault = dir.path().join("existing-user-vault");
    std::fs::create_dir_all(&user_vault).unwrap();
    std::fs::write(user_vault.join("README.md"), "# Hand-written vault index\n").unwrap();
    assert!(call(
        &db_stem,
        "obsidian_export",
        json!({ "project_id": project_stem.id, "output_dir": user_vault, "dry_run": true }),
    )
    .is_err());
    assert!(call(
        &db_stem,
        "obsidian_export",
        json!({ "project_id": project_stem.id, "output_dir": user_vault, "overwrite": true }),
    )
    .is_ok());
}
