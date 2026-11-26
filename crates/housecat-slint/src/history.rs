//! Dedicated History & Checkpoints view (journeys H-26, H-13/14, H-30):
//! drives `ui/history.slint` through the registry actions using strictly
//! translator vocabulary (Checkpoint, Compare, Roll back, Batch, Draft).

use serde_json::{json, Value};
use slint::{ModelRc, VecModel};
use uuid::Uuid;

use crate::{App, DiffRow};

#[derive(Default)]
pub struct HistoryState {
    pub checkpoint_ids: Vec<Uuid>,
    pub current_checkpoint: Option<usize>,
    pub batch_ops: Vec<String>,
    pub current_batch: Option<usize>,
    pub recovered_rows: Vec<Value>,
    pub current_recovered: Option<usize>,
}

fn text(row: &Value, key: &str) -> String {
    row[key].as_str().unwrap_or_default().to_string()
}

fn line_side(side: &Value) -> String {
    if side.is_null() {
        return "(not there)".into();
    }
    if side["target_present"] == json!(false) {
        return "(untranslated)".into();
    }
    let target = text(side, "target");
    let status = text(side, "status").to_lowercase();
    if status.is_empty() {
        target
    } else {
        format!("{target}  [{status}]")
    }
}

impl App {
    pub fn refresh_history_view(&self) {
        let project = self.workspace.borrow().current_project().map(|p| p.id);
        let Some(project) = project else {
            self.window.set_history_checkpoints(App::entries(Vec::new()));
            self.window.set_history_current_checkpoint(-1);
            self.window.set_history_compare_rows(ModelRc::default());
            self.window.set_history_batches(App::entries(Vec::new()));
            self.window.set_history_recovered(App::entries(Vec::new()));
            return;
        };

        // 1. Checkpoints (H-26)
        let mut cp_ids = Vec::new();
        let mut cp_entries = Vec::new();
        if let Ok(val) = self
            .workspace
            .borrow()
            .action("checkpoint_list", json!({ "project_id": project }))
        {
            for cp in val["checkpoints"].as_array().into_iter().flatten() {
                if let Some(id) = cp["id"].as_str().and_then(|s| Uuid::parse_str(s).ok()) {
                    cp_ids.push(id);
                    let note = text(cp, "note");
                    let changed = cp["changed_since"].as_u64().unwrap_or(0);
                    let stamp = text(cp, "created_at");
                    let short = stamp.get(..16).map_or(stamp.as_str(), |s| s).replace('T', " ");
                    cp_entries.push((
                        if note.is_empty() { "Checkpoint".into() } else { note },
                        format!("{short} · {changed} line(s) differ from now"),
                    ));
                }
            }
        }
        let cp_sel = if cp_ids.is_empty() { None } else { Some(0) };
        self.window.set_history_checkpoints(App::entries(cp_entries));
        self.window
            .set_history_current_checkpoint(cp_sel.map_or(-1, |i| i as i32));

        // 2. Batch Undo (H-13 / H-14)
        let mut batch_ops = Vec::new();
        let mut batch_entries = Vec::new();
        if let Ok(val) = self
            .workspace
            .borrow()
            .action("batch_history", json!({ "project_id": project }))
        {
            for row in val["batches"].as_array().into_iter().flatten() {
                let op_id = text(row, "operation_id");
                let undone = row["undone"] == json!(true);
                batch_ops.push(op_id);
                batch_entries.push((
                    format!("{}{}", text(row, "label"), if undone { " (undone)" } else { "" }),
                    format!("{} line(s) · {}", row["lines"], text(row, "committed_at")),
                ));
            }
        }
        let b_sel = if batch_ops.is_empty() { None } else { Some(0) };
        self.window.set_history_batches(App::entries(batch_entries));
        self.window
            .set_history_current_batch(b_sel.map_or(-1, |i| i as i32));

        // 3. Recovered Work (H-30)
        let mut rec_rows = Vec::new();
        let mut rec_entries = Vec::new();
        if let Ok(kept) = self
            .workspace
            .borrow()
            .action("work_recovered", json!({ "project_id": project }))
        {
            for mut draft in kept["drafts"].as_array().cloned().unwrap_or_default() {
                draft["kind"] = json!("draft");
                rec_entries.push((
                    format!("Draft #{}: {}", draft["index"], text(&draft, "draft")),
                    format!("updated {}", text(&draft, "updated_at")),
                ));
                rec_rows.push(draft);
            }
            for mut batch in kept["batches"].as_array().cloned().unwrap_or_default() {
                batch["kind"] = json!("batch");
                rec_entries.push((
                    format!("{}: unfinished", text(&batch, "label")),
                    format!("{} line(s)", batch["lines"]),
                ));
                rec_rows.push(batch);
            }
        }
        let r_sel = if rec_rows.is_empty() { None } else { Some(0) };
        self.window.set_history_recovered(App::entries(rec_entries));
        self.window
            .set_history_current_recovered(r_sel.map_or(-1, |i| i as i32));

        {
            let mut st = self.history.borrow_mut();
            st.checkpoint_ids = cp_ids;
            st.current_checkpoint = cp_sel;
            st.batch_ops = batch_ops;
            st.current_batch = b_sel;
            st.recovered_rows = rec_rows;
            st.current_recovered = r_sel;
        }
        if let Some(idx) = cp_sel {
            self.load_checkpoint_diff(idx);
        } else {
            self.window.set_history_compare_title("".into());
            self.window.set_history_compare_rows(ModelRc::default());
        }
    }

