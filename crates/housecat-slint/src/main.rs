// A release build is a windowed app: no console window behind it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! HouseCat's desktop app on jethaForge's Slint shell.
//!
//! This file is glue between `ui/app.slint` and [`workspace::Workspace`].
//! It decides nothing about translation data.

mod cast;
mod characters;
mod kits;
mod review;
mod plurals;
mod jobs;
mod selftest;
mod selftest_corpus;
mod selftest_docx;
mod selftest_live;
mod settings;
mod tm;
mod workspace;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker, SharedString, VecModel};
use housecat_core::core::{missing_protected, protected_spans, ProtectedKind};
use tools_frontend_slint::marks::{self, Mark, MarkColors, MarkKind};
use tools_frontend_slint::toasts::ToastManager;
use tools_frontend_slint::{Action, Commands, Menu, MenuItem, ShellWindow, ThemeName};
use workspace::{RowStatus, Workspace};

slint::include_modules!();
tools_frontend_slint::shell_window!(AppWindow);

/// How long typing may sit unsaved before it is written.
const AUTOSAVE_DELAY: Duration = Duration::from_millis(800);

/// The autosave delay in force. `HOUSECAT_AUTOSAVE_MS` overrides it so a
/// self-test can look at the unsaved state without racing the timer: reading
/// the window through UI Automation can take longer than 800 ms on a busy
/// machine, and the editor check failed that way.
fn autosave_delay() -> Duration {
    std::env::var("HOUSECAT_AUTOSAVE_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .map(Duration::from_millis)
        .unwrap_or(AUTOSAVE_DELAY)
}

struct Options {
    /// Database file. `None` is the desktop app's own database.
    db: Option<PathBuf>,
    dark: bool,
    /// Open the project at this position in the list on start.
    open_project: Option<usize>,
    /// Quit after this many seconds (for a launch check).
    hold: Option<u64>,
    /// With `--hold`: write the window's own pixels to this PNG before quitting.
    snapshot: Option<PathBuf>,
    /// With `--hold`: type this into the target editor's row and confirm it,
    /// through the same code the keyboard reaches.
    confirm_with: Option<String>,
    /// `--selftest <dir> [journey ids]`: run the journey scenarios against
    /// scratch data under `<dir>` and exit 0 or 1. See `selftest.rs`.
    selftest: Option<PathBuf>,
    /// The journeys to report on; empty means all of them.
    journeys: Vec<String>,
    /// `--open characters` or `--open form:<action id>`: show that view or
    /// action form on start, so an outside check (the IME and screen-reader
    /// harness) finds its fields.
    open: Option<String>,
    /// `--where`: print where this run's data and credentials would be, as
    /// JSON on stdout, and exit without opening anything.
    where_only: bool,
}

fn options() -> Options {
    let mut options = Options {
        db: std::env::var_os("HOUSECAT_DB").filter(|value| !value.is_empty()).map(PathBuf::from),
        dark: false,
        open_project: None,
        hold: None,
        snapshot: None,
        confirm_with: None,
        selftest: None,
        journeys: Vec::new(),
        open: None,
        where_only: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--db" => options.db = args.next().map(PathBuf::from),
            "--dark" => options.dark = true,
            "--open-project" => options.open_project = args.next().and_then(|v| v.parse().ok()),
            "--hold" => options.hold = args.next().and_then(|v| v.parse().ok()),
            "--snapshot" => options.snapshot = args.next().map(PathBuf::from),
            "--confirm-with" => options.confirm_with = args.next(),
            "--selftest" => options.selftest = args.next().map(PathBuf::from),
            "--open" => options.open = args.next(),
            "--where" => options.where_only = true,
            // After `--selftest <dir>`, bare words are journey ids.
            id if options.selftest.is_some() && !id.starts_with('-') => options.journeys.push(id.to_string()),
            other => eprintln!("ignoring unknown argument {other}"),
        }
    }
    options
}

/// The tags and placeholders of `text` as marks. In the editor they are
/// atomic, so one cannot be half-deleted or typed into.
fn tag_marks(text: &str, atomic: bool) -> Vec<Mark> {
    protected_spans(text)
        .into_iter()
        .map(|span| {
            let label = match span.kind {
                ProtectedKind::Tag => format!("Tag {}", span.text),
                ProtectedKind::Placeholder => format!("Placeholder {}", span.text),
            };
            let mark = Mark::new(span.start..span.end, MarkKind::Tag, span.text).labelled(label);
            if atomic { mark.atomic() } else { mark }
        })
        .collect()
}

fn badge(status: RowStatus) -> SegmentStatus {
    match status {
        RowStatus::Untranslated => SegmentStatus::Untranslated,
        RowStatus::Draft => SegmentStatus::Draft,
        RowStatus::Translated => SegmentStatus::Translated,
        RowStatus::Reviewed => SegmentStatus::Reviewed,
        RowStatus::Rejected => SegmentStatus::Rejected,
    }
}

/// The grid's rows, built on demand from the workspace's segments. Only the
/// rows on screen are ever built.
struct SegmentModel {
    workspace: Rc<RefCell<Workspace>>,
    colors: Cell<MarkColors>,
    notify: ModelNotify,
}

impl Model for SegmentModel {
    type Data = SegmentRow;

    fn row_count(&self) -> usize {
        self.workspace.borrow().segments.len()
    }

