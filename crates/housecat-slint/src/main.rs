// A release build is a windowed app: no console window behind it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! HouseCat's desktop app on jethaForge's Slint shell.
//!
//! This file is glue between `ui/app.slint` and [`workspace::Workspace`].
//! It decides nothing about translation data.

mod backup;
mod cast;
mod characters;
mod history;
mod kits;
mod review;
mod plurals;
mod jobs;
mod screenshots;
mod selftest;
mod selftest_corpus;
mod selftest_docx;
mod selftest_live;
mod settings;
mod storylines;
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
tools_frontend_slint::thread_map!(AppWindow);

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
    /// `--open characters`, `--open storylines`, or `--open form:<action id>`:
    /// show that view or action form on start, so an outside check (the IME and
    /// screen-reader harness) finds its fields.
    open: Option<String>,
    /// `--where`: print where this run's data and credentials would be, as
    /// JSON on stdout, and exit without opening anything.
    where_only: bool,
    /// `--screenshots <out-dir>`: render deterministic Dark + Light + narrow
    /// verification PNGs on a synthetic scratch DB and exit.
    screenshots: Option<PathBuf>,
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
        screenshots: None,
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
            "--screenshots" => options.screenshots = args.next().map(PathBuf::from),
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
    /// Active filter ("all", "untranslated", "draft", "reviewed", "locked").
    filter: RefCell<String>,
    /// Cached filtered segment indices when `filter != "all"`.
    visible: RefCell<Vec<usize>>,
    notify: ModelNotify,
}

impl SegmentModel {
    fn rebuild_filter(&self) {
        let filter = self.filter.borrow().clone();
        let workspace = self.workspace.borrow();
        let mut indices = Vec::new();
        if filter != "all" {
            for (idx, seg) in workspace.segments.iter().enumerate() {
                let keep = match filter.as_str() {
                    "untranslated" => RowStatus::of(seg) == RowStatus::Untranslated,
                    "draft" => RowStatus::of(seg) == RowStatus::Draft,
                    "reviewed" => matches!(RowStatus::of(seg), RowStatus::Reviewed | RowStatus::Translated),
                    "locked" => seg.locked,
                    _ => true,
                };
                if keep {
                    indices.push(idx);
                }
            }
        }
        *self.visible.borrow_mut() = indices;
    }

    fn real_index(&self, display_row: usize) -> Option<usize> {
        if self.filter.borrow().as_str() == "all" {
            (display_row < self.workspace.borrow().segments.len()).then_some(display_row)
        } else {
            self.visible.borrow().get(display_row).copied()
        }
    }

    pub(crate) fn display_index(&self, real_row: usize) -> Option<usize> {
        if self.filter.borrow().as_str() == "all" {
            (real_row < self.workspace.borrow().segments.len()).then_some(real_row)
        } else {
            self.visible.borrow().iter().position(|&idx| idx == real_row)
        }
    }
}

impl Model for SegmentModel {
    type Data = SegmentRow;

    fn row_count(&self) -> usize {
        if self.filter.borrow().as_str() == "all" {
            self.workspace.borrow().segments.len()
        } else {
            self.visible.borrow().len()
        }
    }

