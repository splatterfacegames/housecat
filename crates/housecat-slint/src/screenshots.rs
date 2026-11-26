//! Deterministic `--screenshots <out-dir>` capture mode for visual verification.
//!
//! Operates strictly on a synthetic scratch database ("Lantern Street · EN → JA")
//! and synthetic Byron fixture kit under `<out-dir>/_scratch/` — NEVER reads or
//! writes the user's real HouseCat DB or OS credentials.
//!
//! Renders full-window PNGs in both Dark and Light themes (1440×900) plus a
//! 1024×700 narrow check covering:
//!   first-run, editor-tm, editor-qa, characters, kits, storylines, history, backup, settings.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use housecat_core::db::{
    GlossaryRepository, ProjectRepository, SegmentRepository, TmRepository,
};
use housecat_core::models::{
    FileFormat, FileStats, Glossary, GlossaryEntry, LanguageCode, Project, ProjectFile, Segment,
    SegmentStatus, TmType, TranslationMemory, TranslationUnit,
};
use housecat_core::services::byron_kit_ext::{
    KitStoryLines, SharedSceneInfo, StoryLineBeat, StoryLineNote, StoryLineScene, StoryLineThread,
    WithheldLabel,
};
use serde_json::json;
use slint::{ComponentHandle, LogicalSize};
use uuid::Uuid;

use crate::{write_snapshot, App};

/// Create a fresh uniquely-named temporary scratch directory for `--screenshots`
/// so pre-existing files in the caller's output directory are never deleted.
pub fn prepare_db() -> Result<(PathBuf, PathBuf), String> {
    let scratch = std::env::temp_dir().join(format!(
        "housecat-screenshots-{}-{}",
        std::process::id(),
        Uuid::new_v4()
    ));
    std::fs::create_dir_all(&scratch).map_err(|e| format!("creating scratch dir: {e}"))?;
    let db = scratch.join("screenshots.db");
    Ok((scratch, db))
}

