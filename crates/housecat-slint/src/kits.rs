//! The Kits view (journeys H-35, H-36, H-37): glue between `ui/kits.slint`
//! and the registry's kit actions.
//!
//! Nothing here reads or writes a kit. Every read and write is a registry
//! action (`kit_import`, `kit_list`, `kit_segment_list`, `kit_record_list`,
//! `kit_note_add`, `kit_note_list`, `kit_note_delete`, `kit_diff`,
//! `returns_export`), the same ones an agent calls; the kit folder is opened
//! only by `housecat_core::services::byron_kit`, through `byron-formats`,
//! and only for reading. The only file the view can cause to be written is a
//! translator-returns file, which core refuses inside any `.byron` folder.

use serde_json::{Value, json};

use crate::App;

/// What a note is about, as the view's choice numbers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum About {
    #[default]
    Segment,
    Chunk,
    Fact,
}

impl About {
    fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Chunk,
            2 => Self::Fact,
            _ => Self::Segment,
        }
    }

    fn index(self) -> i32 {
        match self {
            Self::Segment => 0,
            Self::Chunk => 1,
            Self::Fact => 2,
        }
    }
}

/// A segment of the open kit as the view lists it.
#[derive(Clone, Debug)]
pub struct KitSegmentRow {
    pub segment_id: String,
    pub file_id: String,
    pub chunk_id: String,
    pub position: String,
}

/// What the view is showing.
#[derive(Default)]
pub struct Kits {
    /// Kit id and label, in `kit_list` order.
    kits: Vec<(String, String)>,
    current: Option<usize>,
    pub segments: Vec<KitSegmentRow>,
    segment: Option<usize>,
    /// Kind and Byron id of each fact, entity and alias.
    pub records: Vec<(String, String)>,
    record: Option<usize>,
    about: About,
    /// Note ids, in `kit_note_list` order, for the open kit only.
    notes: Vec<String>,
    note: Option<usize>,
    /// Chunk ids of the changed delivered segments the last compare listed.
    pub changes: Vec<String>,
}

impl Kits {
    pub fn current_id(&self) -> Option<&str> {
        self.current
            .and_then(|idx| self.kits.get(idx))
            .map(|(id, _)| id.as_str())
    }
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// A value of a kit row as a person reads it: a string as it is, an object
/// (a fact's object) by its first string.
fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Object(map) => map.values().find_map(scalar),
        _ => None,
    }
}

/// One line for a fact, entity or alias row as Byron wrote it.
fn record_detail(row: &Value) -> String {
    ["subject", "predicate", "object", "canonical", "kind", "name", "entity", "register"]
        .iter()
        .filter_map(|key| row.get(*key).and_then(scalar))
        .collect::<Vec<_>>()
        .join(" · ")
}

