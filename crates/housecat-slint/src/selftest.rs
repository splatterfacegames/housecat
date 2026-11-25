//! `--selftest <dir> [journey ids]`: the real window, driven through
//! HouseCat's user journeys against scratch data.
//!
//! The shape is Byron's (`byron-studio --selftest`), so one way of reading a
//! report serves both apps. Each step belongs to one journey from the journey
//! list (`H-08` "Translate a line and confirm it", `H-31` "How much is left",
//! ...). A journey passes when every one of its steps passes. Steps run on a
//! timer so the window renders between them; each writes a line to
//! `<dir>/report.txt` and a screenshot beside it, then the journeys are
//! listed, and the process exits 0 only if every journey that ran passed.
//!
//! Keys are injected into this process's own window
//! (`Window::dispatch_event`), so a run needs no input lock and types into
//! nothing else. That is also its limit: it does not go through the operating
//! system, so it says nothing about the real IME or a screen reader. Those are
//! checked on Windows by `checks/ime-check.sh` and `checks/nvda-check.sh`.
//!
//! Everything a run reads or writes is under `<dir>`, which must be empty and
//! must not be inside the real application's data folders: the database, the
//! project folder and the report. Where the window cannot do something yet
//! (create a project, import a file), the step says "seeded" and does it
//! through the same core service the window will call.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use housecat_core::db::{Database, ProjectRepository, SegmentRepository};
use housecat_core::models::{
    ActorId, EditSegmentRequest, FieldChange, LanguageCode, OperationId, Project, RevisionToken,
    Segment, SegmentPatch, SegmentStatus,
};
use housecat_core::services::file_io::{self, OutsidePlacement};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model, SharedString, Timer, TimerMode};

use crate::App;

/// A step that fails with this prefix is tried again on the next tick, up to
/// [`MAX_WAITS`] times, before it counts as failed. Such a step must only
/// read: a step that presses keys and then waits would press them again.
const WAIT: &str = "WAIT: ";
const MAX_WAITS: usize = 12;
const TICK: Duration = Duration::from_millis(450);

/// Four lines of a visual-novel scene, as a translator receives them.
const SCENE: &str = "「おはよう。」\nブリッジは静かだった。\nHalcyon号は夜明け前に出航する。\n彼女は答えなかった。\n";
const SCENE_LINES: usize = 4;

/// A game's string table: nested keys, a value that is not a string, and an
/// indentation a translator's tool has no business changing.
const STRINGS: &str = "{\n    \"menu\": {\n        \"start\": \"はじめる\",\n        \"quit\": \"やめる\"\n    },\n    \"build\": 3\n}\n";
/// UI strings with inline markup and placeholders, as in the H-09 storyboard.
const UI_STRINGS: &str = "{\n  \"hint\": \"Press <b>{key}</b> to light the lantern.\",\n  \"found\": \"You found {count} lanterns.\"\n}\n";

/// What the game must get back after one string is translated: the same
/// bytes with that one value replaced.
const STRINGS_DELIVERED: &str = "{\n    \"menu\": {\n        \"start\": \"Start\",\n        \"quit\": \"やめる\"\n    },\n    \"build\": 3\n}\n";

struct Step {
    journey: &'static str,
    name: &'static str,
    run: fn(&App, &Path) -> Result<String, String>,
}

const fn step(journey: &'static str, name: &'static str, run: fn(&App, &Path) -> Result<String, String>) -> Step {
    Step { journey, name, run }
}

/// The journeys this binary can run, with the name the journey list gives
/// each. A journey is listed only when the window can take it from start to
/// finish; the rest arrive with the slices that build their screens.
const JOURNEY_NAMES: &[(&str, &str)] = &[
    ("H-08", "Translate a line and confirm it"),
    ("H-31", "How much is left"),
    ("H-04", "Hand back files the engine still loads"),
    ("H-09", "Don't let me break tags and placeholders"),
    ("H-03", "Bring the game's text files in"),
    ("H-05", "Update the source without losing my work"),
    ("H-19", "Keep a card for each character"),
    ("H-11", "Show me what I translated before"),
    ("H-12", "Teach the TM when I confirm"),
    ("H-26", "Checkpoint and go back"),
    ("H-14", "Find that line and fix it everywhere"),
    ("H-13", "Pre-fill the file and fill repeats"),
    ("H-30", "Give me my work back after a crash"),
    ("H-01", "Show me how this works the first time"),
];

/// Every step, in the order it runs. Later journeys rely on the state earlier
/// ones leave behind, so a filtered run still executes the steps of earlier
/// journeys and reports only the ones asked for.
const STEPS: &[Step] = &[
    step("H-08", "the seeded project is listed and opens with its file", open_project),
    step("H-08", "arrow keys move through the grid and Enter starts editing", walk_grid),
    step("H-08", "typing reaches the target editor and is marked unsaved", type_translation),
    step("H-08", "the text is saved as a draft at revision 1", draft_is_saved),
    step("H-08", "Ctrl+Enter confirms and moves to the next untranslated line", confirm_line),
    step("H-08", "the confirmed line is reviewed at revision 2, by this shell", confirmed_in_database),
    step("H-08", "a line changed elsewhere is not overwritten", stale_edit_is_refused),
    step("H-08", "the other writer's text is kept and shown", stale_edit_kept_theirs),
    step("H-31", "the status bar counts match the database", counts_match_database),
    step("H-31", "the counts follow a status change", counts_follow_a_confirm),
    step("H-04", "the string table opens and one string is translated", translate_one_string),
    step("H-04", "Ctrl+K opens the command palette", open_palette),
    step("H-04", "typing finds the export command", find_export_command),
    step("H-04", "Enter opens the export form, asking only for where to write", open_export_form),
    step("H-04", "the path is typed and a preview writes nothing", preview_export),
    step("H-04", "Enter in the form writes the file", run_export),
    step("H-04", "the delivered file differs from the source only by the translation", delivered_bytes),
    step("H-04", "Escape closes the form", close_export_form),
    step("H-09", "the source's tags are counted and the target needs all three", tags_are_counted),
    step("H-09", "F9 inserts the source's tags in order", insert_tags_by_key),
    step("H-09", "the caret steps over a tag and typing cannot land inside one", caret_steps_over_a_tag),
    step("H-09", "Backspace removes a tag whole and Ctrl+Z puts it back", backspace_takes_a_tag_whole),
    step("H-09", "the confirmed line has every tag, and QA finds nothing", tagged_line_is_clean),
    step("H-09", "a line confirmed without its placeholder is counted short and flagged by QA", missing_placeholder_is_flagged),
    step("H-09", "inserting the placeholder clears the count and the finding", inserting_it_fixes_the_line),
    step("H-09", "the exported file has the markup whole", exported_markup_is_whole),
    step("H-03", "Ctrl+K opens the command palette", open_palette),
    step("H-03", "typing finds the import command", find_import_command),
    step("H-03", "Enter opens the import form, asking only for the file", open_import_form),
    step("H-03", "a gettext file comes in with every string", import_po),
    step("H-03", "a subtitle file comes in with every cue", import_srt),
    step("H-03", "an XLIFF file comes in with every unit", import_xliff),
    step("H-03", "a file that is not there is refused with what to do", import_missing_file),
    step("H-03", "Escape closes the form and the three files are listed", close_import_form),
    step("H-05", "two lines of the XLIFF file are translated and confirmed", translate_two_units),
    step("H-05", "the game's source file changes on disk", change_the_source),
    step("H-05", "Ctrl+K opens the command palette", open_palette),
    step("H-05", "typing finds the reimport command", find_reimport_command),
    step("H-05", "Enter reimports the open file", run_reimport),
    step("H-05", "untouched work is kept, a changed line is flagged, a removed line is set aside", reimport_kept_the_work),
    step("H-05", "Ctrl+K opens the command palette", open_palette),
    step("H-05", "typing finds the restore command", find_restore_command),
    step("H-05", "Enter restores what was set aside", run_restore),
    step("H-05", "the removed line is back with its translation and status", restored_line_is_whole),
    step("H-19", "Ctrl+Shift+C opens the Characters view on the project's cards", open_characters),
    step("H-19", "Ctrl+K opens the command palette over the view", open_palette_in_view),
    step("H-19", "typing finds the card import command", find_card_import_command),
    step("H-19", "Enter opens the import form, asking only for the file", open_card_import_form),
    step("H-19", "a SillyTavern V2 card comes in by its typed path, with what HouseCat does not use", import_json_card),
    step("H-19", "Escape closes the form and the card list has the keyboard", close_card_form),
    step("H-19", "exported before any edit, the card is the imported file byte for byte", export_untouched_card),
    step("H-19", "Enter opens the card and Tab reaches Personality, which is edited by keys", edit_personality),
    step("H-19", "Tab walks the other fields to the save note; Enter there saves", save_with_a_note),
    step("H-19", "the save is revision 2 with its note, in the list and in the database", revision_two_is_stored),
    step("H-19", "saving again with nothing changed makes no revision", saving_nothing_makes_no_revision),
    step("H-19", "Enter on a revision compares it with the one before: one field differs", compare_shows_the_edit),
    step("H-19", "the edited card exports as the imported file with only that value changed", export_edited_card),
    step("H-19", "Tab from the card list reaches Import card, and Enter opens the import form", open_import_from_the_button),
    step("H-19", "a PNG card comes in by its typed path, with its image as the avatar", import_png_card),
    step("H-19", "Escape closes the form and the view stays", close_card_form_from_the_button),
    step("H-19", "the keyboard is back on Import card: Shift+Tab twice is the card list", focus_returned_to_the_button),
    step("H-19", "exported before any edit, the PNG card is the imported file byte for byte", export_untouched_png),
    step("H-19", "an edited PNG card keeps every image chunk and carries the edit", export_edited_png),
    step("H-19", "Escape is refused while a card has unsaved edits, then returns to the translation", escape_returns_to_translation),
    step("H-11", "seeded: a master memory and a project memory, linked; a file the memory has seen", seed_memories),
    step("H-11", "a line seen in the same context is offered first, as a 102% context match from the master TM", context_match_comes_first),
    step("H-11", "a close line is offered as a fuzzy match, labelled with its score and origin", close_line_is_a_labelled_fuzzy_match),
    step("H-11", "Ctrl+1 puts the first match in the target and confirms nothing", ctrl_digit_inserts_a_match),
    step("H-12", "Ctrl+Enter confirms and teaches the project memory exactly one unit", confirm_teaches_one_unit),
    step("H-12", "a confirmed line comes back for its repeat, from the project memory", repeat_is_offered_from_the_project_memory),
    step("H-12", "the repeat is its own unit, and confirming a line again adds nothing", confirming_a_known_line_teaches_nothing_new),
    step("H-26", "a checkpoint is saved with a note from the Checkpoints list", save_a_checkpoint),
    step("H-26", "after a change, the checkpoint compares line by line with now", compare_a_checkpoint),
    step("H-26", "roll back puts the line back and saves where you were first; nothing is lost", roll_back_a_checkpoint),
    step("H-14", "Ctrl+F finds a word in source and translation across the project, and Enter goes to the line", find_across_the_project),
    step("H-14", "Replace all fixes every copy, with a preview first, as one batch", replace_everywhere),
    step("H-14", "the replace is one entry in History and one undo puts every line back", undo_the_replace),
    step("H-13", "fill repeats copies one line's translation to its repeats as one batch", fill_the_repeats),
    step("H-13", "pretranslate fills empty lines from the memory as drafts, as one batch", pretranslate_the_file),
    step("H-13", "undo puts every line back exactly, untranslated where it was untranslated", undo_restores_exactly),
    step("H-30", "what is typed is kept as it is typed, and offered back on the next open", typed_work_is_kept),
    step("H-30", "Enter restores the kept draft to its line; Delete discards one", restore_and_discard_drafts),
    step("H-01", "the welcome shows only when there is no project; it sets up a Master TM", first_run_master_tm),
    step("H-01", "the first project is created with the Master TM linked read-only, its own TM and a first checkpoint", first_run_project),
];

fn fill_form(app: &App, values: &[(&str, &str)]) -> Result<(), String> {
    let names: Vec<String> = app.window.get_action_form_fields().iter().map(|field| field.name.to_string()).collect();
    for (name, value) in values {
        let index = names.iter().position(|field| field == name).ok_or_else(|| format!("the form has no {name}: {names:?}"))?;
        app.window.invoke_action_form_edited(index as i32, (*value).into());
    }
    Ok(())
}

fn submit_form(app: &App, dry_run: bool) -> Result<String, String> {
    app.window.invoke_action_form_submitted(dry_run);
    let said = app.window.get_action_form_result().to_string();
    if app.window.get_action_form_failed() {
        return Err(said);
    }
    Ok(said)
}

fn close_form(app: &App) {
    app.window.set_action_form_open(false);
    app.window.invoke_action_form_closed();
}

fn job_titles(app: &App) -> Vec<String> {
    app.window.get_jobs_entries().iter().map(|entry| format!("{} | {}", entry.title, entry.detail)).collect()
}

fn line(app: &App, row: usize) -> Result<Segment, String> {
    stored(app)?.get(row).cloned().ok_or_else(|| format!("no line {row}"))
}

fn save_a_checkpoint(app: &App, _dir: &Path) -> Result<String, String> {
    open_named_file(app, "memory.txt")?;
    app.open_jobs(crate::jobs::Mode::Checkpoints);
    check(app.window.get_jobs_open() && app.window.get_jobs_title() == "Checkpoints", "Checkpoints did not open")?;
    app.window.invoke_jobs_primary();
    check(app.window.get_action_form_open(), "Save a checkpoint did not open its form")?;
    fill_form(app, &[("note", "Before the tone pass")])?;
    let said = submit_form(app, false)?;
    close_form(app);
    app.open_jobs(crate::jobs::Mode::Checkpoints);
    let titles = job_titles(app);
    check(titles.iter().any(|t| t.starts_with("Before the tone pass")), format!("the list is {titles:?}"))?;
    Ok(said.lines().last().unwrap_or_default().to_string())
}

