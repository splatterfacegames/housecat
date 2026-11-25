//! The list screens over the project's batches and history: checkpoints and
//! their comparison with now (H-26), batch history and undo (H-13, H-14), find
//! across the project (H-14) and the work kept after a crash (H-30). They
//! share one list dialog (`ui/picker.slint`); this decides what is in it and
//! what choosing an entry does. Every write is a registry action, so the
//! window, the CLI and MCP do the same thing.

use serde_json::{json, Value};
use uuid::Uuid;

use crate::workspace::Workspace;

#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    Checkpoints,
    Compare(Uuid),
    History,
    Find,
    Recovered,
}

/// What the list shows: the mode, and the rows as the action returned them.
#[derive(Debug, Clone)]
pub struct Jobs {
    pub mode: Mode,
    pub rows: Vec<Value>,
}

/// One entry: a title and a detail line.
pub type Entry = (String, String);

impl Jobs {
    pub fn title(&self) -> String {
        match &self.mode {
            Mode::Checkpoints => "Checkpoints".into(),
            Mode::Compare(_) => "Compare with now".into(),
            Mode::History => "History".into(),
            Mode::Find => "Find in the project".into(),
            Mode::Recovered => "Recovered work".into(),
        }
    }

    pub fn hint(&self) -> &'static str {
        match self.mode {
            Mode::Checkpoints => "Enter compares a checkpoint with now. Save a checkpoint below.",
            Mode::Compare(_) => "Each line that differs, then and now. Roll back below; where you are now is saved first.",
            Mode::History => "Enter undoes that batch, as one step.",
            Mode::Find => "Type to search source and translation. Enter goes to the line. Replace all below.",
            Mode::Recovered => "Enter restores a draft or finishes a batch. Delete discards a draft or undoes a batch.",
        }
    }

    pub fn primary(&self) -> &'static str {
        match self.mode {
            Mode::Checkpoints => "Save a checkpoint…",
            Mode::Compare(_) => "Roll back to this checkpoint",
            Mode::History => "Undo the newest",
            Mode::Find => "Replace all…",
            Mode::Recovered => "Later",
        }
    }

    pub fn empty(&self) -> &'static str {
        match self.mode {
            Mode::Checkpoints => "No checkpoints yet.",
            Mode::Compare(_) => "Nothing differs: every line is as it was then.",
            Mode::History => "No batches yet.",
            Mode::Find => "Type what to look for.",
            Mode::Recovered => "Nothing was kept: no unsaved drafts and no unfinished batches.",
        }
    }

    /// Read the list for `mode` through the registry.
    pub fn load(workspace: &Workspace, mode: Mode, query: &str) -> Result<Self, String> {
        let project = workspace.current_project().map(|p| p.id).ok_or("Open a project first.")?;
        let rows = match &mode {
            Mode::Checkpoints => list(workspace.action("checkpoint_list", json!({ "project_id": project }))?, "checkpoints"),
            Mode::Compare(id) => list(workspace.action("checkpoint_compare", json!({ "checkpoint_id": id }))?, "lines"),
            Mode::History => list(workspace.action("batch_history", json!({ "project_id": project }))?, "batches"),
            Mode::Find if query.trim().is_empty() => Vec::new(),
            Mode::Find => list(workspace.action("segment_search", json!({ "project_id": project, "text": query }))?, "hits"),
            Mode::Recovered => {
                let kept = workspace.action("work_recovered", json!({ "project_id": project }))?;
                let mut rows = list(kept.clone(), "drafts");
                for row in &mut rows {
                    row["kind"] = json!("draft");
                }
                for mut batch in list(kept, "batches") {
                    batch["kind"] = json!("batch");
                    rows.push(batch);
                }
                rows
            }
        };
        Ok(Self { mode, rows })
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.rows.iter().map(|row| entry(&self.mode, row)).collect()
    }
}

fn list(value: Value, key: &str) -> Vec<Value> {
    value[key].as_array().cloned().unwrap_or_default()
}

fn text(row: &Value, key: &str) -> String {
    row[key].as_str().unwrap_or_default().to_string()
}

fn line_text(line: &Value) -> String {
    if line.is_null() {
        return "(not there)".into();
    }
    if line["target_present"] == json!(false) {
        return "(untranslated)".into();
    }
    format!("{} ({})", text(line, "target"), line["status"].as_str().unwrap_or("").to_lowercase())
}

fn entry(mode: &Mode, row: &Value) -> Entry {
    match mode {
        Mode::Checkpoints => (
            text(row, "note"),
            format!("{} · {} line(s) differ from now", text(row, "created_at"), row["changed_since"]),
        ),
        Mode::Compare(_) => (
            format!("#{} {}", row["index"], text(row, "source")),
            format!("then: {} · now: {}", line_text(&row["then"]), line_text(&row["now"])),
        ),
        Mode::History => (
            format!("{}{}", text(row, "label"), if row["undone"] == json!(true) { " (undone)" } else { "" }),
            format!("{} line(s) · {}", row["lines"], text(row, "committed_at")),
        ),
        Mode::Find => (
            format!("{} #{}: {}", text(row, "file"), row["index"], text(row, "source")),
            if row["target_present"] == json!(true) { text(row, "target") } else { "(untranslated)".into() },
        ),
        Mode::Recovered if row["kind"] == "draft" => (
            format!("Draft #{}: {}", row["index"], text(row, "draft")),
            format!("saved now: {} · {}", if row["saved_present"] == json!(true) { text(row, "saved") } else { "(nothing)".into() }, text(row, "updated_at")),
        ),
        Mode::Recovered => (
            format!("{}: unfinished", text(row, "label")),
            format!("{} line(s) · finish it or undo what it applied", row["lines"]),
        ),
    }
}

