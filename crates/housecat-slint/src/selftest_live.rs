//! A live model through the real window (issues #10 and #12), for H-17 and
//! H-20.
//!
//! With `HOUSECAT_LIVE_MT_ENDPOINT` naming the logging proxy
//! (`checks/live-mt/proxy.py`), the self-test appends these steps. They run
//! after every journey, on the cast the H-22 steps built:
//! - **H-17:** a draft of a line of Hana's with her card, then one without it.
//!   Neither is inserted, and the line is unchanged.
//! - **H-20:** a voice check of Hana's confirmed line. It is advice only, and
//!   the line is unchanged.
//!
//! What the window showed goes to `live-results.json`. What the app sent and
//! what the model answered are in the proxy's log, and `checks/live-mt/judge.py`
//! reads both. Without the variable no step is added.

use std::cell::RefCell;
use std::path::Path;

use housecat_core::db::ProjectRepository;
use slint::platform::Key;

use crate::selftest::{
    cast_segments, check, control_shift, open_named_file, picker_details, picker_go_to, picker_ready, picker_titles,
    press, Step, WAIT,
};
use crate::App;

thread_local! {
    static RESULTS: RefCell<serde_json::Map<String, serde_json::Value>> = RefCell::new(serde_json::Map::new());
}

fn endpoint() -> Option<String> {
    std::env::var("HOUSECAT_LIVE_MT_ENDPOINT").ok().filter(|value| !value.is_empty())
}

pub fn steps() -> Vec<Step> {
    if endpoint().is_none() {
        return Vec::new();
    }
    vec![
        Step::new("H-17", "live: the cast's project and Hana's first line are open; Ctrl+Shift+T", open_draft),
        Step::new("H-17", "live: with Hana's card, a real model drafts the line; Escape inserts nothing", draft_with_card),
        Step::new("H-17", "live: Ctrl+Shift+T again", reopen_draft),
        Step::new("H-17", "live: without the card, a real model drafts the line; Escape inserts nothing", draft_without_card),
        Step::new("H-20", "live: a real model checks Hana's confirmed line; advice only", voice_check),
    ]
}

fn record(key: &str, value: serde_json::Value, dir: &Path) {
    RESULTS.with(|results| {
        let mut results = results.borrow_mut();
        results.insert(key.to_string(), value);
        let _ = std::fs::write(
            dir.join("live-results.json"),
            serde_json::to_string_pretty(&serde_json::Value::Object(results.clone())).unwrap_or_default(),
        );
    });
}

/// Open the project that holds cast.vtt, wherever the journeys left off.
fn open_cast(app: &App) -> Result<(), String> {
    let index = {
        let workspace = app.workspace.borrow();
        let database = workspace.database();
        let repo = ProjectRepository::new(&database);
        workspace
            .projects
            .iter()
            .position(|project| {
                repo.list_files(&project.id).is_ok_and(|files| files.iter().any(|file| file.filename == "cast.vtt"))
            })
            .ok_or("no project holds cast.vtt")?
    };
    app.window.invoke_project_chosen(index as i32);
    open_named_file(app, "cast.vtt")
}

/// Hana's first line: her card is the one the cast steps fill in.
const DRAFT_ROW: usize = 0;
const HANA_ROW: usize = 1;

fn open_draft(app: &App, _dir: &Path) -> Result<String, String> {
    let endpoint = endpoint().ok_or("no live endpoint")?;
    // SAFETY: set on the UI thread before the window reads them; nothing
    // else reads these variables concurrently.
    unsafe {
        std::env::set_var("HOUSECAT_MT_PROVIDER", "openai_compatible");
        std::env::set_var("HOUSECAT_MT_ENDPOINT", &endpoint);
    }
    open_cast(app)?;
    app.window.invoke_focus_grid();
    app.window.invoke_select_row(DRAFT_ROW as i32);
    control_shift(app, "T");
    Ok(format!("line {}, Ctrl+Shift+T, endpoint {endpoint}", DRAFT_ROW + 1))
}

fn reopen_draft(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_focus_grid();
    app.window.invoke_select_row(DRAFT_ROW as i32);
    control_shift(app, "T");
    Ok("Ctrl+Shift+T".into())
}

/// Choose `entry`, wait for the draft, record it, and leave with Escape.
fn draft(app: &App, dir: &Path, entry: &str, key: &str) -> Result<String, String> {
    picker_ready(app)?;
    let before = cast_segments(app)?[DRAFT_ROW].clone();
    let titles = picker_titles(app);
    if titles.iter().any(|title| title.starts_with("Draft")) {
        picker_go_to(app, entry)?;
        press(app, Key::Return);
    }
    let shown = picker_titles(app);
    if shown.iter().any(|title| title.starts_with("Draft")) {
        return Err(format!("{WAIT}no draft yet: {shown:?}"));
    }
    let details = picker_details(app);
    record(
        key,
        serde_json::json!({ "line": before.source, "titles": shown, "details": details, "note": app.window.get_picker_note().to_string() }),
        dir,
    );
    press(app, Key::Escape);
    let after = cast_segments(app)?[DRAFT_ROW].clone();
    check(
        after.target == before.target && after.status == before.status && after.revision == before.revision,
        "the draft changed the line",
    )?;
    Ok(format!("{:?}; the line is unchanged", shown.first().cloned().unwrap_or_default()))
}

fn draft_with_card(app: &App, dir: &Path) -> Result<String, String> {
    // "Draft with " and not "Draft with": the other entry is "Draft without ...".
    draft(app, dir, "Draft with ", "draft_with_card")
}

fn draft_without_card(app: &App, dir: &Path) -> Result<String, String> {
    draft(app, dir, "Draft without", "draft_without_card")
}

fn voice_check(app: &App, dir: &Path) -> Result<String, String> {
    let endpoint = endpoint().ok_or("no live endpoint")?;
    // SAFETY: as above.
    unsafe { std::env::set_var("HOUSECAT_OLLAMA_ENDPOINT", &endpoint) };
    let before = cast_segments(app)?[HANA_ROW].clone();
    check(before.target_present, "Hana's line has no translation to check")?;
    app.window.invoke_select_row(HANA_ROW as i32);
    app.window.invoke_focus_grid();
    control_shift(app, "V");
    let titles = picker_titles(app);
    check(!titles.is_empty(), "no verdict was shown")?;
    let details = picker_details(app);
    record(
        "voice_check",
        serde_json::json!({ "line": before.source, "target": before.target, "titles": titles, "details": details }),
        dir,
    );
    let after = cast_segments(app)?[HANA_ROW].clone();
    check(
        after.target == before.target && after.status == before.status && after.revision == before.revision,
        "the voice check changed the line",
    )?;
    press(app, Key::Escape);
    Ok(format!("{:?}; the line is unchanged", titles[0]))
}