fn compare_a_checkpoint(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.set_jobs_open(false);
    let before = line(app, 0)?;
    app.workspace.borrow_mut().set_target(0, "Changed after the checkpoint.").map_err(|e| e.to_string())?;
    app.open_jobs(crate::jobs::Mode::Checkpoints);
    let index = job_titles(app).iter().position(|t| t.starts_with("Before the tone pass")).ok_or("the checkpoint is gone")?;
    app.window.set_jobs_current(index as i32);
    app.window.invoke_jobs_chosen(index as i32);
    check(app.window.get_jobs_title() == "Compare with now", "Enter did not compare")?;
    let lines = job_titles(app);
    check(
        lines.len() == 1 && lines[0].contains("now: Changed after the checkpoint.") && lines[0].contains(&format!("then: {}", before.target)),
        format!("the comparison is {lines:?}"),
    )?;
    Ok(lines.join(" / "))
}

fn roll_back_a_checkpoint(app: &App, _dir: &Path) -> Result<String, String> {
    let primary = app.window.get_jobs_primary_label().to_string();
    check(primary.starts_with("Roll back"), format!("the button is {primary:?}"))?;
    app.window.invoke_jobs_primary();
    let note = app.window.get_jobs_note().to_string();
    check(!app.window.get_jobs_note_failed() && note.starts_with("Rolled back"), format!("roll back said {note:?}"))?;
    let back = line(app, 0)?;
    check(back.target != "Changed after the checkpoint.", "the line was not put back")?;
    // Where the project was is a checkpoint now: nothing is lost.
    app.open_jobs(crate::jobs::Mode::Checkpoints);
    let titles = job_titles(app);
    check(titles.iter().any(|t| t.starts_with("Before rollback")), format!("no 'Before rollback' checkpoint: {titles:?}"))?;
    // No git words on screen.
    let shown = titles.join(" ").to_lowercase() + &note.to_lowercase();
    for word in ["commit", "branch", "git", "revert", "head"] {
        check(!shown.contains(word), format!("the screen says {word:?}"))?;
    }
    app.window.set_jobs_open(false);
    Ok(note)
}

fn find_across_the_project(app: &App, _dir: &Path) -> Result<String, String> {
    for row in [1, 3] {
        app.workspace.borrow_mut().set_target(row, "The kettle sang.").map_err(|e| e.to_string())?;
    }
    app.model.notify.reset();
    chord(app, Key::Control, "f");
    check(app.window.get_jobs_open() && app.window.get_jobs_has_query(), format!("{WAIT}Ctrl+F did not open Find"))?;
    app.window.set_jobs_query("kettle".into());
    app.window.invoke_jobs_query_edited("kettle".into());
    let hits = job_titles(app);
    check(hits.len() == 2, format!("the hits are {hits:?}"))?;
    app.window.set_jobs_current(1);
    app.window.invoke_jobs_chosen(1);
    check(!app.window.get_jobs_open() && app.window.get_current_row() == 3, format!("Enter went to row {}", app.window.get_current_row()))?;
    Ok(hits.join(" / "))
}

fn replace_everywhere(app: &App, _dir: &Path) -> Result<String, String> {
    app.open_jobs(crate::jobs::Mode::Find);
    app.window.invoke_jobs_primary();
    check(app.window.get_action_form_open(), "Replace all did not open its form")?;
    let fields: Vec<(String, String)> = app.window.get_action_form_fields().iter().map(|f| (f.name.to_string(), f.value.to_string())).collect();
    check(fields.iter().any(|(n, v)| n == "find" && v == "kettle"), format!("the form is {fields:?}"))?;
    fill_form(app, &[("replace", "teapot")])?;
    let preview = submit_form(app, true)?;
    check(line(app, 1)?.target == "The kettle sang.", "the preview wrote")?;
    let done = submit_form(app, false)?;
    close_form(app);
    let lines: Vec<String> = [1, 3].iter().map(|row| line(app, *row).map(|s| s.target)).collect::<Result<_, _>>()?;
    check(lines.iter().all(|t| t == "The teapot sang."), format!("the lines are {lines:?}"))?;
    Ok(format!("{} / {}", preview.lines().next().unwrap_or_default(), done.lines().next().unwrap_or_default()))
}

fn undo_the_replace(app: &App, _dir: &Path) -> Result<String, String> {
    app.open_jobs(crate::jobs::Mode::History);
    let batches = job_titles(app);
    check(batches.first().is_some_and(|b| b.contains("teapot") && b.contains("2 line")), format!("the history is {batches:?}"))?;
    app.window.set_jobs_current(0);
    app.window.invoke_jobs_chosen(0);
    let note = app.window.get_jobs_note().to_string();
    check(!app.window.get_jobs_note_failed(), format!("undo said {note:?}"))?;
    let lines: Vec<String> = [1, 3].iter().map(|row| line(app, *row).map(|s| s.target)).collect::<Result<_, _>>()?;
    check(lines.iter().all(|t| t == "The kettle sang."), format!("after undo the lines are {lines:?}"))?;
    app.window.set_jobs_open(false);
    Ok(note)
}

const REPEATS: &str = "鐘が鳴った。\n誰もいない。\n鐘が鳴った。\nまた明日。\n鐘が鳴った。\n";

fn fill_the_repeats(app: &App, _dir: &Path) -> Result<String, String> {
    let db = database(app);
    let project = app.workspace.borrow().current_project().cloned().ok_or("no project is open")?;
    let file = project.path.join("repeats.txt");
    std::fs::write(&file, REPEATS).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &file, OutsidePlacement::ReferenceInPlace, "desktop:import").map_err(|e| e.to_string())?;
    let index = app.window.get_current_project().max(0);
    app.window.invoke_project_chosen(index);
    app.window.set_jobs_open(false);
    open_named_file(app, "repeats.txt")?;
    app.window.invoke_select_row(0);
    app.workspace.borrow_mut().set_target(0, "The bell rang.").map_err(|e| e.to_string())?;
    let said = app.workspace.borrow_mut().run_action("segment_fill_repeats")?;
    let lines = stored(app)?;
    check(lines[2].target == "The bell rang." && lines[4].target == "The bell rang.", format!("the repeats hold {:?} and {:?}", lines[2].target, lines[4].target))?;
    check(!lines[1].target_present, "a line that is not a repeat was filled")?;
    Ok(said)
}

fn pretranslate_the_file(app: &App, _dir: &Path) -> Result<String, String> {
    let said = app.workspace.borrow_mut().run_action("file_pretranslate")?;
    let lines = stored(app)?;
    check(lines[3].target_present && lines[3].target == "See you tomorrow.", format!("line 4 holds {:?}", lines[3].target))?;
    check(lines[3].status == housecat_core::models::SegmentStatus::Draft, "a pretranslated line is not a draft")?;
    Ok(said)
}

fn undo_restores_exactly(app: &App, _dir: &Path) -> Result<String, String> {
    app.open_jobs(crate::jobs::Mode::History);
    let batches = job_titles(app);
    // Newest first: pretranslate, then fill repeats.
    app.window.invoke_jobs_primary();
    app.window.invoke_jobs_primary();
    let lines = stored(app)?;
    check(!lines[3].target_present && !lines[2].target_present && !lines[4].target_present, format!("after two undos: {:?}", lines.iter().map(|l| (l.target_present, l.target.clone())).collect::<Vec<_>>()))?;
    check(lines[0].target == "The bell rang.", "the line typed by hand was undone too")?;
    app.window.set_jobs_open(false);
    Ok(batches.into_iter().take(2).collect::<Vec<_>>().join(" / "))
}

fn typed_work_is_kept(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_select_row(1);
    app.window.invoke_focus_target();
    type_text(app, "Nobody");
    // The machine goes down before the autosave: nothing was saved.
    app.autosave.stop();
    app.pending.borrow_mut().take();
    check(!line(app, 1)?.target_present, "the typing was saved, so there is nothing to recover")?;
    // The next launch opens the project and says what was kept, before
    // anything else: what a launch does, without the relaunch.
    let project = app.workspace.borrow().current_project().map(|p| p.id).ok_or("no project")?;
    app.offered.borrow_mut().remove(&project);
    let index = app.window.get_current_project().max(0);
    app.window.invoke_project_chosen(index);
    check(app.window.get_jobs_open() && app.window.get_jobs_title() == "Recovered work", "opening the project did not offer the kept work")?;
    let kept = job_titles(app);
    check(kept.iter().any(|k| k.contains("Nobody")), format!("kept: {kept:?}"))?;
    Ok(kept.join(" / "))
}

fn restore_and_discard_drafts(app: &App, _dir: &Path) -> Result<String, String> {
    let index = job_titles(app).iter().position(|k| k.contains("Nobody")).ok_or("the draft is gone")?;
    app.window.set_jobs_current(index as i32);
    app.window.invoke_jobs_chosen(index as i32);
    check(!app.window.get_jobs_note_failed(), format!("restore said {}", app.window.get_jobs_note()))?;
    open_named_file(app, "repeats.txt")?;
    check(line(app, 1)?.target == "Nobody", format!("the line holds {:?}", line(app, 1)?.target))?;
    // A second draft, discarded: the line keeps what was saved.
    app.window.set_jobs_open(false);
    app.window.invoke_select_row(3);
    app.window.invoke_focus_target();
    type_text(app, "Later");
    app.autosave.stop();
    app.pending.borrow_mut().take();
    app.open_jobs(crate::jobs::Mode::Recovered);
    let index = job_titles(app).iter().position(|k| k.contains("Later")).ok_or("the second draft was not kept")?;
    app.window.set_jobs_current(index as i32);
    app.window.invoke_jobs_removed(index as i32);
    check(!line(app, 3)?.target_present, "discarding wrote the draft")?;
    check(!job_titles(app).iter().any(|k| k.contains("Later")), "the discarded draft is still offered")?;
    app.window.set_jobs_open(false);
    Ok("restored one draft, discarded another".into())
}

fn first_run_master_tm(app: &App, _dir: &Path) -> Result<String, String> {
    let empty = app.workspace.borrow().projects.is_empty();
    check(app.window.get_first_run() == empty, "the welcome does not follow whether a project exists")?;
    app.first_run_step("master");
    check(app.window.get_action_form_open(), "Set up your Master TM did not open its form")?;
    fill_form(app, &[("source_lang", "ja"), ("target_lang", "en")])?;
    let said = submit_form(app, false)?;
    close_form(app);
    Ok(said.lines().last().unwrap_or_default().to_string())
}

fn first_run_project(app: &App, dir: &Path) -> Result<String, String> {
    app.first_run_step("project");
    check(app.window.get_action_form_open(), "Create your first project did not open its form")?;
    let fields: Vec<(String, String)> = app.window.get_action_form_fields().iter().map(|f| (f.name.to_string(), f.value.to_string())).collect();
    check(fields.iter().any(|(n, v)| n == "master_tm_id" && !v.is_empty()), format!("the Master TM is not filled in: {fields:?}"))?;
    let folder = dir.join("lantern-street");
    fill_form(app, &[("name", "Lantern Street"), ("source_lang", "ja"), ("target_lang", "en"), ("path", folder.to_string_lossy().as_ref())])?;
    let said = submit_form(app, false)?;
    close_form(app);
    let project = app.workspace.borrow().projects.iter().find(|p| p.name == "Lantern Street").cloned().ok_or("the project is not listed")?;
    let links = ProjectRepository::new(&database(app)).get_project_tm_links(&project.id).map_err(|e| e.to_string())?;
    check(links.len() >= 2, format!("the project has {} memory link(s)", links.len()))?;
    let checkpoints = app.workspace.borrow().action("checkpoint_list", serde_json::json!({ "project_id": project.id }))?;
    check(checkpoints.to_string().contains("Project created"), format!("no first checkpoint: {checkpoints}"))?;
    Ok(said.lines().last().unwrap_or_default().to_string())
}

fn check(condition: bool, what: impl Into<String>) -> Result<(), String> {
    if condition { Ok(()) } else { Err(what.into()) }
}

fn key_event(app: &App, text: SharedString, pressed: bool) {
    let event = if pressed {
        WindowEvent::KeyPressed { text }
    } else {
        WindowEvent::KeyReleased { text }
    };
    app.window.window().dispatch_event(event);
}

fn press(app: &App, key: Key) {
    let text: SharedString = key.into();
    key_event(app, text.clone(), true);
    key_event(app, text, false);
}

fn type_text(app: &App, text: &str) {
    for ch in text.chars() {
        let text: SharedString = ch.to_string().into();
        key_event(app, text.clone(), true);
        key_event(app, text, false);
    }
}

/// Hold `modifier`, press `key`, release both.
///
/// A Control chord is recorded by [`foreground`]: whether this window owned
/// the foreground, how often that changed since the previous Control chord,
/// and, if the editor or the grid saw the key (a key they reject still goes
/// on to the shell's shortcuts), whether Control was set on it as they saw
/// it. Control not set there is the lost-Ctrl defect, and is logged on
/// stderr at once.
fn chord(app: &App, modifier: Key, key: impl Into<SharedString>) {
    let is_control = modifier == Key::Control;
    let modifier: SharedString = modifier.into();
    let key: SharedString = key.into();
    let seen_before = app.window.get_last_key_count();
    key_event(app, modifier.clone(), true);
    key_event(app, key.clone(), true);
    if is_control {
        let reached = app.window.get_last_key_count() != seen_before;
        let control = reached.then(|| app.window.get_last_key_control());
        foreground::record_control_chord(&key, reached, control);
    }
    key_event(app, key, false);
    key_event(app, modifier, false);
}