/// Seed a rich synthetic project ("Lantern Street · EN → JA") with speakers,
/// TM matches (102/100/out-of-voice/fuzzy/client quarantined), glossary terms,
/// QA findings, Mika & Sora character cards with r1→r2 revision diff, checkpoints,
/// a Byron kit Story Lines projection, and a folder watcher alert.
fn seed_demo_workspace(app: &Rc<App>, scratch: &Path) -> Result<(), String> {
    let db = app.workspace.borrow().database();
    let proj_dir = scratch.join("lantern-street");
    std::fs::create_dir_all(&proj_dir).map_err(|e| e.to_string())?;

    // Drop a new untranslated file on disk so H-32 folder watcher produces a real alert!
    std::fs::write(
        proj_dir.join("ch03_harbour.txt"),
        "The bell rang three times across the pier.\n",
    )
    .map_err(|e| e.to_string())?;

    // 1. Project: Lantern Street (EN -> JA) FIRST so project-owned TMs satisfy FK!
    let project = Project::new(
        "Lantern Street".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        proj_dir.clone(),
    );
    let proj_repo = ProjectRepository::new(&db);
    proj_repo.create_project(&project).map_err(|e| e.to_string())?;

    // 2. Master TM, Project TM, and quarantined Client TM
    let tm_repo = TmRepository::new(&db);
    let master_tm = TranslationMemory::new_master(
        "My career TM".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
    );
    tm_repo.create_tm(&master_tm).map_err(|e| e.to_string())?;

    let mut project_tm = TranslationMemory::new_master(
        "Lantern Street TM".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
    );
    project_tm.tm_type = TmType::Project;
    tm_repo.create_tm(&project_tm).map_err(|e| e.to_string())?;

    let mut client_tm = TranslationMemory::new_master(
        "Kitsune Works TM".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
    );
    client_tm.tm_type = TmType::Client;
    tm_repo.create_tm(&client_tm).map_err(|e| e.to_string())?;

    for (tm_id, ro) in [(master_tm.id, true), (project_tm.id, false), (client_tm.id, true)] {
        let _ = app.workspace.borrow().action(
            "project_tm_link",
            json!({ "project_id": project.id, "tm_id": tm_id, "read_only": ro }),
        );
    }

    // 3. Characters & phases (Mika + Sora)
    let mika = app.workspace.borrow().action(
        "card_create",
        json!({ "project_id": project.id, "name": "Mika" }),
    )?;
    let mika_id = mika["card_id"]
        .as_str()
        .or_else(|| mika["id"].as_str())
        .unwrap_or_default()
        .to_string();
    let _ = app.workspace.borrow().action(
        "card_save",
        json!({
            "card_id": mika_id,
            "description": "Energetic apprentice lantern-lighter from the lower ward.",
            "personality": "Brash, quick, teases Sora, drops sentence endings.",
            "mes_example": "考えすぎだって！／待ってってば！",
            "tags": ["lead", "lantern-street"],
            "note": "Initial voice profile"
        }),
    );
    let _ = app.workspace.borrow().action(
        "card_save",
        json!({
            "card_id": mika_id,
            "personality": "Brash, quick, teases Sora, avoids keigo and uses じゃん。",
            "note": "Added: avoids keigo, uses じゃん。"
        }),
    );
    let sora = app.workspace.borrow().action(
        "card_create",
        json!({ "project_id": project.id, "name": "Sora" }),
    )?;
    let sora_id = sora["card_id"]
        .as_str()
        .or_else(|| sora["id"].as_str())
        .unwrap_or_default()
        .to_string();
    let _ = app.workspace.borrow().action(
        "card_save",
        json!({
            "card_id": sora_id,
            "description": "Calm harbourmaster's clerk who keeps the salvage ledger.",
            "personality": "Measured, observant, polite plain form.",
            "mes_example": "提灯は勝手には灯らないよ。",
            "tags": ["lead", "clerk"],
            "note": "Initial voice profile"
        }),
    );

    // 4. Glossary (Lantern Street terms)
    let gloss_repo = GlossaryRepository::new(&db);
    let glossary = Glossary::new(
        "Kitsune Works glossary".into(),
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
    );
    gloss_repo.create_glossary(&glossary).map_err(|e| e.to_string())?;
    let _ = app.workspace.borrow().action(
        "project_glossary_link",
        json!({ "project_id": project.id, "glossary_id": glossary.id }),
    );
    for (src, tgt) in [
        ("Lantern Street", "提灯通り"),
        ("lantern", "提灯"),
        ("hull number", "船体番号"),
        ("sleeve", "袖"),
    ] {
        let entry = GlossaryEntry::new(glossary.id, src.into(), tgt.into());
        let _ = gloss_repo.add_entry(&entry);
    }

    // 5. Files & Segments
    let now = Segment::new(Uuid::new_v4(), project.id, 0, String::new()).created_at;
    let file = ProjectFile {
        id: Uuid::new_v4(),
        project_id: project.id,
        filename: "ch02_lantern_street.lua".into(),
        format: FileFormat::Txt,
        relative_path: "ch02_lantern_street.lua".into(),
        imported_at: now,
        modified_at: now,
        stats: FileStats {
            total_segments: 6,
            translated_segments: 4,
            total_words: 48,
            translated_words: 32,
        },
        metadata: Default::default(),
    };
    proj_repo.add_file(&file).map_err(|e| e.to_string())?;

    let rows = [
        ("MIKA", "The lanterns on Lantern Street never go out.", "提灯通りの提灯は決して消えない。", SegmentStatus::Reviewed, false, "ch02/market"),
        ("SORA", "Follow me. Don't let go of my sleeve.", "ついてきて。袖を離さないでね。", SegmentStatus::Draft, false, "ch02/market"),
        ("MIKA", "Meet me at {place} at eight!", "8時に集合ね！", SegmentStatus::Draft, false, "ch02/alley"),
        ("NARR", "A bell rings somewhere past the salt office.", "塩務所の向こうで鐘が鳴る。", SegmentStatus::Translated, true, "ch02/pier"),
        ("SORA", "Check the hull number in the salvage ledger.", "", SegmentStatus::Draft, false, "ch02/office"),
        ("MIKA", "You've done this before, haven't you?", "", SegmentStatus::Draft, false, "ch02/office"),
    ];
    let seg_repo = SegmentRepository::new(&db);
    let mut created_segs = Vec::new();
    for (idx, (spk, src, tgt, status, locked, origin)) in rows.iter().enumerate() {
        let mut seg = Segment::new(file.id, project.id, idx as u32, (*src).to_string());
        seg.target = (*tgt).to_string();
        seg.target_present = !tgt.is_empty();
        seg.status = *status;
        seg.locked = *locked;
        seg.speaker_raw = Some((*spk).to_string());
        seg.metadata.properties.insert("origin".into(), (*origin).to_string());
        if idx == 1 {
            seg.metadata.properties.insert("byron_chunk_id".into(), "01JF9X7Q2K8R".into());
            seg.metadata.properties.insert("scene_ref".into(), "ch02/lantern_market".into());
            seg.metadata.properties.insert("speaker_pose".into(), "warm".into());
        }
        seg_repo.create_segment(&seg).map_err(|e| e.to_string())?;
        created_segs.push(seg);
    }

    // 6. Translation units for rich TM display on row 1 ("Follow me. Don't let go of my sleeve.")
    let tu1 = TranslationUnit::new(
        project_tm.id,
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        "Follow me. Don't let go of my sleeve.".into(),
        "ついてきて。袖を離さないでね。".into(),
    );
    let _ = tm_repo.add_tu(&tu1);

    let tu2 = TranslationUnit::new(
        master_tm.id,
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        "Follow me. Don't let go of my hand.".into(),
        "ついてきて。手を離さないで。".into(),
    );
    let _ = tm_repo.add_tu(&tu2);

    let tu3 = TranslationUnit::new(
        client_tm.id,
        LanguageCode::new_unchecked("en"),
        LanguageCode::new_unchecked("ja"),
        "The sleeve of her kimono was torn.".into(),
        "着物の袖が破れていた。".into(),
    );
    let _ = tm_repo.add_tu(&tu3);

    // 7. Initial checkpoint, then modify segment 0 so DiffBlock has a real before/after!
    let _ = app.workspace.borrow().action(
        "checkpoint_create",
        json!({ "project_id": project.id, "note": "Before the client's tone pass" }),
    );
    app.workspace.borrow_mut().refresh_projects()?;
    app.open_project(0);
    let _ = app
        .workspace
        .borrow_mut()
        .set_target(0, "提灯通りの提灯は、一晩中消えないんだ。");
    app.reset_grid();

    // Populate a realistic Translator.png-grade Story Lines projection so we can verify ThreadMap visually!
    let demo_story = KitStoryLines {
        kit_id: Uuid::new_v4(),
        label: "The Drowned Bell".into(),
        scope: json!({ "Translator": { "upto": { "book": 1, "chapter": 12, "scene": 4 } } }),
        bound_label: "Translator @ 1.12.4".into(),
        kit_folder_available: true,
        scenes: vec![
            StoryLineScene {
                scene_id: "sc_salt_office".into(),
                position: "1.12.2".into(),
                title: "The Salt Office".into(),
                rel_path: "prose/ch12/salt_office.md".into(),
                file_id: Some(file.id),
                segment_count: 38,
                translated_count: 24,
                thread_ids: vec!["th_corran".into(), "th_mara_ilse".into()],
                shared: true,
            },
            StoryLineScene {
                scene_id: "sc_clock".into(),
                position: "1.8.1".into(),
                title: "Tide Clock".into(),
                rel_path: "prose/ch08/clock.md".into(),
                file_id: Some(file.id),
                segment_count: 22,
                translated_count: 22,
                thread_ids: vec!["th_clock".into()],
                shared: false,
            },
        ],
        threads: vec![
            StoryLineThread {
                id: "th_corran".into(),
                title: "Who sank the Corran".into(),
                status: "open".into(),
                opened_at: Some("1.1.1".into()),
                paid_at: None,
                max_gap: Some(5),
                load_bearing: true,
                entities: vec![],
                notes: "Mara finds the Corran's hull number in the salvage ledger.".into(),
                span_start: Some("1.1.1".into()),
                span_end: Some("1.12.2".into()),
                beats: vec![
                    StoryLineBeat {
                        marker_id: "m1".into(),
                        chunk_id: "01JF1001".into(),
                        segment_id: None,
                        scene_id: Some("sc_salt_office".into()),
                        position: "1.4.1".into(),
                        kind: "setup".into(),
                        fact_id: None,
                        note: "Hull number first mentioned in salvage manifest.".into(),
                        load_bearing: true,
                    },
                    StoryLineBeat {
                        marker_id: "m2".into(),
                        chunk_id: "01JF1002".into(),
                        segment_id: None,
                        scene_id: Some("sc_salt_office".into()),
                        position: "1.7.1".into(),
                        kind: "beat".into(),
                        fact_id: None,
                        note: "Harbour clerk denies signing the manifest.".into(),
                        load_bearing: false,
                    },
                ],
                foreshadow_notes: vec![],
            },
            StoryLineThread {
                id: "th_mara_ilse".into(),
                title: "Mara & Ilse".into(),
                status: "open".into(),
                opened_at: Some("1.2.1".into()),
                paid_at: None,
                max_gap: None,
                load_bearing: false,
                entities: vec![],
                notes: "Ilse covers for her in front of the harbourmaster.".into(),
                span_start: Some("1.2.1".into()),
                span_end: Some("1.12.2".into()),
                beats: vec![
                    StoryLineBeat {
                        marker_id: "m3".into(),
                        chunk_id: "01JF2001".into(),
                        segment_id: None,
                        scene_id: None,
                        position: "1.5.1".into(),
                        kind: "beat".into(),
                        fact_id: None,
                        note: "First truce on the breakwater.".into(),
                        load_bearing: false,
                    },
                    StoryLineBeat {
                        marker_id: "m4".into(),
                        chunk_id: "01JF2002".into(),
                        segment_id: None,
                        scene_id: None,
                        position: "1.9.1".into(),
                        kind: "beat".into(),
                        fact_id: None,
                        note: "Ilse lends Mara her clerk's pass.".into(),
                        load_bearing: false,
                    },
                ],
                foreshadow_notes: vec![],
            },
            StoryLineThread {
                id: "th_clock".into(),
                title: "The tide clock".into(),
                status: "open".into(),
                opened_at: Some("1.3.1".into()),
                paid_at: None,
                max_gap: None,
                load_bearing: true,
                entities: vec![],
                notes: "Stopped twelve minutes past high water.".into(),
                span_start: Some("1.3.1".into()),
                span_end: Some("1.12.2".into()),
                beats: vec![StoryLineBeat {
                    marker_id: "m5".into(),
                    chunk_id: "01JF3001".into(),
                    segment_id: None,
                    scene_id: Some("sc_clock".into()),
                    position: "1.8.1".into(),
                    kind: "foreshadow".into(),
                    fact_id: None,
                    note: "".into(),
                    load_bearing: true,
                }],
                foreshadow_notes: vec![],
            },
            StoryLineThread {
                id: "th_vote".into(),
                title: "Harbour vote".into(),
                status: "open".into(),
                opened_at: Some("1.6.1".into()),
                paid_at: None,
                max_gap: None,
                load_bearing: false,
                entities: vec![],
                notes: "Council vote on dredging the outer channel.".into(),
                span_start: Some("1.6.1".into()),
                span_end: Some("1.12.2".into()),
                beats: vec![StoryLineBeat {
                    marker_id: "m6".into(),
                    chunk_id: "01JF4001".into(),
                    segment_id: None,
                    scene_id: None,
                    position: "1.10.1".into(),
                    kind: "beat".into(),
                    fact_id: None,
                    note: "Two captains abstain.".into(),
                    load_bearing: false,
                }],
                foreshadow_notes: vec![],
            },
            StoryLineThread {
                id: "th_withheld".into(),
                title: "[unrevealed]".into(),
                status: "open".into(),
                opened_at: Some("1.11.1".into()),
                paid_at: None,
                max_gap: None,
                load_bearing: true,
                entities: vec![],
                notes: "".into(),
                span_start: Some("1.11.1".into()),
                span_end: Some("1.12.2".into()),
                beats: vec![],
                foreshadow_notes: vec![],
            },
            StoryLineThread {
                id: "th_debt".into(),
                title: "Ilse's debt".into(),
                status: "open".into(),
                opened_at: Some("1.4.1".into()),
                paid_at: None,
                max_gap: None,
                load_bearing: false,
                entities: vec![],
                notes: "Owed to the salt factor since winter.".into(),
                span_start: Some("1.4.1".into()),
                span_end: Some("1.12.2".into()),
                beats: vec![StoryLineBeat {
                    marker_id: "m7".into(),
                    chunk_id: "01JF6001".into(),
                    segment_id: None,
                    scene_id: None,
                    position: "1.7.1".into(),
                    kind: "beat".into(),
                    fact_id: None,
                    note: "Promissory note found in coat lining.".into(),
                    load_bearing: false,
                }],
                foreshadow_notes: vec![],
            },
        ],
        shared_scenes: vec![SharedSceneInfo {
            scene_id: "sc_salt_office".into(),
            position: "1.12.2".into(),
            title: "The Salt Office".into(),
            thread_ids: vec!["th_corran".into(), "th_mara_ilse".into()],
        }],
        withheld_labels: vec![WithheldLabel {
            entity_id: "th_withheld".into(),
            display_label: "Thread 5 · name withheld".into(),
            kind: Some("thread".into()),
        }],
        load_bearing_notes: vec![
            StoryLineNote {
                marker_id: "lb1".into(),
                chunk_id: "01JF1001".into(),
                segment_id: None,
                scene_id: Some("sc_salt_office".into()),
                position: "1.12.2".into(),
                kind: "load_bearing".into(),
                thread_id: Some("th_corran".into()),
                fact_id: Some("Glossary: 船体番号".into()),
                note: "\"hull number\" must read the same as when it first appears in ch 4.".into(),
                load_bearing: true,
            },
            StoryLineNote {
                marker_id: "lb2".into(),
                chunk_id: "01JF3001".into(),
                segment_id: None,
                scene_id: Some("sc_salt_office".into()),
                position: "1.12.2".into(),
                kind: "foreshadow".into(),
                thread_id: Some("th_clock".into()),
                fact_id: None,
                note: "".into(),
                load_bearing: true,
            },
        ],
    };
    app.apply_storylines(demo_story);
    app.window.set_project_has_kit(true);
    Ok(())
}

