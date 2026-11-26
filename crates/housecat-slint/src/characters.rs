//! The Characters view (journey H-19): glue between `ui/characters.slint`
//! and the registry's card actions.
//!
//! Nothing here knows the card format. Every read and write is a registry
//! action (`card_list`, `card_get`, `card_save`, `card_revision_list`,
//! `card_revision_compare`, `card_export`), the same ones an agent calls, so
//! the window cannot do to a card anything the registry does not describe.
//! New and Import go through the action form, as every other path-taking
//! action does.

use serde_json::{Value, json};
use slint::{ModelRc, SharedString, VecModel};

use crate::{App, CardFields, DiffRow, DifferenceView};

/// The text fields of a card, by the name the registry gives each, in the
/// order the view shows them.
const TEXT_FIELDS: [&str; 11] = [
    "name",
    "description",
    "personality",
    "mes_example",
    "creator_notes",
    "scenario",
    "first_mes",
    "system_prompt",
    "post_history_instructions",
    "creator",
    "character_version",
];

struct CardRow {
    id: String,
    name: String,
}

/// What the view is showing.
#[derive(Default)]
pub struct Characters {
    cards: Vec<CardRow>,
    current: Option<usize>,
    /// The open card's fields as last loaded or saved, to tell what changed.
    loaded: Option<Value>,
    /// The open card's revision numbers, newest first.
    revisions: Vec<u64>,
    revision: Option<usize>,
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// Tags as the field shows them, and back.
fn tags_text(fields: &Value) -> String {
    fields
        .get("tags")
        .and_then(Value::as_array)
        .map(|tags| tags.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))
        .unwrap_or_default()
}

fn tags_list(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|tag| !tag.is_empty()).map(str::to_string).collect()
}

fn origin_label(origin: &str) -> &'static str {
    match origin {
        "json" => "imported from JSON",
        "png" => "imported from PNG",
        _ => "made here",
    }
}

/// `2026-11-24T14:03:09.123+00:00` as `2026-11-24 14:03`.
fn short_date(stamp: &str) -> String {
    stamp.get(..16).map_or_else(|| stamp.to_string(), |head| head.replace('T', " "))
}

fn size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} bytes")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// One side of a difference, as a person reads it.
fn shown(value: &Value) -> String {
    match value {
        Value::Null => "(not in this revision)".into(),
        Value::String(text) if text.is_empty() => "(empty)".into(),
        Value::String(text) => text.replace('\n', " ⏎ "),
        Value::Array(items) if items.iter().all(Value::is_string) => {
            if items.is_empty() {
                "(none)".into()
            } else {
                items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
            }
        }
        other => other.to_string(),
    }
}

fn fidelity_words(fidelity: &str) -> &'static str {
    match fidelity {
        "as_imported" => "the imported file, byte for byte",
        "edited_in_place" => "the imported file with only the edited fields changed",
        "image_kept" => "the image and its other chunks kept, the card rewritten",
        _ => "written in HouseCat's SillyTavern V2 layout",
    }
}

fn entries(items: Vec<(String, String)>) -> ModelRc<crate::ListEntry> {
    App::entries(items)
}

impl App {
    /// Run a card action for the open project.
    fn card_action(&self, id: &str, arguments: Value) -> Result<Value, String> {
        self.workspace.borrow().action(id, arguments)
    }

    fn current_card_id(&self) -> Option<String> {
        let state = self.characters.borrow();
        state.current.and_then(|index| state.cards.get(index)).map(|card| card.id.clone())
    }

    /// The view's fields as the registry names them.
    fn card_fields_now(&self) -> Value {
        let fields = self.window.get_card_fields();
        json!({
            "name": fields.name.as_str(),
            "description": fields.description.as_str(),
            "personality": fields.personality.as_str(),
            "scenario": fields.scenario.as_str(),
            "first_mes": fields.first_mes.as_str(),
            "mes_example": fields.mes_example.as_str(),
            "creator_notes": fields.creator_notes.as_str(),
            "system_prompt": fields.system_prompt.as_str(),
            "post_history_instructions": fields.post_history_instructions.as_str(),
            "creator": fields.creator.as_str(),
            "character_version": fields.character_version.as_str(),
            "tags": tags_list(fields.tags.as_str()),
        })
    }

