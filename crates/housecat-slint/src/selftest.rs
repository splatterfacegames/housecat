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
];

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
fn chord(app: &App, modifier: Key, key: impl Into<SharedString>) {
    let modifier: SharedString = modifier.into();
    let key: SharedString = key.into();
    key_event(app, modifier.clone(), true);
    key_event(app, key.clone(), true);
    key_event(app, key, false);
    key_event(app, modifier, false);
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
    let timer = Rc::new(Timer::default());
    let keep = timer.clone();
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
            run.lines.push(format!(
                "{:02} {} {} {}: {}{}",
                index + 1,
                if passed { "ok  " } else { "FAIL" },
                step.journey,
                step.name,
                detail,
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
