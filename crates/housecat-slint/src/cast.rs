//! The cast screens, all on the one picker dialog (ui/picker.slint):
//!
//! * **Speakers** (Ctrl+Shift+S, H-20 and H-22): every speaker tag in the
//!   project with its line count and the character it resolves to. Enter
//!   chooses a character for the tag (a project alias, `voice_add_alias`);
//!   Delete takes the tag's alias away (`speaker_unmap`).
//! * **Who speaks this line** (Ctrl+Shift+W, H-22): choose the line's
//!   character by hand (`voice_set_speaker`), or nobody.
//! * **Mark voice change here** (Ctrl+Shift+M, H-23): choose the phase the
//!   line's character is in from this line on (`voice_mark_phase_boundary`,
//!   decided by a human).
//! * **Stale lines** (Ctrl+Shift+L, H-21): the lines the card of the current
//!   line's speaker made stale; the first entry queues them all for rework
//!   (`card_rework_queue`), the others go to the line.
//! * **Check voice** (Ctrl+Shift+V, H-20): an advisory verdict on the line
//!   (`segment_voice_check`); nothing is written.
//!
//! Every read and write is a registry action; this file only lays out lists.

use serde_json::{json, Value};
use slint::{ModelRc, VecModel};

use crate::{App, ListEntry};

/// What the picker is showing.
#[derive(Clone, Debug, Default)]
pub enum Pick {
    #[default]
    None,
    /// The project's speaker tags, in the order listed.
    Speakers(Vec<String>),
    /// Characters a tag can be mapped to: (tag, character ids).
    MapTag(String, Vec<String>),
    /// Characters for the current line: the first entry is "nobody".
    SetSpeaker(String, Vec<Option<String>>),
    /// Phases of the line's character: (character, segment, file, phase ids).
    MarkPhase { character: String, segment: String, file: String, phases: Vec<String> },
    /// Stale lines of a card: (card, segment ids); the first entry queues.
    Stale(String, Vec<String>),
    /// The voice verdict (one entry).
    Verdict,
}

/// The Ollama server the voice check asks. `HOUSECAT_OLLAMA_ENDPOINT` points
/// it elsewhere (the self-test's stand-in).
fn ollama_endpoint() -> String {
    std::env::var("HOUSECAT_OLLAMA_ENDPOINT").unwrap_or_else(|_| "http://localhost:11434".to_string())
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_string()
}

impl App {
    pub(crate) fn show_picker(&self, title: &str, entries: Vec<(String, String)>, empty: &str, hint: &str, pick: Pick) {
        self.window.set_picker_title(title.into());
        self.window.set_picker_has_query(false);
        self.window.set_picker_entries(ModelRc::new(VecModel::from(
            entries
                .into_iter()
                .map(|(title, detail)| ListEntry { title: title.into(), detail: detail.into() })
                .collect::<Vec<_>>(),
        )));
        self.window.set_picker_current(0);
        self.window.set_picker_empty_text(empty.into());
        self.window.set_picker_hint(hint.into());
        *self.pick.borrow_mut() = pick;
        if !self.window.get_picker_open() {
            self.window.set_picker_note("".into());
            self.window.set_picker_note_failed(false);
        }
        self.window.set_picker_open(true);
    }

    fn picker_says(&self, note: impl Into<String>, failed: bool) {
        self.window.set_picker_note(note.into().into());
        self.window.set_picker_note_failed(failed);
    }

    fn act(&self, id: &str, arguments: Value) -> Result<Value, String> {
        self.workspace.borrow().action(id, arguments)
    }

    fn project_id(&self) -> Option<String> {
        self.workspace.borrow().current_project().map(|project| project.id.to_string())
    }

    fn current_segment(&self) -> Option<housecat_core::models::Segment> {
        let row = self.window.get_current_row().max(0) as usize;
        self.workspace.borrow().segments.get(row).cloned()
    }

    /// Read the open file again so the grid shows new speakers and phases.
    fn reload_grid(&self) {
        self.workspace.borrow().forget_voice_names();
        let row = self.window.get_current_row();
        let file = self.workspace.borrow().file;
        if let Some(file) = file {
            self.open_file(file);
            self.window.invoke_select_row(row);
        }
    }

    pub(crate) fn open_speakers(&self) {
        let Some(project_id) = self.project_id() else {
            self.toasts.error("Open a project first.");
            return;
        };
        match self.act("speaker_list", json!({ "project_id": project_id })) {
            Ok(value) => {
                let speakers = value["speakers"].as_array().cloned().unwrap_or_default();
                let characters = self.characters_by_id(&project_id);
                let mut tags = Vec::new();
                let entries = speakers
                    .iter()
                    .map(|speaker| {
                        let tag = text(speaker, "speaker");
                        tags.push(tag.clone());
                        let who = speaker["character_id"]
                            .as_str()
                            .map(|id| characters.iter().find(|(cid, _)| cid == id).map(|(_, name)| format!("→ {name}")).unwrap_or_else(|| "→ a character".into()))
                            .unwrap_or_else(|| "unattributed: Enter to choose a character".into());
                        (format!("{tag} · {} lines", speaker["segment_count"]), who)
                    })
                    .collect();
                self.show_picker(
                    "Speakers in this project",
                    entries,
                    "No line in this project has a speaker tag.",
                    "Enter: choose the character for the tag · Delete: take the tag's alias away · Escape: close",
                    Pick::Speakers(tags),
                );
            }
            Err(message) => {
                self.toasts.error(message);
            }
        }
    }

