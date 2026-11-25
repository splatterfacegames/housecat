//! Real-world files through the real window (issue #8), for H-03 and H-04.
//!
//! With `HOUSECAT_FORMAT_CORPUS` naming a folder, the self-test appends these
//! steps for every file in it, in name order:
//! - **H-03:** the file is imported through Ctrl+K and the import form.
//! - **H-04, untouched:** it is opened in the grid and exported through the
//!   export form with nothing changed.
//! - **H-04, translated:** two lines are typed into the grid's editor and
//!   confirmed, and the file is exported again.
//!
//! Every outcome goes to `corpus-results.json` in the self-test folder. The
//! byte comparison is `checks/format-corpus/judge.py`: an untouched export
//! must equal the source, and a translated one may differ only where the two
//! markers went. Without the variable no step is added.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use housecat_core::db::SegmentRepository;
use slint::platform::Key;
use slint::Model;

use crate::selftest::{chord, check, form_opens, form_ready, press, type_text, Step, WAIT};
use crate::App;

/// The ASCII markers typed as translations: plain enough to survive every
/// writer's escaping, so the judge can find them in the bytes.
const MARKERS: [&str; 2] = ["HCX1 corpus", "HCX2 corpus"];

#[derive(Default)]
struct Corpus {
    files: Vec<PathBuf>,
    index: usize,
    current: serde_json::Map<String, serde_json::Value>,
    results: Vec<serde_json::Value>,
}

thread_local! {
    static CORPUS: RefCell<Corpus> = RefCell::new(Corpus::default());
}

/// The corpus folder, when one was given.
fn corpus_dir() -> Option<PathBuf> {
    std::env::var_os("HOUSECAT_FORMAT_CORPUS").filter(|value| !value.is_empty()).map(PathBuf::from)
}

/// The steps for every corpus file, or none without a corpus.
pub fn steps() -> Vec<Step> {
    let Some(dir) = corpus_dir() else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|entries| entries.filter_map(|entry| entry.ok().map(|entry| entry.path())).filter(|path| path.is_file()).collect())
        .unwrap_or_default();
    files.sort();
    let count = files.len();
    CORPUS.with(|corpus| corpus.borrow_mut().files = files);
    let per_file: [Step; 17] = [
        Step::new("H-03", "corpus: Ctrl+K opens the command palette", crate::selftest::open_palette),
        Step::new("H-03", "corpus: typing finds the import command", crate::selftest::find_import_command),
        Step::new("H-03", "corpus: Enter opens the import form", import_form),
        Step::new("H-03", "corpus: a real-world file comes in", import_file),
        Step::new("H-03", "corpus: Escape closes the form", close_form),
        Step::new("H-04", "corpus: the file opens in the grid", open_file),
        Step::new("H-04", "corpus: Ctrl+K opens the command palette", crate::selftest::open_palette),
        Step::new("H-04", "corpus: typing finds the export command", crate::selftest::find_export_command),
        Step::new("H-04", "corpus: Enter opens the export form", export_form),
        Step::new("H-04", "corpus: the untouched file is exported", export_untouched),
        Step::new("H-04", "corpus: Escape closes the form", close_form),
        Step::new("H-04", "corpus: two lines are translated in the grid", translate_two),
        Step::new("H-04", "corpus: Ctrl+K opens the command palette", crate::selftest::open_palette),
        Step::new("H-04", "corpus: typing finds the export command", crate::selftest::find_export_command),
        Step::new("H-04", "corpus: Enter opens the export form", export_form),
        Step::new("H-04", "corpus: the translated file is exported", export_translated),
        Step::new("H-04", "corpus: Escape closes the form; next file", close_and_next),
    ];
    // A TBX file is a glossary, not a file of segments: it comes in through
    // the glossary import (H-15) and goes back out as TBX.
    let per_glossary: [Step; 15] = [
        Step::new("H-15", "corpus: Ctrl+K opens the command palette", crate::selftest::open_palette),
        Step::new("H-15", "corpus: typing finds the glossary command", find_glossary_create),
        Step::new("H-15", "corpus: Enter opens the form", glossary_create_form),
        Step::new("H-15", "corpus: a glossary is made for the file", glossary_create),
        Step::new("H-15", "corpus: Escape closes the form", close_form),
        Step::new("H-15", "corpus: Ctrl+K opens the command palette", crate::selftest::open_palette),
        Step::new("H-15", "corpus: typing finds the TBX import", find_tbx_import),
        Step::new("H-15", "corpus: Enter opens the TBX import form", tbx_import_form),
        Step::new("H-15", "corpus: a real-world TBX file comes in", tbx_import),
        Step::new("H-15", "corpus: Escape closes the form", close_form),
        Step::new("H-15", "corpus: Ctrl+K opens the command palette", crate::selftest::open_palette),
        Step::new("H-15", "corpus: typing finds the TBX export", find_tbx_export),
        Step::new("H-15", "corpus: Enter opens the TBX export form", tbx_export_form),
        Step::new("H-15", "corpus: the glossary goes back out as TBX", tbx_export),
        Step::new("H-15", "corpus: Escape closes the form; next file", close_and_next),
    ];
    let files = CORPUS.with(|corpus| corpus.borrow().files.clone());
    let _ = count;
    files
        .iter()
        .flat_map(|file| if is_tbx(file) { per_glossary.to_vec() } else { per_file.to_vec() })
        .collect()
}