    pub fn load_checkpoint_diff(&self, index: usize) {
        let id = self.history.borrow().checkpoint_ids.get(index).copied();
        let Some(id) = id else { return };
        self.history.borrow_mut().current_checkpoint = Some(index);
        self.window.set_history_current_checkpoint(index as i32);
        match self
            .workspace
            .borrow()
            .action("checkpoint_compare", json!({ "checkpoint_id": id }))
        {
            Ok(val) => {
                let rows: Vec<DiffRow> = val["lines"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|line| DiffRow {
                        field: format!("#{} · {}", line["index"], text(line, "source")).into(),
                        before: line_side(&line["then"]).into(),
                        after: line_side(&line["now"]).into(),
                        unchanged: false,
                    })
                    .collect();
                let count = rows.len();
                self.window.set_history_compare_title(
                    format!("Compare with now · {count} changed segment(s)").into(),
                );
                self.window
                    .set_history_compare_rows(ModelRc::new(VecModel::from(rows)));
            }
            Err(error) => {
                self.window.set_history_compare_title(error.into());
                self.window.set_history_compare_rows(ModelRc::default());
            }
        }
    }

    pub fn history_create_checkpoint(&self, note: &str) {
        let Some(project) = self.workspace.borrow().current_project().map(|p| p.id) else {
            return;
        };
        let note = note.trim();
        let label = if note.is_empty() { "Manual checkpoint" } else { note };
        if !self.flush() {
            return;
        }
        match self
            .workspace
            .borrow()
            .action("checkpoint_create", json!({ "project_id": project, "note": label }))
        {
            Ok(_) => {
                self.window.set_history_checkpoint_note("".into());
                self.window
                    .set_history_rollback_banner(format!("Saved checkpoint \"{label}\".").into());
                self.window.set_history_rollback_failed(false);
                self.refresh_history_view();
            }
            Err(error) => {
                self.window.set_history_rollback_banner(error.into());
                self.window.set_history_rollback_failed(true);
            }
        }
    }

    pub fn history_rollback_selected(&self) {
        let id = {
            let st = self.history.borrow();
            st.current_checkpoint
                .and_then(|idx| st.checkpoint_ids.get(idx).copied())
        };
        let Some(id) = id else { return };
        if !self.flush() {
            return;
        }
        let result = self.workspace.borrow().action(
            "checkpoint_rollback",
            json!({ "checkpoint_id": id, "request_key": Uuid::new_v4().to_string() }),
        );
        match result {
            Ok(done) => {
                let before = text(&done["saved_before"], "note");
                let msg = format!(
                    "Rolled back: {} line(s) restored.{}",
                    done["restored"],
                    if before.is_empty() {
                        String::new()
                    } else {
                        format!(" Your previous state was saved as \"{before}\".")
                    }
                );
                self.reload_open_file();
                self.window.set_history_rollback_banner(msg.into());
                self.window.set_history_rollback_failed(false);
                self.refresh_history_view();
            }
            Err(error) => {
                self.window.set_history_rollback_banner(error.into());
                self.window.set_history_rollback_failed(true);
            }
        }
    }

    pub fn history_undo_batch(&self, index: usize) {
        let Some(project) = self.workspace.borrow().current_project().map(|p| p.id) else {
            return;
        };
        let op = self.history.borrow().batch_ops.get(index).cloned();
        let Some(op) = op else { return };
        let result = self.workspace.borrow().action(
            "batch_undo",
            json!({ "project_id": project, "operation_id": op, "request_key": Uuid::new_v4().to_string() }),
        );
        match result {
            Ok(done) => {
                self.reload_open_file();
                self.window
                    .set_history_batch_result(format!("Batch undone ({} lines put back).", done["restored"]).into());
                self.window.set_history_batch_failed(false);
                self.refresh_history_view();
            }
            Err(error) => {
                self.window.set_history_batch_result(error.into());
                self.window.set_history_batch_failed(true);
            }
        }
    }

    pub fn history_recovered_action(&self, index: usize, restore: bool) {
        let Some(project) = self.workspace.borrow().current_project().map(|p| p.id) else {
            return;
        };
        let row = self.history.borrow().recovered_rows.get(index).cloned();
        let Some(row) = row else { return };
        let res = if row["kind"] == "draft" {
            if restore {
                self.workspace.borrow().action(
                    "draft_restore",
                    json!({ "segment_id": row["segment_id"], "request_key": Uuid::new_v4().to_string() }),
                )
            } else {
                self.workspace
                    .borrow()
                    .action("draft_discard", json!({ "segment_id": row["segment_id"] }))
            }
        } else if restore {
            self.workspace.borrow().action(
                "batch_finish",
                json!({ "project_id": project, "operation_id": row["operation_id"] }),
            )
        } else {
            self.window.set_history_recovered_result(
                "Unfinished batches must be finished before they can be undone from Batch Undo.".into(),
            );
            self.window.set_history_recovered_failed(true);
            return;
        };
        match res {
            Ok(_) => {
                self.reload_open_file();
                self.window.set_history_recovered_result(
                    (if restore { "Recovered item applied." } else { "Recovered item discarded." }).into(),
                );
                self.window.set_history_recovered_failed(false);
                self.refresh_history_view();
            }
            Err(error) => {
                self.window.set_history_recovered_result(error.into());
                self.window.set_history_recovered_failed(true);
            }
        }
    }
}