    /// What `card_save` should be sent: the fields that differ from the card
    /// as loaded. Empty when nothing was edited.
    fn card_changes(&self) -> serde_json::Map<String, Value> {
        let state = self.characters.borrow();
        let Some(loaded) = state.loaded.as_ref() else {
            return serde_json::Map::new();
        };
        let now = self.card_fields_now();
        let mut changes = serde_json::Map::new();
        for field in TEXT_FIELDS {
            // The name is stored trimmed; typing a space after it is no edit.
            let typed = text(&now, field);
            let typed = if field == "name" { typed.trim().to_string() } else { typed };
            if typed != text(loaded, field) {
                changes.insert(field.to_string(), Value::String(typed));
            }
        }
        if tags_list(&tags_text(&now)) != tags_list(&tags_text(loaded)) {
            changes.insert("tags".into(), now["tags"].clone());
        }
        changes
    }

    /// Whether the open card has edits that are not saved.
    pub fn card_is_dirty(&self) -> bool {
        !self.card_changes().is_empty()
    }

    fn refuse_while_dirty(&self) -> bool {
        if !self.card_is_dirty() {
            return false;
        }
        let name = self.window.get_card_title();
        self.window.set_card_save_result(
            format!(
                "{name} has changes that are not saved. Save them with Ctrl+S, or choose \"Discard changes to the card\" from the Characters menu."
            )
            .into(),
        );
        self.window.set_card_save_failed(true);
        true
    }

    /// Show the Characters view, on the open project's cards.
    pub fn open_characters(&self) {
        if !self.flush() {
            return;
        }
        self.window.set_kits_open(false);
        self.window.set_storylines_open(false);
        self.window.set_history_open(false);
        self.window.set_backup_open(false);
        if !self.window.get_characters_open() {
            self.refresh_characters(None);
            self.window.set_characters_open(true);
        }
        self.window.set_active_view("characters".into());
        self.window.invoke_focus_cards();
    }

    /// Go back to the translation. Refused while the card has unsaved edits.
    pub fn close_characters(&self) {
        if !self.window.get_characters_open() || self.refuse_while_dirty() {
            return;
        }
        self.window.set_characters_open(false);
        self.window.set_active_view("editor".into());
        self.window.invoke_focus_grid();
    }

    /// Throw away the edits to the open card and show it as stored.
    pub fn discard_card_changes(&self) {
        let current = self.characters.borrow().current;
        self.characters.borrow_mut().loaded = None;
        self.load_card(current);
        self.clear_card_results();
    }

    /// Read the project's cards again and show the one with id `select`, or
    /// the one that was open, or the first.
    pub fn refresh_characters(&self, select: Option<&str>) {
        let project = self.workspace.borrow().current_project().map(|project| project.id);
        let keep = select.map(str::to_string).or_else(|| self.current_card_id());
        let mut rows = Vec::new();
        let mut listed = Vec::new();
        if let Some(project) = project {
            match self.card_action("card_list", json!({ "project_id": project })) {
                Ok(result) => {
                    for card in result["cards"].as_array().into_iter().flatten() {
                        let name = text(card, "name");
                        listed.push((
                            name.clone(),
                            format!("r{} · {}", card["revision"].as_u64().unwrap_or(1), origin_label(&text(card, "origin"))),
                        ));
                        rows.push(CardRow { id: text(card, "id"), name });
                    }
                }
                Err(message) => drop(self.toasts.error(message)),
            }
        }
        let current = keep
            .and_then(|id| rows.iter().position(|card| card.id == id))
            .or(if rows.is_empty() { None } else { Some(0) });
        self.window.set_cards(entries(listed));
        self.characters.borrow_mut().cards = rows;
        self.load_card(current);
    }