/// Whether this process's window is the foreground one, watched for the
/// length of a self-test run. On a shared desktop another program can take
/// the foreground mid-run, and Slint forgets the held modifiers when its
/// window is deactivated, so a Control chord can arrive as a plain key. This
/// is what lets a report say so instead of a bare "Ctrl+S did nothing".
mod foreground {
    use std::cell::RefCell;

    #[derive(Default)]
    struct Watch {
        /// What the last poll saw; `None` before the first, or where it
        /// cannot be known (not Windows).
        last: Option<bool>,
        /// Changes of foreground seen since the run started.
        changes: u32,
        /// `changes` at the previous Control chord.
        changes_at_last_chord: u32,
        /// The last Control chord, as a sentence for a failure report.
        last_chord: Option<String>,
        /// Control chords whose key arrived with Control not set.
        lost: u32,
    }

    thread_local! {
        static WATCH: RefCell<Watch> = RefCell::new(Watch::default());
    }

    /// This process owns the foreground window. `None` where that cannot be
    /// asked.
    #[cfg(windows)]
    pub fn owns_foreground() -> Option<bool> {
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        // SAFETY: GetForegroundWindow takes nothing; GetWindowThreadProcessId
        // writes one u32 through a pointer to a local and accepts any handle.
        unsafe {
            let window = GetForegroundWindow();
            if window.is_null() {
                return Some(false);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, &mut pid);
            Some(pid == GetCurrentProcessId())
        }
    }

    #[cfg(not(windows))]
    pub fn owns_foreground() -> Option<bool> {
        None
    }

    fn describe(value: Option<bool>) -> &'static str {
        match value {
            Some(true) => "yes",
            Some(false) => "no",
            None => "unknown",
        }
    }

    /// Look once and count a change. Called by a fast timer for the whole
    /// run, and around each Control chord.
    pub fn poll() {
        let now = owns_foreground();
        WATCH.with(|watch| {
            let mut watch = watch.borrow_mut();
            if let (Some(before), Some(after)) = (watch.last, now) {
                if before != after {
                    watch.changes += 1;
                }
            }
            if now.is_some() {
                watch.last = now;
            }
        });
    }

    pub fn record_control_chord(key: &str, reached_element: bool, control: Option<bool>) {
        poll();
        let codes: Vec<String> = key.chars().map(|c| format!("U+{:04X}", c as u32)).collect();
        WATCH.with(|watch| {
            let mut watch = watch.borrow_mut();
            let since = watch.changes - watch.changes_at_last_chord;
            watch.changes_at_last_chord = watch.changes;
            let delivery = match control {
                None => "was not seen by the editor or grid",
                Some(true) => "was seen by the editor or grid with control set",
                Some(false) => "was seen by the editor or grid with control NOT set",
            };
            let line = format!(
                "Ctrl+{} {delivery}; window in the foreground: {}; foreground changes since the previous Ctrl chord: {since}, in the run: {}",
                codes.join(" "),
                describe(watch.last),
                watch.changes,
            );
            if reached_element && control == Some(false) {
                watch.lost += 1;
                eprintln!("housecat-slint: ctrl-loss: {line}");
            }
            watch.last_chord = Some(line);
        });
    }

    /// For a failed step: the last Control chord and the foreground now.
    pub fn note() -> String {
        poll();
        WATCH.with(|watch| {
            let watch = watch.borrow();
            format!(
                " [foreground now: {}, changes in the run: {}, Ctrl chords that lost Control: {}; last Ctrl chord: {}]",
                describe(watch.last),
                watch.changes,
                watch.lost,
                watch.last_chord.as_deref().unwrap_or("none"),
            )
        })
    }
}

// ---------------------------------------------------------------------------
// H-11: show me what I translated before; H-12: teach the TM when I confirm
// ---------------------------------------------------------------------------

/// A file whose second line the master memory has seen in the same context,
/// whose fourth is close to a line it has seen, and whose fifth repeats the
/// third.
const MEMORY_SCENE: &str = "扉が開いた。\nありがとう。\nまた明日。\nありがとうございます。\nまた明日。\n";
const PROJECT_MEMORY: &str = "Self-test project memory";

/// A unit as the test reads it back from the database.
struct StoredUnit {
    source: String,
    target: String,
    origin: Option<String>,
    created_by: Option<String>,
    context_prev: Option<String>,
}

fn memory_units(app: &App, name: &str) -> Result<Vec<StoredUnit>, String> {
    let db = database(app);
    let conn = db.get().map_err(|error| error.to_string())?;
    let mut statement = conn
        .prepare(
            "SELECT u.source, u.target, u.origin, u.created_by, u.context_prev
             FROM translation_units u JOIN translation_memories m ON m.id = u.tm_id
             WHERE m.name = ?1 ORDER BY u.created_at",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([name], |row| {
            Ok(StoredUnit {
                source: row.get(0)?,
                target: row.get(1)?,
                origin: row.get(2)?,
                created_by: row.get(3)?,
                context_prev: row.get(4)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
}

fn match_titles(app: &App) -> Vec<String> {
    app.window.get_tm_matches().iter().map(|found| found.title.to_string()).collect()
}

fn seed_memories(app: &App, _dir: &Path) -> Result<String, String> {
    use housecat_core::db::TmRepository;
    use housecat_core::models::{TmType, TranslationMemory, TranslationUnit};
    let db = database(app);
    let project = app.workspace.borrow().current_project().cloned().ok_or("no project is open")?;
    let lang = |code: &str| LanguageCode::new(code).map_err(|error| error.to_string());
    let repo = TmRepository::new(&db);

    let master = TranslationMemory::new_master("Career".into(), lang("ja")?, lang("en")?);
    repo.create_tm(&master).map_err(|error| error.to_string())?;
    let mut seen = TranslationUnit::new(master.id, lang("ja")?, lang("en")?, "ありがとう。".into(), "Thank you.".into());
    seen.set_context(Some("扉が開いた。".into()), Some("また明日。".into()));
    repo.add_tu(&seen).map_err(|error| error.to_string())?;
    let close = TranslationUnit::new(master.id, lang("ja")?, lang("en")?, "ありがとうございました。".into(), "Thank you very much.".into());
    repo.add_tu(&close).map_err(|error| error.to_string())?;

    let mut working = TranslationMemory::new_master(PROJECT_MEMORY.into(), lang("ja")?, lang("en")?);
    working.tm_type = TmType::Project;
    repo.create_tm(&working).map_err(|error| error.to_string())?;
    let projects = ProjectRepository::new(&db);
    // The career corpus is read-only in a project; the project memory is
    // the one a confirm may teach.
    projects.link_tm(&project.id, &master.id, 1, true).map_err(|error| error.to_string())?;
    projects.link_tm(&project.id, &working.id, 0, false).map_err(|error| error.to_string())?;

    let file = project.path.join("memory.txt");
    std::fs::write(&file, MEMORY_SCENE).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &file, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    let index = app.window.get_current_project().max(0);
    app.window.invoke_project_chosen(index);
    open_named_file(app, "memory.txt")?;
    Ok("seeded: a master memory (read-only here) with two lines, an empty project memory, both linked; memory.txt imported".into())
}

fn context_match_comes_first(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_focus_grid();
    press(app, Key::DownArrow);
    check(app.window.get_current_row() == 1, format!("row {} is selected", app.window.get_current_row()))?;
    let titles = match_titles(app);
    let first = app.window.get_tm_matches().row_data(0).ok_or_else(|| format!("no matches shown: {titles:?}"))?;
    check(first.title == "1. 102% context match · master TM", format!("the first match is {:?}", first.title))?;
    check(first.target == "Thank you.", format!("it offers {:?}", first.target))?;
    let said = app.window.get_tm_announcement().to_string();
    check(said.contains("best 102% context match from the master TM"), format!("a screen reader is told {said:?}"))?;
    Ok(format!("{} match(es); first {:?}; announced {said:?}", titles.len(), first.title))
}

fn close_line_is_a_labelled_fuzzy_match(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::DownArrow);
    press(app, Key::DownArrow);
    check(app.window.get_current_row() == 3, format!("row {} is selected", app.window.get_current_row()))?;
    let titles = match_titles(app);
    let fuzzy = app
        .window
        .get_tm_matches()
        .iter()
        .find(|found| found.target == "Thank you very much.")
        .ok_or_else(|| format!("the close line is not offered: {titles:?}"))?;
    check(
        fuzzy.title.ends_with("fuzzy match · master TM") && fuzzy.title.starts_with("1. "),
        format!("it is labelled {:?}", fuzzy.title),
    )?;
    check(!titles.iter().any(|title| title.contains("100%") || title.contains("context")), format!("an exact match was claimed: {titles:?}"))?;
    Ok(format!("offered as {:?}", fuzzy.title))
}

fn ctrl_digit_inserts_a_match(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::UpArrow);
    press(app, Key::UpArrow);
    check(app.window.get_current_row() == 1, format!("row {} is selected", app.window.get_current_row()))?;
    chord(app, Key::Control, "1");
    check(app.window.get_target_text() == "Thank you.", format!("the target is {:?}", app.window.get_target_text()))?;
    check(app.window.get_target_focused(), "the keyboard is not in the target editor")?;
    let row = &stored(app)?[1];
    check(row.status != SegmentStatus::Reviewed, "inserting a match confirmed the line")?;
    Ok("Ctrl+1 put the 102% match in the target; nothing confirmed".into())
}

fn confirm_teaches_one_unit(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, Key::Return);
    let stored = stored(app)?;
    check(stored[1].status == SegmentStatus::Reviewed && stored[1].target == "Thank you.", format!("line 2 is {:?}", stored[1].target))?;
    let units = memory_units(app, PROJECT_MEMORY)?;
    check(units.len() == 1, format!("the project memory holds {} units", units.len()))?;
    let unit = &units[0];
    check(
        unit.source == "ありがとう。" && unit.target == "Thank you." && unit.origin.as_deref() == Some("confirm")
            && unit.created_by.as_deref() == Some(crate::workspace::ACTOR),
        format!("the unit is {:?} -> {:?}, origin {:?}, by {:?}", unit.source, unit.target, unit.origin, unit.created_by),
    )?;
    check(unit.context_prev.as_deref() == Some("扉が開いた。"), "the unit lost its context")?;
    check(memory_units(app, "Career")?.len() == 2, "the read-only master memory was written to")?;
    let said = app.window.get_tm_learned().to_string();
    check(said.contains("learned this line"), format!("the pane says {said:?}"))?;
    check(app.window.get_current_row() == 2, format!("confirming moved to row {}", app.window.get_current_row()))?;
    let ops = ledger(app, &stored[1])?;
    check(ops.len() == 1, format!("{} ledger operations for the line; insert and confirm are one", ops.len()))?;
    Ok(format!("one unit in the project memory, one operation for the line; {said:?}"))
}

fn repeat_is_offered_from_the_project_memory(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "See you tomorrow.");
    chord(app, Key::Control, Key::Return);
    check(memory_units(app, PROJECT_MEMORY)?.len() == 2, "the second confirm did not teach its line")?;
    app.window.invoke_focus_grid();
    press(app, Key::End);
    check(app.window.get_current_row() == 4, format!("row {} is selected", app.window.get_current_row()))?;
    let first = app.window.get_tm_matches().row_data(0).ok_or("no match for the repeated line")?;
    check(first.title == "1. 100% match · project TM", format!("the repeat is offered as {:?}", first.title))?;
    check(first.target == "See you tomorrow.", format!("it offers {:?}", first.target))?;
    Ok(format!("the fifth line is offered {:?} -> {:?}", first.title, first.target))
}

fn confirming_a_known_line_teaches_nothing_new(app: &App, _dir: &Path) -> Result<String, String> {
    // The repeat is a line of its own: inserting the match and confirming it
    // teaches one unit for it, as every confirmed line does.
    chord(app, Key::Control, "1");
    chord(app, Key::Control, Key::Return);
    let stored = stored(app)?;
    check(stored[4].status == SegmentStatus::Reviewed && stored[4].target == "See you tomorrow.", format!("line 5 is {:?}", stored[4].target))?;
    check(memory_units(app, PROJECT_MEMORY)?.len() == 3, "confirming the repeat did not teach its line")?;
    // Confirming the same line again adds nothing, and the pane says so.
    app.window.invoke_focus_grid();
    press(app, Key::End);
    check(app.window.get_current_row() == 4, format!("row {} is selected", app.window.get_current_row()))?;
    chord(app, Key::Control, Key::Return);
    let units = memory_units(app, PROJECT_MEMORY)?;
    check(units.len() == 3, format!("the project memory holds {} units: the confirmed line was added again", units.len()))?;
    let said = app.window.get_tm_learned().to_string();
    check(said.contains("nothing new was learned"), format!("the pane says {said:?}"))?;
    Ok(format!("one unit per confirmed line (3); confirming line 5 again added none; {said:?}"))
}

fn database(app: &App) -> std::sync::Arc<Database> {
    app.workspace.borrow().database()
}

/// The open file's segments as the database holds them now.
fn stored(app: &App) -> Result<Vec<Segment>, String> {
    let workspace = app.workspace.borrow();
    let file = workspace.current_file().ok_or("no file is open")?;
    SegmentRepository::new(&workspace.database())
        .list_segments_by_file(&file.id)
        .map_err(|error| error.to_string())
}