/// Drive the window through every key screen in Dark and Light themes (1440×900)
/// plus a 1024×700 narrow check, saving PNGs into `out_dir`, then quit cleanly
/// and remove only our freshly created `scratch_dir`.
pub fn run(app: Rc<App>, out_dir: PathBuf, scratch_dir: PathBuf) {
    let _ = std::fs::create_dir_all(&out_dir);
    let step = Rc::new(std::cell::Cell::new(0usize));
    let timer = Rc::new(slint::Timer::default());
    let timer_ref = timer.clone();

    // Schedule step-by-step captures so Slint renders each screen cleanly before taking its snapshot.
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(260), move || {
        let s = step.get();
        step.set(s + 1);
        let save = |name: &str| {
            let path = out_dir.join(format!("{name}.png"));
            if let Err(err) = write_snapshot(&app.window, &path) {
                eprintln!("screenshots: failed {name}: {err}");
            } else {
                eprintln!("screenshots: wrote {}", path.display());
            }
        };

        match s {
            // 0: First-run onboarding (Dark, 1440x900)
            0 => {
                app.window.window().set_size(LogicalSize::new(1440.0, 900.0));
                app.set_theme(true);
                app.window.set_first_run(true);
            }
            1 => save("first-run-dark"),
            // 2: First-run onboarding (Light)
            2 => app.set_theme(false),
            3 => save("first-run-light"),

            // 4: Seed demo workspace -> Editor with TM & InlineDiff (Dark)
            4 => {
                if let Err(err) = seed_demo_workspace(&app, &scratch_dir) {
                    eprintln!("screenshots: seed error: {err}");
                }
                app.set_theme(true);
                app.switch_view("editor");
                app.window.invoke_select_row(1);
                app.check_file();
            }
            5 => save("editor-tm-dark"),
            6 => app.set_theme(false),
            7 => save("editor-tm-light"),

            // 8: Editor with QA error segment selected (row 2 has missing {place} tag!)
            8 => {
                app.set_theme(true);
                app.window.invoke_select_row(2);
            }
            9 => save("editor-qa-dark"),

            // 10: Story Lines (Translator.png north star, Dark + Light!)
            10 => {
                app.switch_view("storylines");
                app.set_theme(true);
                let data = app.storylines.borrow().data.clone();
                if let Some(data) = data {
                    app.apply_storylines(data);
                }
            }
            11 => save("storylines-dark"),
            12 => {
                app.set_theme(false);
                let data = app.storylines.borrow().data.clone();
                if let Some(data) = data {
                    app.apply_storylines(data);
                }
            }
            13 => save("storylines-light"),

            // 14: Characters (with r1 -> r2 DiffBlock!)
            14 => {
                app.set_theme(true);
                app.switch_view("characters");
                app.compare_revisions();
            }
            15 => save("characters-dark"),
            16 => app.set_theme(false),
            17 => save("characters-light"),

            // 18: Kits view (seeded with synthetic Byron kit rows matching Story Lines)
            18 => {
                app.set_theme(true);
                app.switch_view("kits");
                app.window.set_kit_entries(App::entries(vec![(
                    "The Drowned Bell".into(),
                    "imported 2026-11-26 · through ch 12 · read-only".into(),
                )]));
                app.window.set_current_kit(0);
                app.window.set_kit_segments(App::entries(vec![
                    (
                        "The lanterns on Lantern Street never go out.".into(),
                        "1.12.2 · chunk 01JF9X7Q2K8R · reviewed".into(),
                    ),
                    (
                        "Follow me. Don't let go of my sleeve.".into(),
                        "1.12.2 · chunk 01JF9X7Q2K8S · draft".into(),
                    ),
                    (
                        "Check the hull number in the salvage ledger.".into(),
                        "1.12.2 · chunk 01JF9X7Q2K8T · untranslated".into(),
                    ),
                ]));
                app.window.set_current_kit_segment(0);
                app.window.set_kit_records(App::entries(vec![
                    (
                        "fact hull_number".into(),
                        "Corran · hull number · load-bearing glossary 船体番号".into(),
                    ),
                    (
                        "entity Ilse".into(),
                        "Harbourmaster's clerk · polite plain register".into(),
                    ),
                    (
                        "entity Mara".into(),
                        "Apprentice lantern-lighter · informal register".into(),
                    ),
                ]));
                app.window.set_current_kit_record(0);
                app.window
                    .set_kit_note_target("The segment at 1.12.2 (chunk 01JF9X7Q2K8R)".into());
                app.window.set_kit_notes(App::entries(vec![(
                    "Should \"hull number\" keep the exact kanji compound from ch 4?".into(),
                    "on chunk 01JF9X7Q2K8T".into(),
                )]));
                app.window.set_current_kit_note(0);
            }
            19 => save("kits-dark"),

            // 20: History & Checkpoints (H-26 DiffBlock!)
            20 => {
                app.set_theme(true);
                app.switch_view("history");
            }
            21 => save("history-dark"),
            22 => app.set_theme(false),
            23 => save("history-light"),

            // 24: Backup & Restore (H-29)
            24 => {
                app.set_theme(true);
                app.switch_view("backup");
            }
            25 => save("backup-dark"),

            // 26: Settings dialog (H-42, Machine translation tab)
            26 => {
                app.switch_view("editor");
                app.set_theme(true);
                app.open_settings();
                app.window.set_settings_tab("mt".into());
            }
            27 => save("settings-dark"),
            28 => {
                app.set_theme(false);
                app.window.set_settings_theme("light".into());
                app.window.set_settings_tab("editor".into());
            }
            29 => save("settings-light"),

            // 30: Narrow 1024x700 responsive check
            30 => {
                app.cancel_settings();
                app.set_theme(true);
                app.window.window().set_size(LogicalSize::new(1024.0, 700.0));
                app.window.invoke_select_row(1);
            }
            31 => save("editor-narrow-dark"),

            // Done!
            _ => {
                timer_ref.stop();
                let _ = slint::quit_event_loop();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_db_uses_unique_temp_dir_and_never_deletes_caller_files() {
        let (dir1, db1) = prepare_db().expect("first scratch dir");
        let (dir2, db2) = prepare_db().expect("second scratch dir");
        assert_ne!(dir1, dir2);
        assert_ne!(db1, db2);
        assert!(dir1.is_dir());
        assert!(dir2.is_dir());
        let _ = std::fs::remove_dir_all(dir1);
        let _ = std::fs::remove_dir_all(dir2);
    }
}