    /// Load the card at `index` into the editor, with its revisions.
    fn load_card(&self, index: Option<usize>) {
        let id = index.and_then(|index| self.characters.borrow().cards.get(index).map(|card| card.id.clone()));
        let card = id.as_ref().and_then(|id| match self.card_action("card_get", json!({ "card_id": id })) {
            Ok(card) => Some(card),
            Err(message) => {
                self.toasts.error(message);
                None
            }
        });
        let switched = id != self.current_card_id();
        let Some(card) = card else {
            {
                let mut state = self.characters.borrow_mut();
                state.current = None;
                state.loaded = None;
                state.revisions.clear();
                state.revision = None;
            }
            self.window.set_current_card(-1);
            self.window.set_card_title("".into());
            self.window.set_card_revision("".into());
            self.window.set_card_fields(CardFields::default());
            self.window.set_card_save_label("Save".into());
            self.window.set_card_kept("".into());
            self.window.set_card_revisions(entries(Vec::new()));
            self.window.set_current_card_revision(-1);
            self.window.set_card_compare_label("".into());
            self.clear_card_results();
            return;
        };
        let fields = &card["fields"];
        let revision = card["revision"].as_u64().unwrap_or(1);
        let field = |name: &str| -> SharedString { text(fields, name).into() };
        self.window.set_card_fields(CardFields {
            name: field("name"),
            description: field("description"),
            personality: field("personality"),
            scenario: field("scenario"),
            first_mes: field("first_mes"),
            mes_example: field("mes_example"),
            creator_notes: field("creator_notes"),
            system_prompt: field("system_prompt"),
            post_history_instructions: field("post_history_instructions"),
            creator: field("creator"),
            character_version: field("character_version"),
            tags: tags_text(fields).into(),
        });
        self.window.set_current_card(index.map_or(-1, |index| index as i32));
        self.window.set_card_title(text(&card, "name").into());
        self.window.set_card_revision(format!("r{revision}").into());
        self.window.set_card_save_label(format!("Save as r{}", revision + 1).into());
        let kept: Vec<&str> = card["kept"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        self.window.set_card_kept(kept.join(" · ").into());
        {
            let mut state = self.characters.borrow_mut();
            state.current = index;
            state.loaded = Some(fields.clone());
        }
        if switched {
            self.window.set_card_save_note("".into());
            self.window.set_card_export_path("".into());
            self.clear_card_results();
        }
        self.load_revisions(id.as_deref().unwrap_or_default());
    }

    fn clear_card_results(&self) {
        self.window.set_card_save_result("".into());
        self.window.set_card_save_failed(false);
        self.window.set_card_export_result("".into());
        self.window.set_card_export_failed(false);
        self.window.set_card_compare_title("".into());
        self.window.set_card_differences(ModelRc::new(VecModel::from(Vec::<DifferenceView>::new())));
        self.window.set_card_diff_rows(ModelRc::new(VecModel::from(Vec::<DiffRow>::new())));
    }

    /// List the card's revisions, newest first, and select the newest.
    fn load_revisions(&self, card_id: &str) {
        let mut numbers = Vec::new();
        let mut listed = Vec::new();
        match self.card_action("card_revision_list", json!({ "card_id": card_id })) {
            Ok(result) => {
                for revision in result["revisions"].as_array().into_iter().flatten() {
                    let number = revision["revision"].as_u64().unwrap_or(0);
                    let note = revision["note"].as_str().filter(|note| !note.is_empty());
                    let title = match (note, number) {
                        (Some(note), _) => format!("r{number}  {note}"),
                        (None, 1) => "r1  First revision".to_string(),
                        (None, _) => format!("r{number}  (no note)"),
                    };
                    listed.push((title, short_date(&text(revision, "created_at"))));
                    numbers.push(number);
                }
            }
            Err(message) => drop(self.toasts.error(message)),
        }
        self.window.set_card_revisions(entries(listed));
        let first = if numbers.is_empty() { None } else { Some(0) };
        self.characters.borrow_mut().revisions = numbers;
        self.choose_revision(first);
    }

    /// The revision the selection is on and the one before it, if any.
    fn compared_pair(&self) -> Option<(u64, u64)> {
        let state = self.characters.borrow();
        let index = state.revision?;
        Some((*state.revisions.get(index + 1)?, *state.revisions.get(index)?))
    }

    pub fn choose_revision(&self, index: Option<usize>) {
        self.characters.borrow_mut().revision = index;
        self.window.set_current_card_revision(index.map_or(-1, |index| index as i32));
        let label = self.compared_pair().map_or_else(String::new, |(from, to)| format!("Compare r{from} and r{to}"));
        self.window.set_card_compare_label(label.into());
    }

    pub fn choose_card(&self, index: usize) {
        if Some(index) == self.characters.borrow().current || self.refuse_while_dirty() {
            return;
        }
        self.load_card(Some(index));
    }

    /// Save the open card as a new revision with the note in the note field.
    pub fn save_card(&self) {
        let Some(card_id) = self.current_card_id() else {
            return;
        };
        let changes = self.card_changes();
        let revision = self.window.get_card_revision();
        if changes.is_empty() {
            self.window
                .set_card_save_result(format!("Nothing has changed since {revision}, so no revision was made.").into());
            self.window.set_card_save_failed(false);
            return;
        }
        let mut arguments = changes;
        arguments.insert("card_id".into(), Value::String(card_id.clone()));
        if let Some(project) = self.workspace.borrow().current_project() {
            arguments.insert("project_id".into(), Value::String(project.id.to_string()));
        }
        let note = self.window.get_card_save_note().trim().to_string();
        if !note.is_empty() {
            arguments.insert("note".into(), Value::String(note.clone()));
        }
        match self.card_action("card_save", Value::Object(arguments)) {
            Ok(saved) => {
                let fields: Vec<&str> =
                    saved["changed_fields"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let mut said = format!("Saved as r{}", saved["revision"].as_u64().unwrap_or(0));
                if !note.is_empty() {
                    said.push_str(&format!(": {note}"));
                }
                said.push_str(&format!(" ({} changed)", fields.join(", ")));
                if let Some(stale) = saved["stale_segment_count"].as_u64().filter(|count| *count > 0) {
                    said.push_str(&format!(
                        ". {stale} translated line{} of this character predate{} it; nothing was done to them",
                        if stale == 1 { "" } else { "s" },
                        if stale == 1 { "s" } else { "" },
                    ));
                }
                said.push('.');
                self.window.set_card_save_note("".into());
                self.refresh_characters(Some(&card_id));
                self.window.set_card_save_result(said.into());
                self.window.set_card_save_failed(false);
            }
            Err(message) => {
                self.window.set_card_save_result(message.into());
                self.window.set_card_save_failed(true);
            }
        }
    }

    /// Compare the selected revision with the one before it.
    pub fn compare_revisions(&self) {
        let (Some(card_id), Some((from, to))) = (self.current_card_id(), self.compared_pair()) else {
            return;
        };
        match self.card_action("card_revision_compare", json!({ "card_id": card_id, "from": from, "to": to })) {
            Ok(result) => {
                let rows: Vec<DifferenceView> = result["differences"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|difference| DifferenceView {
                        field: text(difference, "field").into(),
                        before: shown(&difference["before"]).into(),
                        after: shown(&difference["after"]).into(),
                    })
                    .collect();
                let diff_rows: Vec<DiffRow> = rows
                    .iter()
                    .map(|row| DiffRow {
                        field: row.field.clone(),
                        before: row.before.clone(),
                        after: row.after.clone(),
                        unchanged: false,
                    })
                    .collect();
                let title = match rows.len() {
                    0 => format!("r{from} and r{to} are the same"),
                    1 => format!("r{from} → r{to}: 1 field differs"),
                    n => format!("r{from} → r{to}: {n} fields differ"),
                };
                self.window.set_card_compare_title(title.into());
                self.window.set_card_differences(ModelRc::new(VecModel::from(rows)));
                self.window.set_card_diff_rows(ModelRc::new(VecModel::from(diff_rows)));
            }
            Err(message) => {
                self.window.set_card_compare_title(message.into());
                self.window.set_card_differences(ModelRc::new(VecModel::from(Vec::<DifferenceView>::new())));
                self.window.set_card_diff_rows(ModelRc::new(VecModel::from(Vec::<DiffRow>::new())));
            }
        }
    }

    /// Native file picker for card export destination.
    pub fn browse_card_export_path(&self) {
        let default_name = format!(
            "{}.json",
            self.window
                .get_card_title()
                .to_string()
                .to_lowercase()
                .replace(' ', "-")
        );
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Export character card")
            .set_file_name(&default_name)
            .add_filter("Character card", &["json", "png"])
            .save_file()
        {
            self.window
                .set_card_export_path(path.to_string_lossy().as_ref().into());
        }
    }

    /// Write the open card to the path in the export field. `format` is
    /// `json`, `png`, or empty to go by the path's ending. What is written is
    /// the card as saved: unsaved edits are refused first.
    pub fn export_card(&self, format: &str) {
        let Some(card_id) = self.current_card_id() else {
            return;
        };
        let fail = |message: String| {
            self.window.set_card_export_result(message.into());
            self.window.set_card_export_failed(true);
        };
        if self.card_is_dirty() {
            fail("The card has changes that are not saved; an export writes the saved card. Save first (Ctrl+S).".into());
            return;
        }
        let path = self.window.get_card_export_path().trim().to_string();
        if path.is_empty() {
            fail("Type where to write the card: a path ending in .json or .png.".into());
            return;
        }
        let mut arguments = json!({ "card_id": card_id, "output_path": path });
        if !format.is_empty() {
            arguments["format"] = Value::String(format.to_string());
        }
        match self.card_action("card_export", arguments) {
            Ok(result) => {
                let written = text(&result, "path");
                let name = std::path::Path::new(&written)
                    .file_name()
                    .map_or_else(|| written.clone(), |name| name.to_string_lossy().to_string());
                let mut said = format!(
                    "{name} · {} · {}",
                    size(result["bytes"].as_u64().unwrap_or(0)),
                    fidelity_words(&text(&result, "fidelity"))
                );
                if result["changed"] == Value::Bool(false) {
                    said.push_str(" (the file already held exactly this)");
                }
                self.window.set_card_export_result(said.into());
                self.window.set_card_export_failed(false);
            }
            Err(message) => fail(message),
        }
    }

    /// After the action form ran a card action: show its card in the view.
    pub fn card_action_ran(&self, result: &Value) {
        let id = result.get("id").and_then(Value::as_str).map(str::to_string);
        self.refresh_characters(id.as_deref());
        self.window.set_characters_open(true);
    }

    /// The names of the cards listed, for the self-test.
    pub fn card_names(&self) -> Vec<String> {
        self.characters.borrow().cards.iter().map(|card| card.name.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_read_from_a_comma_separated_field_and_shown_as_one() {
        assert_eq!(tags_list(" lead, , lantern-street ,"), ["lead", "lantern-street"]);
        assert_eq!(tags_text(&json!({ "tags": ["lead", "lantern-street"] })), "lead, lantern-street");
        assert_eq!(tags_text(&json!({})), "");
    }

    #[test]
    fn a_difference_is_shown_as_a_person_reads_it() {
        assert_eq!(shown(&Value::Null), "(not in this revision)");
        assert_eq!(shown(&json!("")), "(empty)");
        assert_eq!(shown(&json!("a\nb")), "a ⏎ b");
        assert_eq!(shown(&json!(["x", "y"])), "x, y");
        assert_eq!(shown(&json!({ "depth": 4 })), "{\"depth\":4}");
    }

    #[test]
    fn sizes_and_dates_are_short() {
        assert_eq!(size(512), "512 bytes");
        assert_eq!(size(4198), "4.1 KB");
        assert_eq!(short_date("2026-11-24T14:03:09.123+00:00"), "2026-11-24 14:03");
        assert_eq!(short_date("soon"), "soon");
    }
}