fn is_tbx(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("tbx"))
}

const GLOSSARY: &str = "Corpus glossary";

fn corpus_glossary(app: &App) -> Result<housecat_core::models::Glossary, String> {
    let database = app.workspace.borrow().database();
    housecat_core::db::GlossaryRepository::new(&database)
        .list_glossaries()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|glossary| glossary.name == GLOSSARY)
        .ok_or_else(|| format!("no glossary named {GLOSSARY}"))
}

fn find_glossary_create(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Create a glossary");
    Ok("typed the command's name".into())
}

fn glossary_create_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_opens(app, "Create a glossary")?;
    let file = current_file()?;
    note("name", file_name(&file));
    note("source", file.to_string_lossy().to_string());
    Ok(format!("for {}", file_name(&file)))
}

fn glossary_create(app: &App, _dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    if corpus_glossary(app).is_ok() {
        press(app, Key::Escape);
        return Ok("the corpus glossary is already there".into());
    }
    type_text(app, GLOSSARY);
    press(app, Key::Tab);
    type_text(app, "en");
    press(app, Key::Tab);
    type_text(app, "es");
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    Ok(format!("{GLOSSARY}, en to es: {}", corpus_glossary(app)?.id))
}

fn find_tbx_import(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Import a TBX file into a glossary");
    Ok("typed the command's name".into())
}

fn tbx_import_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_opens(app, "Import a TBX file into a glossary")?;
    Ok("glossary, file path".into())
}

fn tbx_import(app: &App, _dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    let glossary = corpus_glossary(app)?;
    let file = current_file()?;
    type_text(app, &glossary.id.to_string());
    press(app, Key::Tab);
    type_text(app, &file.to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    note("import", said.clone());
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    let database = app.workspace.borrow().database();
    let entries = housecat_core::db::GlossaryRepository::new(&database)
        .list_entries(&glossary.id)
        .map_err(|error| error.to_string())?;
    note("segments", entries.len());
    check(!entries.is_empty(), "the glossary holds no entry")?;
    Ok(format!("{} entries", entries.len()))
}

fn find_tbx_export(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Export a glossary as TBX");
    Ok("typed the command's name".into())
}

fn tbx_export_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_opens(app, "Export a glossary as TBX")?;
    Ok("glossary, output path".into())
}