/// What a key or button does to the row at `index`. Returns what to say.
pub enum Step {
    /// Show this list instead.
    Show(Mode),
    /// Go to this line in the grid.
    GoTo { file_id: Uuid, segment_id: Uuid },
    /// Something was written; say this.
    Done(String),
    /// Open the action form on this action, with these values typed in.
    Form(&'static str, Vec<(String, String)>),
    Close,
    Nothing,
}

fn uuid(row: &Value, key: &str) -> Option<Uuid> {
    row[key].as_str().and_then(|text| Uuid::parse_str(text).ok())
}

/// Enter on a row.
pub fn choose(workspace: &Workspace, jobs: &Jobs, index: usize) -> Result<Step, String> {
    let Some(row) = jobs.rows.get(index) else { return Ok(Step::Nothing) };
    let project = workspace.current_project().map(|p| p.id).ok_or("Open a project first.")?;
    Ok(match &jobs.mode {
        Mode::Checkpoints => match uuid(row, "id") {
            Some(id) => Step::Show(Mode::Compare(id)),
            None => Step::Nothing,
        },
        Mode::Compare(_) | Mode::Find => match (uuid(row, "file_id"), uuid(row, "segment_id")) {
            (Some(file_id), Some(segment_id)) => Step::GoTo { file_id, segment_id },
            (None, Some(segment_id)) => Step::GoTo { file_id: Uuid::nil(), segment_id },
            _ => Step::Nothing,
        },
        Mode::History => {
            let undone = workspace.action(
                "batch_undo",
                json!({ "project_id": project, "operation_id": row["operation_id"], "request_key": Uuid::new_v4().to_string() }),
            )?;
            Step::Done(format!("Undone: {} ({} line(s) put back).", text(row, "label"), count(&undone)))
        }
        Mode::Recovered if row["kind"] == "draft" => {
            workspace.action(
                "draft_restore",
                json!({ "segment_id": row["segment_id"], "request_key": Uuid::new_v4().to_string() }),
            )?;
            Step::Done(format!("Draft #{} restored to its line.", row["index"]))
        }
        Mode::Recovered => {
            let done = workspace.action("batch_finish", json!({ "project_id": project, "operation_id": row["operation_id"] }))?;
            Step::Done(format!("{} finished ({} line(s)).", text(row, "label"), count(&done)))
        }
    })
}

/// Delete on a row: discard a kept draft, or undo an unfinished batch.
pub fn remove(workspace: &Workspace, jobs: &Jobs, index: usize) -> Result<Step, String> {
    let Some(row) = jobs.rows.get(index) else { return Ok(Step::Nothing) };
    if jobs.mode != Mode::Recovered {
        return Ok(Step::Nothing);
    }
    let project = workspace.current_project().map(|p| p.id).ok_or("Open a project first.")?;
    if row["kind"] == "draft" {
        workspace.action("draft_discard", json!({ "segment_id": row["segment_id"] }))?;
        return Ok(Step::Done(format!("Draft #{} discarded; the line keeps what was saved.", row["index"])));
    }
    let undone = workspace.action(
        "batch_undo",
        json!({ "project_id": project, "operation_id": row["operation_id"], "request_key": Uuid::new_v4().to_string() }),
    )?;
    Ok(Step::Done(format!("{} undone ({} line(s) put back).", text(row, "label"), count(&undone))))
}

/// The footer button.
pub fn primary(workspace: &Workspace, jobs: &Jobs, query: &str) -> Result<Step, String> {
    let project = workspace.current_project().map(|p| p.id).ok_or("Open a project first.")?;
    Ok(match &jobs.mode {
        Mode::Checkpoints => Step::Form("checkpoint_create", Vec::new()),
        Mode::Compare(id) => {
            let done = workspace.action(
                "checkpoint_rollback",
                json!({ "checkpoint_id": id, "request_key": Uuid::new_v4().to_string() }),
            )?;
            let before = text(&done["saved_before"], "note");
            Step::Done(format!(
                "Rolled back: {} line(s) put back.{}",
                done["restored"],
                if before.is_empty() { String::new() } else { format!(" Where you were is saved as \"{before}\".") }
            ))
        }
        Mode::History => {
            let undone = workspace.action(
                "batch_undo",
                json!({ "project_id": project, "request_key": Uuid::new_v4().to_string() }),
            )?;
            Step::Done(format!("The newest batch is undone ({} line(s) put back).", count(&undone)))
        }
        Mode::Find => Step::Form("segment_replace_all", vec![("find".into(), query.to_string())]),
        Mode::Recovered => Step::Close,
    })
}

fn count(value: &Value) -> String {
    for key in ["restored", "lines", "changed_lines", "count"] {
        match &value[key] {
            Value::Number(n) => return n.to_string(),
            Value::Array(items) => return items.len().to_string(),
            _ => {}
        }
    }
    "the".into()
}