    fn row_data(&self, row: usize) -> Option<SegmentRow> {
        let workspace = self.workspace.borrow();
        let segment = workspace.segments.get(row)?;
        Some(SegmentRow {
            number: segment.index as i32 + 1,
            status: badge(RowStatus::of(segment)),
            source: marks::styled(&segment.source, &tag_marks(&segment.source, false), &self.colors.get()),
            source_plain: segment.source.as_str().into(),
            target: segment.target.as_str().into(),
            locked: segment.locked,
            speaker: workspace.speaker_label(segment).into(),
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

struct App {
    window: AppWindow,
    workspace: Rc<RefCell<Workspace>>,
    model: Rc<SegmentModel>,
    toasts: ToastManager,
    dark: Cell<bool>,
    /// Text typed into the target editor that has not been saved yet, and the
    /// row it belongs to.
    pending: RefCell<Option<(usize, String)>>,
    autosave: slint::Timer,
    /// The registry action the action form is open on, and what has been
    /// typed into each of its fields.
    form: RefCell<Option<(&'static str, Vec<(String, String)>)>>,
    /// What the Characters view is showing.
    characters: RefCell<characters::Characters>,
    /// What the Kits view is showing.
    kits: RefCell<kits::Kits>,
    /// Used only by the self-test: whether a step that waits has already
    /// pressed its key, so a retry does not press it again.
    selftest_flag: Cell<bool>,
    /// The review column: glossary terms and the QA list (H-15, H-16).
    review: review::Review,
    /// The targets of the matches on screen, in their order, for Ctrl+digit.
    matches: RefCell<Vec<String>>,
    /// What the picker dialog is showing (cast.rs).
    pick: RefCell<cast::Pick>,
    /// The open segment's plural forms (H-10).
    plurals: RefCell<plurals::Plurals>,
    /// The settings as the Settings dialog last read them (H-42).
    settings: RefCell<settings::Loaded>,
    /// The list screen that is open (checkpoints, history, find, recovered
    /// work), if one is.
    jobs: RefCell<Option<jobs::Jobs>>,
    /// Projects whose kept work has been offered in this run: it is offered
    /// on the first open after a launch, not on every reopen.
    offered: RefCell<std::collections::HashSet<uuid::Uuid>>,
}

impl App {
    fn colors(&self) -> MarkColors {
        MarkColors::from(self.theme().palette())
    }

    fn theme(&self) -> ThemeName {
        if self.dark.get() {
            ThemeName::Dark
        } else {
            ThemeName::Light
        }
    }

    /// Open the Settings dialog on the settings as they are now (H-42).
    pub fn open_settings(&self) {
        let loaded = settings::load(&self.workspace.borrow());
        match loaded {
            Ok(loaded) => {
                let value = |index: usize| SharedString::from(loaded.values[index].as_str());
                self.window.set_settings_theme(value(0));
                self.window.set_settings_font_size(value(1));
                self.window.set_settings_ollama_endpoint(value(2));
                self.window.set_settings_compatible_endpoint(value(3));
                self.clear_typed_keys();
                self.show_key_states(&loaded);
                self.window.set_settings_result(SharedString::default());
                self.window.set_settings_failed(false);
                *self.settings.borrow_mut() = loaded;
                self.window.set_settings_open(true);
            }
            Err(error) => drop(self.toasts.error(error)),
        }
    }

    fn clear_typed_keys(&self) {
        self.window.set_settings_deepl_key(SharedString::default());
        self.window.set_settings_openai_key(SharedString::default());
        self.window.set_settings_compatible_key(SharedString::default());
    }

    fn show_key_states(&self, loaded: &settings::Loaded) {
        self.window.set_settings_deepl_state(settings::state(loaded, "deepl").into());
        self.window.set_settings_openai_state(settings::state(loaded, "openai").into());
        self.window.set_settings_compatible_state(settings::state(loaded, "openai_compatible").into());
    }

    /// Save the Settings dialog: settings through the registry, keys into
    /// the OS credential store. The typed keys are cleared from the window
    /// whatever happens.
    pub fn save_settings(&self) {
        let w = &self.window;
        let values: Vec<String> = [
            w.get_settings_theme(),
            w.get_settings_font_size(),
            w.get_settings_ollama_endpoint(),
            w.get_settings_compatible_endpoint(),
        ]
        .iter()
        .map(|value| value.to_string())
        .collect();
        let keys = [
            ("deepl", w.get_settings_deepl_key().to_string()),
            ("openai", w.get_settings_openai_key().to_string()),
            ("openai_compatible", w.get_settings_compatible_key().to_string()),
        ];
        self.clear_typed_keys();
        let before = self.settings.borrow().clone();
        let saved = settings::save(&self.workspace.borrow(), &before, &values, &keys);
        let reread = settings::load(&self.workspace.borrow());
        if let Ok(loaded) = &reread {
            self.show_key_states(loaded);
            self.set_theme(loaded.values[0] == "dark");
            *self.settings.borrow_mut() = loaded.clone();
        }
        match saved {
            Ok(said) => {
                w.set_settings_failed(false);
                w.set_settings_result(said.into());
            }
            Err(error) => {
                w.set_settings_failed(true);
                w.set_settings_result(error.into());
            }
        }
    }

    /// The Test buttons: ask a provider whether it answers.
    pub fn test_settings(&self, provider: &str) {
        let said = settings::test(&self.workspace.borrow(), provider);
        self.window.set_settings_failed(said.is_err());
        self.window.set_settings_result(said.unwrap_or_else(|error| error).into());
    }

    /// Cancel: nothing typed is applied, and the typed keys are dropped.
    pub fn cancel_settings(&self) {
        self.clear_typed_keys();
        self.window.set_settings_open(false);
        self.window.set_settings_result(SharedString::default());
    }

    fn set_theme(&self, dark: bool) {
        self.dark.set(dark);
        self.window.set_theme(self.theme());
        self.model.colors.set(self.colors());
        self.model.notify.reset();
        self.show_row(self.window.get_current_row().max(0) as usize);
    }

    fn entries(items: Vec<(String, String)>) -> ModelRc<ListEntry> {
        ModelRc::new(VecModel::from(
            items
                .into_iter()
                .map(|(title, detail)| ListEntry {
                    title: title.into(),
                    detail: detail.into(),
                })
                .collect::<Vec<_>>(),
        ))
    }

    /// Push the project and file lists and the status bar to the window.
    fn refresh_lists(&self) {
        let workspace = self.workspace.borrow();
        self.window.set_first_run(workspace.projects.is_empty());
        self.window.set_projects(Self::entries(
            workspace
                .projects
                .iter()
                .map(|project| {
                    (
                        project.name.clone(),
                        format!(
                            "{} → {}",
                            project.source_lang.as_str(),
                            project.target_lang.as_str()
                        ),
                    )
                })
                .collect(),
        ));
        self.window
            .set_current_project(workspace.project.map_or(-1, |index| index as i32));
        self.window.set_files(Self::entries(
            workspace
                .files
                .iter()
                .map(|file| {
                    (
                        file.filename.clone(),
                        format!("{} segments", file.stats.total_segments),
                    )
                })
                .collect(),
        ));
        self.window
            .set_current_file(workspace.file.map_or(-1, |index| index as i32));
        drop(workspace);
        self.refresh_status();
        self.refresh_findings();
    }

    fn refresh_status(&self) {
        let workspace = self.workspace.borrow();
        let mut items: Vec<SharedString> = Vec::new();
        match workspace.current_project() {
            Some(project) => items.push(project.name.as_str().into()),
            None => items.push("No project open".into()),
        }
        if let Some(file) = workspace.current_file() {
            let progress = workspace.progress();
            let row = self.window.get_current_row().max(0) as usize;
            items.push(file.filename.as_str().into());
            if progress.total > 0 {
                items.push(format!("Segment {} of {}", row + 1, progress.total).into());
                items.push(
                    format!(
                        "{} reviewed · {} translated · {} draft · {} untranslated",
                        progress.reviewed,
                        progress.translated,
                        progress.draft,
                        progress.untranslated
                    )
                    .into(),
                );
                if progress.rejected > 0 {
                    items.push(format!("{} to review", progress.rejected).into());
                }
            }
        }
        if self.pending.borrow().is_some() {
            items.push("Unsaved".into());
        }
        self.window
            .set_status_items(ModelRc::new(VecModel::from(items)));
    }

    /// Load `row` into the source pane and the target editor.
    fn show_row(&self, row: usize) {
        self.workspace.borrow_mut().active_row = row;
        let workspace = self.workspace.borrow();
        let (source, target, locked) = workspace
            .segments
            .get(row)
            .map(|segment| (segment.source.clone(), segment.target.clone(), segment.locked))
            .unwrap_or_default();
        drop(workspace);
        self.window
            .set_source_marks(marks::styled(&source, &tag_marks(&source, false), &self.colors()));
        self.window.set_source_text(source.as_str().into());
        self.window.set_target_read_only(locked);
        // The marks first: they must be current for the text they protect.
        self.refresh_tags(&source, &target);
        self.refresh_terms(&source, &target);
        self.window.set_target_text(target.into());
        self.announce_row(row);
        self.refresh_matches(row);
        self.refresh_plurals(row);
        self.refresh_status();
    }

    /// Read the plural forms of `row`'s segment into the pane (H-10). An
    /// ordinary segment has none and the pane is not shown.
    fn refresh_plurals(&self, row: usize) {
        let workspace = self.workspace.borrow();
        let id = workspace.segments.get(row).map(|segment| segment.id);
        let loaded = plurals::Plurals::load(&workspace, id);
        drop(workspace);
        let forms: Vec<PluralFormView> = (0..loaded.drafts.len())
            .map(|index| PluralFormView {
                label: loaded.label(index).into(),
                source: loaded.source(index).into(),
                text: loaded.drafts[index].as_str().into(),
            })
            .collect();
        let notes: Vec<SharedString> = loaded.notes().into_iter().map(Into::into).collect();
        self.window.set_plural_summary(loaded.summary().into());
        self.window.set_plural_forms(ModelRc::new(VecModel::from(forms)));
        self.window.set_plural_notes(ModelRc::new(VecModel::from(notes)));
        *self.plurals.borrow_mut() = loaded;
    }

    /// Save plural form `index` of the open segment, then read the row and
    /// its forms again: form 0 is also the segment's target in the grid.
    pub fn save_plural_form(&self, index: usize) {
        let row = self.window.get_current_row().max(0) as usize;
        let result = self.plurals.borrow().save(&self.workspace.borrow(), index);
        match result {
            Ok(said) => {
                let id = self.workspace.borrow().segments.get(row).map(|segment| segment.id);
                if let Some(id) = id {
                    let _ = self.workspace.borrow_mut().reload_row(row, id);
                }
                self.model.notify.row_changed(row);
                self.refresh_plurals(row);
                self.window.set_current_announcement(said.as_str().into());
                drop(self.toasts.success(said));
            }
            Err(error) => drop(self.toasts.error(error)),
        }
    }

    /// Show the translation memory's matches for `row` (journey H-11).
    fn refresh_matches(&self, row: usize) {
        let found = self.workspace.borrow().matches(row);
        let (views, announcement, empty) = match found {
            Ok(found) => {
                let views: Vec<TmMatchView> = found
                    .iter()
                    .enumerate()
                    .map(|(index, found)| TmMatchView {
                        title: tm::title(index, found).into(),
                        source: found.tu.source.as_str().into(),
                        target: found.tu.target.as_str().into(),
                        out_of_voice: found.match_type == housecat_core::models::TmMatchType::ExactOutOfVoice,
                    })
                    .collect();
                let empty = if self.workspace.borrow().segments.is_empty() {
                    "Open a segment to see what the memory holds for it."
                } else {
                    "No matches in the memories linked to this project."
                };
                (views, tm::announcement(&found), empty.to_string())
            }
            Err(error) => (Vec::new(), String::new(), format!("The memory could not be searched: {error}")),
        };
        *self.matches.borrow_mut() = views.iter().map(|view| view.target.to_string()).collect();
        self.window.set_tm_matches(ModelRc::new(VecModel::from(views)));
        self.window.set_tm_empty_text(empty.into());
        self.window.set_tm_announcement(announcement.into());
    }

    /// Replace the target with match `index`, as one undoable edit. The
    /// translator still confirms it: nothing is confirmed by inserting.
    fn insert_match(&self, index: usize) {
        if self.window.get_target_read_only() || self.window.get_characters_open() {
            return;
        }
        let Some(target) = self.matches.borrow().get(index).cloned() else {
            drop(self.toasts.info(format!("There is no match {}.", index + 1)));
            return;
        };
        self.window.invoke_focus_target();
        self.window.invoke_replace_target(target.into());
    }

    /// Say what the last confirm taught the memory (journey H-12).
    fn show_learned(&self) {
        use housecat_core::services::confirm::NotLearned;
        let workspace = self.workspace.borrow();
        let text = match &workspace.last_confirm {
            _ if workspace.last_confirm_unchanged => {
                "Already confirmed with this text. Nothing changed and nothing new was learned.".to_string()
            }
            None => String::new(),
            Some(receipt) if receipt.learned => "Confirmed. The project memory learned this line.".to_string(),
            Some(receipt) => match receipt.not_learned {
                Some(NotLearned::NoEligibleProjectTm) => {
                    "Confirmed. Nothing was learned: no writable project memory is linked to this project.".to_string()
                }
                Some(NotLearned::EmptyTarget) => "Confirmed. Nothing was learned: the translation is empty.".to_string(),
                Some(NotLearned::EmptySource) => "Confirmed. Nothing was learned: the source is empty.".to_string(),
                None if receipt.tm.is_some() => {
                    "Confirmed. The project memory already held this line.".to_string()
                }
                None => "Confirmed.".to_string(),
            },
        };
        drop(workspace);
        self.window.set_tm_learned(text.into());
    }

    /// Mark the target's tags and placeholders and count them against the
    /// source's. Called whenever either text changes.
    fn refresh_tags(&self, source: &str, target: &str) {
        let mut marks = tag_marks(target, true);
        let spelling = self.spell_marks(target, &marks);
        marks.extend(spelling);
        self.window.set_target_decorations(tools_frontend_slint::editor_marks!(&marks));
        let wanted = protected_spans(source).len();
        let missing = missing_protected(source, target).len();
        let extra = missing_protected(target, source).len();
        let counter = match (wanted, extra) {
            (0, 0) => String::new(),
            (_, 0) => format!("Tags {} of {wanted}", wanted - missing),
            (_, extra) => format!("Tags {} of {wanted}, {extra} not in the source", wanted - missing),
        };
        self.window.set_tag_counter(counter.into());
        self.window.set_tags_complete(missing == 0 && extra == 0);
    }

    /// The source text of the current row.
    fn current_source(&self) -> String {
        let row = self.window.get_current_row().max(0) as usize;
        self.workspace.borrow().segments.get(row).map(|segment| segment.source.clone()).unwrap_or_default()
    }

    /// Insert, at the caret, the next of the source's tags and placeholders
    /// the target does not have yet.
    fn insert_next_tag(&self) {
        if self.window.get_target_read_only() {
            return;
        }
        let source = self.current_source();
        let target = self.window.get_target_text().to_string();
        match missing_protected(&source, &target).into_iter().next() {
            Some(next) => {
                self.window.invoke_focus_target();
                self.window.invoke_insert_in_target(next.text.into());
            }
            None if protected_spans(&source).is_empty() => drop(self.toasts.info("The source has no tags or placeholders.")),
            None => drop(self.toasts.info("Every tag and placeholder of the source is already in the target.")),
        }
    }

    /// Replace the target with the source text, as one undoable edit.
    fn copy_source(&self) {
        if self.window.get_target_read_only() {
            return;
        }
        let source = self.current_source();
        self.window.invoke_focus_target();
        self.window.invoke_replace_target(source.into());
    }

    /// Tell a screen reader what the current row is: its number, its status
    /// and its source text, the same words the row's own label carries.
    fn announce_row(&self, row: usize) {
        let workspace = self.workspace.borrow();
        let text = workspace
            .segments
            .get(row)
            .map(|segment| {
                let status = match RowStatus::of(segment) {
                    RowStatus::Untranslated => "untranslated",
                    RowStatus::Draft => "draft",
                    RowStatus::Translated => "translated",
                    RowStatus::Reviewed => "reviewed",
                    RowStatus::Rejected => "rejected",
                };
                format!(
                    "Segment {}, {}{}: {}",
                    segment.index + 1,
                    status,
                    if segment.locked { ", locked" } else { "" },
                    segment.source
                )
            })
            .unwrap_or_default();
        drop(workspace);
        self.window.set_current_announcement(text.into());
    }

    /// Write any unsaved typing. Returns `false` if it could not be saved, in
    /// which case the text is still in the editor and a toast says why.
    fn flush(&self) -> bool {
        self.autosave.stop();
        let Some((row, text)) = self.pending.borrow_mut().take() else {
            return true;
        };
        let result = self.workspace.borrow_mut().set_target(row, &text);
        self.model.notify.row_changed(row);
        let saved = match result {
            Ok(_) => {
                self.workspace.borrow().clear_draft(row);
                true
            }
            Err(problem) => {
                self.toasts.error(problem.to_string());
                false
            }
        };
        self.refresh_status();
        saved
    }

    fn typed(self: &Rc<Self>, text: String) {
        let row = self.window.get_current_row().max(0) as usize;
        self.refresh_tags(&self.current_source(), &text);
        self.refresh_terms(&self.current_source(), &text);
        self.workspace.borrow().record_draft(row, &text);
        *self.pending.borrow_mut() = Some((row, text));
        let weak = Rc::downgrade(self);
        self.autosave
            .start(slint::TimerMode::SingleShot, autosave_delay(), move || {
                if let Some(app) = weak.upgrade() {
                    app.flush();
                }
            });
        self.refresh_status();
    }

    fn reset_grid(&self) {
        self.model.notify.reset();
        self.window.set_current_row(0);
        self.window.invoke_scroll_to_top();
        self.show_row(0);
    }

    fn open_project(&self, index: usize) {
        if !self.flush() {
            return;
        }
        let result = self.workspace.borrow_mut().open_project(index);
        let opened = result.is_ok();
        if let Err(message) = result {
            self.toasts.error(message);
        }
        self.refresh_lists();
        self.reset_grid();
        if opened {
            self.offer_recovered_work();
        }
    }

    /// H-30: on opening a project, say what was kept from a run that did
    /// not end cleanly, before anything else is done, and open the list.
    fn offer_recovered_work(&self) {
        let Some(project) = self.workspace.borrow().current_project().map(|p| p.id) else { return };
        if !self.offered.borrow_mut().insert(project) {
            return;
        }
        let found = jobs::Jobs::load(&self.workspace.borrow(), jobs::Mode::Recovered, "");
        if let Ok(found) = found {
            if !found.rows.is_empty() {
                let drafts = found.rows.iter().filter(|row| row["kind"] == "draft").count();
                let batches = found.rows.len() - drafts;
                drop(self.toasts.warning(format!(
                    "HouseCat kept {drafts} unsaved draft(s) and {batches} unfinished batch(es) from last time."
                )));
                self.show_jobs(found, String::new(), false);
            }
        }
    }

    /// Open a list screen.
    pub fn open_jobs(&self, mode: jobs::Mode) {
        if !self.flush() {
            return;
        }
        let query = if mode == jobs::Mode::Find { self.window.get_jobs_query().to_string() } else { String::new() };
        match jobs::Jobs::load(&self.workspace.borrow(), mode, &query) {
            Ok(found) => self.show_jobs(found, String::new(), false),
            Err(error) => drop(self.toasts.error(error)),
        }
    }

    fn show_jobs(&self, found: jobs::Jobs, note: String, failed: bool) {
        let w = &self.window;
        w.set_jobs_title(found.title().into());
        w.set_jobs_has_query(found.mode == jobs::Mode::Find);
        w.set_jobs_entries(Self::entries(found.entries()));
        let current = w.get_jobs_current().clamp(0, (found.rows.len() as i32 - 1).max(0));
        w.set_jobs_current(current);
        w.set_jobs_empty(found.empty().into());
        w.set_jobs_hint(found.hint().into());
        w.set_jobs_primary_label(found.primary().into());
        w.set_jobs_note(note.into());
        w.set_jobs_note_failed(failed);
        *self.jobs.borrow_mut() = Some(found);
        w.set_jobs_open(true);
    }

    /// The list again, after a write, with what the write did.
    fn reload_jobs(&self, note: String, failed: bool) {
        let mode = self.jobs.borrow().as_ref().map(|jobs| jobs.mode.clone());
        let Some(mode) = mode else { return };
        let query = self.window.get_jobs_query().to_string();
        match jobs::Jobs::load(&self.workspace.borrow(), mode, &query) {
            Ok(found) => self.show_jobs(found, note, failed),
            Err(error) => {
                self.window.set_jobs_note(error.into());
                self.window.set_jobs_note_failed(true);
            }
        }
    }

    fn jobs_step(&self, step: Result<jobs::Step, String>) {
        match step {
            Ok(jobs::Step::Show(mode)) => {
                self.window.set_jobs_current(0);
                self.open_jobs(mode);
            }
            Ok(jobs::Step::GoTo { file_id, segment_id }) => {
                self.window.set_jobs_open(false);
                *self.jobs.borrow_mut() = None;
                self.go_to(file_id, segment_id);
            }
            Ok(jobs::Step::Done(said)) => {
                // A batch, a restore or a rollback changed lines: the grid
                // and the open line are read again.
                self.reload_open_file();
                self.window.set_current_announcement(said.as_str().into());
                self.reload_jobs(said, false);
            }
            Ok(jobs::Step::Form(id, values)) => {
                self.window.set_jobs_open(false);
                *self.jobs.borrow_mut() = None;
                self.open_action_form_with(id, &values);
            }
            Ok(jobs::Step::Close) => {
                self.window.set_jobs_open(false);
                *self.jobs.borrow_mut() = None;
            }
            Ok(jobs::Step::Nothing) => {}
            Err(error) => {
                self.window.set_jobs_note(error.into());
                self.window.set_jobs_note_failed(true);
            }
        }
    }

    /// Read the open file's lines again and show the current one.
    fn reload_open_file(&self) {
        let file = self.workspace.borrow().file;
        if let Some(index) = file {
            let _ = self.workspace.borrow_mut().open_file(index);
        }
        self.model.notify.reset();
        self.show_row(self.window.get_current_row().max(0) as usize);
    }

    /// Open the file that holds `segment_id` and put the grid on that line.
    fn go_to(&self, file_id: uuid::Uuid, segment_id: uuid::Uuid) {
        let open = self.workspace.borrow().current_file().map(|file| file.id);
        if open != Some(file_id) && !file_id.is_nil() {
            let index = self.workspace.borrow().files.iter().position(|file| file.id == file_id);
            if let Some(index) = index {
                self.open_file(index);
            }
        }
        let row = self.workspace.borrow().segments.iter().position(|segment| segment.id == segment_id);
        match row {
            Some(row) => self.window.invoke_select_row(row as i32),
            None => drop(self.toasts.error("That line is not in the open file.")),
        }
    }

    /// H-01: the first-run buttons.
    fn first_run_step(&self, step: &str) {
        if step == "master" {
            self.open_action_form_with(
                "tm_create",
                &[("name".into(), "My career TM".into()), ("tm_type".into(), "master".into())],
            );
            return;
        }
        // The newest master memory, if one was made, is linked read-only.
        let master = self
            .workspace
            .borrow()
            .action("tm_list", serde_json::json!({}))
            .ok()
            .and_then(|list| {
                let rows = list.as_array().cloned().or_else(|| list["tms"].as_array().cloned()).unwrap_or_default();
                rows.into_iter()
                    .rev()
                    .find(|tm| tm["tm_type"].as_str().is_some_and(|kind| kind.eq_ignore_ascii_case("master")))
                    .and_then(|tm| tm["id"].as_str().map(str::to_string))
            });
        let mut values = Vec::new();
        if let Some(id) = master {
            values.push(("master_tm_id".to_string(), id));
        }
        self.open_action_form_with("project_start", &values);
    }

    fn open_file(&self, index: usize) {
        if !self.flush() {
            return;
        }
        let result = self.workspace.borrow_mut().open_file(index);
        if let Err(message) = result {
            self.toasts.error(message);
        }
        self.refresh_lists();
        self.reset_grid();
    }

    fn reload_projects(&self) {
        if !self.flush() {
            return;
        }
        let result = self.workspace.borrow_mut().refresh_projects();
        match result {
            Ok(()) => drop(self.toasts.info("Project list reloaded.")),
            Err(message) => drop(self.toasts.error(message)),
        }
        self.refresh_lists();
        self.model.notify.reset();
    }

    /// Open the action form on a registry action that needs arguments the
    /// window cannot supply.
    fn open_action_form(&self, id: &'static str) {
        self.open_action_form_with(id, &[]);
    }

    /// The action form, with some fields already filled in (they can still
    /// be changed).
    fn open_action_form_with(&self, id: &'static str, prefill: &[(String, String)]) {
        let Some(action) = housecat_core::services::actions::find(id) else {
            return;
        };
        let fields = Workspace::form_fields(id);
        let filled = |name: &str| prefill.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()).unwrap_or_default();
        *self.form.borrow_mut() =
            Some((id, fields.iter().map(|field| (field.name.to_string(), filled(field.name))).collect()));
        self.window.set_action_form_title(action.spec.title.into());
        self.window.set_action_form_about(action.spec.about.into());
        self.window.set_action_form_writes(action.spec.writes);
        self.window.set_action_form_result("".into());
        self.window.set_action_form_failed(false);
        self.window.set_action_form_fields(ModelRc::new(VecModel::from(
            fields
                .into_iter()
                .map(|field| ActionField {
                    name: field.name.into(),
                    label: field.label.into(),
                    hint: field.hint.into(),
                    value: filled(field.name).into(),
                })
                .collect::<Vec<_>>(),
        )));
        self.window.set_action_form_ready(false);
        self.window.set_action_form_open(true);
    }

    fn action_form_edited(&self, index: usize, text: String) {
        if let Some((_, values)) = self.form.borrow_mut().as_mut() {
            if let Some(value) = values.get_mut(index) {
                value.1 = text;
            }
        }
    }

    /// Preview or run the action the form is open on, and show what it said
    /// in the form. The form stays open: after a preview the next step is
    /// Run, and after a run the result is there to read.
    fn action_form_submitted(&self, dry_run: bool) {
        let Some((id, values)) = self.form.borrow().clone() else {
            return;
        };
        if !self.flush() {
            return;
        }
        let result = self.workspace.borrow_mut().run_action_with(id, &values, dry_run);
        match result {
            Ok(value) => {
                let heading = if dry_run { "Preview (nothing was written)" } else { "Done" };
                self.window
                    .set_action_form_result(format!("{heading}\n{}", workspace::describe_result(&value)).into());
                self.window.set_action_form_failed(false);
                if !dry_run {
                    // An action may have made a project (project_start,
                    // project_create): the list is read again.
                    let _ = self.workspace.borrow_mut().refresh_projects();
                    self.refresh_lists();
                    self.model.notify.reset();
                    self.show_row(self.window.get_current_row().max(0) as usize);
                    // A card made or imported is shown where cards live.
                    if id.starts_with("card_") {
                        self.card_action_ran(&value);
                    }
                    // A kit imported from the palette is shown in the Kits view.
                    if id.starts_with("kit_") && self.window.get_kits_open() {
                        self.refresh_kits(value.get("kit_id").and_then(serde_json::Value::as_str));
                    }
                }
            }
            Err(message) => {
                self.window.set_action_form_result(message.into());
                self.window.set_action_form_failed(true);
            }
        }
    }

    /// Run a registry action from the palette or the Actions menu, and show
    /// what it did (or why it did not, and what to do next) as a toast. An
    /// action that needs more than the open project and file opens the
    /// action form instead.
    fn run_registry_action(&self, id: &'static str) {
        // The form is for what the action cannot run without. One whose only
        // open arguments are optional runs at once with its defaults.
        if Workspace::form_fields(id).iter().any(|field| field.required) {
            self.open_action_form(id);
            return;
        }
        if !self.flush() {
            return;
        }
        let result = self.workspace.borrow_mut().run_action(id);
        match result {
            Ok(message) => drop(self.toasts.info(message)),
            Err(message) => drop(self.toasts.error(message)),
        }
        self.refresh_lists();
        self.reset_grid();
    }

    /// Confirm the current segment with what is in the editor, then move to
    /// the next untranslated segment, or the next segment when none is left.
    fn confirm(&self) {
        self.autosave.stop();
        let row = self.window.get_current_row().max(0) as usize;
        let text = self
            .pending
            .borrow_mut()
            .take()
            .map(|(_, text)| text)
            .unwrap_or_else(|| self.window.get_target_text().to_string());
        let result = self.workspace.borrow_mut().confirm(row, &text);
        self.model.notify.row_changed(row);
        self.recheck_row(row);
        match result {
            Ok(_) => {
                self.show_learned();
                let next = self.workspace.borrow().next_untranslated(row);
                let count = self.workspace.borrow().segments.len();
                match next {
                    Some(next) => self.window.invoke_select_row(next as i32),
                    None if row + 1 < count => self.window.invoke_select_row(row as i32 + 1),
                    None => self.show_row(row),
                }
            }
            Err(problem @ workspace::EditProblem::Blocked(_)) => {
                // Nothing was confirmed. The text is kept, saved as a draft,
                // and checked, so the QA list shows what blocks it.
                self.toasts.error(problem.to_string());
                *self.pending.borrow_mut() = Some((row, text));
                self.flush();
                self.recheck_row(row);
            }
            Err(problem) => {
                self.toasts.error(problem.to_string());
                self.show_row(row);
            }
        }
    }
}

fn commands(app: &Rc<App>) -> Rc<Commands> {
    let action = |id: &str, label: &str, shortcut: &str, group: &str, run: Box<dyn Fn(&App)>| {
        let app = Rc::downgrade(app);
        let described = Action::new(id, label).group(group);
        // An empty shortcut means the command has none.
        let described = if shortcut.is_empty() { described } else { described.shortcut(shortcut) };
        described
            .on_invoke(move || {
                if let Some(app) = app.upgrade() {
                    run(&app);
                }
            })
    };
    let actions = vec![
        action(
            "file.reload-projects",
            "Reload the project list",
            "Ctrl O",
            "File",
            Box::new(App::reload_projects),
        ),
        action(
            "file.save",
            "Save the current segment",
            "Ctrl S",
            "File",
            Box::new(|app| {
                // In the Characters view the thing to save is the card.
                if app.window.get_characters_open() {
                    app.save_card();
                } else {
                    app.flush();
                }
            }),
        ),
        action(
            "file.settings",
            "Settings: editor, machine translation and keys",
            "Ctrl ,",
            "File",
            Box::new(App::open_settings),
        ),
        action(
            "history.checkpoints",
            "Checkpoints: save one, compare with now, roll back",
            "Ctrl Shift K",
            "History",
            Box::new(|app| app.open_jobs(jobs::Mode::Checkpoints)),
        ),
        action(
            "history.batches",
            "History: undo a batch (replace, pretranslate, fill)",
            "Ctrl Shift Y",
            "History",
            Box::new(|app| app.open_jobs(jobs::Mode::History)),
        ),
        action(
            "edit.find",
            "Find in the project, then replace everywhere",
            "Ctrl F",
            "Edit",
            Box::new(|app| app.open_jobs(jobs::Mode::Find)),
        ),
        action(
            "history.recovered",
            "Recovered work: drafts and batches kept after a crash",
            "",
            "History",
            Box::new(|app| app.open_jobs(jobs::Mode::Recovered)),
        ),
        action(
            "view.theme",
            "Toggle theme",
            "Ctrl Shift D",
            "View",
            Box::new(|app| app.set_theme(!app.dark.get())),
        ),
        action(
            "go.grid",
            "Focus the segment grid",
            "Ctrl G",
            "Go",
            Box::new(|app| app.window.invoke_focus_grid()),
        ),
        action(
            "go.target",
            "Focus the target editor",
            "Ctrl T",
            "Go",
            Box::new(|app| app.window.invoke_focus_target()),
        ),
        action(
            "segment.confirm",
            "Confirm segment and go to the next",
            "Ctrl Enter",
            "Segment",
            Box::new(App::confirm),
        ),
        action(
            "segment.insert-tag",
            "Insert the next tag or placeholder from the source",
            "F9",
            "Segment",
            Box::new(App::insert_next_tag),
        ),
        action(
            "segment.copy-source",
            "Copy the source into the target",
            "Ctrl Insert",
            "Segment",
            Box::new(App::copy_source),
        ),
        action(
            "segment.next",
            "Next segment",
            "Alt Down",
            "Segment",
            Box::new(|app| {
                app.window
                    .invoke_select_row(app.window.get_current_row() + 1)
            }),
        ),
        action(
            "segment.previous",
            "Previous segment",
            "Alt Up",
            "Segment",
            Box::new(|app| {
                app.window
                    .invoke_select_row(app.window.get_current_row() - 1)
            }),
        ),
        // The review column (H-15, H-16).
        action(
            "segment.insert-term",
            "Insert the next glossary term the target lacks",
            "F8",
            "Segment",
            Box::new(App::insert_next_term),
        ),
        action(
            "qa.check-file",
            "Check this file for QA findings",
            "F7",
            "Segment",
            Box::new(App::check_file),
        ),
        action(
            "file.reopen-project",
            "Close and reopen the project",
            "Ctrl Shift O",
            "File",
            Box::new(App::reopen_project),
        ),
        action("cast.speakers", "Speakers: tie each tag to a character", "Ctrl Shift S", "Cast", Box::new(App::open_speakers)),
        action("cast.set-speaker", "Say who speaks this line", "Ctrl Shift W", "Cast", Box::new(App::open_set_speaker)),
        action("cast.mark-phase", "Mark a voice change at this line", "Ctrl Shift M", "Cast", Box::new(App::open_mark_phase)),
        action("cast.stale", "Lines the speaker's card revision made stale", "Ctrl Shift L", "Cast", Box::new(App::open_stale_lines)),
        action("cast.check-voice", "Check this line's voice (advice only)", "Ctrl Shift V", "Cast", Box::new(App::check_voice)),
        action("mt.draft", "Machine translation draft for this line", "Ctrl Shift T", "Cast", Box::new(App::open_mt_draft)),
        action(
            "characters.open",
            "Characters: a card for each character",
            "Ctrl Shift C",
            "Characters",
            Box::new(|app| {
                app.close_kits();
                app.open_characters();
            }),
        ),
        action(
            "characters.revisions",
            "Go to the card's revisions",
            "Ctrl R",
            "Characters",
            Box::new(|app| {
                if app.window.get_characters_open() {
                    app.window.invoke_focus_card_revisions();
                }
            }),
        ),
        action(
            "characters.export",
            "Export the card",
            "Ctrl E",
            "Characters",
            Box::new(|app| {
                if app.window.get_characters_open() {
                    app.window.invoke_focus_card_export();
                }
            }),
        ),
        action(
            "characters.discard",
            "Discard changes to the card",
            "",
            "Characters",
            Box::new(|app| {
                if app.window.get_characters_open() {
                    app.discard_card_changes();
                }
            }),
        ),
        action(
            "characters.close",
            "Back to the translation",
            "",
            "Characters",
            Box::new(App::close_characters),
        ),
        // The Kits view (H-35, H-36, H-37).
        action(
            "kits.open",
            "Byron kits: open a kit, compare a newer one, send notes back",
            "Ctrl Shift B",
            "Kits",
            Box::new(App::open_kits),
        ),
        action("kits.close", "Back to the translation from the kits", "", "Kits", Box::new(App::close_kits)),
    ];
    // Ctrl+1 to Ctrl+9 insert the translation memory's match of that number.
    let mut actions = actions;
    let mut tm_ids: Vec<String> = Vec::new();
    for index in 0..tm::SHORTCUTS {
        let id = format!("tm.insert-{}", index + 1);
        let weak = Rc::downgrade(app);
        actions.push(
            Action::new(id.as_str(), format!("Insert translation memory match {}", index + 1).as_str())
                .group("Translation memory")
                .shortcut(format!("Ctrl {}", index + 1).as_str())
                .on_invoke(move || {
                    if let Some(app) = weak.upgrade() {
                        app.insert_match(index);
                    }
                }),
        );
        tm_ids.push(id);
    }
    let tm_items: Vec<&str> = tm_ids.iter().map(String::as_str).collect();
    // Every registry action the window can supply the arguments for is a
    // command: in the palette (Ctrl+K) and under the Actions menu. Nothing
    // here names one; a new registry entry appears by itself.
    let mut actions = actions;
    let mut registry_ids: Vec<String> = Vec::new();
    for spec in Workspace::palette_actions() {
        let id = format!("action.{}", spec.id);
        let weak = Rc::downgrade(app);
        let action_id = spec.id;
        actions.push(Action::new(id.as_str(), spec.title).group("Actions").on_invoke(move || {
            if let Some(app) = weak.upgrade() {
                app.run_registry_action(action_id);
            }
        }));
        registry_ids.push(id);
    }
    let registry_items: Vec<&str> = registry_ids.iter().map(String::as_str).collect();
    let menu = |id: &str, label: &str, items: &[&str]| {
        Menu::new(
            id,
            label,
            items.iter().map(|item| MenuItem::of(*item)).collect(),
        )
    };
    Rc::new(Commands::new(
        actions,
        vec![
            menu("file", "File", &["file.reload-projects", "file.reopen-project", "file.save"]),
            menu("view", "View", &["view.theme"]),
            menu("go", "Go", &["go.grid", "go.target"]),
            menu(
                "segment",
                "Segment",
                &[
                    "segment.confirm",
                    "segment.insert-tag",
                    "segment.insert-term",
                    "qa.check-file",
                    "segment.copy-source",
                    "segment.next",
                    "segment.previous",
                ],
            ),
            menu(
                "cast",
                "Cast",
                &[
                    "cast.speakers",
                    "cast.set-speaker",
                    "cast.mark-phase",
                    "cast.stale",
                    "cast.check-voice",
                    "mt.draft",
                    "action.project_voice_set",
                ],
            ),
            menu(
                "characters",
                "Characters",
                &[
                    "characters.open",
                    "action.card_create",
                    "action.card_import",
                    "file.save",
                    "characters.revisions",
                    "characters.export",
                    "characters.discard",
                    "characters.close",
                ],
            ),
            menu(
                "kits",
                "Kits",
                &[
                    "kits.open",
                    "action.kit_import",
                    "action.kit_diff",
                    "action.returns_export",
                    "kits.close",
                ],
            ),
            menu("tm", "Memory", &tm_items),
            menu("actions", "Actions", &registry_items),
        ],
    ))
}

/// Write what the window has rendered (its own pixels, nothing else on the
/// desktop) to a PNG.
fn write_snapshot(window: &AppWindow, path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let snapshot = window.window().take_snapshot()?;
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, snapshot.width(), snapshot.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()?
        .write_image_data(snapshot.as_bytes())?;
    Ok(())
}

/// Where this run keeps its data, resolved as the Tauri app resolved it:
/// `--db` or `HOUSECAT_DB` names the database, `HOUSECAT_DATA_DIR` the folder
/// for backups and logs, and with neither it is the platform default
/// (`%APPDATA%\housecat\HouseCat\data` on Windows), so an existing
/// install's data is found.
///
/// `HOUSECAT_CREDENTIAL_SERVICE` stores this run's keys under another
/// service name than `com.housecat.app`. With `HOUSECAT_SELFTEST` set (as the
/// self-test and the install check set it) the run is refused unless both the
/// data and the credentials are away from the real ones.
fn data_location(options: &Options) -> Result<housecat_core::init::DataLocation, String> {
    use housecat_core::init;
    if let Some(service) = std::env::var("HOUSECAT_CREDENTIAL_SERVICE").ok().filter(|name| !name.trim().is_empty()) {
        // Credential Manager compares names without case.
        if service.trim().eq_ignore_ascii_case(housecat_core::secrets::SERVICE) {
            return Err(format!("HOUSECAT_CREDENTIAL_SERVICE must not be the real service name {}", housecat_core::secrets::SERVICE));
        }
        housecat_core::secrets::use_isolated_service(service.trim());
    }
    let location = match (&options.selftest, &options.db) {
        // A self-test keeps everything in its own folder: its backups must
        // never land in (and rotate out) a folder HOUSECAT_DATA_DIR names.
        (Some(_), Some(db)) => init::DataLocation {
            data_dir: db.parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")),
            db_path: db.clone(),
            isolated: true,
        },
        _ => init::resolve_data_location(options.db.clone()).map_err(|error| error.to_string())?,
    };
    let isolated_run = options.selftest.is_some() || std::env::var_os(init::SELFTEST_ENV).is_some();
    if isolated_run {
        init::ensure_selftest_is_isolated(&location, &init::real_data_roots())
            .map_err(|error| format!("{error} (this run resolved to {})", location.data_dir.display()))?;
        if !housecat_core::secrets::is_isolated() {
            return Err("refusing to run on the real credentials: set HOUSECAT_CREDENTIAL_SERVICE to a test service name".into());
        }
    }
    Ok(location)
}

/// What `--where` prints: the resolved folders, the credential service, and
/// which provider keys that service holds (never a key itself).
fn where_json(location: &housecat_core::init::DataLocation) -> String {
    let keys: serde_json::Map<String, serde_json::Value> = housecat_core::services::settings::stored_keys()
        .into_iter()
        .map(|(provider, stored)| (provider.to_string(), serde_json::Value::Bool(stored)))
        .collect();
    serde_json::json!({
        "data_dir": location.data_dir,
        "db_path": location.db_path,
        "isolated": location.isolated,
        "credential_service": housecat_core::secrets::service_name(),
        "keys_stored": keys,
    })
    .to_string()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut options = options();
    if let Some(dir) = options.selftest.clone() {
        let unknown = selftest::unknown_journeys(&options.journeys);
        if !unknown.is_empty() {
            eprintln!("housecat-slint: no self-test journey named {}", unknown.join(", "));
            std::process::exit(2);
        }
        // A self-test only ever sees the scratch database it makes here.
        match selftest::prepare(&dir) {
            Ok(db) => options.db = Some(db),
            Err(message) => {
                eprintln!("housecat-slint: self-test refused: {message}");
                std::process::exit(2);
            }
        }
        options.open_project = None;
        options.hold = None;
        options.confirm_with = None;
        // Scratch data gets a scratch credential service, so a self-test can
        // neither read nor overwrite the real API keys. Its entries are
        // deleted on exit.
        housecat_core::secrets::use_isolated_service(&format!("com.housecat.selftest.{}", std::process::id()));
    }
    let location = match data_location(&options) {
        Ok(location) => location,
        Err(message) => {
            eprintln!("housecat-slint: {message}");
            std::process::exit(2);
        }
    };
    if options.where_only {
        println!("{}", where_json(&location));
        return Ok(());
    }
    housecat_core::init::set_active_location(&location);
    let db = housecat_core::init::initialize_database_at(&location)
        .map_err(|error| format!("opening the database: {error}"))?;
    let workspace = Rc::new(RefCell::new(Workspace::new(std::sync::Arc::new(db))?));

    let window = AppWindow::new()?;
    window.install_runtime();
    let toasts = tools_frontend_slint::install_toasts(&window);
    // The theme saved in Settings, unless --dark asks for the dark one.
    if !options.dark {
        options.dark = housecat_core::services::settings::stored_theme(&workspace.borrow().database()).as_deref() == Some("dark");
    }
    let theme = if options.dark {
        ThemeName::Dark
    } else {
        ThemeName::Light
    };
    let model = Rc::new(SegmentModel {
        workspace: workspace.clone(),
        colors: Cell::new(MarkColors::from(theme.palette())),
        notify: ModelNotify::default(),
    });
    let app = Rc::new(App {
        window,
        workspace,
        model: model.clone(),
        toasts,
        dark: Cell::new(options.dark),
        pending: RefCell::new(None),
        autosave: slint::Timer::default(),
        form: RefCell::new(None),
        characters: RefCell::new(characters::Characters::default()),
        kits: RefCell::new(kits::Kits::default()),
        selftest_flag: Cell::new(false),
        review: review::Review::default(),
        matches: RefCell::new(Vec::new()),
        pick: RefCell::new(cast::Pick::None),
        plurals: RefCell::new(plurals::Plurals::default()),
        settings: RefCell::new(settings::Loaded::default()),
        jobs: RefCell::new(None),
        offered: RefCell::new(std::collections::HashSet::new()),
    });
    let window = &app.window;
    window.set_theme(theme);
    window.set_commands(commands(&app));
    window.set_segments(ModelRc::from(model));
    app.refresh_lists();
    app.show_row(0);

    let weak = Rc::downgrade(&app);
    window.on_plural_form_edited(move |index, text| {
        if let Some(app) = weak.upgrade() {
            if let Some(draft) = app.plurals.borrow_mut().drafts.get_mut(index.max(0) as usize) {
                *draft = text.to_string();
            }
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_jobs_query_edited(move |_| {
        if let Some(app) = weak.upgrade() {
            app.reload_jobs(String::new(), false);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_jobs_chosen(move |index| {
        if let Some(app) = weak.upgrade() {
            let step = app.jobs.borrow().as_ref().map(|jobs| jobs::choose(&app.workspace.borrow(), jobs, index.max(0) as usize));
            if let Some(step) = step {
                app.jobs_step(step);
            }
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_plural_form_saved(move |index| {
        if let Some(app) = weak.upgrade() {
            app.save_plural_form(index.max(0) as usize);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_settings_save(move || {
        if let Some(app) = weak.upgrade() {
            app.save_settings();
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_settings_test(move |provider| {
        if let Some(app) = weak.upgrade() {
            app.test_settings(&provider);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_settings_cancel(move || {
        if let Some(app) = weak.upgrade() {
            app.cancel_settings();
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_jobs_removed(move |index| {
        if let Some(app) = weak.upgrade() {
            let step = app.jobs.borrow().as_ref().map(|jobs| jobs::remove(&app.workspace.borrow(), jobs, index.max(0) as usize));
            if let Some(step) = step {
                app.jobs_step(step);
            }
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_jobs_primary(move || {
        if let Some(app) = weak.upgrade() {
            let query = app.window.get_jobs_query().to_string();
            let step = app.jobs.borrow().as_ref().map(|jobs| jobs::primary(&app.workspace.borrow(), jobs, &query));
            if let Some(step) = step {
                app.jobs_step(step);
            }
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_jobs_closed(move || {
        if let Some(app) = weak.upgrade() {
            *app.jobs.borrow_mut() = None;
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_first_run_step(move |step| {
        if let Some(app) = weak.upgrade() {
            app.first_run_step(&step);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_project_chosen(move |index| {
        if let Some(app) = weak.upgrade() {
            app.open_project(index.max(0) as usize);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_file_chosen(move |index| {
        if let Some(app) = weak.upgrade() {
            app.open_file(index.max(0) as usize);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_target_edited(move |text| {
        if let Some(app) = weak.upgrade() {
            app.typed(text.to_string());
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_action_form_edited(move |index, text| {
        if let Some(app) = weak.upgrade() {
            app.action_form_edited(index.max(0) as usize, text.to_string());
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_action_form_submitted(move |dry_run| {
        if let Some(app) = weak.upgrade() {
            app.action_form_submitted(dry_run);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_action_form_closed(move || {
        if let Some(app) = weak.upgrade() {
            *app.form.borrow_mut() = None;
            // The form was opened from a view that may now be hidden.
            if app.window.get_characters_open() {
                app.window.invoke_focus_cards();
            } else {
                // Otherwise the keyboard goes back to the grid, so the
                // window's shortcuts (Ctrl+K among them) keep working.
                app.window.invoke_focus_grid();
            }
            if app.window.get_kits_open() {
                app.window.invoke_focus_kits();
            }
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_card_chosen(move |index| {
        if let Some(app) = weak.upgrade() {
            app.choose_card(index.max(0) as usize);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_card_new(move || {
        if let Some(app) = weak.upgrade() {
            app.open_action_form("card_create");
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_card_import(move || {
        if let Some(app) = weak.upgrade() {
            app.open_action_form("card_import");
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_card_save(move || {
        if let Some(app) = weak.upgrade() {
            app.save_card();
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_card_revision_chosen(move |index| {
        if let Some(app) = weak.upgrade() {
            app.choose_revision(Some(index.max(0) as usize));
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_card_compare(move || {
        if let Some(app) = weak.upgrade() {
            app.compare_revisions();
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_card_export(move |format| {
        if let Some(app) = weak.upgrade() {
            app.export_card(format.as_str());
        }
    });
    // The picker (cast.rs).
    let weak = Rc::downgrade(&app);
    window.on_picker_chosen(move |index| {
        if let Some(app) = weak.upgrade() {
            app.picker_chosen(index.max(0) as usize);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_picker_removed(move |index| {
        if let Some(app) = weak.upgrade() {
            app.picker_removed(index.max(0) as usize);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_picker_closed(move || {
        if let Some(app) = weak.upgrade() {
            app.picker_closed();
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_characters_close(move || {
        if let Some(app) = weak.upgrade() {
            app.close_characters();
        }
    });
    // The Kits view (H-35, H-36, H-37).
    macro_rules! on_kits {
        ($setter:ident, |$app:ident $(, $arg:ident)*| $body:expr) => {{
            let weak = Rc::downgrade(&app);
            window.$setter(move |$($arg),*| {
                if let Some($app) = weak.upgrade() {
                    $body;
                }
            });
        }};
    }
    on_kits!(on_kit_chosen, |app, index| app.choose_kit(index.max(0) as usize));
    on_kits!(on_kit_import, |app| app.import_kit());
    on_kits!(on_kit_segment_chosen, |app, index| app.choose_kit_segment(index.max(0) as usize));
    on_kits!(on_kit_segment_activated, |app, index| app.translate_kit_segment(index.max(0) as usize));
    on_kits!(on_kit_record_chosen, |app, index| app.choose_kit_record(index.max(0) as usize));
    on_kits!(on_kit_about_chosen, |app, about| app.choose_note_about(about));
    on_kits!(on_kit_note_add, |app| app.add_kit_note());
    on_kits!(on_kit_note_chosen, |app, index| app.choose_kit_note(index.max(0) as usize));
    on_kits!(on_kit_note_delete, |app, index| app.delete_kit_note(index.max(0) as usize));
    on_kits!(on_kit_returns_export, |app| app.export_kit_returns());
    on_kits!(on_kit_compare, |app| app.compare_kit());
    on_kits!(on_kit_change_chosen, |app, index| app.choose_kit_change(index.max(0) as usize));
    on_kits!(on_kits_close, |app| app.close_kits());
    // The review column (H-15, H-16).
    let weak = Rc::downgrade(&app);
    window.on_qa_finding_chosen(move |index| {
        if let Some(app) = weak.upgrade() {
            app.finding_chosen(index.max(0) as usize);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_qa_finding_toggled(move |index| {
        if let Some(app) = weak.upgrade() {
            app.finding_toggled(index.max(0) as usize);
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_qa_reason_accepted(move |text| {
        if let Some(app) = weak.upgrade() {
            app.reason_accepted(text.as_str());
        }
    });
    let weak = Rc::downgrade(&app);
    window.on_qa_reason_cancelled(move || {
        if let Some(app) = weak.upgrade() {
            app.reason_cancelled();
        }
    });
    app.refresh_findings();

    let weak = Rc::downgrade(&app);
    window.on_row_selected(move |index| {
        if let Some(app) = weak.upgrade() {
            // Typing belongs to the row it was typed in: save it before the
            // editor is given another row's text.
            app.flush();
            app.show_row(index.max(0) as usize);
        }
    });
    let weak = Rc::downgrade(&app);
    window.window().on_close_requested(move || {
        if let Some(app) = weak.upgrade() {
            app.flush();
        }
        slint::CloseRequestResponse::HideWindow
    });

    if let Some(index) = options.open_project {
        app.open_project(index);
    }

    window.show()?;
    window.invoke_focus_grid();
    if let Some(view) = options.open.clone() {
        // Half a second in, so the window has laid out.
        let weak = Rc::downgrade(&app);
        slint::Timer::single_shot(Duration::from_millis(500), move || {
            let Some(app) = weak.upgrade() else { return };
            match view.as_str() {
                "characters" => app.open_characters(),
                form => match form.strip_prefix("form:").and_then(housecat_core::services::actions::find) {
                    Some(action) => app.open_action_form(action.spec.id),
                    None => eprintln!("--open: no view or action {form}"),
                },
            }
        });
    }
    if let Some(text) = options.confirm_with.clone() {
        // Half a second in, so the window has laid out and the grid has rows.
        let weak = Rc::downgrade(&app);
        slint::Timer::single_shot(Duration::from_millis(500), move || {
            if let Some(app) = weak.upgrade() {
                app.window.set_target_text(text.as_str().into());
                app.typed(text.clone());
                app.confirm();
            }
        });
    }
    if let Some(seconds) = options.hold {
        let weak = Rc::downgrade(&app);
        let snapshot = options.snapshot.clone();
        slint::Timer::single_shot(Duration::from_secs(seconds), move || {
            if let Some(app) = weak.upgrade() {
                app.flush();
                if let Some(path) = &snapshot {
                    match write_snapshot(&app.window, path) {
                        Ok(()) => eprintln!("housecat-slint: snapshot written to {}", path.display()),
                        Err(error) => eprintln!("housecat-slint: snapshot failed: {error}"),
                    }
                }
                let workspace = app.workspace.borrow();
                eprintln!(
                    "housecat-slint: held {seconds}s; {} project(s), {} file(s), {} segment row(s) in the grid model",
                    workspace.projects.len(),
                    workspace.files.len(),
                    workspace.segments.len()
                );
            }
            let _ = slint::quit_event_loop();
        });
    }
    let selftest_failed = Rc::new(Cell::new(false));
    if let Some(dir) = options.selftest.clone() {
        let dir = std::path::absolute(&dir).unwrap_or(dir);
        selftest::run(app.clone(), dir, options.journeys.clone(), selftest_failed.clone());
    }
    slint::run_event_loop()?;
    if housecat_core::secrets::is_isolated() {
        housecat_core::secrets::delete_isolated_entries();
    }
    if selftest_failed.get() {
        std::process::exit(1);
    }
    Ok(())
}
