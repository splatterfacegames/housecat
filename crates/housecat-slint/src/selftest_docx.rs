//! H-04 for a Word document: import, translate a tagged line in the grid,
//! export through the preserved engine, all by keys.
//!
//! The line is typed as a translator types it: F9 puts the opening tag
//! back, then the text, then F9 for the rest. The stored target is that
//! display form, and "Export this file" authors the document's target graph
//! from it. The byte-level guarantees (untouched members and paragraphs,
//! run formatting, reimport) are in core's `docx_delivery` tests; this checks
//! that the window gets there.

use std::path::{Path, PathBuf};

use housecat_core::db::SegmentRepository;
use housecat_core::parser::{BilingualParser, DocxParser};
use slint::platform::Key;
use slint::Model;

use crate::selftest::{chord, check, form_opens, form_ready, press, type_text, Step};
use crate::App;

const DOCX: &[u8] = include_bytes!("../../../tests/fixtures/docx-target-graph/target-graph.docx");
const NAME: &str = "letter.docx";
const MARKER: &str = "Translated by keys";

pub fn steps() -> Vec<Step> {
    vec![
        Step::new("H-04", "Word: Ctrl+K opens the command palette", crate::selftest::open_palette),
        Step::new("H-04", "Word: typing finds the import command", crate::selftest::find_import_command),
        Step::new("H-04", "Word: Enter opens the import form", import_form),
        Step::new("H-04", "Word: a Word document comes in", import_docx),
        Step::new("H-04", "Word: Escape closes the form", crate::selftest_corpus::close_form),
        Step::new("H-04", "Word: a tagged line is translated in the grid with F9 and confirmed", translate_line),
        Step::new("H-04", "Word: Ctrl+K opens the command palette", crate::selftest::open_palette),
        Step::new("H-04", "Word: typing finds the export command", crate::selftest::find_export_command),
        Step::new("H-04", "Word: Enter opens the export form", export_form),
        Step::new("H-04", "Word: the translated document is exported and reads back with the translation", export_docx),
        Step::new("H-04", "Word: Escape closes the form", crate::selftest_corpus::close_form),
    ]
}

fn source_path(dir: &Path) -> PathBuf {
    dir.join("project").join(NAME)
}

fn delivered(dir: &Path) -> PathBuf {
    dir.join("delivered").join(NAME)
}

fn import_form(app: &App, dir: &Path) -> Result<String, String> {
    form_opens(app, "Import a file")?;
    std::fs::create_dir_all(dir.join("project")).map_err(|error| error.to_string())?;
    std::fs::write(source_path(dir), DOCX).map_err(|error| error.to_string())?;
    Ok(format!("{} bytes of Word document", DOCX.len()))
}

fn import_docx(app: &App, dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    chord(app, Key::Control, "a");
    type_text(app, &source_path(dir).to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    Ok(format!("{} lines", segments(app)?.len()))
}

fn segments(app: &App) -> Result<Vec<housecat_core::models::Segment>, String> {
    let workspace = app.workspace.borrow();
    let file = workspace.files.iter().find(|file| file.filename == NAME).ok_or("the Word document is not in the project")?;
    SegmentRepository::new(&workspace.database()).list_segments_by_file(&file.id).map_err(|error| error.to_string())
}

/// The first body line with text slots and no code, which the
/// engine says can be written. (The fixture also holds paragraphs it keeps
/// locked on purpose, crossed bookmarks for one; those refuse any edit.)
fn line(app: &App) -> Result<usize, String> {
    use housecat_core::parser::docx::{DocxArchiveLimits, DocxPreservedDocument};
    let document = DocxPreservedDocument::parse(DOCX, DocxArchiveLimits::default()).map_err(|error| error.to_string())?;
    let set = document.target_skeletons_v1().map_err(|error| error.to_string())?;
    segments(app)?
        .iter()
        .position(|segment| {
            let Ok(Some(binding)) = housecat_core::services::docx_delivery::segment_unit_binding(segment) else {
                return false;
            };
            let writable = set
                .unit(&binding.part_uri, &binding.paragraph_path)
                .is_ok_and(|skeleton| !skeleton.writable_text_intervals().is_empty());
            binding.part_uri == "word/document.xml"
                && writable
                && segment.source.contains("<g ")
                && !segment.source.contains("<x ")
        })
        .ok_or_else(|| "no writable line with text slots".to_string())
}

fn translate_line(app: &App, _dir: &Path) -> Result<String, String> {
    let index = app
        .window
        .get_files()
        .iter()
        .position(|entry| entry.title == NAME)
        .ok_or("the Word document is not in the file list")?;
    app.window.invoke_file_chosen(index as i32);
    let row = line(app)?;
    app.window.invoke_focus_grid();
    press(app, Key::Home);
    for _ in 0..row {
        press(app, Key::DownArrow);
    }
    check(app.window.get_current_row() == row as i32, format!("Down left row {}", app.window.get_current_row()))?;
    press(app, Key::Return);
    check(app.window.get_target_focused(), "Enter did not reach the target editor")?;
    chord(app, Key::Control, "a");
    // The first slot's opening tag, the text inside it, then every other
    // tag back in order (the later slots stay empty).
    let tags = housecat_core::core::protected_spans(&segments(app)?[row].source).len();
    press(app, Key::F9);
    type_text(app, MARKER);
    for _ in 1..tags {
        press(app, Key::F9);
    }
    chord(app, Key::Control, Key::Return);
    app.flush();
    let stored = &segments(app)?[row];
    check(
        stored.target.starts_with(&format!("<g id=\"1\">{MARKER}</g>")),
        format!("line {} holds {:?}", row + 1, stored.target),
    )?;
    if app.window.get_target_focused() {
        press(app, Key::Escape);
    }
    Ok(format!("line {}: {:?}", row + 1, stored.target))
}

fn export_form(app: &App, dir: &Path) -> Result<String, String> {
    form_opens(app, "Export this file")?;
    std::fs::create_dir_all(dir.join("delivered")).map_err(|error| error.to_string())?;
    Ok("output path, format".into())
}

fn export_docx(app: &App, dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    type_text(app, &delivered(dir).to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    let bytes = std::fs::read(delivered(dir)).map_err(|error| error.to_string())?;
    let before = DocxParser::new().parse_bytes(DOCX).map_err(|error| error.to_string())?;
    let after = DocxParser::new().parse_bytes(&bytes).map_err(|error| error.to_string())?;
    check(before.segments.len() == after.segments.len(), "the delivered document has another number of lines")?;
    let changed: Vec<usize> = (0..before.segments.len())
        .filter(|index| before.segments[*index].source != after.segments[*index].source)
        .collect();
    check(changed.len() == 1, format!("lines changed: {changed:?}"))?;
    check(
        after.segments[changed[0]].source.contains(MARKER),
        format!("the changed line reads {:?}", after.segments[changed[0]].source),
    )?;
    Ok(format!("{} bytes; one line reads {MARKER:?}, every other line as it was", bytes.len()))
}