fn status_bar(app: &App) -> Vec<String> {
    app.window.get_status_items().iter().map(|item| item.to_string()).collect()
}

fn ledger(app: &App, segment: &Segment) -> Result<Vec<(String, String)>, String> {
    let db = database(app);
    let conn = db.get().map_err(|error| error.to_string())?;
    let mut statement = conn
        .prepare(
            "SELECT o.kind, o.actor_id FROM operations o \
             JOIN operation_changes c ON c.operation_id = o.id \
             WHERE c.entity_id = ?1 ORDER BY o.committed_at, o.id",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([segment.id.to_string()], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// H-08: translate a line and confirm it
// ---------------------------------------------------------------------------

fn open_project(app: &App, _dir: &Path) -> Result<String, String> {
    let projects = app.window.get_projects();
    check(projects.row_count() == 1, format!("{} projects listed, expected the seeded one", projects.row_count()))?;
    check(app.window.get_current_project() == -1, "a project was open before one was chosen")?;
    app.window.invoke_project_chosen(0);
    check(app.window.get_current_project() == 0, "choosing the project did not open it")?;
    check(app.window.get_files().row_count() == 3, "the project's three files are not listed")?;
    let scene = app
        .window
        .get_files()
        .iter()
        .position(|entry| entry.title == "scene.txt")
        .ok_or("scene.txt is not in the file list")?;
    app.window.invoke_file_chosen(scene as i32);
    check(app.window.get_current_file() == scene as i32, "scene.txt was not opened")?;
    let rows = app.window.get_segments().row_count();
    check(rows == SCENE_LINES, format!("{rows} rows in the grid, expected {SCENE_LINES}"))?;
    let first = app.window.get_segments().row_data(0).ok_or("the grid has no first row")?;
    check(first.source_plain == "「おはよう。」", format!("first source is {:?}", first.source_plain))?;
    Ok(format!("1 project, 3 files, {rows} rows in scene.txt (project and files seeded: the window cannot create or import yet)"))
}

fn walk_grid(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_focus_grid();
    press(app, Key::DownArrow);
    press(app, Key::DownArrow);
    check(app.window.get_current_row() == 2, format!("two Down presses left row {}", app.window.get_current_row()))?;
    check(
        app.window.get_source_text() == "Halcyon号は夜明け前に出航する。",
        format!("the source pane shows {:?}", app.window.get_source_text()),
    )?;
    press(app, Key::Home);
    check(app.window.get_current_row() == 0, "Home did not return to the first row")?;
    press(app, Key::Return);
    check(app.window.get_target_focused(), "Enter in the grid did not focus the target editor")?;
    Ok("Down, Down, Home, Enter".into())
}

fn type_translation(app: &App, _dir: &Path) -> Result<String, String> {
    check(app.window.get_target_focused(), "the target editor lost focus")?;
    type_text(app, "Good morning.");
    check(
        app.window.get_target_text() == "Good morning.",
        format!("the editor holds {:?}", app.window.get_target_text()),
    )?;
    check(status_bar(app).iter().any(|item| item == "Unsaved"), format!("no Unsaved marker in {:?}", status_bar(app)))?;
    let before = &stored(app)?[0];
    check(before.target.is_empty() && before.revision == 0, "the text was written before the autosave delay")?;
    Ok("13 key presses".into())
}

fn draft_is_saved(app: &App, _dir: &Path) -> Result<String, String> {
    let segment = &stored(app)?[0];
    if segment.revision == 0 {
        return Err(format!("{WAIT}the autosave has not run yet"));
    }
    check(segment.target == "Good morning.", format!("stored target is {:?}", segment.target))?;
    check(segment.target_present, "the stored target is not marked present")?;
    check(segment.status == SegmentStatus::Draft, format!("typing changed the status to {:?}", segment.status))?;
    check(segment.revision == 1, format!("revision {} after one save", segment.revision))?;
    check(!status_bar(app).iter().any(|item| item == "Unsaved"), "still marked Unsaved after the save")?;
    let row = app.window.get_segments().row_data(0).ok_or("no first row")?;
    check(row.target == "Good morning.", format!("the grid row shows {:?}", row.target))?;
    Ok("draft, revision 1".into())
}

fn confirm_line(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, Key::Return);
    let row = app.window.get_current_row();
    check(row == 1, format!("after confirming, the current row is {row}, expected the next untranslated line (1)"))?;
    check(app.window.get_target_text().is_empty(), "the editor still holds the confirmed line's text")?;
    Ok("Ctrl+Enter".into())
}

fn confirmed_in_database(app: &App, _dir: &Path) -> Result<String, String> {
    let segments = stored(app)?;
    let segment = &segments[0];
    check(segment.status == SegmentStatus::Reviewed, format!("status is {:?}", segment.status))?;
    check(segment.target == "Good morning.", format!("stored target is {:?}", segment.target))?;
    check(segment.revision == 2, format!("revision {} after save and confirm", segment.revision))?;
    let operations = ledger(app, segment)?;
    check(
        operations.len() == 2 && operations.iter().all(|(_, actor)| actor == crate::workspace::ACTOR),
        format!("ledger for the line: {operations:?}"),
    )?;
    check(segments[1..].iter().all(|other| other.revision == 0), "another line was written")?;
    Ok(format!("reviewed, revision 2, {} ledger operations by {}", operations.len(), crate::workspace::ACTOR))
}

/// The revision check: another writer changes line 2 after the window loaded
/// it; what is typed in the window afterwards must not replace their text.
fn stale_edit_is_refused(app: &App, _dir: &Path) -> Result<String, String> {
    let theirs = stored(app)?[1].clone();
    let outcome = housecat_core::services::edit::apply_edit(
        &database(app),
        &EditSegmentRequest {
            operation_id: OperationId(uuid::Uuid::new_v4()),
            actor_id: ActorId("selftest:other-writer".into()),
            segment_id: theirs.id,
            expected_revision: RevisionToken(theirs.revision),
            patch: SegmentPatch {
                target: FieldChange::Set("The bridge was quiet.".into()),
                ..SegmentPatch::default()
            },
            draft_key: None,
        },
    )
    .map_err(|error| error.to_string())?;
    check(
        matches!(outcome, housecat_core::models::ApplyOutcome::Applied { .. }),
        "the other writer's edit did not apply",
    )?;
    check(app.window.get_current_row() == 1, "the window is not on line 2")?;
    app.window.invoke_focus_target();
    type_text(app, "Overwritten");
    // If the keys did not arrive there is nothing to refuse, and the next
    // step would pass for the wrong reason.
    check(
        app.window.get_target_text() == "Overwritten",
        format!("the typing did not reach the editor: {:?}", app.window.get_target_text()),
    )?;
    check(status_bar(app).iter().any(|item| item == "Unsaved"), "the typed text is not pending")?;
    chord(app, Key::Control, "s");
    // Ctrl+S saves at once; the refusal is immediate, not left to autosave.
    check(
        !status_bar(app).iter().any(|item| item == "Unsaved"),
        format!(
            "Ctrl+S did not attempt the save (still marked Unsaved); keyboard focus: {}; modal depth {}, palette open {}, editor {:?}",
            // An element reports focus only while its window is the active
            // one, so "nothing" also covers a window that lost the foreground.
            if app.window.get_target_focused() {
                "the target editor"
            } else if app.window.get_grid_focused() {
                "the grid"
            } else {
                "nothing (no element has it, or the window is not active)"
            },
            app.window.global::<crate::ShellRuntime>().get_modal_depth(),
            app.window.global::<crate::ShellCommands>().get_palette_open(),
            app.window.get_target_text(),
        ),
    )?;
    Ok("typed over a line another writer had changed, then Ctrl+S".into())
}

fn stale_edit_kept_theirs(app: &App, _dir: &Path) -> Result<String, String> {
    let segment = &stored(app)?[1];
    check(
        segment.target == "The bridge was quiet.",
        format!("the stale edit replaced the other writer's text with {:?}", segment.target),
    )?;
    check(segment.revision == 1, format!("revision {} after a refused edit", segment.revision))?;
    let row = app.window.get_segments().row_data(1).ok_or("no second row")?;
    if row.target != "The bridge was quiet." {
        // The refusal reloads the row when the save is attempted. On a busy
        // machine that has been seen to land a tick late, so this waits.
        return Err(format!("{WAIT}the grid row was not reloaded: {:?}", row.target));
    }
    let operations = ledger(app, segment)?;
    check(
        operations.iter().filter(|(_, actor)| actor == "selftest:other-writer").count() == 1,
        format!("ledger for the line: {operations:?}"),
    )?;
    Ok("their text is stored and shown; nothing of the stale edit was written".into())
}

// ---------------------------------------------------------------------------
// H-31: how much is left
// ---------------------------------------------------------------------------

/// The counts line the status bar must show for what the database holds.
fn expected_counts(app: &App) -> Result<(usize, String), String> {
    let segments = stored(app)?;
    let count = |wanted: fn(&Segment) -> bool| segments.iter().filter(|segment| wanted(segment)).count();
    let reviewed = count(|s| matches!(s.status, SegmentStatus::Reviewed | SegmentStatus::Approved));
    let translated = count(|s| s.status == SegmentStatus::Translated);
    let draft = count(|s| s.status == SegmentStatus::Draft && !s.target.is_empty());
    let untranslated = count(|s| s.status == SegmentStatus::Draft && s.target.is_empty());
    Ok((
        segments.len(),
        format!("{reviewed} reviewed · {translated} translated · {draft} draft · {untranslated} untranslated"),
    ))
}

fn counts_match_database(app: &App, _dir: &Path) -> Result<String, String> {
    // Leave the editor, so nothing is pending, and reread the row.
    press(app, Key::Escape);
    app.window.invoke_select_row(1);
    let (total, counts) = expected_counts(app)?;
    let bar = status_bar(app);
    check(bar.contains(&counts), format!("status bar {bar:?} does not show {counts:?}"))?;
    let position = format!("Segment 2 of {total}");
    check(bar.contains(&position), format!("status bar {bar:?} does not show {position:?}"))?;
    check(counts == "1 reviewed · 0 translated · 1 draft · 2 untranslated", format!("unexpected counts {counts:?}"))?;
    Ok(counts)
}

fn counts_follow_a_confirm(app: &App, _dir: &Path) -> Result<String, String> {
    // Confirm line 2 as it stands (the other writer's text).
    app.window.invoke_focus_target();
    chord(app, Key::Control, Key::Return);
    let (_, counts) = expected_counts(app)?;
    let bar = status_bar(app);
    check(bar.contains(&counts), format!("status bar {bar:?} does not show {counts:?}"))?;
    check(counts == "2 reviewed · 0 translated · 0 draft · 2 untranslated", format!("unexpected counts {counts:?}"))?;
    let second = &stored(app)?[1];
    check(
        second.status == SegmentStatus::Reviewed && second.target == "The bridge was quiet.",
        format!("line 2 is {:?} with {:?}", second.status, second.target),
    )?;
    Ok(counts)
}

// ---------------------------------------------------------------------------
// H-04: hand back files the engine still loads
// ---------------------------------------------------------------------------

fn delivered_path(dir: &Path) -> PathBuf {
    dir.join("delivered").join("strings.json")
}

fn translate_one_string(app: &App, _dir: &Path) -> Result<String, String> {
    let files = app.window.get_files();
    let index = files
        .iter()
        .position(|entry| entry.title == "strings.json")
        .ok_or("strings.json is not in the file list")?;
    app.window.invoke_file_chosen(index as i32);
    let rows = app.window.get_segments().row_count();
    check(rows == 2, format!("{rows} rows for the string table, expected 2"))?;
    let first = app.window.get_segments().row_data(0).ok_or("no first row")?;
    check(first.source_plain == "はじめる", format!("first string is {:?}", first.source_plain))?;
    app.window.invoke_focus_grid();
    press(app, Key::Return);
    type_text(app, "Start");
    chord(app, Key::Control, Key::Return);
    let stored = stored(app)?;
    check(
        stored[0].target == "Start" && stored[0].status == SegmentStatus::Reviewed,
        format!("the first string is {:?} / {:?}", stored[0].target, stored[0].status),
    )?;
    check(stored[1].target.is_empty(), "the second string was touched")?;
    Ok("\"はじめる\" confirmed as \"Start\"; \"やめる\" left untranslated".into())
}

fn open_palette(app: &App, _dir: &Path) -> Result<String, String> {
    // Leave the editor first: the palette is a window-level shortcut.
    press(app, Key::Escape);
    chord(app, Key::Control, "k");
    Ok("Ctrl+K".into())
}

fn find_export_command(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Export this file");
    Ok("typed the command's name".into())
}

fn open_export_form(app: &App, dir: &Path) -> Result<String, String> {
    if !app.window.get_action_form_open() {
        // Once only: the palette needs a tick to list the match before Enter
        // can choose it, and a retry must not press Enter into the form.
        if !app.selftest_flag.replace(true) {
            press(app, Key::Return);
        }
        if !app.window.get_action_form_open() {
            return Err(format!("{WAIT}the export form has not opened"));
        }
    }
    app.selftest_flag.set(false);
    check(app.window.get_action_form_title() == "Export this file", "the form is titled for another action")?;
    let fields: Vec<String> =
        app.window.get_action_form_fields().iter().map(|field| field.name.to_string()).collect();
    check(fields == ["output_path", "format"], format!("the form asks for {fields:?}"))?;
    check(app.window.get_action_form_writes(), "the form offers no preview for an action that writes")?;
    std::fs::create_dir_all(dir.join("delivered")).map_err(|error| error.to_string())?;
    Ok("fields: output path, format (optional); the open file is not asked for".into())
}

fn preview_export(app: &App, dir: &Path) -> Result<String, String> {
    let out = delivered_path(dir);
    // The first field has the keyboard when the form opens.
    type_text(app, &out.to_string_lossy());
    // The Preview button's own handler; the pointer is not simulated.
    app.window.invoke_action_form_submitted(true);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed(), format!("the preview was refused: {said}"))?;
    check(said.starts_with("Preview (nothing was written)"), format!("the form says {said:?}"))?;
    check(said.contains("segment count: 2"), format!("the preview does not count the strings: {said:?}"))?;
    check(!out.exists(), "the preview wrote the file")?;
    Ok(format!("typed {} characters of path; preview reports 2 strings, no file", out.to_string_lossy().chars().count()))
}

fn run_export(app: &App, dir: &Path) -> Result<String, String> {
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed(), format!("the export was refused: {said}"))?;
    check(said.starts_with("Done"), format!("the form says {said:?}"))?;
    check(delivered_path(dir).is_file(), "no file was written")?;
    Ok("Enter".into())
}