fn tbx_export(app: &App, dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    let glossary = corpus_glossary(app)?;
    let name = file_name(&current_file()?);
    let index = CORPUS.with(|corpus| corpus.borrow().index);
    let out = out_dir(dir)?.join(format!("{index:02}-glossary-{name}"));
    type_text(app, &glossary.id.to_string());
    press(app, Key::Tab);
    type_text(app, &out.to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    note("glossary_said", said.clone());
    check(!app.window.get_action_form_failed() && said.starts_with("Done") && out.is_file(), format!("the form says {said:?}"))?;
    note("glossary", out.to_string_lossy().to_string());
    Ok(format!("{} bytes", std::fs::metadata(&out).map(|meta| meta.len()).unwrap_or(0)))
}

fn current_file() -> Result<PathBuf, String> {
    CORPUS.with(|corpus| {
        let corpus = corpus.borrow();
        corpus.files.get(corpus.index).cloned().ok_or_else(|| "no corpus file left".to_string())
    })
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default()
}

fn note(key: &str, value: impl Into<serde_json::Value>) {
    CORPUS.with(|corpus| {
        corpus.borrow_mut().current.insert(key.to_string(), value.into());
    });
}

fn out_dir(dir: &Path) -> Result<PathBuf, String> {
    let out = dir.join("corpus-out");
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    Ok(out)
}

fn import_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_opens(app, "Import a file")?;
    let file = current_file()?;
    note("name", file_name(&file));
    note("source", file.to_string_lossy().to_string());
    Ok(format!("for {}", file_name(&file)))
}