    /// The project's characters as (id, name), the narrative characters the
    /// cards are the sheets of.
    fn characters_by_id(&self, project_id: &str) -> Vec<(String, String)> {
        self.act("voice_list_characters", json!({ "project_id": project_id }))
            .ok()
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .map(|character| (text(character, "id"), text(character, "name")))
            .collect()
    }

    fn choose_character_for_tag(&self, tag: String) {
        let Some(project_id) = self.project_id() else { return };
        let characters = self.characters_by_id(&project_id);
        let ids = characters.iter().map(|(id, _)| id.clone()).collect();
        let entries = characters.into_iter().map(|(_, name)| (name, format!("Map {tag} to this character"))).collect();
        self.show_picker(
            &format!("Map {tag} to"),
            entries,
            "This project has no characters yet: create one with Ctrl+K, Create a character, or import a card.",
            "Enter: map the tag · Escape: close",
            Pick::MapTag(tag, ids),
        );
    }

    pub(crate) fn open_set_speaker(&self) {
        let (Some(project_id), Some(segment)) = (self.project_id(), self.current_segment()) else {
            self.toasts.error("Choose a line first.");
            return;
        };
        let characters = self.characters_by_id(&project_id);
        let mut ids = vec![None];
        let mut entries = vec![("Nobody".to_string(), "Clear the line's speaker".to_string())];
        for (id, name) in characters {
            ids.push(Some(id));
            entries.push((name, "Speaks this line".to_string()));
        }
        self.show_picker(
            &format!("Who speaks line {}", segment.index + 1),
            entries,
            "",
            "Enter: set the line's speaker · Escape: close",
            Pick::SetSpeaker(segment.id.to_string(), ids),
        );
    }

    pub(crate) fn open_mark_phase(&self) {
        let Some(segment) = self.current_segment() else {
            self.toasts.error("Choose a line first.");
            return;
        };
        let Some(character) = segment.speaker_id else {
            self.toasts.error("This line has no speaker yet: Ctrl+Shift+W says who speaks it.");
            return;
        };
        let phases = self
            .act("voice_list_phases", json!({ "character_id": character }))
            .ok()
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default();
        let ids = phases.iter().map(|phase| text(phase, "id")).collect();
        let entries = phases
            .iter()
            .map(|phase| (text(phase, "name"), format!("From line {} on", segment.index + 1)))
            .collect();
        self.show_picker(
            &format!("Mark voice change at line {}", segment.index + 1),
            entries,
            "This character has no phases yet: add one with Ctrl+K, Import a card for a character.",
            "Enter: mark the phase from this line on (decided by you) · Escape: close",
            Pick::MarkPhase {
                character: character.to_string(),
                segment: segment.id.to_string(),
                file: segment.file_id.to_string(),
                phases: ids,
            },
        );
    }

    /// The card the current line is read against.
    fn current_card(&self) -> Option<String> {
        let segment = self.current_segment()?;
        let db = self.workspace.borrow().database();
        housecat_core::db::CharacterCardRepository::new(&db)
            .card_for_segment(&segment.id)
            .ok()
            .flatten()
            .map(|card| card.id.to_string())
    }

    pub(crate) fn open_stale_lines(&self) {
        let (Some(project_id), Some(card)) = (self.project_id(), self.current_card()) else {
            self.toasts.error("This line's speaker is not tied to a card: Ctrl+Shift+S maps the tag.");
            return;
        };
        match self.act("card_stale_lines", json!({ "project_id": project_id, "card_id": card })) {
            Ok(value) => {
                let lines = value["lines"].as_array().cloned().unwrap_or_default();
                let mut ids = Vec::new();
                let mut entries = Vec::new();
                if !lines.is_empty() {
                    entries.push((
                        format!("Queue all {} for rework", lines.len()),
                        format!("Against card revision {}; a line already queued is skipped", value["card_revision"]),
                    ));
                }
                for line in &lines {
                    ids.push(text(line, "segment_id"));
                    entries.push((
                        format!("Line {} · {}", line["index"].as_u64().unwrap_or(0) + 1, text(line, "target")),
                        format!("{}{}", text(line, "source"), if line["open_rework"] == true { " · queued" } else { "" }),
                    ));
                }
                self.show_picker(
                    &format!("{} lines predate card revision {}", lines.len(), value["card_revision"]),
                    entries,
                    "No line predates this card's revision.",
                    "Enter on the first entry: queue them all · Enter on a line: go to it · Escape: close",
                    Pick::Stale(card, ids),
                );
            }
            Err(message) => {
                self.toasts.error(message);
            }
        }
    }