fn delivered_bytes(app: &App, dir: &Path) -> Result<String, String> {
    let _ = app;
    let delivered = std::fs::read_to_string(delivered_path(dir)).map_err(|error| error.to_string())?;
    check(
        delivered == STRINGS_DELIVERED,
        format!("the delivered file is not the source with one value replaced:\n{delivered}"),
    )?;
    let source = std::fs::read_to_string(dir.join("project").join("strings.json")).map_err(|error| error.to_string())?;
    check(source == STRINGS, "the project's source file was changed by the export")?;
    Ok(format!("{} bytes; one value differs from the source", delivered.len()))
}

fn close_export_form(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Escape);
        }
        if app.window.get_action_form_open() {
            return Err(format!("{WAIT}the form is still open"));
        }
    }
    app.selftest_flag.set(false);
    Ok("Escape".into())
}

// ---------------------------------------------------------------------------
// H-09: don't let me break tags and placeholders
// ---------------------------------------------------------------------------

/// The rule ids QA raised for the stored segment at `row` of the open file
/// that concern tags or placeholders.
fn markup_findings(app: &App, row: usize) -> Result<Vec<String>, String> {
    let segment = stored(app)?.into_iter().nth(row).ok_or("no such row")?;
    let result = housecat_core::services::qa::run_segment_qa(&database(app), &segment.id, None)
        .map_err(|error| error.to_string())?;
    Ok(result
        .issues
        .iter()
        .map(|issue| issue.rule_id.clone())
        .filter(|rule| rule.contains("tag") || rule.contains("placeholder") || rule.contains("printf") || rule.contains("messageformat"))
        .collect())
}

fn tags_are_counted(app: &App, _dir: &Path) -> Result<String, String> {
    let index = app
        .window
        .get_files()
        .iter()
        .position(|entry| entry.title == "ui.json")
        .ok_or("ui.json is not in the file list")?;
    app.window.invoke_file_chosen(index as i32);
    let hint = app
        .window
        .get_segments()
        .iter()
        .position(|row| row.source_plain == "Press <b>{key}</b> to light the lantern.")
        .ok_or("the hint string is not in the grid")?;
    app.window.invoke_select_row(hint as i32);
    check(app.window.get_tag_counter() == "Tags 0 of 3", format!("the counter says {:?}", app.window.get_tag_counter()))?;
    check(!app.window.get_tags_complete(), "an empty target is shown as complete")?;
    Ok("Tags 0 of 3".into())
}

fn insert_tags_by_key(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_focus_target();
    for expected in ["<b>", "<b>{key}", "<b>{key}</b>"] {
        press(app, Key::F9);
        check(
            app.window.get_target_text() == expected,
            format!("after inserting, the target is {:?}, expected {expected:?}", app.window.get_target_text()),
        )?;
    }
    check(app.window.get_tag_counter() == "Tags 3 of 3", format!("the counter says {:?}", app.window.get_tag_counter()))?;
    check(app.window.get_tags_complete(), "all three are placed but the counter is not marked complete")?;
    type_text(app, "を押して提灯を灯す");
    check(
        app.window.get_target_text() == "<b>{key}</b>を押して提灯を灯す",
        format!("the target is {:?}", app.window.get_target_text()),
    )?;
    let decorations = app.window.get_target_decorations();
    check(
        decorations.row_count() == 3 && decorations.iter().all(|mark| mark.atomic),
        format!("{} marks in the editor, expected 3 atomic ones", decorations.row_count()),
    )?;
    Ok("<b>, {key}, </b> inserted by three key presses, then the sentence typed".into())
}

fn caret_steps_over_a_tag(app: &App, _dir: &Path) -> Result<String, String> {
    // Home, then Right once: the caret must be after "<b>", not inside it.
    chord(app, Key::Control, Key::Home);
    press(app, Key::RightArrow);
    let caret = app.window.get_target_cursor();
    check(caret == 3, format!("one Right from the start put the caret at byte {caret}, expected 3 (after <b>)"))?;
    type_text(app, "X");
    check(
        app.window.get_target_text() == "<b>X{key}</b>を押して提灯を灯す",
        format!("typing landed inside a tag: {:?}", app.window.get_target_text()),
    )?;
    Ok("Right from the start lands after <b>; a typed letter goes between the tags".into())
}

fn backspace_takes_a_tag_whole(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Backspace);
    check(app.window.get_target_text() == "<b>{key}</b>を押して提灯を灯す", "Backspace did not remove the typed letter")?;
    press(app, Key::Backspace);
    check(
        app.window.get_target_text() == "{key}</b>を押して提灯を灯す",
        format!("Backspace after a tag left {:?}", app.window.get_target_text()),
    )?;
    check(app.window.get_tag_counter() == "Tags 2 of 3", format!("the counter says {:?}", app.window.get_tag_counter()))?;
    chord(app, Key::Control, "z");
    check(
        app.window.get_target_text() == "<b>{key}</b>を押して提灯を灯す",
        format!("Ctrl+Z gave {:?}", app.window.get_target_text()),
    )?;
    check(app.window.get_tag_counter() == "Tags 3 of 3", "the counter did not follow the undo")?;
    Ok("one Backspace removed <b> whole (Tags 2 of 3); Ctrl+Z restored it".into())
}

fn tagged_line_is_clean(app: &App, _dir: &Path) -> Result<String, String> {
    let row = app.window.get_current_row().max(0) as usize;
    chord(app, Key::Control, Key::Return);
    let segment = stored(app)?.into_iter().nth(row).ok_or("no such row")?;
    check(
        segment.target == "<b>{key}</b>を押して提灯を灯す" && segment.status == SegmentStatus::Reviewed,
        format!("stored {:?} / {:?}", segment.target, segment.status),
    )?;
    let findings = markup_findings(app, row)?;
    check(findings.is_empty(), format!("QA raised {findings:?} on a line with every tag"))?;
    Ok("stored with all three; no tag or placeholder finding".into())
}

fn missing_placeholder_is_flagged(app: &App, _dir: &Path) -> Result<String, String> {
    let found = app
        .window
        .get_segments()
        .iter()
        .position(|row| row.source_plain == "You found {count} lanterns.")
        .ok_or("the second string is not in the grid")?;
    app.window.invoke_select_row(found as i32);
    app.window.invoke_focus_target();
    type_text(app, "提灯を見つけた");
    check(app.window.get_tag_counter() == "Tags 0 of 1", format!("the counter says {:?}", app.window.get_tag_counter()))?;
    chord(app, Key::Control, "s");
    let findings = markup_findings(app, found)?;
    check(!findings.is_empty(), "QA raised nothing for a line that lost {count}")?;
    Ok(format!("Tags 0 of 1; QA: {}", findings.join(", ")))
}

fn inserting_it_fixes_the_line(app: &App, _dir: &Path) -> Result<String, String> {
    let row = app.window.get_current_row().max(0) as usize;
    press(app, Key::F9);
    check(
        app.window.get_target_text() == "提灯を見つけた{count}",
        format!("the target is {:?}", app.window.get_target_text()),
    )?;
    check(app.window.get_tag_counter() == "Tags 1 of 1" && app.window.get_tags_complete(), "the counter is not complete")?;
    chord(app, Key::Control, Key::Return);
    let findings = markup_findings(app, row)?;
    check(findings.is_empty(), format!("QA still raises {findings:?}"))?;
    Ok("{count} inserted at the caret; Tags 1 of 1; QA clean".into())
}

fn exported_markup_is_whole(app: &App, dir: &Path) -> Result<String, String> {
    let out = dir.join("delivered").join("ui.json");
    let typed = vec![("output_path".to_string(), out.to_string_lossy().to_string())];
    app.workspace.borrow_mut().run_action_with("file_export", &typed, false)?;
    let delivered = std::fs::read_to_string(&out).map_err(|error| error.to_string())?;
    let expected = UI_STRINGS
        .replace("Press <b>{key}</b> to light the lantern.", "<b>{key}</b>を押して提灯を灯す")
        .replace("You found {count} lanterns.", "提灯を見つけた{count}");
    check(delivered == expected, format!("the delivered file is:\n{delivered}"))?;
    Ok("the delivered JSON has <b>{key}</b> and {count} as typed (exported through the registry action, not the form)".into())
}

// ---------------------------------------------------------------------------
// H-03: bring the game's text files in
// ---------------------------------------------------------------------------

const INCOMING_PO: &str = "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n#: menu.c:12\nmsgid \"New game\"\nmsgstr \"\"\n\n#: menu.c:13\nmsgid \"Load game\"\nmsgstr \"\"\n\n#: menu.c:14\nmsgid \"Quit\"\nmsgstr \"\"\n";
const INCOMING_SRT: &str = "1\n00:00:01,000 --> 00:00:03,000\nおはよう。\n\n2\n00:00:04,000 --> 00:00:06,500\nブリッジは静かだった。\n";
const INCOMING_XLIFF: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n  <file source-language=\"ja\" target-language=\"en\" datatype=\"plaintext\" original=\"chapter.txt\">\n    <body>\n      <trans-unit id=\"a\"><source>港に着いた。</source></trans-unit>\n      <trans-unit id=\"b\"><source>誰も迎えに来なかった。</source></trans-unit>\n      <trans-unit id=\"c\"><source>雨が降っていた。</source></trans-unit>\n    </body>\n  </file>\n</xliff>\n";
/// The same file after the developer's update: `a` is gone, `b` is reworded,
/// `c` is untouched and `d` is new.
const UPDATED_XLIFF: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n  <file source-language=\"ja\" target-language=\"en\" datatype=\"plaintext\" original=\"chapter.txt\">\n    <body>\n      <trans-unit id=\"b\"><source>誰一人、迎えに来なかった。</source></trans-unit>\n      <trans-unit id=\"c\"><source>雨が降っていた。</source></trans-unit>\n      <trans-unit id=\"d\"><source>傘はなかった。</source></trans-unit>\n    </body>\n  </file>\n</xliff>\n";

fn incoming(dir: &Path, name: &str) -> PathBuf {
    dir.join("project").join(name)
}

/// The sources of a project file as the database holds them, in order.
fn stored_sources(app: &App, filename: &str) -> Result<Vec<String>, String> {
    let workspace = app.workspace.borrow();
    let file = workspace
        .files
        .iter()
        .find(|file| file.filename == filename)
        .ok_or_else(|| format!("{filename} is not in the project"))?;
    Ok(SegmentRepository::new(&workspace.database())
        .list_segments_by_file(&file.id)
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|segment| segment.source)
        .collect())
}

fn find_import_command(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Import a file");
    Ok("typed the command's name".into())
}

/// Wait for the form titled `title` to be open, pressing Enter once to
/// choose the palette's match.
fn form_opens(app: &App, title: &str) -> Result<(), String> {
    if !app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Return);
        }
        if !app.window.get_action_form_open() {
            return Err(format!("{WAIT}the form has not opened"));
        }
    }
    app.selftest_flag.set(false);
    check(app.window.get_action_form_title() == title, format!("the form is titled {:?}", app.window.get_action_form_title()))
}

fn open_import_form(app: &App, dir: &Path) -> Result<String, String> {
    form_opens(app, "Import a file")?;
    let fields: Vec<String> =
        app.window.get_action_form_fields().iter().map(|field| field.name.to_string()).collect();
    check(fields == ["file_path"], format!("the form asks for {fields:?}"))?;
    std::fs::write(incoming(dir, "menu.po"), INCOMING_PO).map_err(|error| error.to_string())?;
    std::fs::write(incoming(dir, "intro.srt"), INCOMING_SRT).map_err(|error| error.to_string())?;
    std::fs::write(incoming(dir, "chapter.xlf"), INCOMING_XLIFF).map_err(|error| error.to_string())?;
    Ok("one field: file path (the open project is not asked for)".into())
}

/// Replace the form's field with `path` by keys and press Enter; the form
/// must say it is done and the file must hold exactly `expected`.
fn import_by_form(app: &App, dir: &Path, name: &str, expected: &[&str]) -> Result<String, String> {
    chord(app, Key::Control, "a");
    type_text(app, &incoming(dir, name).to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed(), format!("the import was refused: {said}"))?;
    check(said.starts_with("Done"), format!("the form says {said:?}"))?;
    let sources = stored_sources(app, name)?;
    check(sources == expected, format!("{name} holds {sources:?}, expected {expected:?}"))?;
    let listed = app
        .window
        .get_files()
        .iter()
        .find(|entry| entry.title == name)
        .map(|entry| entry.detail.to_string())
        .ok_or_else(|| format!("{name} is not in the file list"))?;
    check(listed == format!("{} segments", expected.len()), format!("the file list says {listed:?}"))?;
    Ok(format!("{} strings, in file order", expected.len()))
}