    fn row_data(&self, row: usize) -> Option<SegmentRow> {
        let real = self.real_index(row)?;
        let workspace = self.workspace.borrow();
        let segment = workspace.segments.get(real)?;
        let (speaker_name, phase_name, speaker_color) = workspace.speaker_parts(segment);
        let tags = tag_marks(&segment.source, false);
        let tag_count = tags.len() as i32;
        Some(SegmentRow {
            number: segment.index as i32 + 1,
            status: badge(RowStatus::of(segment)),
            source: marks::styled(&segment.source, &tags, &self.colors.get()),
            source_plain: segment.source.as_str().into(),
            target: segment.target.as_str().into(),
            locked: segment.locked,
            speaker: workspace.speaker_label(segment).into(),
            speaker_name: speaker_name.into(),
            phase_name: phase_name.into(),
            speaker_color,
            tag_count,
            chunk_badge: workspace.chunk_badge(segment).into(),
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
    /// Story Lines view state (X-01 / Translator.png).
    storylines: RefCell<storylines::StoryLinesState>,
    /// Dedicated History & Checkpoints view state (H-26 / H-13 / H-30).
    history: RefCell<history::HistoryState>,
    /// Active H-32 folder watcher alert fingerprints for dismissal.
    watcher_fingerprints: RefCell<Vec<String>>,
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
                if self.window.global::<ShellRuntime>().get_modal_depth() > 0 {
                    let weak = self.window.as_weak();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak.upgrade() {
                            w.set_settings_open(true);
                        }
                    });
                } else {
                    self.window.set_settings_open(true);
                }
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

    /// Top-level NavBar view switching: keeps `characters_open`, `kits_open`,
    /// `storylines_open`, `history_open`, `backup_open`, and `active_view` in sync.
    pub fn switch_view(&self, view: &str) {
        if view != "characters" && self.window.get_characters_open() {
            self.close_characters();
            if self.window.get_characters_open() {
                // Refused because of unsaved card edits.
                self.window.set_active_view("characters".into());
                return;
            }
        }
        match view {
            "characters" => self.open_characters(),
            "kits" => self.open_kits(),
            "storylines" => {
                if !self.flush() {
                    return;
                }
                self.window.set_characters_open(false);
                self.window.set_kits_open(false);
                self.window.set_history_open(false);
                self.window.set_backup_open(false);
                self.window.set_storylines_open(true);
                self.window.set_active_view("storylines".into());
                if self.storylines.borrow().data.is_none() {
                    self.refresh_storylines();
                }
                // When opened from CommandPalette (Ctrl+K), palette dismissal at the end
                // of this tick restores parent focus; deferring focus to the next event-loop
                // turn keeps keyboard focus on the Story Lines map/surface.
                if self.window.global::<ShellRuntime>().get_modal_depth() > 0
                    || self.window.global::<ShellCommands>().get_palette_open()
                {
                    let weak = self.window.as_weak();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(w) = weak.upgrade()
                            && w.get_storylines_open()
                        {
                            w.invoke_focus_storylines();
                        }
                    });
                } else {
                    self.window.invoke_focus_storylines();
                }
            }
            "history" => {
                if !self.flush() {
                    return;
                }
                self.window.set_characters_open(false);
                self.window.set_kits_open(false);
                self.window.set_storylines_open(false);
                self.window.set_backup_open(false);
                self.window.set_history_open(true);
                self.window.set_active_view("history".into());
                self.refresh_history_view();
            }
            "backup" => {
                if !self.flush() {
                    return;
                }
                self.window.set_characters_open(false);
                self.window.set_kits_open(false);
                self.window.set_storylines_open(false);
                self.window.set_history_open(false);
                self.window.set_backup_open(true);
                self.window.set_active_view("backup".into());
                self.refresh_backup_view();
            }
            _ => {
                self.window.set_characters_open(false);
                self.window.set_kits_open(false);
                self.window.set_storylines_open(false);
                self.window.set_history_open(false);
                self.window.set_backup_open(false);
                self.window.set_active_view("editor".into());
                self.window.invoke_focus_grid();
            }
        }
    }

    /// Populate the ShellHeader NavBar tabs with live icons and count badges.
    fn refresh_nav_bar(&self) {
        let icons = self.window.global::<Icons>();
        let qa_errors = self.window.get_qa_errors();
        let has_kit = self.window.get_project_has_kit();
        let watcher_count = self.window.get_watcher_alert_count();
        let editor_badge = if qa_errors > 0 {
            qa_errors.to_string()
        } else if watcher_count > 0 {
            watcher_count.to_string()
        } else {
            String::new()
        };
        let editor_tone = if qa_errors > 0 {
            BadgeTone::Danger
        } else {
            BadgeTone::Warning
        };
        let items = vec![
            NavItem {
                id: "editor".into(),
                label: "Editor".into(),
                icon: icons.get_languages(),
                badge: editor_badge.into(),
                badge_tone: editor_tone,
            },
            NavItem {
                id: "characters".into(),
                label: "Characters".into(),
                icon: icons.get_users(),
                badge: "".into(),
                badge_tone: BadgeTone::Neutral,
            },
            NavItem {
                id: "kits".into(),
                label: "Kits".into(),
                icon: icons.get_package(),
                badge: if has_kit { "kit".into() } else { "".into() },
                badge_tone: BadgeTone::Info,
            },
            NavItem {
                id: "storylines".into(),
                label: "Story Lines".into(),
                icon: icons.get_story_lines(),
                badge: "".into(),
                badge_tone: BadgeTone::Neutral,
            },
            NavItem {
                id: "history".into(),
                label: "History".into(),
                icon: icons.get_history(),
                badge: "".into(),
                badge_tone: BadgeTone::Neutral,
            },
            NavItem {
                id: "backup".into(),
                label: "Backup".into(),
                icon: icons.get_download(),
                badge: "".into(),
                badge_tone: BadgeTone::Neutral,
            },
        ];
        self.window
            .set_header_nav_items(ModelRc::new(VecModel::from(items)));
    }

    /// Scan the active project folder for new/changed files on disk (H-32).
    fn refresh_watcher_alerts(&self) {
        let project = self.workspace.borrow().current_project().map(|p| p.id);
        let Some(project) = project else {
            self.watcher_fingerprints.borrow_mut().clear();
            self.window.set_watcher_alert_count(0);
            self.window.set_watcher_alert_summary("".into());
            return;
        };
        match self
            .workspace
            .borrow()
            .action("project_folder_scan", serde_json::json!({ "project_id": project }))
        {
            Ok(val) => {
                let alerts = val["alerts"].as_array().cloned().unwrap_or_default();
                let fps: Vec<String> = alerts
                    .iter()
                    .filter_map(|a| a["fingerprint"].as_str().map(str::to_string))
                    .collect();
                let new_files = val["new_files"].as_u64().unwrap_or(0);
                let modified = val["modified_files"].as_u64().unwrap_or(0);
                let summary = if alerts.is_empty() {
                    String::new()
                } else {
                    format!("{new_files} new, {modified} modified on disk.")
                };
                *self.watcher_fingerprints.borrow_mut() = fps;
                self.window.set_watcher_alert_count(alerts.len() as i32);
                self.window.set_watcher_alert_summary(summary.into());
            }
            Err(_) => {
                self.watcher_fingerprints.borrow_mut().clear();
                self.window.set_watcher_alert_count(0);
                self.window.set_watcher_alert_summary("".into());
            }
        }
    }

    fn dismiss_watcher_alerts(&self) {
        let Some(project) = self.workspace.borrow().current_project().map(|p| p.id) else {
            return;
        };
        let fps = self.watcher_fingerprints.borrow().clone();
        for fp in fps {
            let _ = self.workspace.borrow().action(
                "project_alert_dismiss",
                serde_json::json!({ "project_id": project, "fingerprint": fp }),
            );
        }
        self.refresh_watcher_alerts();
        self.refresh_nav_bar();
    }

    /// Run a Concordance search across the active project's linked TMs (H-11 step 4).
    fn run_concordance(&self, query: &str) {
        let q = query.trim();
        if q.is_empty() {
            self.window.set_concordance_hits(ModelRc::default());
            self.window
                .set_concordance_empty("Type a word and press Enter to search every linked TM.".into());
            return;
        }
        let Some((project_id, src_lang, tgt_lang)) = self.workspace.borrow().current_project().map(|p| {
            (
                p.id,
                p.source_lang.as_str().to_string(),
                p.target_lang.as_str().to_string(),
            )
        }) else {
            return;
        };
        let links_val = match self
            .workspace
            .borrow()
            .action("project_tm_links", serde_json::json!({ "project_id": project_id }))
        {
            Ok(v) => v,
            Err(err) => {
                self.window.set_concordance_hits(ModelRc::default());
                self.window.set_concordance_empty(err.into());
                return;
            }
        };
        let links = links_val["links"].as_array().cloned().unwrap_or_default();
        if links.is_empty() {
            self.window.set_concordance_hits(ModelRc::default());
            self.window
                .set_concordance_empty("No translation memories are linked to this project.".into());
            return;
        }
        let db = self.workspace.borrow().database();
        let tm_repo = housecat_core::db::TmRepository::new(&db);
        let mut tm_ids = Vec::new();
        let mut tm_meta: std::collections::HashMap<String, (String, bool)> = std::collections::HashMap::new();
        for link in &links {
            let Some(tm_id) = link["tm_id"].as_str() else { continue };
            tm_ids.push(tm_id.to_string());
            let tm_type = link["tm_type"].as_str().unwrap_or_default();
            let quarantined = tm_type.eq_ignore_ascii_case("client");
            let name = uuid::Uuid::parse_str(tm_id)
                .ok()
                .and_then(|id| tm_repo.get_tm(&id).ok().flatten())
                .map(|tm| tm.name)
                .unwrap_or_else(|| {
                    if quarantined {
                        "Client TM".to_string()
                    } else if tm_type.eq_ignore_ascii_case("master") {
                        "Master TM".to_string()
                    } else {
                        "Project TM".to_string()
                    }
                });
            tm_meta.insert(tm_id.to_string(), (name, quarantined));
        }
        let result = self.workspace.borrow().action(
            "tm_concordance",
            serde_json::json!({
                "query": q,
                "source_lang": src_lang,
                "target_lang": tgt_lang,
                "tm_ids": tm_ids,
                "limit": 40
            }),
        );
        match result {
            Ok(val) => {
                let rows = val
                    .as_array()
                    .or_else(|| val["units"].as_array())
                    .cloned()
                    .unwrap_or_default();
                let hits: Vec<ConcordanceHit> = rows
                    .iter()
                    .map(|row| {
                        let tu = if row["tu"].is_object() { &row["tu"] } else { row };
                        let source = tu["source"].as_str().unwrap_or_default();
                        let target = tu["target"].as_str().unwrap_or_default();
                        let tm_id = tu["tm_id"]
                            .as_str()
                            .or_else(|| row["tm_id"].as_str())
                            .unwrap_or_default();
                        let (origin, quarantined) = tm_meta
                            .get(tm_id)
                            .cloned()
                            .unwrap_or_else(|| ("Translation memory".to_string(), false));
                        ConcordanceHit {
                            source: source.into(),
                            target: target.into(),
                            origin: origin.into(),
                            quarantined,
                        }
                    })
                    .collect();
                let empty = if hits.is_empty() {
                    format!("No TM entries contain \"{q}\".")
                } else {
                    String::new()
                };
                self.window
                    .set_concordance_hits(ModelRc::new(VecModel::from(hits)));
                self.window.set_concordance_empty(empty.into());
            }
            Err(error) => {
                self.window.set_concordance_hits(ModelRc::default());
                self.window.set_concordance_empty(error.into());
            }
        }
    }

    /// Native file/folder picker for any `ParamKind::Path` field in the Action Form.
    fn action_form_browse(&self, index: usize) {
        let param_name = self
            .form
            .borrow()
            .as_ref()
            .and_then(|(_, vals)| vals.get(index).map(|(n, _)| n.clone()));
        let Some(name) = param_name else { return };
        let lower = name.to_ascii_lowercase();
        let chosen = if lower.contains("dir")
            || lower.contains("folder")
            || lower == "new"
            || lower == "vault_dir"
            || (lower == "path"
                && self
                    .form
                    .borrow()
                    .as_ref()
                    .is_some_and(|(id, _)| id.starts_with("kit_")))
        {
            rfd::FileDialog::new()
                .set_title(&format!("Choose {name}"))
                .pick_folder()
        } else if lower.contains("output") || lower.contains("destination") || lower == "out" {
            rfd::FileDialog::new()
                .set_title(&format!("Save {name}"))
                .save_file()
        } else {
            rfd::FileDialog::new()
                .set_title(&format!("Choose {name}"))
                .pick_file()
        };
        if let Some(path) = chosen {
            let text = path.to_string_lossy().to_string();
            self.action_form_edited(index, text.clone());
            // Update displayed model row too
            let fields = self.window.get_action_form_fields();
            if let Some(mut item) = fields.row_data(index) {
                item.value = text.into();
                fields.set_row_data(index, item);
            }
        }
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
        let subtitle = workspace
            .current_project()
            .map(|p| {
                format!(
                    "{} · {} → {}",
                    p.name,
                    p.source_lang.as_str().to_uppercase(),
                    p.target_lang.as_str().to_uppercase()
                )
            })
            .unwrap_or_default();
        self.window.set_project_subtitle(subtitle.into());
        let has_master = workspace
            .action("tm_list", serde_json::json!({}))
            .ok()
            .and_then(|list| {
                let rows = list.as_array().cloned().or_else(|| list["tms"].as_array().cloned()).unwrap_or_default();
                Some(rows.iter().any(|tm| tm["tm_type"].as_str().is_some_and(|k| k.eq_ignore_ascii_case("master"))))
            })
            .unwrap_or(false);
        self.window.set_has_master_tm(has_master);
        let has_kit = workspace
            .current_project()
            .and_then(|p| workspace.action("kit_list", serde_json::json!({ "project_id": p.id })).ok())
            .and_then(|v| v["count"].as_u64())
            .is_some_and(|c| c > 0);
        self.window.set_project_has_kit(has_kit);
        if !has_kit && self.storylines.borrow().data.is_none() {
            self.window.set_header_context_badge("".into());
        }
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
        self.refresh_watcher_alerts();
        self.refresh_nav_bar();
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

    /// Resolve the currently highlighted grid row (display index) to the
    /// underlying segment index in `workspace.segments`. Returns `None` when
    /// no rows are visible (for example, an active filter with 0 matches).
    pub(crate) fn current_real_row(&self) -> Option<usize> {
        let display = self.window.get_current_row();
        if display < 0 {
            return None;
        }
        self.model.real_index(display as usize)
    }

    /// Load `display_row` (filtered grid index) into the source pane and the target editor.
    fn show_row(&self, display_row: usize) {
        let Some(row) = self.model.real_index(display_row) else {
            self.window.set_source_marks(slint::StyledText::default());
            self.window.set_source_text("".into());
            self.window.set_active_speaker("".into());
            self.window.set_active_phase("".into());
            self.window.set_active_speaker_color(0);
            self.window.set_active_chunk_badge("".into());
            self.window.set_active_origin("".into());
            self.window.set_active_context_cue("".into());
            self.window.set_target_read_only(true);
            self.window.set_target_text("".into());
            self.refresh_tags("", "");
            self.refresh_terms("", "");
            self.window.set_tm_matches(ModelRc::default());
            self.window.set_plural_summary("".into());
            self.window.set_plural_forms(ModelRc::default());
            self.window.set_plural_notes(ModelRc::default());
            self.refresh_status();
            return;
        };
        self.workspace.borrow_mut().active_row = row;
        let workspace = self.workspace.borrow();
        let (source, target, locked, spk, phase, spk_color, chunk, origin, cue) = workspace
            .segments
            .get(row)
            .map(|segment| {
                let (s, p, c) = workspace.speaker_parts(segment);
                let props = &segment.metadata.properties;
                let cue = ["scene_ref", "speaker_pose", "ui_region", "screenshot"]
                    .iter()
                    .filter_map(|k| {
                        props
                            .get(*k)
                            .or_else(|| props.get(&format!("housecat:cue:{k}")))
                            .map(|v| v.trim())
                            .filter(|v| !v.is_empty())
                    })
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" · ");
                (
                    segment.source.clone(),
                    segment.target.clone(),
                    segment.locked,
                    s,
                    p,
                    c,
                    workspace.chunk_badge(segment),
                    workspace.segment_origin(segment),
                    cue,
                )
            })
            .unwrap_or_default();
        drop(workspace);
        self.window
            .set_source_marks(marks::styled(&source, &tag_marks(&source, false), &self.colors()));
        self.window.set_source_text(source.as_str().into());
        self.window.set_active_speaker(spk.into());
        self.window.set_active_phase(phase.into());
        self.window.set_active_speaker_color(spk_color);
        self.window.set_active_chunk_badge(chunk.into());
        self.window.set_active_origin(origin.into());
        self.window.set_active_context_cue(cue.into());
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
        let mut loaded = plurals::Plurals::load(&workspace, id);
        drop(workspace);
        {
            let previous = self.plurals.borrow();
            let same_segment = previous.unit.as_ref().map(|unit| unit.segment_id)
                == loaded.unit.as_ref().map(|unit| unit.segment_id);
            if same_segment {
                loaded.carry_dirty_from(&previous);
            }
        }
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
        let Some(row) = self.current_real_row() else { return };
        // An ICU branch lives in the whole-message target. The target editor
        // may hold a draft that has not autosaved yet; write it first, since
        // flushing it after the branch is saved would overwrite the branch.
        let is_icu = self
            .plurals
            .borrow()
            .unit
            .as_ref()
            .and_then(|unit| unit.forms.get(index))
            .is_some_and(|form| form.kind == "icu");
        if is_icu && !self.flush() {
            return;
        }
        let result = self.plurals.borrow().save(&self.workspace.borrow(), index);
        match result {
            Ok(said) => {
                let id = self.workspace.borrow().segments.get(row).map(|segment| segment.id);
                if let Some(id) = id {
                    let _ = self.workspace.borrow_mut().reload_row(row, id);
                }
                if let Some(display) = self.model.display_index(row) {
                    self.model.notify.row_changed(display);
                    // The target is the whole ICU message: the editor must
                    // show the branch just saved, not the stale text.
                    self.show_row(display);
                } else {
                    self.refresh_plurals(row);
                }
                self.window.set_current_announcement(said.as_str().into());
                drop(self.toasts.success(said));
            }
            Err(error) => drop(self.toasts.error(error)),
        }
    }

    /// Show the translation memory's matches for `row` (journey H-11).
    fn refresh_matches(&self, row: usize) {
        use housecat_core::models::{TmMatchType, TmSourceType};
        let active_source = self
            .workspace
            .borrow()
            .segments
            .get(row)
            .map(|s| s.source.clone())
            .unwrap_or_default();
        let palette = self.theme().palette();
        let found = self.workspace.borrow().matches(row);
        let (views, announcement, empty) = match found {
            Ok(found) => {
                let views: Vec<TmMatchView> = found
                    .iter()
                    .enumerate()
                    .map(|(index, found)| {
                        let out_of_voice = found.match_type == TmMatchType::ExactOutOfVoice;
                        let is_fuzzy = found.match_type == TmMatchType::Fuzzy;
                        let has_diff = is_fuzzy && found.tu.source != active_source;
                        let source_diff = if has_diff {
                            marks::inline_diff_styled(&found.tu.source, &active_source, palette)
                        } else {
                            slint::StyledText::default()
                        };
                        let shortcut = if index < tm::SHORTCUTS {
                            (index + 1).to_string()
                        } else {
                            String::new()
                        };
                        TmMatchView {
                            title: tm::title(index, found).into(),
                            score_badge: tm::score_badge(found).into(),
                            shortcut: shortcut.into(),
                            origin: tm::origin(found).into(),
                            source: found.tu.source.as_str().into(),
                            target: found.tu.target.as_str().into(),
                            source_diff,
                            has_diff,
                            out_of_voice,
                            quarantined: found.tm_source == Some(TmSourceType::Client),
                            exact: matches!(
                                found.match_type,
                                TmMatchType::ContextDouble | TmMatchType::ContextSingle | TmMatchType::Exact
                            ),
                            is_mt: found.tm_source == Some(TmSourceType::Mt),
                        }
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
        let Some(row) = self.current_real_row() else {
            return String::new();
        };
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
        if self.model.filter.borrow().as_str() == "all" {
            self.model.notify.row_changed(row);
        } else {
            self.model.rebuild_filter();
            self.model.notify.reset();
        }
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
        let Some(row) = self.current_real_row() else { return };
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
        self.model.rebuild_filter();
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
        *self.model.filter.borrow_mut() = "all".to_string();
        self.window.set_segment_filter("all".into());
        self.clear_storylines();
        self.refresh_lists();
        self.reset_grid();
        if opened {
            self.refresh_storylines();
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
        if step == "restore" {
            self.switch_view("backup");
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
                    kind: field.kind.into(),
                })
                .collect::<Vec<_>>(),
        )));
        self.window.set_action_form_ready(false);
        // When opened from CommandPalette (Ctrl+K), CommandPalette's `changed open`
        // closes its popup at the end of this tick and restores parent focus; opening
        // the modal on the next event-loop turn (0ms) lets `jethac/slint#85` native
        // `init` focus stick without any 30ms timer workaround.
        if self.window.global::<ShellRuntime>().get_modal_depth() > 0 {
            let weak = self.window.as_weak();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(w) = weak.upgrade() {
                    w.set_action_form_open(true);
                }
            });
        } else {
            self.window.set_action_form_open(true);
        }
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
        let Some(row) = self.current_real_row() else { return };
        let display_before = self.window.get_current_row().max(0) as usize;
        let text = self
            .pending
            .borrow_mut()
            .take()
            .map(|(_, text)| text)
            .unwrap_or_else(|| self.window.get_target_text().to_string());
        let result = self.workspace.borrow_mut().confirm(row, &text);
        let filtered = self.model.filter.borrow().as_str() != "all";
        if filtered {
            self.model.rebuild_filter();
            self.model.notify.reset();
        } else {
            self.model.notify.row_changed(row);
        }
        self.recheck_row(row);
        match result {
            Ok(_) => {
                self.show_learned();
                if filtered {
                    let vis_count = self.model.row_count();
                    if vis_count == 0 {
                        self.show_row(0);
                    } else {
                        let next_display = display_before.min(vis_count - 1);
                        self.window.invoke_select_row(next_display as i32);
                    }
                } else {
                    let next = self.workspace.borrow().next_untranslated(row);
                    let count = self.workspace.borrow().segments.len();
                    match next {
                        Some(next) => self.window.invoke_select_row(next as i32),
                        None if row + 1 < count => self.window.invoke_select_row(row as i32 + 1),
                        None => self.show_row(row),
                    }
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
                self.show_row(self.model.display_index(row).unwrap_or(0));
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
        // The Kits view (H-35, H-36, H-37) and Story Lines view (X-01).
        action(
            "kits.open",
            "Byron kits: open a kit, compare a newer one, send notes back",
            "Ctrl Shift B",
            "Kits",
            Box::new(App::open_kits),
        ),
        action(
            "storylines.open",
            "Story Lines: Byron kit threads and beats",
            "Ctrl Shift G",
            "Kits",
            Box::new(|app| app.switch_view("storylines")),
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
    let mut tools_items: Vec<&str> = vec![
        "view.theme",
        "kits.open",
        "storylines.open",
        "action.kit_import",
        "action.kit_diff",
        "action.returns_export",
    ];
    tools_items.extend(tm_items.iter().copied());
    tools_items.extend(registry_items.iter().copied());
    Rc::new(Commands::new(
        actions,
        vec![
            menu(
                "file",
                "File",
                &[
                    "file.reload-projects",
                    "file.reopen-project",
                    "file.save",
                    "go.grid",
                    "go.target",
                ],
            ),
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
                    "characters.open",
                    "action.card_create",
                    "action.card_import",
                    "characters.revisions",
                    "characters.export",
                    "action.project_voice_set",
                ],
            ),
            menu("tools", "Tools", &tools_items),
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
    let location = match (&options.selftest, &options.screenshots, &options.db) {
        // A self-test or screenshot capture keeps everything in its own folder.
        (Some(_), _, Some(db)) | (_, Some(_), Some(db)) => init::DataLocation {
            data_dir: db.parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")),
            db_path: db.clone(),
            isolated: true,
        },
        _ => init::resolve_data_location(options.db.clone()).map_err(|error| error.to_string())?,
    };
    let isolated_run = options.selftest.is_some()
        || options.screenshots.is_some()
        || std::env::var_os(init::SELFTEST_ENV).is_some();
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
    let mut screenshot_scratch: Option<std::path::PathBuf> = None;
    if options.screenshots.is_some() {
        match screenshots::prepare_db() {
            Ok((scratch_dir, db)) => {
                screenshot_scratch = Some(scratch_dir);
                options.db = Some(db);
            }
            Err(message) => {
                eprintln!("housecat-slint: screenshots refused: {message}");
                std::process::exit(2);
            }
        }
        options.open_project = None;
        options.hold = None;
        options.confirm_with = None;
        housecat_core::secrets::use_isolated_service(&format!(
            "com.housecat.screenshots.{}",
            std::process::id()
        ));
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
    window.install_thread_map();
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
        filter: RefCell::new("all".to_string()),
        visible: RefCell::new(Vec::new()),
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
        storylines: RefCell::new(storylines::StoryLinesState::default()),
        history: RefCell::new(history::HistoryState::default()),
        watcher_fingerprints: RefCell::new(Vec::new()),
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
    on_kits!(on_kit_browse_path, |app| app.browse_kit_path());
    on_kits!(on_kit_import, |app| app.import_kit());
    on_kits!(on_kit_open_storylines, |app| app.switch_view("storylines"));
    on_kits!(on_kit_run_qa, |app| app.run_kit_qa());
    on_kits!(on_kit_segment_chosen, |app, index| app.choose_kit_segment(index.max(0) as usize));
    on_kits!(on_kit_segment_activated, |app, index| app.translate_kit_segment(index.max(0) as usize));
    on_kits!(on_kit_record_chosen, |app, index| app.choose_kit_record(index.max(0) as usize));
    on_kits!(on_kit_about_chosen, |app, about| app.choose_note_about(about));
    on_kits!(on_kit_note_add, |app| app.add_kit_note());
    on_kits!(on_kit_note_chosen, |app, index| app.choose_kit_note(index.max(0) as usize));
    on_kits!(on_kit_note_delete, |app, index| app.delete_kit_note(index.max(0) as usize));
    on_kits!(on_kit_browse_returns, |app| app.browse_kit_returns_path());
    on_kits!(on_kit_returns_export, |app| app.export_kit_returns());
    on_kits!(on_kit_browse_newer, |app| app.browse_kit_newer_path());
    on_kits!(on_kit_compare, |app| app.compare_kit());
    on_kits!(on_kit_upgrade, |app| app.upgrade_kit());
    on_kits!(on_kit_change_chosen, |app, index| app.choose_kit_change(index.max(0) as usize));
    on_kits!(on_kits_close, |app| app.close_kits());

    // Header NavBar + Editor toolbar + TM Concordance + Glossary/QA + Action Form Browse
    on_kits!(on_view_selected, |app, id| app.switch_view(id.as_str()));
    on_kits!(on_action_form_browse, |app, index| app.action_form_browse(index.max(0) as usize));
    on_kits!(on_tm_match_chosen, |app, index| app.insert_match(index.max(0) as usize));
    on_kits!(on_concordance_search, |app, query| app.run_concordance(query.as_str()));
    on_kits!(on_new_project_clicked, |app| app.first_run_step("project"));
    on_kits!(on_import_file_clicked, |app| app.open_action_form("file_import"));
    on_kits!(on_watcher_scan_clicked, |app| app.refresh_watcher_alerts());
    on_kits!(on_watcher_dismiss_clicked, |app| app.dismiss_watcher_alerts());
    on_kits!(on_segment_filter_changed, |app, filter| {
        *app.model.filter.borrow_mut() = filter.to_string();
        app.reset_grid();
    });
    on_kits!(on_find_clicked, |app| app.open_jobs(jobs::Mode::Find));
    on_kits!(on_toolbar_insert_tag, |app| app.insert_next_tag());
    on_kits!(on_toolbar_copy_source, |app| app.copy_source());
    on_kits!(on_toolbar_mt_draft, |app| app.open_mt_draft());
    on_kits!(on_toolbar_ask_llm, |app| app.open_action_form("segment_ask_llm"));
    on_kits!(on_toolbar_draft_voice, |app| app.open_action_form("segment_draft_in_character"));
    on_kits!(on_toolbar_check_voice, |app| app.check_voice());
    on_kits!(on_toolbar_confirm, |app| app.confirm());
    on_kits!(on_glossary_term_chosen, |app, index| app.glossary_term_chosen(index.max(0) as usize));
    on_kits!(on_glossary_quick_add, |app, src, tgt| app.glossary_quick_add(src.as_str(), tgt.as_str()));
    on_kits!(on_qa_run, |app| app.check_file());
    on_kits!(on_qa_run_kit, |app| app.run_kit_qa());
    on_kits!(on_qa_run_lqa, |app| app.open_action_form("lqa_issue_add"));
    on_kits!(on_kit_deliver_byron, |app| app.open_action_form("kit_deliver_byron"));
    on_kits!(on_card_open_speakers, |app| app.open_speakers());
    on_kits!(on_card_open_stale, |app| app.open_stale_lines());
    on_kits!(on_card_browse_export, |app| app.browse_card_export_path());

    // Story Lines view (X-01 / Translator.png)
    on_kits!(on_storylines_item_selected, |app, id| app.select_storylines_item(id.as_str()));
    on_kits!(on_storylines_thread_selected, |app, id| app.select_storylines_thread(id.as_str()));
    on_kits!(on_storylines_go_segments, |app| app.storylines_go_to_segments());
    on_kits!(on_storylines_ask_author, |app| app.storylines_ask_author());
    on_kits!(on_storylines_open_kits, |app| app.open_kits());
    on_kits!(on_storylines_close, |app| app.switch_view("editor"));

    // Dedicated History & Checkpoints view (H-26 / H-13 / H-30)
    on_kits!(on_history_tab_changed, |app, _tab| app.refresh_history_view());
    on_kits!(on_history_create_checkpoint, |app, note| app.history_create_checkpoint(note.as_str()));
    on_kits!(on_history_checkpoint_chosen, |app, idx| app.load_checkpoint_diff(idx.max(0) as usize));
    on_kits!(on_history_rollback, |app| app.history_rollback_selected());
    on_kits!(on_history_batch_chosen, |app, idx| {
        app.history.borrow_mut().current_batch = Some(idx.max(0) as usize);
        app.window.set_history_current_batch(idx);
    });
    on_kits!(on_history_batch_undo, |app, idx| app.history_undo_batch(idx.max(0) as usize));
    on_kits!(on_history_recovered_chosen, |app, idx| {
        app.history.borrow_mut().current_recovered = Some(idx.max(0) as usize);
        app.window.set_history_current_recovered(idx);
    });
    on_kits!(on_history_recovered_restore, |app, idx| app.history_recovered_action(idx.max(0) as usize, true));
    on_kits!(on_history_recovered_discard, |app, idx| app.history_recovered_action(idx.max(0) as usize, false));
    on_kits!(on_history_close, |app| app.switch_view("editor"));

    // Backup, Restore, Kit Relocate, Obsidian Vault & Agency Packages (H-29 / #7 / H-07)
    on_kits!(on_backup_browse, |app| app.browse_backup_destination());
    on_kits!(on_backup_run, |app, dry| app.run_project_backup(dry));
    on_kits!(on_restore_browse, |app| app.browse_restore_archive());
    on_kits!(on_restore_run, |app, dry| app.run_project_restore(dry));
    on_kits!(on_relocate_browse, |app| app.browse_relocate_kit());
    on_kits!(on_relocate_run, |app| app.run_relocate_kit());
    on_kits!(on_obsidian_export_browse, |app| app.browse_obsidian_export());
    on_kits!(on_obsidian_export_run, |app, dry| app.run_obsidian_export(dry));
    on_kits!(on_obsidian_import_browse, |app| app.browse_obsidian_import());
    on_kits!(on_obsidian_import_run, |app, dry| app.run_obsidian_import(dry));
    on_kits!(on_agency_import_open, |app| app.open_action_form("package_import"));
    on_kits!(on_agency_export_open, |app| app.open_action_form("package_export"));
    on_kits!(on_sync_export_open, |app| app.open_action_form("sync_bundle_export"));
    on_kits!(on_sync_inspect_open, |app| app.open_action_form("sync_bundle_inspect"));
    on_kits!(on_sync_import_open, |app| app.open_action_form("sync_bundle_import"));
    on_kits!(on_backup_close, |app| app.switch_view("editor"));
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
                "storylines" => app.switch_view("storylines"),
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
    } else if let Some(out_dir) = options.screenshots.clone() {
        let out_dir = std::path::absolute(&out_dir).unwrap_or(out_dir);
        if let Some(scratch_dir) = screenshot_scratch.clone() {
            screenshots::run(app.clone(), out_dir, scratch_dir);
        }
    }
    slint::run_event_loop()?;
    if let Some(scratch_dir) = screenshot_scratch {
        let _ = std::fs::remove_dir_all(scratch_dir);
    }
    if housecat_core::secrets::is_isolated() {
        housecat_core::secrets::delete_isolated_entries();
    }
    if selftest_failed.get() {
        std::process::exit(1);
    }
    Ok(())
}