fn plural(count: u64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// `2026-11-24T14:03:09.123+00:00` as `2026-11-24 14:03`.
fn short_date(stamp: &str) -> String {
    stamp.get(..16).map_or_else(|| stamp.to_string(), |head| head.replace('T', " "))
}

impl App {
    fn kit_action(&self, id: &str, arguments: Value) -> Result<Value, String> {
        self.workspace.borrow().action(id, arguments)
    }

    fn current_kit_id(&self) -> Option<String> {
        let state = self.kits.borrow();
        state.current.and_then(|index| state.kits.get(index)).map(|(id, _)| id.clone())
    }

    /// Show the Kits view, on the open project's kits. The Characters view
    /// is closed first (refused while its card has unsaved edits).
    pub fn open_kits(&self) {
        if !self.flush() {
            return;
        }
        if self.window.get_characters_open() {
            self.close_characters();
            if self.window.get_characters_open() {
                return;
            }
        }
        self.window.set_storylines_open(false);
        self.window.set_history_open(false);
        self.window.set_backup_open(false);
        if !self.window.get_kits_open() {
            self.refresh_kits(None);
            self.window.set_kits_open(true);
        }
        self.window.set_active_view("kits".into());
        self.window.invoke_focus_kits();
    }

    /// Go back to the translation.
    pub fn close_kits(&self) {
        if !self.window.get_kits_open() {
            return;
        }
        self.window.set_kits_open(false);
        self.window.set_active_view("editor".into());
        self.window.invoke_focus_grid();
    }

    /// Read the project's kits again and show the one with id `select`, or
    /// the one that was open, or the first.
    pub fn refresh_kits(&self, select: Option<&str>) {
        let project = self.workspace.borrow().current_project().map(|project| project.id);
        let keep = select.map(str::to_string).or_else(|| self.current_kit_id());
        let mut rows = Vec::new();
        let mut listed = Vec::new();
        if let Some(project) = project {
            match self.kit_action("kit_list", json!({ "project_id": project })) {
                Ok(result) => {
                    for kit in result["kits"].as_array().into_iter().flatten() {
                        let label = text(kit, "label");
                        listed.push((label.clone(), format!("imported {}", short_date(&text(kit, "imported_at")))));
                        rows.push((text(kit, "kit_id"), label));
                    }
                }
                Err(message) => drop(self.toasts.error(message)),
            }
        }
        let current = keep
            .and_then(|id| rows.iter().position(|(kit, _)| *kit == id))
            .or(if rows.is_empty() { None } else { Some(0) });
        self.window.set_kit_entries(App::entries(listed));
        self.kits.borrow_mut().kits = rows;
        self.load_kit(current);
    }

    /// Show the kit at `index`: its segments, facts and notes.
    fn load_kit(&self, index: Option<usize>) {
        let previous = self.current_kit_id();
        let kit = index.and_then(|index| self.kits.borrow().kits.get(index).map(|(id, _)| id.clone()));
        let switched = kit != previous;
        self.kits.borrow_mut().current = kit.as_ref().and(index);
        self.window.set_current_kit(if kit.is_some() { index.map_or(-1, |index| index as i32) } else { -1 });

        let mut segments = Vec::new();
        let mut segment_entries = Vec::new();
        let mut records = Vec::new();
        let mut record_entries = Vec::new();
        if let Some(kit) = &kit {
            match self.kit_action("kit_segment_list", json!({ "kit_id": kit })) {
                Ok(result) => {
                    for segment in result["segments"].as_array().into_iter().flatten() {
                        let row = KitSegmentRow {
                            segment_id: text(segment, "segment_id"),
                            file_id: text(segment, "file_id"),
                            chunk_id: text(segment, "chunk_id"),
                            position: text(segment, "position"),
                        };
                        segment_entries.push((
                            text(segment, "source").replace('\n', " ⏎ "),
                            format!("{} · chunk {} · {}", row.position, row.chunk_id, text(segment, "status")),
                        ));
                        segments.push(row);
                    }
                }
                Err(message) => drop(self.toasts.error(message)),
            }
            match self.kit_action("kit_record_list", json!({ "kit_id": kit })) {
                Ok(result) => {
                    for record in result["records"].as_array().into_iter().flatten() {
                        let (kind, id) = (text(record, "kind"), text(record, "id"));
                        record_entries.push((format!("{kind} {id}"), record_detail(&record["row"])));
                        records.push((kind, id));
                    }
                }
                Err(message) => drop(self.toasts.error(message)),
            }
        }
        {
            let mut state = self.kits.borrow_mut();
            let keep = |selected: Option<usize>, len: usize| match selected {
                Some(index) if !switched && index < len => Some(index),
                _ if len > 0 => Some(0),
                _ => None,
            };
            state.segment = keep(state.segment, segments.len());
            state.record = keep(state.record, records.len());
            state.segments = segments;
            state.records = records;
        }
        self.window.set_kit_segments(App::entries(segment_entries));
        self.window.set_kit_records(App::entries(record_entries));
        let (segment, record) = {
            let state = self.kits.borrow();
            (state.segment, state.record)
        };
        self.window.set_current_kit_segment(segment.map_or(-1, |index| index as i32));
        self.window.set_current_kit_record(record.map_or(-1, |index| index as i32));
        if switched {
            self.kits.borrow_mut().changes.clear();
            self.window.set_kit_changes(App::entries(Vec::new()));
            self.window.set_current_kit_change(-1);
            self.window.set_kit_diff_summary("".into());
            self.window.set_kit_diff_failed(false);
            self.window.set_kit_upgrade_result("".into());
            self.window.set_kit_upgrade_failed(false);
            self.window.set_kit_note_result("".into());
            self.window.set_kit_returns_result("".into());
        }
        self.load_kit_notes(None);
        self.show_note_target();
    }

    /// List the open kit's notes and select the one with id `select`.
    fn load_kit_notes(&self, select: Option<&str>) {
        let kit = self.current_kit_id();
        let project = self.workspace.borrow().current_project().map(|project| project.id);
        let mut ids = Vec::new();
        let mut listed = Vec::new();
        if let (Some(kit), Some(project)) = (&kit, project) {
            match self.kit_action("kit_note_list", json!({ "project_id": project })) {
                Ok(result) => {
                    for note in result["notes"].as_array().into_iter().flatten().filter(|note| text(note, "kit_id") == *kit) {
                        listed.push((
                            text(note, "note"),
                            format!("on {} {}", text(note, "target_kind"), text(note, "target_id")),
                        ));
                        ids.push(text(note, "id"));
                    }
                }
                Err(message) => drop(self.toasts.error(message)),
            }
        }
        let current = select
            .and_then(|id| ids.iter().position(|note| note == id))
            .or_else(|| self.kits.borrow().note.filter(|index| *index < ids.len()))
            .or(if ids.is_empty() { None } else { Some(0) });
        self.window.set_kit_notes(App::entries(listed));
        self.window.set_current_kit_note(current.map_or(-1, |index| index as i32));
        let mut state = self.kits.borrow_mut();
        state.notes = ids;
        state.note = current;
    }

    /// Say what the note will be about.
    fn show_note_target(&self) {
        let state = self.kits.borrow();
        let segment = state.segment.and_then(|index| state.segments.get(index));
        let record = state.record.and_then(|index| state.records.get(index));
        let label = match state.about {
            About::Segment => segment.map_or_else(
                || "Choose a segment first.".to_string(),
                |row| format!("The segment at {} (chunk {})", row.position, row.chunk_id),
            ),
            About::Chunk => segment.map_or_else(
                || "Choose a segment first; the note is on its chunk.".to_string(),
                |row| format!("Chunk {}", row.chunk_id),
            ),
            About::Fact => match record {
                Some((kind, id)) if kind == "fact" => format!("Fact {id}"),
                _ => "Choose a fact in Facts and entities.".to_string(),
            },
        };
        self.window.set_kit_note_about(state.about.index());
        self.window.set_kit_note_target(label.into());
    }

    pub fn choose_kit(&self, index: usize) {
        if Some(index) != self.kits.borrow().current {
            self.load_kit(Some(index));
        }
    }

    pub fn choose_kit_segment(&self, index: usize) {
        {
            let mut state = self.kits.borrow_mut();
            if index >= state.segments.len() {
                return;
            }
            state.segment = Some(index);
            if state.about == About::Fact {
                state.about = About::Segment;
            }
        }
        self.window.set_current_kit_segment(index as i32);
        self.show_note_target();
    }

    pub fn choose_kit_record(&self, index: usize) {
        {
            let mut state = self.kits.borrow_mut();
            if index >= state.records.len() {
                return;
            }
            state.record = Some(index);
            state.about = About::Fact;
        }
        self.window.set_current_kit_record(index as i32);
        self.show_note_target();
    }

    pub fn choose_note_about(&self, about: i32) {
        self.kits.borrow_mut().about = About::from_index(about);
        self.show_note_target();
    }

    pub fn choose_kit_note(&self, index: usize) {
        if index < self.kits.borrow().notes.len() {
            self.kits.borrow_mut().note = Some(index);
            self.window.set_current_kit_note(index as i32);
        }
    }

    pub fn choose_kit_change(&self, index: usize) {
        if index < self.kits.borrow().changes.len() {
            self.window.set_current_kit_change(index as i32);
        }
    }

    /// Import the kit folder typed in the view, through `kit_import`, into
    /// the open project.
    pub fn import_kit(&self) {
        let fail = |message: String| {
            self.window.set_kit_import_result(message.into());
            self.window.set_kit_import_failed(true);
        };
        let path = self.window.get_kit_path().trim().to_string();
        if path.is_empty() {
            fail("Type the kit folder Byron exported.".into());
            return;
        }
        if !self.flush() {
            return;
        }
        let result = self.workspace.borrow_mut().run_action_with("kit_import", &[("path".to_string(), path)], false);
        match result {
            Ok(result) => {
                let label = text(&result, "label");
                let said = if result["changed"] == Value::Bool(true) {
                    format!(
                        "{label}: {} in {}, {}, {}. The kit folder was only read.",
                        plural(result["segments"].as_u64().unwrap_or(0), "segment", "segments"),
                        plural(result["files"].as_array().map_or(0, Vec::len) as u64, "scene", "scenes"),
                        plural(result["facts"].as_u64().unwrap_or(0), "fact", "facts"),
                        plural(result["entities"].as_u64().unwrap_or(0), "entity", "entities"),
                    )
                } else {
                    format!("{label} is already imported into this project; nothing was written.")
                };
                // The kit's scenes are files of the project now.
                self.refresh_lists();
                self.model.notify.reset();
                self.show_row(self.window.get_current_row().max(0) as usize);
                self.refresh_kits(Some(&text(&result, "kit_id")));
                self.window.set_kit_import_result(said.into());
                self.window.set_kit_import_failed(false);
            }
            Err(message) => fail(message),
        }
    }

    /// Open the kit segment at `index` in the translation, with the target
    /// editor ready for typing.
    pub fn translate_kit_segment(&self, index: usize) {
        let Some(row) = self.kits.borrow().segments.get(index).cloned() else {
            return;
        };
        if !self.flush() {
            return;
        }
        let file = self.workspace.borrow().files.iter().position(|file| file.id.to_string() == row.file_id);
        let Some(file) = file else {
            self.toasts.error("That segment's file is not in the open project.");
            return;
        };
        if self.workspace.borrow().file != Some(file) {
            self.open_file(file);
        }
        let line = self.workspace.borrow().segments.iter().position(|segment| segment.id.to_string() == row.segment_id);
        let Some(line) = line else {
            self.toasts.error("That segment is not in its file any more.");
            return;
        };
        self.window.set_kits_open(false);
        self.window.invoke_select_row(line as i32);
        self.window.invoke_focus_target();
    }

    /// Add the note typed in the view, about what the view says it is about.
    pub fn add_kit_note(&self) {
        let fail = |message: String| {
            self.window.set_kit_note_result(message.into());
            self.window.set_kit_note_failed(true);
        };
        let Some(kit) = self.current_kit_id() else {
            return;
        };
        let note = self.window.get_kit_note_text().trim().to_string();
        if note.is_empty() {
            fail("Type the note first.".into());
            return;
        }
        let mut arguments = json!({ "kit_id": kit, "text": note });
        let target: Result<(&str, String), &str> = {
            let state = self.kits.borrow();
            let segment = state.segment.and_then(|index| state.segments.get(index));
            let record = state.record.and_then(|index| state.records.get(index));
            match (state.about, segment, record) {
                (About::Segment, Some(row), _) => Ok(("segment_id", row.segment_id.clone())),
                (About::Chunk, Some(row), _) => Ok(("chunk", row.chunk_id.clone())),
                (About::Fact, _, Some((kind, id))) if kind == "fact" => Ok(("fact", id.clone())),
                (About::Fact, _, _) => Err(
                    "Choose a fact in Facts and entities; a note on an entity or an alias is not something Byron takes back.",
                ),
                _ => Err("Choose a segment first."),
            }
        };
        match target {
            Ok((key, id)) => arguments[key] = json!(id),
            Err(message) => {
                fail(message.to_string());
                return;
            }
        }
        match self.kit_action("kit_note_add", arguments) {
            Ok(result) => {
                let stored = &result["note"];
                let id = text(stored, "id");
                let on = format!("{} {}", text(stored, "target_kind"), text(stored, "target_id"));
                let said = if result["changed"] == Value::Bool(true) {
                    format!("Added note {id} on {on}.")
                } else {
                    format!("That note is already on {on} ({id}); nothing was added.")
                };
                self.window.set_kit_note_text("".into());
                self.load_kit_notes(Some(&id));
                self.window.set_kit_note_result(said.into());
                self.window.set_kit_note_failed(false);
            }
            Err(message) => fail(message),
        }
    }

    /// Delete the note at `index` of the notes list.
    pub fn delete_kit_note(&self, index: usize) {
        let Some(id) = self.kits.borrow().notes.get(index).cloned() else {
            return;
        };
        match self.kit_action("kit_note_delete", json!({ "note_id": id })) {
            Ok(result) => {
                let said = if result["changed"] == Value::Bool(true) {
                    format!("Deleted note {id}.")
                } else {
                    format!("Note {id} was already gone.")
                };
                self.kits.borrow_mut().note = Some(index.saturating_sub(1));
                self.load_kit_notes(None);
                self.window.set_kit_note_result(said.into());
                self.window.set_kit_note_failed(false);
            }
            Err(message) => {
                self.window.set_kit_note_result(message.into());
                self.window.set_kit_note_failed(true);
            }
        }
    }

    /// Write the open kit's notes as Byron translator returns to the path
    /// typed in the view.
    pub fn export_kit_returns(&self) {
        let fail = |message: String| {
            self.window.set_kit_returns_result(message.into());
            self.window.set_kit_returns_failed(true);
        };
        let Some(kit) = self.current_kit_id() else {
            return;
        };
        let out = self.window.get_kit_returns_path().trim().to_string();
        if out.is_empty() {
            fail("Type where to write the returns file, outside any .byron folder.".into());
            return;
        }
        match self.kit_action("returns_export", json!({ "kit_id": kit, "out": out })) {
            Ok(result) => {
                let mut said = format!(
                    "{} · {} ({} on facts, {} on chunks) · Byron translator returns v1",
                    text(&result, "path"),
                    plural(result["notes"].as_u64().unwrap_or(0), "note", "notes"),
                    result["fact_notes"].as_u64().unwrap_or(0),
                    result["chunk_notes"].as_u64().unwrap_or(0),
                );
                if result["changed"] == Value::Bool(false) {
                    said.push_str(" (the file already held exactly this)");
                }
                self.window.set_kit_returns_result(said.into());
                self.window.set_kit_returns_failed(false);
            }
            Err(message) => fail(message),
        }
    }

    /// Compare the open kit with the newer kit folder typed in the view and
    /// list every delivered segment the author's changes touch.
    pub fn compare_kit(&self) {
        let fail = |message: String| {
            self.kits.borrow_mut().changes.clear();
            self.window.set_kit_changes(App::entries(Vec::new()));
            self.window.set_current_kit_change(-1);
            self.window.set_kit_diff_summary(message.into());
            self.window.set_kit_diff_failed(true);
        };
        let Some(kit) = self.current_kit_id() else {
            return;
        };
        let newer = self.window.get_kit_newer_path().trim().to_string();
        if newer.is_empty() {
            fail("Type the newer kit folder Byron exported.".into());
            return;
        }
        if !self.flush() {
            return;
        }
        match self.kit_action("kit_diff", json!({ "kit_id": kit, "new": newer })) {
            Ok(result) => {
                let affected = result["affected"].as_array().cloned().unwrap_or_default();
                let delivered: Vec<&Value> =
                    affected.iter().filter(|segment| segment["delivered"] == Value::Bool(true)).collect();
                let chunks: Vec<String> = delivered.iter().map(|segment| text(segment, "chunk_id")).collect();
                let rows: Vec<(String, String)> = delivered
                    .iter()
                    .map(|segment| {
                        let reasons: Vec<&str> =
                            segment["reasons"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                        let gone = if segment["in_new_kit"] == Value::Bool(false) { " · rewritten or withdrawn" } else { "" };
                        (
                            format!("chunk {}", text(segment, "chunk_id")),
                            format!("{} · {}{gone} · {}", text(segment, "position"), text(segment, "status"), reasons.join(", ")),
                        )
                    })
                    .collect();
                let undelivered = affected.len() - delivered.len();
                let fresh = result["new_chunks_without_segment"].as_array().map_or(0, Vec::len) as u64;
                let mut summary = format!(
                    "{} changed. {} not delivered yet {} touched too. ",
                    plural(delivered.len() as u64, "delivered segment", "delivered segments"),
                    plural(undelivered as u64, "line", "lines"),
                    if undelivered == 1 { "is" } else { "are" },
                );
                if fresh > 0 {
                    summary.push_str(&format!("{} in the newer kit {} no segment here yet. ", plural(fresh, "chunk", "chunks"), if fresh == 1 { "has" } else { "have" }));
                }
                summary.push_str(&text(&result, "matching"));
                self.window.set_kit_changes(App::entries(rows));
                self.window.set_current_kit_change(if chunks.is_empty() { -1 } else { 0 });
                self.kits.borrow_mut().changes = chunks;
                self.window.set_kit_diff_summary(summary.into());
                self.window.set_kit_diff_failed(false);
            }
            Err(message) => fail(message),
        }
    }

    /// Upgrade the open kit to a newer Byron kit folder, carrying translations
    /// across unchanged chunk IDs (`kit_upgrade`, H-36).
    pub fn upgrade_kit(&self) {
        let fail = |message: String| {
            self.window.set_kit_upgrade_result(message.into());
            self.window.set_kit_upgrade_failed(true);
        };
        let Some(kit) = self.current_kit_id() else {
            fail("Select an imported kit first.".into());
            return;
        };
        let newer = self.window.get_kit_newer_path().trim().to_string();
        if newer.is_empty() {
            fail("Choose the newer Byron kit folder first.".into());
            return;
        }
        if !self.flush() {
            return;
        }
        match self.kit_action("kit_upgrade", json!({ "kit_id": kit, "new": newer })) {
            Ok(result) => {
                let said = if result["changed"] == Value::Bool(false) {
                    "This newer kit is already imported; nothing changed.".to_string()
                } else {
                    format!(
                        "Upgraded: {} carried by chunk ID · {} flagged to review · {} new · {} notes carried.",
                        result["carried_segments"].as_u64().unwrap_or(0),
                        result["flagged_for_review"].as_u64().unwrap_or(0),
                        result["new_segments"].as_u64().unwrap_or(0),
                        result["carried_notes"].as_u64().unwrap_or(0),
                    )
                };
                self.refresh_lists();
                self.model.notify.reset();
                self.show_row(self.window.get_current_row().max(0) as usize);
                self.refresh_kits(result["new_kit_id"].as_str());
                self.refresh_storylines();
                self.window.set_kit_upgrade_result(said.into());
                self.window.set_kit_upgrade_failed(false);
            }
            Err(message) => fail(message),
        }
    }

    pub fn browse_kit_path(&self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose a Byron translator kit folder")
            .pick_folder()
        {
            self.window
                .set_kit_path(folder.to_string_lossy().as_ref().into());
        }
    }

    pub fn browse_kit_returns_path(&self) {
        if let Some(file) = rfd::FileDialog::new()
            .set_title("Save Byron translator returns (JSONL)")
            .set_file_name("translator-returns.jsonl")
            .add_filter("Translator returns", &["jsonl"])
            .save_file()
        {
            self.window
                .set_kit_returns_path(file.to_string_lossy().as_ref().into());
        }
    }

    pub fn browse_kit_newer_path(&self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose the newer Byron kit folder")
            .pick_folder()
        {
            self.window
                .set_kit_newer_path(folder.to_string_lossy().as_ref().into());
        }
    }

    /// The open kit's state, for the self-test.
    pub fn kits_state(&self) -> std::cell::Ref<'_, Kits> {
        self.kits.borrow()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kit_row_is_one_line_a_person_reads() {
        let fact = json!({ "id": "fact_rank", "subject": "ent_mira", "predicate": "rank", "object": { "literal": "cadet" }, "note": "" });
        assert_eq!(record_detail(&fact), "ent_mira · rank · cadet");
        let entity = json!({ "id": "ent_halcyon", "kind": "object", "canonical": "Halcyon" });
        assert_eq!(record_detail(&entity), "Halcyon · object");
        assert_eq!(record_detail(&json!({})), "");
    }

    #[test]
    fn what_a_note_is_about_cycles_through_three_choices() {
        for about in [About::Segment, About::Chunk, About::Fact] {
            assert_eq!(About::from_index(about.index()), about);
        }
        assert_eq!(About::from_index(7), About::Segment);
        assert_eq!(plural(1, "note", "notes"), "1 note");
        assert_eq!(plural(2, "note", "notes"), "2 notes");
    }
}