fn import_po(app: &App, dir: &Path) -> Result<String, String> {
    import_by_form(app, dir, "menu.po", &["New game", "Load game", "Quit"])
}

fn import_srt(app: &App, dir: &Path) -> Result<String, String> {
    import_by_form(app, dir, "intro.srt", &["おはよう。", "ブリッジは静かだった。"])
}

fn import_xliff(app: &App, dir: &Path) -> Result<String, String> {
    import_by_form(app, dir, "chapter.xlf", &["港に着いた。", "誰も迎えに来なかった。", "雨が降っていた。"])
}

fn import_missing_file(app: &App, dir: &Path) -> Result<String, String> {
    let before = app.window.get_files().row_count();
    chord(app, Key::Control, "a");
    type_text(app, &incoming(dir, "not-there.po").to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(app.window.get_action_form_failed(), format!("a missing file was accepted: {said}"))?;
    check(!said.trim().is_empty(), "the refusal says nothing")?;
    check(app.window.get_files().row_count() == before, "a refused import added a file")?;
    Ok(said.lines().next().unwrap_or_default().chars().take(160).collect())
}

fn close_import_form(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Escape);
        }
        if app.window.get_action_form_open() {
            return Err(format!("{WAIT}the form is still open"));
        }
    }
    app.selftest_flag.set(false);
    let titles: Vec<String> = app.window.get_files().iter().map(|entry| entry.title.to_string()).collect();
    for name in ["menu.po", "intro.srt", "chapter.xlf"] {
        check(titles.iter().any(|title| title == name), format!("{name} is missing from {titles:?}"))?;
    }
    check(titles.len() == 6, format!("{} files listed, expected 6", titles.len()))?;
    Ok(format!("{} files in the project", titles.len()))
}

// ---------------------------------------------------------------------------
// H-05: update the source without losing my work
// ---------------------------------------------------------------------------

fn open_named_file(app: &App, name: &str) -> Result<(), String> {
    let index = app
        .window
        .get_files()
        .iter()
        .position(|entry| entry.title == name)
        .ok_or_else(|| format!("{name} is not in the file list"))?;
    app.window.invoke_file_chosen(index as i32);
    Ok(())
}

fn translate_two_units(app: &App, _dir: &Path) -> Result<String, String> {
    open_named_file(app, "chapter.xlf")?;
    app.window.invoke_select_row(0);
    app.window.invoke_focus_target();
    type_text(app, "We reached the harbour.");
    chord(app, Key::Control, Key::Return);
    check(app.window.get_current_row() == 1, "confirming did not move to the second line")?;
    type_text(app, "Nobody came to meet us.");
    chord(app, Key::Control, Key::Return);
    let stored = stored(app)?;
    check(
        stored[0].target == "We reached the harbour." && stored[0].status == SegmentStatus::Reviewed,
        format!("line 1 is {:?} / {:?}", stored[0].target, stored[0].status),
    )?;
    check(
        stored[1].target == "Nobody came to meet us." && stored[1].status == SegmentStatus::Reviewed,
        format!("line 2 is {:?} / {:?}", stored[1].target, stored[1].status),
    )?;
    check(stored[2].target.is_empty(), "line 3 was touched")?;
    Ok("lines a and b reviewed; c untranslated".into())
}

fn change_the_source(app: &App, dir: &Path) -> Result<String, String> {
    press(app, Key::Escape);
    std::fs::write(incoming(dir, "chapter.xlf"), UPDATED_XLIFF).map_err(|error| error.to_string())?;
    Ok("a removed, b reworded, c untouched, d added (written by the test, as the game's developer would)".into())
}

fn find_reimport_command(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Reimport a file");
    Ok("typed the command's name".into())
}

fn run_reimport(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Return);
    Ok("Enter".into())
}

fn reimport_kept_the_work(app: &App, _dir: &Path) -> Result<String, String> {
    let segments = stored(app)?;
    let sources: Vec<&str> = segments.iter().map(|segment| segment.source.as_str()).collect();
    if sources.contains(&"港に着いた。") {
        return Err(format!("{WAIT}the reimport has not run yet"));
    }
    check(
        sources == ["誰一人、迎えに来なかった。", "雨が降っていた。", "傘はなかった。"],
        format!("after the reimport the file holds {sources:?}"),
    )?;
    let reworded = &segments[0];
    check(
        reworded.target == "Nobody came to meet us.",
        format!("the reworded line lost its translation: {:?}", reworded.target),
    )?;
    check(
        reworded.status == SegmentStatus::Rejected,
        format!("the reworded line is {:?}, expected it flagged for review", reworded.status),
    )?;
    check(segments[1].target.is_empty() && segments[1].status == SegmentStatus::Draft, "the untouched line changed")?;
    check(segments[2].target.is_empty(), "the new line arrived with a translation")?;
    let rows = app.window.get_segments().row_count();
    check(rows == 3, format!("the grid shows {rows} rows"))?;
    check(
        status_bar(app).iter().any(|item| item == "1 to review"),
        format!("the status bar does not say a line needs review: {:?}", status_bar(app)),
    )?;
    let set_aside = file_io::list_set_aside(&database(app), reworded.file_id).map_err(|error| error.to_string())?;
    check(set_aside.len() == 1, format!("{} segments set aside, expected the removed line", set_aside.len()))?;
    Ok("b kept its translation and is flagged; c untouched; d new; a set aside, not lost".into())
}

fn find_restore_command(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Restore segments set aside by reimport");
    Ok("typed the command's name".into())
}

fn run_restore(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Return);
    Ok("Enter".into())
}

fn restored_line_is_whole(app: &App, _dir: &Path) -> Result<String, String> {
    let segments = stored(app)?;
    if segments.len() < 4 {
        return Err(format!("{WAIT}the restore has not run yet"));
    }
    check(segments.len() == 4, format!("{} segments after the restore", segments.len()))?;
    let back = segments.last().ok_or("no last segment")?;
    check(back.source == "港に着いた。", format!("the last line is {:?}", back.source))?;
    check(
        back.target == "We reached the harbour." && back.status == SegmentStatus::Reviewed,
        format!("it came back as {:?} / {:?}", back.target, back.status),
    )?;
    let rows = app.window.get_segments().row_count();
    check(rows == 4, format!("the grid shows {rows} rows"))?;
    let row = app.window.get_segments().row_data(3).ok_or("no fourth row")?;
    check(row.target == "We reached the harbour.", format!("the grid shows {:?}", row.target))?;
    let left = file_io::list_set_aside(&database(app), back.file_id).map_err(|error| error.to_string())?;
    check(left.is_empty(), "the line is still listed as set aside")?;
    Ok("back at the end of the file, reviewed, with its translation".into())
}

// ---------------------------------------------------------------------------
// H-19: keep a card for each character
// ---------------------------------------------------------------------------

/// A V2 card as SillyTavern writes one: the fields repeated at the top level
/// for V1 readers, four-space indentation, and things HouseCat has no field
/// for: `extensions`, a `character_book`, unknown keys in and beside `data`,
/// an escape and a number written the long way.
const MIKA_CARD: &str = r#"{
    "name": "Mika",
    "description": "Second-year. Sora's oldest friend.",
    "personality": "Brash, quick, teases Sora.",
    "mes_example": "<START>\n{{char}}: 考えすぎだって！",
    "fav": false,
    "talkativeness": "0.5",
    "spec": "chara_card_v2",
    "spec_version": "2.0",
    "data": {
        "name": "Mika",
        "description": "Second-year. Sora's oldest friend.",
        "personality": "Brash, quick, teases Sora.",
        "mes_example": "<START>\n{{char}}: 考えすぎだって！",
        "creator_notes": "café scenes only",
        "tags": ["lantern-street", "lead"],
        "extensions": {
            "depth_prompt": { "depth": 4, "prompt": "Stay terse.", "role": "system" },
            "world": "Lantern Street"
        },
        "character_book": {
            "name": "Lantern Street",
            "entries": [
                { "keys": ["Sora"], "content": "Mika's oldest friend.", "enabled": true, "insertion_order": 100 },
                { "keys": ["festival"], "content": "Held on the last night of summer.", "enabled": true, "insertion_order": 1.0e2 }
            ]
        },
        "x_studio_build": 7,
        "nickname": null
    }
}
"#;
const MIKA_PERSONALITY: &str = "Brash, quick, teases Sora.";
const MIKA_ADDED: &str = " Avoids keigo, uses じゃん.";
const MIKA_NOTE: &str = "Added: avoids keigo, uses じゃん.";
/// The card inside the PNG fixture.
const SORA_CARD: &str = r#"{"spec":"chara_card_v2","spec_version":"2.0","data":{"name":"Sora","description":"Quiet first-year.","personality":"Soft-spoken, drops sentence endings.","extensions":{"depth_prompt":{"depth":2,"prompt":"Trail off."}},"x_studio_build":7}}"#;
const SORA_ADDED: &str = " Reads on the roof.";

fn cards_dir(dir: &Path) -> PathBuf {
    dir.join("cards")
}

/// Hold Control and Shift, press `key`, release all three.
fn control_shift(app: &App, key: &str) {
    let control: SharedString = Key::Control.into();
    let shift: SharedString = Key::Shift.into();
    let seen_before = app.window.get_last_key_count();
    key_event(app, control.clone(), true);
    key_event(app, shift.clone(), true);
    key_event(app, key.into(), true);
    let reached = app.window.get_last_key_count() != seen_before;
    let control_seen = reached.then(|| app.window.get_last_key_control());
    foreground::record_control_chord(&format!("Shift+{key}"), reached, control_seen);
    key_event(app, key.into(), false);
    key_event(app, shift, false);
    key_event(app, control, false);
}

fn view_focus(app: &App) -> String {
    app.window.get_characters_focus().to_string()
}

/// Press Tab until the view's control called `wanted` has the keyboard, at
/// most `limit` times. Returns the named controls passed on the way,
/// `wanted` included; a stop with no name (a button) is recorded as "".
fn tab_to(app: &App, wanted: &str, limit: usize) -> Result<Vec<String>, String> {
    let mut passed = Vec::new();
    for _ in 0..limit {
        press(app, Key::Tab);
        passed.push(view_focus(app));
        if passed.last().is_some_and(|name| name == wanted) {
            return Ok(passed);
        }
    }
    Err(format!("{limit} Tab presses did not reach {wanted}; they passed {passed:?}"))
}

/// The self-test project's cards as the database holds them.
fn stored_cards(app: &App) -> Result<Vec<housecat_core::models::CharacterCard>, String> {
    let workspace = app.workspace.borrow();
    let project = workspace.current_project().ok_or("no project is open")?;
    housecat_core::db::CharacterCardRepository::new(&workspace.database())
        .list_cards(&project.id)
        .map_err(|error| error.to_string())
}

fn stored_card(app: &App, name: &str) -> Result<housecat_core::models::CharacterCard, String> {
    stored_cards(app)?
        .into_iter()
        .find(|card| card.data.name == name)
        .ok_or_else(|| format!("no card named {name} is stored"))
}

fn stored_revisions(app: &App, name: &str) -> Result<Vec<(u32, Option<String>)>, String> {
    let card = stored_card(app, name)?;
    Ok(housecat_core::db::CharacterCardRepository::new(&database(app))
        .list_revisions(&card.id)
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|revision| (revision.revision, revision.note))
        .collect())
}

/// Focus the export field by its shortcut, replace what is in it with `path`
/// and press Enter. Returns what the view said.
fn export_by_keys(app: &App, path: &Path) -> Result<String, String> {
    chord(app, Key::Control, "e");
    check(view_focus(app) == "export-path", format!("Ctrl+E left the keyboard on {:?}", view_focus(app)))?;
    chord(app, Key::Control, "a");
    type_text(app, &path.to_string_lossy());
    check(
        app.window.get_card_export_path() == path.to_string_lossy().as_ref(),
        format!("the export field holds {:?}", app.window.get_card_export_path()),
    )?;
    press(app, Key::Return);
    let said = app.window.get_card_export_result().to_string();
    check(!app.window.get_card_export_failed(), format!("the export was refused: {said}"))?;
    check(path.is_file(), format!("no file was written; the view says {said:?}"))?;
    Ok(said)
}

fn open_characters(app: &App, _dir: &Path) -> Result<String, String> {
    // Leave the target editor first, as a person would.
    press(app, Key::Escape);
    check(!app.window.get_characters_open(), "the Characters view was open before it was asked for")?;
    control_shift(app, "C");
    check(app.window.get_characters_open(), "Ctrl+Shift+C did not open the Characters view")?;
    check(app.window.get_cards().row_count() == 0, "a project with no cards lists some")?;
    check(stored_cards(app)?.is_empty(), "the database already holds cards")?;
    check(view_focus(app) == "cards", format!("the keyboard is on {:?}, expected the card list", view_focus(app)))?;
    Ok("an empty card list with the keyboard on it".into())
}

fn open_palette_in_view(app: &App, _dir: &Path) -> Result<String, String> {
    // No Escape first: in this view Escape goes back to the translation.
    chord(app, Key::Control, "k");
    Ok("Ctrl+K".into())
}

fn find_card_import_command(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Import a character card");
    Ok("typed the command's name".into())
}

fn open_card_import_form(app: &App, dir: &Path) -> Result<String, String> {
    form_opens(app, "Import a character card")?;
    let fields: Vec<String> =
        app.window.get_action_form_fields().iter().map(|field| field.name.to_string()).collect();
    check(fields == ["path"], format!("the form asks for {fields:?}"))?;
    std::fs::create_dir_all(cards_dir(dir)).map_err(|error| error.to_string())?;
    std::fs::write(cards_dir(dir).join("mika.json"), MIKA_CARD).map_err(|error| error.to_string())?;
    Ok("one field: path (the open project is not asked for)".into())
}