    pub(crate) fn check_voice(&self) {
        let Some(segment) = self.current_segment() else {
            self.toasts.error("Choose a line first.");
            return;
        };
        if !self.flush() {
            return;
        }
        let checked = self.act(
            "segment_voice_check",
            json!({ "segment_id": segment.id, "endpoint": ollama_endpoint() }),
        );
        let title = format!("Voice check, line {}", segment.index + 1);
        match checked {
            Ok(value) => {
                let verdict = match value["verdict"].as_str() {
                    Some("in_voice") => "In voice",
                    Some("off_voice") => "Off voice",
                    _ => "Unclear",
                };
                self.show_picker(
                    &title,
                    vec![(
                        format!("{verdict} · advice only"),
                        format!("Checked by {} against {}'s card, revision {}", text(&value, "checked_by"), text(&value, "character_name"), value["card_revision"]),
                    )],
                    "",
                    "The line's text and status are unchanged · Escape: close",
                    Pick::Verdict,
                );
                self.picker_says(text(&value, "rationale"), false);
            }
            Err(message) => {
                self.show_picker(&title, Vec::new(), "No verdict.", "Escape: close", Pick::Verdict);
                self.picker_says(message, true);
            }
        }
    }

    pub(crate) fn picker_chosen(&self, index: usize) {
        let pick = self.pick.borrow().clone();
        match pick {
            Pick::Speakers(tags) => {
                if let Some(tag) = tags.get(index) {
                    self.choose_character_for_tag(tag.clone());
                }
            }
            Pick::MapTag(tag, ids) => {
                let (Some(project_id), Some(character)) = (self.project_id(), ids.get(index)) else { return };
                match self.act("voice_add_alias", json!({ "project_id": project_id, "character_id": character, "alias": tag })) {
                    Ok(_) => {
                        self.reload_grid();
                        self.open_speakers();
                        self.picker_says(format!("{tag} is mapped; its lines are attributed."), false);
                    }
                    Err(message) => self.picker_says(message, true),
                }
            }
            Pick::SetSpeaker(segment, ids) => {
                let Some(choice) = ids.get(index) else { return };
                let mut arguments = json!({ "segment_id": segment });
                if let Some(character) = choice {
                    arguments["character_id"] = json!(character);
                }
                match self.act("voice_set_speaker", arguments) {
                    Ok(_) => {
                        self.window.set_picker_open(false);
                        self.reload_grid();
                        self.toasts.success("The line's speaker is set.");
                    }
                    Err(message) => self.picker_says(message, true),
                }
            }
            Pick::MarkPhase { character, segment, file, phases } => {
                let (Some(project_id), Some(phase)) = (self.project_id(), phases.get(index)) else { return };
                let marked = self.act(
                    "voice_mark_phase_boundary",
                    json!({
                        "project_id": project_id,
                        "character_id": character,
                        "phase_id": phase,
                        "file_id": file,
                        "from_segment_id": segment,
                        "note": "Marked in the editor",
                    }),
                );
                match marked {
                    Ok(value) => {
                        self.reload_grid();
                        self.picker_says(
                            format!(
                                "Boundary marked: lines {} to {}, {} restamped.",
                                value["from_idx"].as_u64().unwrap_or(0) + 1,
                                value["to_idx"].as_u64().unwrap_or(0) + 1,
                                value["segments_restamped"]
                            ),
                            false,
                        );
                    }
                    Err(message) => self.picker_says(message, true),
                }
            }
            Pick::Stale(card, ids) => {
                if index == 0 {
                    let Some(project_id) = self.project_id() else { return };
                    match self.act("card_rework_queue", json!({ "project_id": project_id, "card_id": card })) {
                        Ok(value) => {
                            let note = format!("{} queued · {} skipped (already queued)", value["queued"], value["skipped"]);
                            self.open_stale_lines();
                            self.picker_says(note, false);
                        }
                        Err(message) => self.picker_says(message, true),
                    }
                } else if let Some(segment) = ids.get(index - 1) {
                    self.window.set_picker_open(false);
                    let row = self.workspace.borrow().segments.iter().position(|s| s.id.to_string() == *segment);
                    if let Some(row) = row {
                        self.window.invoke_select_row(row as i32);
                        self.window.invoke_focus_target();
                    }
                }
            }
            Pick::Verdict | Pick::None => {}
        }
    }

    pub(crate) fn picker_removed(&self, index: usize) {
        let pick = self.pick.borrow().clone();
        if let Pick::Speakers(tags) = pick {
            let (Some(project_id), Some(tag)) = (self.project_id(), tags.get(index)) else { return };
            match self.act("speaker_unmap", json!({ "project_id": project_id, "speaker": tag })) {
                Ok(value) => {
                    self.reload_grid();
                    self.open_speakers();
                    let note = if value["changed"] == true {
                        format!("{tag}'s alias is gone.")
                    } else {
                        format!("{tag} had no project alias to take away.")
                    };
                    self.picker_says(note, false);
                }
                Err(message) => self.picker_says(message, true),
            }
        }
    }

    pub(crate) fn picker_closed(&self) {
        *self.pick.borrow_mut() = Pick::None;
        self.window.invoke_focus_grid();
    }
}