fn import_file(app: &App, _dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    let file = current_file()?;
    chord(app, Key::Control, "a");
    type_text(app, &file.to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    note("import", said.clone());
    check(!app.window.get_action_form_failed(), format!("{} was refused: {said}", file_name(&file)))?;
    check(said.starts_with("Done"), format!("the form says {said:?}"))?;
    let name = file_name(&file);
    let segments = segments_of(app, &name)?;
    note("segments", segments.len());
    check(!segments.is_empty(), format!("{name} came in with no segments"))?;
    Ok(format!("{name}: {} segments", segments.len()))
}

fn segments_of(app: &App, name: &str) -> Result<Vec<housecat_core::models::Segment>, String> {
    let workspace = app.workspace.borrow();
    let file = workspace
        .files
        .iter()
        .find(|file| file.filename == name)
        .ok_or_else(|| format!("{name} is not in the project"))?;
    SegmentRepository::new(&workspace.database()).list_segments_by_file(&file.id).map_err(|error| error.to_string())
}

pub(crate) fn close_form(app: &App, _dir: &Path) -> Result<String, String> {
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

fn open_file(app: &App, _dir: &Path) -> Result<String, String> {
    let name = file_name(&current_file()?);
    let index = app
        .window
        .get_files()
        .iter()
        .position(|entry| entry.title == name.as_str())
        .ok_or_else(|| format!("{name} is not in the file list"))?;
    app.window.invoke_file_chosen(index as i32);
    let rows = app.window.get_segments().row_count();
    check(rows > 0, format!("{name} shows no rows"))?;
    Ok(format!("{rows} rows"))
}

fn export_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_opens(app, "Export this file")?;
    Ok("output path, format".into())
}

fn export_to(app: &App, dir: &Path, kind: &str) -> Result<String, String> {
    form_ready(app)?;
    let name = file_name(&current_file()?);
    let index = CORPUS.with(|corpus| corpus.borrow().index);
    let out = out_dir(dir)?.join(format!("{index:02}-{kind}-{name}"));
    type_text(app, &out.to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    note(&format!("{kind}_said"), said.clone());
    let written = !app.window.get_action_form_failed() && said.starts_with("Done") && out.is_file();
    note(kind, if written { serde_json::Value::String(out.to_string_lossy().to_string()) } else { serde_json::Value::Null });
    // A refusal is recorded for the judge, which knows the formats whose
    // same-format export is refused on purpose; the window itself is fine.
    if written {
        Ok(format!("{} bytes", std::fs::metadata(&out).map(|meta| meta.len()).unwrap_or(0)))
    } else {
        Ok(format!("not written: {}", said.lines().next().unwrap_or_default()))
    }
}

fn export_untouched(app: &App, dir: &Path) -> Result<String, String> {
    export_to(app, dir, "untouched")
}

fn export_translated(app: &App, dir: &Path) -> Result<String, String> {
    export_to(app, dir, "translated")
}

/// Type a marker into each of two lines and confirm it, by keys: Home and
/// Down to the row, Enter to edit, Ctrl+A, the marker, Ctrl+Enter. The lines
/// are the first two (of the first 200) whose source has text and no tag or
/// placeholder; failing that, lines with tags, which F9 puts back.
fn translate_two(app: &App, _dir: &Path) -> Result<String, String> {
    let name = file_name(&current_file()?);
    let segments = segments_of(app, &name)?;
    // Lines without tags first; a file whose every line has tags (a Word
    // document's runs) gets its tags back with F9, as a translator does.
    let tags = |row: usize| housecat_core::core::protected_spans(&segments[row].source).len();
    let mut rows: Vec<usize> = (0..segments.len().min(200))
        .filter(|row| !segments[*row].source.trim().is_empty() && tags(*row) == 0)
        .take(2)
        .collect();
    for row in 0..segments.len().min(200) {
        if rows.len() == 2 {
            break;
        }
        if !rows.contains(&row) && !segments[row].source.trim().is_empty() && tags(row) <= 8 {
            rows.push(row);
        }
    }
    rows.sort_unstable();
    check(!rows.is_empty(), format!("{name} has no line to translate"))?;
    let mut done = Vec::new();
    for (row, marker) in rows.iter().zip(MARKERS) {
        if app.window.get_target_focused() {
            press(app, Key::Escape);
        }
        app.window.invoke_focus_grid();
        press(app, Key::Home);
        for _ in 0..*row {
            press(app, Key::DownArrow);
        }
        check(app.window.get_current_row() == *row as i32, format!("Down left row {}, wanted {row}", app.window.get_current_row()))?;
        press(app, Key::Return);
        check(app.window.get_target_focused(), "Enter did not reach the target editor")?;
        chord(app, Key::Control, "a");
        // The text goes after the first tag, so it sits inside the run a
        // Word document's opening tag starts; the other tags follow it.
        let count = tags(*row);
        if count > 0 {
            press(app, Key::F9);
        }
        type_text(app, marker);
        for _ in 1..count {
            press(app, Key::F9);
        }
        chord(app, Key::Control, Key::Return);
        app.flush();
        let stored = segments_of(app, &name)?;
        let segment = &stored[*row];
        check(segment.target.contains(marker), format!("row {row} holds {:?} after Ctrl+Enter", segment.target))?;
        done.push(serde_json::json!({ "row": row, "source": segment.source, "marker": marker, "status": format!("{:?}", segment.status) }));
    }
    if app.window.get_target_focused() {
        press(app, Key::Escape);
    }
    let count = done.len();
    note("translated_rows", serde_json::Value::Array(done));
    Ok(format!("rows {rows:?} confirmed with the markers ({count})"))
}

fn close_and_next(app: &App, dir: &Path) -> Result<String, String> {
    close_form(app, dir)?;
    let name = CORPUS.with(|corpus| {
        let mut corpus = corpus.borrow_mut();
        let current = std::mem::take(&mut corpus.current);
        let name = current.get("name").and_then(|name| name.as_str()).unwrap_or_default().to_string();
        corpus.results.push(serde_json::Value::Object(current));
        corpus.index += 1;
        let results = serde_json::Value::Array(corpus.results.clone());
        let _ = std::fs::write(
            dir.join("corpus-results.json"),
            serde_json::to_string_pretty(&results).unwrap_or_default(),
        );
        name
    });
    Ok(format!("{name} recorded"))
}