fn import_json_card(app: &App, dir: &Path) -> Result<String, String> {
    type_text(app, &cards_dir(dir).join("mika.json").to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed(), format!("the import was refused: {said}"))?;
    check(said.starts_with("Done"), format!("the form says {said:?}"))?;
    let card = stored_card(app, "Mika")?;
    check(card.revision == 1, format!("the imported card is at revision {}", card.revision))?;
    check(card.data.personality == MIKA_PERSONALITY, format!("stored personality {:?}", card.data.personality))?;
    check(card.data.creator_notes == "café scenes only", format!("stored notes {:?}", card.data.creator_notes))?;
    check(
        card.data.extensions.contains_key("depth_prompt") && card.data.extra.contains_key("character_book"),
        "the extensions or the character book were not stored",
    )?;
    check(app.window.get_characters_open(), "the Characters view is not showing after the import")?;
    check(app.card_names() == ["Mika"], format!("the view lists {:?}", app.card_names()))?;
    let row = app.window.get_cards().row_data(0).ok_or("no card row")?;
    check(row.detail == "r1 · imported from JSON", format!("the card row says {:?}", row.detail))?;
    check(app.window.get_card_fields().personality == MIKA_PERSONALITY, "the editor does not show the card")?;
    let kept = app.window.get_card_kept().to_string();
    check(
        kept == "extensions.depth_prompt · extensions.world · character_book (2 entries) · 2 unknown keys",
        format!("the view says it keeps {kept:?}"),
    )?;
    Ok(format!("Mika, r1; kept as imported: {kept}"))
}

fn close_card_form(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Escape);
        }
        if app.window.get_action_form_open() {
            return Err(format!("{WAIT}the form is still open"));
        }
    }
    app.selftest_flag.set(false);
    check(app.window.get_characters_open(), "closing the form also closed the Characters view")?;
    if view_focus(app) != "cards" {
        return Err(format!("{WAIT}the keyboard is on {:?}, not the card list", view_focus(app)));
    }
    Ok("Escape; the view stays, with the keyboard on the card list".into())
}

/// The form was opened from the Import card button, so closing it gives the
/// keyboard back to that button, not to the list.
fn close_card_form_from_the_button(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Escape);
        }
        if app.window.get_action_form_open() {
            return Err(format!("{WAIT}the form is still open"));
        }
    }
    app.selftest_flag.set(false);
    check(app.window.get_characters_open(), "closing the form also closed the Characters view")?;
    Ok("Escape".into())
}

fn focus_returned_to_the_button(app: &App, _dir: &Path) -> Result<String, String> {
    check(view_focus(app).is_empty(), format!("the keyboard is on {:?}, expected a button", view_focus(app)))?;
    press(app, Key::Backtab);
    check(view_focus(app).is_empty(), format!("one Shift+Tab landed on {:?}, expected New card", view_focus(app)))?;
    press(app, Key::Backtab);
    check(view_focus(app) == "cards", format!("two Shift+Tabs landed on {:?}, expected the card list", view_focus(app)))?;
    Ok("Shift+Tab, Shift+Tab: New card, then the card list".into())
}

fn export_untouched_card(app: &App, dir: &Path) -> Result<String, String> {
    let out = cards_dir(dir).join("mika-untouched.json");
    let said = export_by_keys(app, &out)?;
    let written = std::fs::read(&out).map_err(|error| error.to_string())?;
    check(
        written == MIKA_CARD.as_bytes(),
        format!("the export is not the imported file ({} bytes against {})", written.len(), MIKA_CARD.len()),
    )?;
    let source = std::fs::read(cards_dir(dir).join("mika.json")).map_err(|error| error.to_string())?;
    check(source == MIKA_CARD.as_bytes(), "the import or the export changed the source file")?;
    check(said.contains("byte for byte"), format!("the view says {said:?}"))?;
    Ok(format!("{} bytes, identical to the source; the view says: {said}", written.len()))
}

fn edit_personality(app: &App, _dir: &Path) -> Result<String, String> {
    control_shift(app, "C");
    check(view_focus(app) == "cards", format!("Ctrl+Shift+C left the keyboard on {:?}", view_focus(app)))?;
    press(app, Key::Return);
    check(view_focus(app) == "name", format!("Enter on the card left the keyboard on {:?}", view_focus(app)))?;
    let passed = tab_to(app, "personality", 6)?;
    check(passed == ["tags", "description", "personality"], format!("Tab from Name passed {passed:?}"))?;
    chord(app, Key::Control, Key::End);
    type_text(app, MIKA_ADDED);
    let shown = app.window.get_card_fields().personality.to_string();
    check(shown == format!("{MIKA_PERSONALITY}{MIKA_ADDED}"), format!("the field holds {shown:?}"))?;
    let card = stored_card(app, "Mika")?;
    check(card.revision == 1 && card.data.personality == MIKA_PERSONALITY, "the edit was stored before it was saved")?;
    Ok("Enter, Tab ×3, Ctrl+End, then the sentence typed".into())
}

fn save_with_a_note(app: &App, _dir: &Path) -> Result<String, String> {
    let passed = tab_to(app, "note", 14)?;
    let expected = [
        "mes_example",
        "creator_notes",
        "scenario",
        "first_mes",
        "system_prompt",
        "post_history_instructions",
        "creator",
        "character_version",
        "note",
    ];
    check(passed == expected, format!("Tab from Personality passed {passed:?}"))?;
    check(app.window.get_card_save_label() == "Save as r2", format!("the button says {:?}", app.window.get_card_save_label()))?;
    type_text(app, MIKA_NOTE);
    check(app.window.get_card_save_note() == MIKA_NOTE, format!("the note field holds {:?}", app.window.get_card_save_note()))?;
    press(app, Key::Return);
    let said = app.window.get_card_save_result().to_string();
    check(!app.window.get_card_save_failed(), format!("the save was refused: {said}"))?;
    check(said.starts_with("Saved as r2"), format!("the view says {said:?}"))?;
    Ok(format!("{} Tab stops, the note typed, Enter: {said}", passed.len()))
}

fn revision_two_is_stored(app: &App, _dir: &Path) -> Result<String, String> {
    let card = stored_card(app, "Mika")?;
    check(card.revision == 2, format!("the card is at revision {}", card.revision))?;
    check(
        card.data.personality == format!("{MIKA_PERSONALITY}{MIKA_ADDED}"),
        format!("stored personality {:?}", card.data.personality),
    )?;
    check(
        card.data.extensions.contains_key("depth_prompt")
            && card.data.extra.get("x_studio_build") == Some(&serde_json::json!(7))
            && card.data.tags == ["lantern-street", "lead"],
        "the save lost a field it was not asked to change",
    )?;
    let revisions = stored_revisions(app, "Mika")?;
    check(
        revisions == [(2, Some(MIKA_NOTE.to_string())), (1, None)],
        format!("the stored revisions are {revisions:?}"),
    )?;
    let listed: Vec<String> = app.window.get_card_revisions().iter().map(|entry| entry.title.to_string()).collect();
    check(
        listed == [format!("r2  {MIKA_NOTE}"), "r1  First revision".to_string()],
        format!("the revision list shows {listed:?}"),
    )?;
    check(app.window.get_card_revision() == "r2", format!("the title says {:?}", app.window.get_card_revision()))?;
    check(app.window.get_card_save_label() == "Save as r3", format!("the button says {:?}", app.window.get_card_save_label()))?;
    check(app.window.get_card_save_note().is_empty(), "the note field was not cleared")?;
    let row = app.window.get_cards().row_data(0).ok_or("no card row")?;
    check(row.detail == "r2 · imported from JSON", format!("the card row says {:?}", row.detail))?;
    Ok(format!("r2 \"{MIKA_NOTE}\" above r1; every other field as imported"))
}

fn saving_nothing_makes_no_revision(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, "s");
    let said = app.window.get_card_save_result().to_string();
    check(said.starts_with("Nothing has changed since r2"), format!("the view says {said:?}"))?;
    let revisions = stored_revisions(app, "Mika")?;
    check(revisions.len() == 2, format!("{} revisions after saving nothing", revisions.len()))?;
    Ok(format!("Ctrl+S: {said}"))
}

fn compare_shows_the_edit(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, "r");
    check(view_focus(app) == "revisions", format!("Ctrl+R left the keyboard on {:?}", view_focus(app)))?;
    check(app.window.get_current_card_revision() == 0, "the newest revision is not the one selected")?;
    check(
        app.window.get_card_compare_label() == "Compare r1 and r2",
        format!("the button says {:?}", app.window.get_card_compare_label()),
    )?;
    // Down and back up: the selection moves by keys, and r1 has nothing before it.
    press(app, Key::DownArrow);
    check(app.window.get_current_card_revision() == 1, "Down did not move to r1")?;
    check(app.window.get_card_compare_label().is_empty(), "r1 offers a compare with nothing")?;
    press(app, Key::UpArrow);
    press(app, Key::Return);
    let rows: Vec<(String, String, String)> = app
        .window
        .get_card_differences()
        .iter()
        .map(|row| (row.field.to_string(), row.before.to_string(), row.after.to_string()))
        .collect();
    check(
        rows == [("personality".to_string(), MIKA_PERSONALITY.to_string(), format!("{MIKA_PERSONALITY}{MIKA_ADDED}"))],
        format!("the compare shows {rows:?}"),
    )?;
    let title = app.window.get_card_compare_title().to_string();
    check(title == "r1 → r2: 1 field differs", format!("the compare is titled {title:?}"))?;
    Ok(format!("{title}: personality"))
}

fn export_edited_card(app: &App, dir: &Path) -> Result<String, String> {
    let out = cards_dir(dir).join("mika-edited.json");
    let said = export_by_keys(app, &out)?;
    let written = std::fs::read_to_string(&out).map_err(|error| error.to_string())?;
    // The imported text with the one value replaced, in `data` and in its
    // top-level copy. Everything else is the other tool's bytes.
    let was = format!("\"{MIKA_PERSONALITY}\"");
    let now = format!("\"{MIKA_PERSONALITY}{MIKA_ADDED}\"");
    check(MIKA_CARD.matches(&was).count() == 2, "the fixture does not hold the value twice")?;
    check(
        written == MIKA_CARD.replace(&was, &now),
        format!("the edited export is not the source with one value replaced:\n{written}"),
    )?;
    // The same, as values: only `personality` differs, and nothing HouseCat
    // does not know was dropped or added.
    let source: serde_json::Value = serde_json::from_str(MIKA_CARD).map_err(|error| error.to_string())?;
    let exported: serde_json::Value = serde_json::from_str(&written).map_err(|error| error.to_string())?;
    let mut expected = source.clone();
    expected["personality"] = serde_json::json!(format!("{MIKA_PERSONALITY}{MIKA_ADDED}"));
    expected["data"]["personality"] = expected["personality"].clone();
    check(exported == expected, "the edited export differs from the source in more than the edited field")?;
    for kept in ["extensions", "character_book", "x_studio_build", "nickname"] {
        check(exported["data"].get(kept) == source["data"].get(kept), format!("{kept} was not kept"))?;
    }
    check(
        exported["fav"] == source["fav"] && exported["talkativeness"] == source["talkativeness"],
        "a top-level key was not kept",
    )?;
    check(!written.contains("housecat"), "HouseCat's own record leaked into the export")?;
    check(said.contains("only the edited fields changed"), format!("the view says {said:?}"))?;
    Ok(format!("{} bytes: the source with \"personality\" replaced in both places; {said}", written.len()))
}

/// A card PNG: a real 2×2 image with a comment chunk, and the card embedded
/// by the same core function a PNG export uses.
fn write_png_card(path: &Path) -> Result<Vec<u8>, String> {
    let mut plain = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut plain, 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .add_text_chunk("Comment".to_string(), "painted in a hurry".to_string())
            .map_err(|error| error.to_string())?;
        let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
        writer
            .write_image_data(&[200, 80, 60, 255, 60, 200, 80, 255, 80, 60, 200, 255, 20, 20, 20, 255])
            .map_err(|error| error.to_string())?;
    }
    let card = housecat_core::parser::parse_card_json(SORA_CARD).map_err(|error| error.to_string())?;
    let bytes = housecat_core::parser::embed_card_in_png(&plain, &card).map_err(|error| error.to_string())?;
    std::fs::write(path, &bytes).map_err(|error| error.to_string())?;
    Ok(bytes)
}

/// The chunks of a PNG that are not a character card: type and data.
fn image_chunks(png: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut at = 8;
    while at + 12 <= png.len() {
        let length = u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]) as usize;
        if at + 12 + length > png.len() {
            break;
        }
        let kind = String::from_utf8_lossy(&png[at + 4..at + 8]).to_string();
        let data = png[at + 8..at + 8 + length].to_vec();
        if !(kind == "tEXt" && (data.starts_with(b"chara\0") || data.starts_with(b"ccv3\0"))) {
            found.push((kind, data));
        }
        at += 12 + length;
    }
    found
}

/// Tab from the card list to the Import card button and press Enter. The
/// path is typed in the next step, once the form's field has the keyboard.
fn open_import_from_the_button(app: &App, dir: &Path) -> Result<String, String> {
    let source = cards_dir(dir).join("sora.png");
    if !app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            write_png_card(&source)?;
            control_shift(app, "C");
            check(view_focus(app) == "cards", format!("the keyboard is on {:?}", view_focus(app)))?;
            // New card, then Import card: two stops after the list.
            press(app, Key::Tab);
            press(app, Key::Tab);
            check(
                view_focus(app).is_empty(),
                format!("two Tabs from the list landed on {:?}, expected a button", view_focus(app)),
            )?;
            press(app, Key::Return);
        }
        if !app.window.get_action_form_open() {
            return Err(format!("{WAIT}the import form has not opened"));
        }
    }
    if !app.selftest_flag.replace(false) {
        return Err("the import form was open before Import card was pressed".into());
    }
    check(
        app.window.get_action_form_title() == "Import a character card",
        format!("Enter on the second button opened {:?}", app.window.get_action_form_title()),
    )?;
    Ok("Tab, Tab, Enter: the import form".into())
}

fn import_png_card(app: &App, dir: &Path) -> Result<String, String> {
    let source = cards_dir(dir).join("sora.png");
    type_text(app, &source.to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed(), format!("the import was refused: {said}"))?;
    check(said.starts_with("Done"), format!("the form says {said:?}"))?;
    let card = stored_card(app, "Sora")?;
    check(card.revision == 1, format!("the PNG card is at revision {}", card.revision))?;
    check(
        card.avatar_path.as_deref() == Some(source.to_string_lossy().as_ref()),
        format!("the card's avatar is {:?}", card.avatar_path),
    )?;
    check(card.data.extra.contains_key("x_studio_build"), "the PNG card's unknown key was not stored")?;
    check(app.card_names() == ["Mika", "Sora"], format!("the view lists {:?}", app.card_names()))?;
    check(app.window.get_card_title() == "Sora", format!("the editor shows {:?}", app.window.get_card_title()))?;
    let row = app.window.get_cards().row_data(1).ok_or("no second card row")?;
    check(row.detail == "r1 · imported from PNG", format!("the card row says {:?}", row.detail))?;
    Ok("the path typed, Enter: Sora, r1, its file as the avatar".into())
}

fn export_untouched_png(app: &App, dir: &Path) -> Result<String, String> {
    let out = cards_dir(dir).join("sora-untouched.png");
    let said = export_by_keys(app, &out)?;
    let source = std::fs::read(cards_dir(dir).join("sora.png")).map_err(|error| error.to_string())?;
    let written = std::fs::read(&out).map_err(|error| error.to_string())?;
    check(
        written == source,
        format!("the PNG export is not the imported file ({} bytes against {})", written.len(), source.len()),
    )?;
    check(said.contains("byte for byte"), format!("the view says {said:?}"))?;
    Ok(format!("{} bytes, identical to the source", written.len()))
}

fn export_edited_png(app: &App, dir: &Path) -> Result<String, String> {
    control_shift(app, "C");
    press(app, Key::Return);
    let passed = tab_to(app, "description", 4)?;
    check(passed == ["tags", "description"], format!("Tab from Name passed {passed:?}"))?;
    chord(app, Key::Control, Key::End);
    type_text(app, SORA_ADDED);
    chord(app, Key::Control, "s");
    let saved = app.window.get_card_save_result().to_string();
    check(!app.window.get_card_save_failed() && saved.starts_with("Saved as r2"), format!("the view says {saved:?}"))?;
    let revisions = stored_revisions(app, "Sora")?;
    check(revisions == [(2, None), (1, None)], format!("the stored revisions are {revisions:?}"))?;

    let out = cards_dir(dir).join("sora-edited.png");
    let said = export_by_keys(app, &out)?;
    let source = std::fs::read(cards_dir(dir).join("sora.png")).map_err(|error| error.to_string())?;
    let written = std::fs::read(&out).map_err(|error| error.to_string())?;
    check(written != source, "the edited PNG is the unedited file")?;
    let kept = image_chunks(&written);
    check(kept == image_chunks(&source), "a chunk that is not the card changed")?;
    let kinds: Vec<&str> = kept.iter().map(|(kind, _)| kind.as_str()).collect();
    check(
        kinds.first() == Some(&"IHDR") && kinds.contains(&"IDAT") && kinds.contains(&"tEXt") && kinds.last() == Some(&"IEND"),
        format!("the image chunks are {kinds:?}"),
    )?;
    let held = housecat_core::parser::extract_card_from_png(&written).map_err(|error| error.to_string())?;
    check(
        held.description == format!("Quiet first-year.{SORA_ADDED}"),
        format!("the PNG holds description {:?}", held.description),
    )?;
    check(
        held.personality == "Soft-spoken, drops sentence endings."
            && held.extensions.get("depth_prompt").and_then(|prompt| prompt.get("prompt"))
                == Some(&serde_json::json!("Trail off."))
            && held.extra.get("x_studio_build") == Some(&serde_json::json!(7))
            && !held.extensions.contains_key("housecat"),
        "the PNG's card lost a field, or carries HouseCat's own record",
    )?;
    Ok(format!(
        "chunks {} kept byte for byte; the card inside has the edit and its unknown fields; {said}",
        kinds.join(" ")
    ))
}

fn escape_returns_to_translation(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_characters_open() {
        if !app.selftest_flag.replace(true) {
            control_shift(app, "C");
            press(app, Key::Return);
            check(view_focus(app) == "name", format!("the keyboard is on {:?}", view_focus(app)))?;
            press(app, Key::End);
            type_text(app, "x");
            press(app, Key::Escape);
            check(app.window.get_characters_open(), "Escape left the view with an unsaved edit")?;
            let said = app.window.get_card_save_result().to_string();
            check(app.window.get_card_save_failed() && said.contains("not saved"), format!("the view says {said:?}"))?;
            press(app, Key::Backspace);
            press(app, Key::Escape);
        }
        if app.window.get_characters_open() {
            return Err(format!("{WAIT}the Characters view is still open"));
        }
    }
    app.selftest_flag.set(false);
    let card = stored_card(app, "Sora")?;
    check(card.revision == 2 && card.data.name == "Sora", "the refused Escape or the undone edit changed the card")?;
    if !app.window.get_grid_focused() {
        return Err(format!("{WAIT}the segment grid does not have the keyboard"));
    }
    Ok("refused with one unsaved letter; after Backspace, Escape goes back to the grid".into())
}

// ---------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------

/// Create the scratch data a run works on and return the database path.
/// Refuses a folder that is not empty or that lies inside the real
/// application's data folders.
pub fn prepare(dir: &Path) -> Result<PathBuf, String> {
    if dir.exists() {
        let occupied = std::fs::read_dir(dir).map_err(|error| error.to_string())?.next().is_some();
        if occupied {
            return Err(format!("{} is not empty; a self-test needs an empty folder of its own", dir.display()));
        }
    }
    // Checked before anything is created (a refused run must not leave even
    // an empty folder in the real data), and again on the resolved path, in
    // case a link leads there.
    let real = housecat_core::init::real_data_roots();
    let refuse_real = |path: &Path| -> Result<(), String> {
        match housecat_core::init::first_path_inside(&[path.to_path_buf()], &real) {
            Some((path, root)) => Err(format!(
                "{} is inside the real data folder {}; a self-test never runs there",
                path.display(),
                root.display()
            )),
            None => Ok(()),
        }
    };
    let absolute = std::path::absolute(dir).map_err(|error| error.to_string())?;
    refuse_real(&absolute)?;
    let existed = absolute.exists();
    std::fs::create_dir_all(&absolute).map_err(|error| error.to_string())?;
    let dir = absolute.canonicalize().map_err(|error| error.to_string())?;
    if let Err(refusal) = refuse_real(&dir) {
        if !existed {
            let _ = std::fs::remove_dir(&absolute);
        }
        return Err(refusal);
    }

    let db_path = dir.join("housecat.db");
    let db = housecat_core::init::initialize_database(Some(db_path.clone())).map_err(|error| error.to_string())?;
    let project_dir = dir.join("project");
    std::fs::create_dir_all(&project_dir).map_err(|error| error.to_string())?;
    let project = Project::new(
        "Self-test".into(),
        LanguageCode::new("ja").map_err(|error| error.to_string())?,
        LanguageCode::new("en").map_err(|error| error.to_string())?,
        project_dir.clone(),
    );
    ProjectRepository::new(&db).create_project(&project).map_err(|error| error.to_string())?;
    let scene = project_dir.join("scene.txt");
    std::fs::write(&scene, SCENE).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &scene, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    let ui = project_dir.join("ui.json");
    std::fs::write(&ui, UI_STRINGS).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &ui, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    let strings = project_dir.join("strings.json");
    std::fs::write(&strings, STRINGS).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &strings, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    Ok(db_path)
}

/// Whether `journey` was asked for. No ids means every journey.
fn wanted(only: &[String], journey: &str) -> bool {
    only.is_empty() || only.iter().any(|id| id.eq_ignore_ascii_case(journey))
}

/// Check the ids on the command line against the journeys this binary has.
pub fn unknown_journeys(only: &[String]) -> Vec<String> {
    only.iter()
        .filter(|id| !JOURNEY_NAMES.iter().any(|(known, _)| id.eq_ignore_ascii_case(known)))
        .cloned()
        .collect()
}

struct Run {
    lines: Vec<String>,
    /// One entry per finished step: its journey and whether it passed.
    results: Vec<(&'static str, bool)>,
    next: usize,
    waits: usize,
}

/// Run the steps on a timer and quit the event loop when they are done.
/// `failed` is set if any journey that was asked for did not pass.
pub fn run(app: Rc<App>, dir: PathBuf, only: Vec<String>, failed: Rc<Cell<bool>>) {
    // Steps stop at the last journey asked for; everything before it still
    // runs, because it builds the state that journey starts from.
    let last = STEPS.iter().rposition(|step| wanted(&only, step.journey)).map_or(0, |index| index + 1);
    let state = Rc::new(RefCell::new(Run { lines: Vec::new(), results: Vec::new(), next: 0, waits: 0 }));
    // Watch the foreground for the whole run; see `foreground`.
    let watch = Rc::new(Timer::default());
    foreground::poll();
    watch.start(TimerMode::Repeated, Duration::from_millis(25), foreground::poll);
    let timer = Rc::new(Timer::default());
    let keep = (timer.clone(), watch);
    timer.start(TimerMode::Repeated, TICK, move || {
        let _held = &keep;
        let mut run = state.borrow_mut();
        if run.next < last {
            let index = run.next;
            let step = &STEPS[index];
            let outcome = (step.run)(&app, &dir);
            if let Err(message) = &outcome {
                if message.starts_with(WAIT) && run.waits < MAX_WAITS {
                    run.waits += 1;
                    return;
                }
            }
            run.waits = 0;
            let shot = dir.join(format!("{:02}-{}.png", index + 1, step.journey));
            let shot_note = match crate::write_snapshot(&app.window, &shot) {
                Ok(()) => String::new(),
                Err(error) => format!(" (no screenshot: {error})"),
            };
            let (passed, detail) = match outcome {
                Ok(detail) => (true, detail),
                Err(message) => (false, message.trim_start_matches(WAIT).to_string()),
            };
            // On a failure, say what the window last handed to the editor or
            // the grid. A chord the shell's shortcuts took never gets there;
            // one that arrived with Control not set did, and shows here as
            // "control no". That tells a dropped shortcut from a modifier the
            // window stopped believing was held.
            let key_note = if passed {
                String::new()
            } else {
                let text = app.window.get_last_key_text();
                let codes: Vec<String> = text.chars().map(|c| format!("U+{:04X}", c as u32)).collect();
                format!(
                    " [last key handed to the editor or grid: {} (control {}), {} so far; focus: {}]",
                    if codes.is_empty() { "none".to_string() } else { codes.join(" ") },
                    if app.window.get_last_key_control() { "yes" } else { "no" },
                    app.window.get_last_key_count(),
                    if app.window.get_target_focused() {
                        "target editor"
                    } else if app.window.get_grid_focused() {
                        "grid"
                    } else {
                        "neither the editor nor the grid"
                    },
                ) + &foreground::note()
            };
            run.lines.push(format!(
                "{:02} {} {} {}: {}{}{}",
                index + 1,
                if passed { "ok  " } else { "FAIL" },
                step.journey,
                step.name,
                detail,
                key_note,
                shot_note
            ));
            run.results.push((step.journey, passed));
            run.next += 1;
            // A failed step leaves the window in an unknown state: the steps
            // after it would fail for the wrong reason, so stop here and
            // report them as not run.
            if !passed {
                run.next = last.max(run.next);
                for skipped in &STEPS[index + 1..last] {
                    run.lines.push(format!("-- skip {} {}", skipped.journey, skipped.name));
                    run.results.push((skipped.journey, false));
                }
            }
            return;
        }

        // Done: the journeys, then the verdict.
        let mut passed_count = 0;
        let mut asked = 0;
        let mut journey_lines = Vec::new();
        for (id, name) in JOURNEY_NAMES {
            if !wanted(&only, id) {
                continue;
            }
            asked += 1;
            let steps: Vec<bool> = run.results.iter().filter(|(journey, _)| journey == id).map(|(_, ok)| *ok).collect();
            let passed = !steps.is_empty() && steps.iter().all(|ok| *ok);
            if passed {
                passed_count += 1;
            }
            journey_lines.push(format!("{id} {} {name} ({} steps)", if passed { "pass" } else { "FAIL" }, steps.len()));
        }
        let verdict = format!("{passed_count} of {asked} journeys passed");
        let mut report = run.lines.join("\n");
        report.push_str("\n\n");
        report.push_str(&journey_lines.join("\n"));
        report.push_str("\n\n");
        report.push_str(&verdict);
        report.push('\n');
        if let Err(error) = std::fs::write(dir.join("report.txt"), &report) {
            eprintln!("housecat-slint: could not write the report: {error}");
        }
        eprint!("{report}");
        failed.set(passed_count != asked || asked == 0);
        app.flush();
        let _ = slint::quit_event_loop();
    });
}
