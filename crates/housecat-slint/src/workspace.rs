//! The state behind the window: which project and file are open, the
//! segments on screen, and the edits made to them.
//!
//! Nothing here knows about Slint, so it is tested without a window. It holds
//! no logic of its own either: every read is a repository call and every
//! write goes through `housecat_core::services::edit::apply_edit`, the same
//! revision-checked operation the Tauri shell's `apply_segment_edit` command
//! calls. The shell only decides *which* edit to ask for.

use std::cell::RefCell;
use std::sync::Arc;

use housecat_core::db::{Database, ProjectRepository, SegmentRepository};
use housecat_core::models::{
    ActorId, ApplyOutcome, EditSegmentRequest, FieldChange, OperationId, Project, ProjectFile,
    RevisionToken, Segment, SegmentPatch, SegmentStatus,
};
use housecat_core::models::TmMatch;
use housecat_core::services::confirm::{self, ConfirmError, ConfirmReceipt, ConfirmRequest};
use housecat_core::services::edit;
use housecat_core::services::qa_review;
use housecat_core::services::terminology::SegmentTerminology;
use housecat_core::services::tm_match::{self, TmMatchQuery};
use uuid::Uuid;

/// The actor recorded on every edit made from this shell. The Tauri shell
/// uses the same value, so the operation ledger does not distinguish the two.
pub const ACTOR: &str = "desktop:local";

/// What the status column shows. `Draft` with no target text is shown as
/// untranslated; the stored status is unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowStatus {
    Untranslated,
    Draft,
    Translated,
    Reviewed,
    Rejected,
}

impl RowStatus {
    pub fn of(segment: &Segment) -> Self {
        match segment.status {
            SegmentStatus::Draft if segment.target.is_empty() => Self::Untranslated,
            SegmentStatus::Draft => Self::Draft,
            SegmentStatus::Translated => Self::Translated,
            SegmentStatus::Reviewed | SegmentStatus::Approved => Self::Reviewed,
            SegmentStatus::Rejected => Self::Rejected,
        }
    }
}

/// Why an edit did not land. The text is shown to the translator as is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditProblem {
    /// Nothing is open at that row.
    NoSuchRow,
    /// Someone else changed the segment since it was loaded. The row has been
    /// reloaded from the database; the translator's text was not written.
    Conflict,
    /// The edit service refused it (a locked segment, for instance).
    Rejected { code: String, message: String },
    /// A database or service failure.
    Failed(String),
    /// QA found something the project's profile blocks a confirm on (H-16).
    /// Nothing was written; the messages say what to fix.
    Blocked(Vec<String>),
}

impl std::fmt::Display for EditProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSuchRow => write!(f, "No segment is selected."),
            Self::Conflict => write!(
                f,
                "This segment changed somewhere else. It was reloaded and your edit was not saved."
            ),
            Self::Rejected { message, .. } => write!(f, "Not saved: {message}"),
            Self::Failed(message) => write!(f, "Not saved: {message}"),
            Self::Blocked(messages) => write!(
                f,
                "Not confirmed: QA blocks this line. {} Fix it, or ignore the finding with a reason in the QA panel (F7).",
                messages.join(" ")
            ),
        }
    }
}

/// One argument the action form asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormField {
    pub name: &'static str,
    pub required: bool,
    pub label: String,
    pub hint: &'static str,
    pub kind: &'static str,
}

/// A registry action's result as a person reads it: one line per top-level
/// field, lists as a count, nested objects by their own scalar fields.
pub fn describe_result(value: &serde_json::Value) -> String {
    use serde_json::Value;
    fn scalar(value: &Value) -> Option<String> {
        match value {
            Value::String(text) => Some(text.clone()),
            Value::Bool(flag) => Some(if *flag { "yes".into() } else { "no".into() }),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        }
    }
    let Value::Object(map) = value else {
        return scalar(value).unwrap_or_else(|| value.to_string());
    };
    let mut lines = Vec::new();
    for (key, value) in map {
        let label = key.replace('_', " ");
        match value {
            Value::Null => {}
            Value::Array(items) if key == "drafts" => {
                if items.is_empty() {
                    lines.push("drafts: 0".to_string());
                } else {
                    lines.push(format!("drafts ({}):", items.len()));
                    for (idx, item) in items.iter().enumerate() {
                        let text = item["text"]
                            .as_str()
                            .or_else(|| item["target"].as_str())
                            .unwrap_or_default();
                        let rationale = item["rationale"]
                            .as_str()
                            .or_else(|| item["notes"].as_str())
                            .unwrap_or_default();
                        if rationale.is_empty() {
                            lines.push(format!("  {}. {}", idx + 1, text));
                        } else {
                            lines.push(format!("  {}. {} — {}", idx + 1, text, rationale));
                        }
                    }
                }
            }
            Value::Array(items) => lines.push(format!("{label}: {}", items.len())),
            Value::Object(inner) => {
                let parts: Vec<String> = inner
                    .iter()
                    .filter_map(|(key, value)| scalar(value).map(|text| format!("{} {text}", key.replace('_', " "))))
                    .collect();
                lines.push(format!("{label}: {}", parts.join(", ")));
            }
            other => lines.push(format!("{label}: {}", scalar(other).unwrap_or_default())),
        }
    }
    lines.join("\n")
}

/// Counts for the status bar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub total: usize,
    pub untranslated: usize,
    pub draft: usize,
    pub translated: usize,
    pub reviewed: usize,
    pub rejected: usize,
}

pub struct Workspace {
    db: Arc<Database>,
    pub projects: Vec<Project>,
    pub project: Option<usize>,
    pub files: Vec<ProjectFile>,
    pub file: Option<usize>,
    pub segments: Vec<Segment>,
    /// Character and phase names by id, for the grid's speaker column.
    voice_names: RefCell<std::collections::HashMap<Uuid, String>>,
    /// The open file's QA findings as last checked (H-16), in segment order.
    pub findings: Vec<qa_review::Finding>,
    /// Whether the open file has been checked since it was opened.
    pub findings_checked: bool,
    /// What the last confirm did, for the status line: whether the project
    /// memory learned the line, and why not when it did not.
    pub last_confirm: Option<ConfirmReceipt>,
    /// The last confirm found the line already confirmed with this text and
    /// wrote nothing.
    pub last_confirm_unchanged: bool,
    /// The row on screen, for an action that takes "the segment under the
    /// caret".
    pub active_row: usize,
}

impl Workspace {
    pub fn new(db: Arc<Database>) -> Result<Self, String> {
        let mut workspace = Self {
            db,
            projects: Vec::new(),
            project: None,
            files: Vec::new(),
            file: None,
            segments: Vec::new(),
            voice_names: RefCell::new(std::collections::HashMap::new()),
            findings: Vec::new(),
            findings_checked: false,
            last_confirm: None,
            last_confirm_unchanged: false,
            active_row: 0,
        };
        workspace.refresh_projects()?;
        Ok(workspace)
    }

    /// Reload the project list (the Tauri `list_projects` command).
    pub fn refresh_projects(&mut self) -> Result<(), String> {
        let open = self.current_project().map(|project| project.id);
        self.projects = ProjectRepository::new(&self.db)
            .list_projects()
            .map_err(|error| error.to_string())?;
        self.project = open.and_then(|id| self.projects.iter().position(|p| p.id == id));
        if self.project.is_none() {
            self.files.clear();
            self.file = None;
            self.segments.clear();
        }
        Ok(())
    }

    /// The database behind the window, for a self-test to read back what the
    /// window stored.
    pub fn database(&self) -> Arc<Database> {
        self.db.clone()
    }

    pub fn current_project(&self) -> Option<&Project> {
        self.project.and_then(|index| self.projects.get(index))
    }

    pub fn current_file(&self) -> Option<&ProjectFile> {
        self.file.and_then(|index| self.files.get(index))
    }

    /// Open a project: load its files (`list_project_files`) and open the
    /// first one, as the React shell does when a project has files.
    pub fn open_project(&mut self, index: usize) -> Result<(), String> {
        let project = self
            .projects
            .get(index)
            .ok_or_else(|| "No such project.".to_string())?;
        let files = ProjectRepository::new(&self.db)
            .list_files(&project.id)
            .map_err(|error| error.to_string())?;
        self.project = Some(index);
        self.files = files;
        self.file = None;
        self.segments.clear();
        if !self.files.is_empty() {
            self.open_file(0)?;
        }
        Ok(())
    }

    /// The registry actions the command palette offers: every one the
    /// registry marks for a palette (it leaves out the calls only a program
    /// makes, such as an edit carrying an operation id and a JSON patch). One
    /// whose arguments the window knows (the open project, the open file)
    /// runs at once; one that needs more (a path, a name) opens the action
    /// form, which asks for exactly those.
    pub fn palette_actions() -> Vec<&'static housecat_core::services::actions::Spec> {
        housecat_core::services::actions::all()
            .iter()
            .map(|action| &action.spec)
            .filter(|spec| spec.palette)
            .collect()
    }

    /// What was typed into an action-form field, as the JSON value its kind
    /// of parameter takes: a whole number, true or false (also yes and no), a
    /// list split on commas and whitespace, an object written as JSON. Text
    /// that is not what the kind wants is sent as the text it is, so the
    /// registry's own refusal says what is wrong and what to type.
    pub fn typed_value(
        kind: housecat_core::services::actions::ParamKind,
        text: &str,
    ) -> serde_json::Value {
        use housecat_core::services::actions::ParamKind;
        use serde_json::Value;

        let as_typed = || Value::String(text.to_string());
        match kind {
            ParamKind::UuidList | ParamKind::TextList => Value::Array(
                text.split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|item| !item.is_empty())
                    .map(|item| Value::String(item.to_string()))
                    .collect(),
            ),
            ParamKind::Integer => text.parse::<i64>().map_or_else(|_| as_typed(), Value::from),
            ParamKind::Boolean => match text.to_ascii_lowercase().as_str() {
                "true" | "yes" => Value::Bool(true),
                "false" | "no" => Value::Bool(false),
                _ => as_typed(),
            },
            ParamKind::Object => serde_json::from_str::<Value>(text)
                .ok()
                .filter(Value::is_object)
                .unwrap_or_else(as_typed),
            ParamKind::ObjectList => serde_json::from_str::<Value>(text)
                .ok()
                .filter(Value::is_array)
                .unwrap_or_else(as_typed),
            // Text, paths and ids go as typed; the registry checks them and
            // says what is wrong.
            _ => as_typed(),
        }
    }

    /// What the action form must ask for: every argument of `id` the window
    /// cannot fill in from what is open. Empty when the action can run as is.
    pub fn form_fields(id: &str) -> Vec<FormField> {
        use housecat_core::services::actions::ParamKind;
        let Some(action) = housecat_core::services::actions::find(id) else {
            return Vec::new();
        };
        action
            .spec
            .params
            .iter()
            .filter(|param| param.context.is_none())
            .map(|param| FormField {
                name: param.name,
                required: param.required,
                label: if param.required {
                    param.name.replace('_', " ")
                } else {
                    format!("{} (optional)", param.name.replace('_', " "))
                },
                hint: param.about,
                kind: match param.kind {
                    ParamKind::Path => "path",
                    ParamKind::Boolean => "bool",
                    ParamKind::Integer => "int",
                    _ => "text",
                },
            })
            .collect()
    }

    /// Run a registry action. The open project and file fill the arguments
    /// that name them; `typed` holds what the action form collected, by
    /// argument name (an empty value is an argument left out). The segments
    /// and the file list are read again after a real run, since an action may
    /// have changed them.
    pub fn run_action_with(
        &mut self,
        id: &str,
        typed: &[(String, String)],
        dry_run: bool,
    ) -> Result<serde_json::Value, String> {
        use housecat_core::services::actions::{self, Context};

        let action = actions::find(id).ok_or_else(|| format!("There is no action named {id}."))?;
        let mut arguments = serde_json::Map::new();
        for param in action.spec.params {
            let context = match param.context {
                Some(Context::Project) => Some(
                    self.current_project().map(|project| project.id).ok_or("Open a project first.")?,
                ),
                Some(Context::File) => {
                    Some(self.current_file().map(|file| file.id).ok_or("Open a file first.")?)
                }
                Some(Context::Segment) => Some(
                    self.segments.get(self.active_row).map(|segment| segment.id).ok_or("Open a line first.")?,
                ),
                None => None,
            };
            if let Some(id) = context {
                arguments.insert(param.name.to_string(), serde_json::Value::String(id.to_string()));
                continue;
            }
            let Some(text) = typed
                .iter()
                .find(|(name, _)| name == param.name)
                .map(|(_, value)| value.trim())
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            arguments.insert(param.name.to_string(), Self::typed_value(param.kind, text));
        }
        if dry_run {
            arguments.insert("dry_run".to_string(), serde_json::Value::Bool(true));
        }
        let result = actions::run(&self.db, id, &arguments, "desktop:local")
            .map_err(|failure| format!("{} {}", failure.error, failure.next))?;
        if !dry_run {
            self.reload_open()?;
        }
        Ok(result)
    }

    /// Run a registry action with exactly these arguments, as this shell.
    /// For a screen that supplies every argument itself (the Characters
    /// view); nothing is filled in from what is open and nothing is reloaded.
    pub fn action(&self, id: &str, arguments: serde_json::Value) -> Result<serde_json::Value, String> {
        let arguments = arguments.as_object().cloned().unwrap_or_default();
        housecat_core::services::actions::run(&self.db, id, &arguments, ACTOR)
            .map_err(|failure| format!("{} {}", failure.error, failure.next))
    }

    /// H-30: keep what is typed into `row`, as it is typed, so a crash before
    /// the autosave loses nothing. The draft is dropped once the line holds it.
    pub fn record_draft(&self, row: usize, text: &str) {
        if let Some(segment) = self.segments.get(row) {
            let _ = housecat_core::services::drafts::record(
                &self.db,
                housecat_core::services::drafts::DESKTOP_CLIENT,
                segment.id,
                text,
            );
        }
    }

    /// The line holds what was typed: its kept draft is no longer needed.
    pub fn clear_draft(&self, row: usize) {
        if let Some(segment) = self.segments.get(row) {
            let _ = housecat_core::services::drafts::clear(
                &self.db,
                housecat_core::services::drafts::DESKTOP_CLIENT,
                segment.id,
            );
        }
    }

    /// Read the open project's files and the open file's segments again.
    fn reload_open(&mut self) -> Result<(), String> {
        let Some(project) = self.current_project().map(|project| project.id) else {
            return Ok(());
        };
        let open_file = self.current_file().map(|file| file.id);
        self.files = ProjectRepository::new(&self.db).list_files(&project).map_err(|error| error.to_string())?;
        self.file = open_file.and_then(|id| self.files.iter().position(|file| file.id == id));
        match self.file {
            Some(index) => self.open_file(index)?,
            None => self.segments.clear(),
        }
        Ok(())
    }

    /// Run a registry action with the open project and file as its
    /// arguments, and say in one line what happened.
    pub fn run_action(&mut self, id: &str) -> Result<String, String> {
        let result = self.run_action_with(id, &[], false)?;
        let title = housecat_core::services::actions::find(id).map_or(id, |action| action.spec.title);
        let count = |key: &str| result.get(key).and_then(serde_json::Value::as_array).map(Vec::len);
        Ok(if let Some(restored) = count("restored") {
            match restored {
                0 => format!("{title}: nothing to restore."),
                1 => format!("{title}: 1 segment restored at the end of the file."),
                n => format!("{title}: {n} segments restored at the end of the file."),
            }
        } else if let Some(found) = result.get("count").and_then(serde_json::Value::as_u64) {
            format!("{title}: {found}.")
        } else {
            format!("{title}: done.")
        })
    }

    /// Open a file of the current project (`list_segments_by_file`).
    pub fn open_file(&mut self, index: usize) -> Result<(), String> {
        let file = self
            .files
            .get(index)
            .ok_or_else(|| "No such file.".to_string())?;
        let same_file = self.current_file().map(|open| open.id) == Some(file.id);
        let file_id = file.id;
        self.segments = SegmentRepository::new(&self.db)
            .list_segments_by_file(&file_id)
            .map_err(|error| error.to_string())?;
        self.voice_names.borrow_mut().clear();
        self.file = Some(index);
        // Another file's findings are not this one's; the same file read
        // again (after an action) keeps its list.
        if !same_file {
            self.findings.clear();
            self.findings_checked = false;
        }
        Ok(())
    }

    pub fn progress(&self) -> Progress {
        let mut progress = Progress {
            total: self.segments.len(),
            ..Progress::default()
        };
        for segment in &self.segments {
            match RowStatus::of(segment) {
                RowStatus::Untranslated => progress.untranslated += 1,
                RowStatus::Draft => progress.draft += 1,
                RowStatus::Translated => progress.translated += 1,
                RowStatus::Reviewed => progress.reviewed += 1,
                RowStatus::Rejected => progress.rejected += 1,
            }
        }
        progress
    }

    /// Save the target text of `row`. Typing into a segment that had no
    /// status beyond draft leaves it a draft; the status is not touched.
    ///
    /// Returns whether anything changed.
    pub fn set_target(&mut self, row: usize, text: &str) -> Result<bool, EditProblem> {
        let unchanged = self
            .segments
            .get(row)
            .ok_or(EditProblem::NoSuchRow)?
            .target
            == text;
        if unchanged {
            return Ok(false);
        }
        self.apply(
            row,
            SegmentPatch {
                target: FieldChange::Set(text.to_string()),
                ..SegmentPatch::default()
            },
        )
    }

    /// Who speaks `segment` and in which phase, split for the SpeakerBadge chip:
    /// `(speaker_name, phase_name, deterministic_color_index)`.
    pub fn speaker_parts(&self, segment: &Segment) -> (String, String, i32) {
        let name = |id: Uuid, character: bool| -> Option<String> {
            if let Some(known) = self.voice_names.borrow().get(&id) {
                return Some(known.clone());
            }
            let found = if character {
                housecat_core::services::character::get_character(&self.db, &id).ok().flatten().map(|c| c.name)
            } else {
                housecat_core::services::character::get_phase(&self.db, &id).ok().flatten().map(|p| p.name)
            }?;
            self.voice_names.borrow_mut().insert(id, found.clone());
            Some(found)
        };
        let who = segment
            .speaker_id
            .and_then(|id| name(id, true))
            .or_else(|| segment.speaker_raw.clone())
            .unwrap_or_default();
        let phase = segment
            .phase_id
            .and_then(|id| name(id, false))
            .unwrap_or_default();
        let color = who.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32)) as i32;
        (who, phase, color)
    }

    /// Who speaks `segment` and in which phase, for the grid: "Mika · Before
    /// the fire", the raw tag when it resolves to no character, or nothing.
    pub fn speaker_label(&self, segment: &Segment) -> String {
        let (who, phase, _) = self.speaker_parts(segment);
        if !who.is_empty() && !phase.is_empty() {
            format!("{who} · {phase}")
        } else {
            who
        }
    }

    /// Short Byron chunk badge if this segment carries a Byron chunk id in metadata.
    pub fn chunk_badge(&self, segment: &Segment) -> String {
        let Some(chunk) = segment.metadata.properties.get("byron_chunk_id").filter(|c| !c.is_empty()) else {
            return String::new();
        };
        if chunk.len() > 10 {
            format!("chunk {}…{}", &chunk[..4], &chunk[chunk.len() - 2..])
        } else {
            format!("chunk {chunk}")
        }
    }

    /// Short origin cue for the Source header ("ch02/market · line 214").
    pub fn segment_origin(&self, segment: &Segment) -> String {
        let origin = segment
            .metadata
            .properties
            .get("origin")
            .or_else(|| segment.metadata.properties.get("byron_position"))
            .or(segment.metadata.context_group.as_ref())
            .cloned()
            .unwrap_or_default();
        if origin.is_empty() {
            format!("Line {}", segment.index + 1)
        } else {
            format!("{origin} · line {}", segment.index + 1)
        }
    }

    /// Forget the cached names (after a character or phase changed).
    pub fn forget_voice_names(&self) {
        self.voice_names.borrow_mut().clear();
    }

    /// Confirm `row` with `text`: one journalled operation through
    /// `services::confirm` saves the text if it differs, marks the segment
    /// reviewed and teaches the project memory the line (journey H-12). The
    /// Tauri shell's Ctrl+Enter and the `segment_confirm` action call the
    /// same service. It presents the revision this window last read, so a
    /// write from elsewhere since is a conflict, not an overwrite.
    ///
    /// Returns whether anything changed.
    pub fn confirm(&mut self, row: usize, text: &str) -> Result<bool, EditProblem> {
        let segment = self.segments.get(row).ok_or(EditProblem::NoSuchRow)?;
        // A confirmed line confirmed again unchanged writes nothing, not even
        // a ledger operation.
        if segment.target == text && segment.target_present && segment.status == SegmentStatus::Reviewed {
            self.last_confirm_unchanged = true;
            return Ok(false);
        }
        let blockers = self.confirm_blockers(row, text)?;
        if !blockers.is_empty() {
            return Err(EditProblem::Blocked(blockers.into_iter().map(|finding| finding.message).collect()));
        }
        self.last_confirm_unchanged = false;
        let segment_id = segment.id;
        let request = ConfirmRequest {
            segment_id,
            actor_id: ActorId(ACTOR.to_string()),
            operation_id: OperationId(Uuid::new_v4()),
            expected_revision: Some(RevisionToken(segment.revision)),
            policy: None,
            target: Some(text.to_string()),
        };
        match confirm::confirm_segment(&self.db, &request) {
            Ok(receipt) => {
                let changed = receipt.status_changed || receipt.learned;
                self.reload_row(row, segment_id)?;
                self.last_confirm = Some(receipt);
                Ok(changed)
            }
            Err(ConfirmError::RevisionConflict { .. }) => {
                self.reload_row(row, segment_id)?;
                Err(EditProblem::Conflict)
            }
            Err(ConfirmError::SegmentLocked(_)) => Err(EditProblem::Rejected {
                code: "locked".into(),
                message: "this segment is locked".into(),
            }),
            Err(error) => Err(EditProblem::Failed(error.to_string())),
        }
    }

    /// The translation memory's matches for `row`, best first, in the
    /// product's order (102%, 101%, 100%, out of voice, fuzzy), from the
    /// memories linked to the project. The same service the Tauri
    /// `find_tm_matches` command and the `tm_find_matches` action call.
    pub fn matches(&self, row: usize) -> Result<Vec<TmMatch>, String> {
        let (Some(project), Some(segment)) = (self.current_project(), self.segments.get(row)) else {
            return Ok(Vec::new());
        };
        let neighbour = |index: Option<usize>| {
            index.and_then(|index| self.segments.get(index)).map(|segment| segment.source.clone())
        };
        let query = TmMatchQuery {
            source_text: segment.source.clone(),
            source_lang: project.source_lang.to_string(),
            target_lang: project.target_lang.to_string(),
            tm_ids: Vec::new(),
            project_id: project.id.to_string(),
            preceding_source: neighbour(row.checked_sub(1)),
            following_source: neighbour(Some(row + 1)),
            fuzzy_threshold: None,
            segment_id: Some(segment.id.to_string()),
            voice_scope: None,
        };
        tm_match::find_matches(&self.db, &query).map_err(|error| error.to_string())
    }

    /// The next row after `row` that still needs a translation, wrapping
    /// around once. `None` when every other row has one.
    pub fn next_untranslated(&self, row: usize) -> Option<usize> {
        let count = self.segments.len();
        (1..count)
            .map(|step| (row + step) % count)
            .find(|index| RowStatus::of(&self.segments[*index]) == RowStatus::Untranslated)
    }

    fn apply(&mut self, row: usize, patch: SegmentPatch) -> Result<bool, EditProblem> {
        let segment = self.segments.get(row).ok_or(EditProblem::NoSuchRow)?;
        let segment_id = segment.id;
        let outcome = edit::apply_edit(
            &self.db,
            &EditSegmentRequest {
                operation_id: OperationId(Uuid::new_v4()),
                actor_id: ActorId(ACTOR.to_string()),
                segment_id,
                expected_revision: RevisionToken(segment.revision),
                patch,
                draft_key: None,
            },
        )
        .map_err(|error| EditProblem::Failed(error.to_string()))?;

        match outcome {
            ApplyOutcome::Applied { value, .. } => {
                self.reload_row(row, segment_id)?;
                Ok(value.changed)
            }
            ApplyOutcome::Conflict { .. } => {
                self.reload_row(row, segment_id)?;
                Err(EditProblem::Conflict)
            }
            ApplyOutcome::Rejected { code, message } => {
                // A stale revision is reported as a rejection by the edit
                // service; show it as the conflict it is and reload.
                if code.contains("stale") || code.contains("revision") {
                    self.reload_row(row, segment_id)?;
                    return Err(EditProblem::Conflict);
                }
                Err(EditProblem::Rejected { code, message })
            }
        }
    }

    // -- Glossary and QA (H-15, H-16) --------------------------------------
    //
    // Every read and write here is a registry action; the window only
    // decides when to ask.

    /// The open project's glossary terms recognised in `source` (and, with
    /// `target`, which of them the target uses): `glossary_match`, the same
    /// recognition QA and the MT hint use. `None` when no project is open.
    pub fn terms(&self, source: &str, target: Option<&str>) -> Result<Option<SegmentTerminology>, String> {
        let Some(project) = self.current_project().map(|project| project.id) else {
            return Ok(None);
        };
        if source.is_empty() {
            return Ok(None);
        }
        let mut arguments = serde_json::json!({ "project_id": project, "text": source });
        if let Some(target) = target.filter(|target| !target.is_empty()) {
            arguments["target"] = serde_json::Value::String(target.to_string());
        }
        let value = self.action("glossary_match", arguments)?;
        serde_json::from_value(value).map(Some).map_err(|error| error.to_string())
    }

    /// The findings that stop confirming `row` with `text`: `qa_findings`
    /// with that target, those marked blocking.
    pub fn confirm_blockers(&self, row: usize, text: &str) -> Result<Vec<qa_review::Finding>, EditProblem> {
        let segment = self.segments.get(row).ok_or(EditProblem::NoSuchRow)?;
        let value = self
            .action("qa_findings", serde_json::json!({ "segment_id": segment.id, "target": text }))
            .map_err(|message| EditProblem::Failed(format!("QA could not check the line: {message}")))?;
        let findings: Vec<qa_review::Finding> = serde_json::from_value(value["findings"].clone())
            .map_err(|error| EditProblem::Failed(error.to_string()))?;
        Ok(findings.into_iter().filter(|finding| finding.blocking).collect())
    }

    /// Check the whole open file (`qa_findings` on the file) and keep the
    /// findings. Returns how many there are.
    pub fn check_file(&mut self) -> Result<usize, String> {
        let file = self.current_file().map(|file| file.id).ok_or("Open a file first.")?;
        let value = self.action("qa_findings", serde_json::json!({ "file_id": file }))?;
        self.findings = serde_json::from_value(value["findings"].clone()).map_err(|error| error.to_string())?;
        self.findings_checked = true;
        Ok(self.findings.len())
    }

    /// Check one row again (after a confirm) and put its findings in the
    /// list in place of the old ones. The batch checks (inconsistent
    /// translations) are run only by [`Self::check_file`].
    pub fn check_row(&mut self, row: usize) -> Result<(), String> {
        let segment = self.segments.get(row).ok_or("No segment is selected.")?;
        let (id, index) = (segment.id, segment.index);
        let value = self.action("qa_findings", serde_json::json!({ "segment_id": id }))?;
        let fresh: Vec<qa_review::Finding> =
            serde_json::from_value(value["findings"].clone()).map_err(|error| error.to_string())?;
        self.findings.retain(|finding| finding.segment_id != id);
        let at = self.findings.iter().position(|finding| finding.segment_index > index).unwrap_or(self.findings.len());
        self.findings.splice(at..at, fresh);
        self.findings_checked = true;
        Ok(())
    }

    /// The row of the segment a finding is on.
    pub fn row_of(&self, finding: &qa_review::Finding) -> Option<usize> {
        self.segments.iter().position(|segment| segment.id == finding.segment_id)
    }

    /// Ignore finding `index` of the list with `reason` (`qa_finding_ignore`),
    /// or, when it is already ignored, stop ignoring it
    /// (`qa_finding_restore`). The file is checked again either way.
    pub fn toggle_finding(&mut self, index: usize, reason: &str) -> Result<serde_json::Value, String> {
        let finding = self.findings.get(index).cloned().ok_or("There is no such finding.")?;
        let arguments = serde_json::json!({ "segment_id": finding.segment_id, "finding_key": finding.key });
        let result = if finding.ignored.is_some() {
            self.action("qa_finding_restore", arguments)?
        } else {
            let mut arguments = arguments;
            arguments["reason"] = serde_json::Value::String(reason.to_string());
            self.action("qa_finding_ignore", arguments)?
        };
        self.check_file()?;
        Ok(result)
    }

    /// Close the current project and open it again, reading everything from
    /// the database: the project list, its files, the open file's segments.
    /// The QA list starts unchecked, as after any open.
    pub fn reopen_project(&mut self) -> Result<(), String> {
        let project = self.current_project().map(|project| project.id).ok_or("Open a project first.")?;
        let file = self.current_file().map(|file| file.id);
        self.project = None;
        self.files.clear();
        self.file = None;
        self.segments.clear();
        self.findings.clear();
        self.findings_checked = false;
        self.refresh_projects()?;
        let index = self.projects.iter().position(|p| p.id == project).ok_or("The project is no longer there.")?;
        self.open_project(index)?;
        if let Some(index) = file.and_then(|id| self.files.iter().position(|f| f.id == id)) {
            self.open_file(index)?;
        }
        Ok(())
    }

    pub fn reload_row(&mut self, row: usize, segment_id: Uuid) -> Result<(), EditProblem> {
        let fresh = SegmentRepository::new(&self.db)
            .get_segment(&segment_id)
            .map_err(|error| EditProblem::Failed(error.to_string()))?
            .ok_or_else(|| EditProblem::Failed("the segment no longer exists".to_string()))?;
        self.segments[row] = fresh;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use housecat_core::models::{FileFormat, FileStats, LanguageCode};

    struct Fixture {
        _dir: tempfile::TempDir,
        db: Arc<Database>,
        project_id: Uuid,
    }

    fn fixture(sources: &[&str]) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Database::new(dir.path().join("slint.db")).unwrap());
        let project = Project::new(
            "Slint slice".into(),
            LanguageCode::new_unchecked("ja"),
            LanguageCode::new_unchecked("en"),
            dir.path().to_path_buf(),
        );
        let repo = ProjectRepository::new(&db);
        repo.create_project(&project).unwrap();
        let now = housecat_core::models::Segment::new(Uuid::new_v4(), project.id, 0, String::new())
            .created_at;
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id: project.id,
            filename: "scene.txt".into(),
            format: FileFormat::Txt,
            relative_path: "scene.txt".into(),
            imported_at: now,
            modified_at: now,
            stats: FileStats {
                total_segments: sources.len() as u32,
                translated_segments: 0,
                total_words: 0,
                translated_words: 0,
            },
            metadata: Default::default(),
        };
        repo.add_file(&file).unwrap();
        let segments: Vec<Segment> = sources
            .iter()
            .enumerate()
            .map(|(index, source)| Segment::new(file.id, project.id, index as u32, source.to_string()))
            .collect();
        SegmentRepository::new(&db)
            .bulk_insert_segments(&segments)
            .unwrap();
        Fixture {
            _dir: dir,
            db,
            project_id: project.id,
        }
    }

    fn opened(fixture: &Fixture) -> Workspace {
        let mut workspace = Workspace::new(fixture.db.clone()).unwrap();
        let index = workspace
            .projects
            .iter()
            .position(|project| project.id == fixture.project_id)
            .unwrap();
        workspace.open_project(index).unwrap();
        workspace
    }

    #[test]
    fn opening_a_project_lists_its_files_and_loads_the_first() {
        let fixture = fixture(&["おはよう。", "ありがとう。", "さようなら。"]);
        let mut workspace = Workspace::new(fixture.db.clone()).unwrap();
        assert_eq!(workspace.projects.len(), 1);
        assert!(workspace.current_project().is_none());
        assert!(workspace.segments.is_empty());

        workspace.open_project(0).unwrap();
        assert_eq!(workspace.current_project().unwrap().name, "Slint slice");
        assert_eq!(workspace.files.len(), 1);
        assert_eq!(workspace.current_file().unwrap().filename, "scene.txt");
        let sources: Vec<&str> = workspace.segments.iter().map(|s| s.source.as_str()).collect();
        assert_eq!(sources, ["おはよう。", "ありがとう。", "さようなら。"]);
        assert_eq!(
            workspace.progress(),
            Progress {
                total: 3,
                untranslated: 3,
                ..Progress::default()
            }
        );
        assert!(workspace.open_project(7).is_err());
        assert!(workspace.open_file(7).is_err());
    }

    #[test]
    fn typing_saves_the_target_through_the_edit_service_and_keeps_the_status() {
        let fixture = fixture(&["おはよう。", "ありがとう。"]);
        let mut workspace = opened(&fixture);
        let before = workspace.segments[0].revision;

        assert_eq!(workspace.set_target(0, "Good morning."), Ok(true));
        assert_eq!(workspace.segments[0].target, "Good morning.");
        assert_eq!(workspace.segments[0].status, SegmentStatus::Draft);
        assert_eq!(RowStatus::of(&workspace.segments[0]), RowStatus::Draft);
        assert!(workspace.segments[0].revision > before);

        // The same text again writes nothing.
        let revision = workspace.segments[0].revision;
        assert_eq!(workspace.set_target(0, "Good morning."), Ok(false));
        assert_eq!(workspace.segments[0].revision, revision);

        // It is in the database, and in the operation ledger under this actor.
        let stored = SegmentRepository::new(&fixture.db)
            .get_segment(&workspace.segments[0].id)
            .unwrap()
            .unwrap();
        assert_eq!(stored.target, "Good morning.");
        let conn = fixture.db.get().unwrap();
        let operations: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM operations WHERE actor_id = ?1",
                [ACTOR],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(operations, 1);

        assert_eq!(workspace.set_target(9, "x"), Err(EditProblem::NoSuchRow));
    }

    #[test]
    fn confirm_saves_the_text_and_marks_the_segment_reviewed_in_one_operation() {
        let fixture = fixture(&["おはよう。", "ありがとう。", "さようなら。"]);
        let mut workspace = opened(&fixture);

        assert_eq!(workspace.confirm(0, "Good morning."), Ok(true));
        assert_eq!(workspace.segments[0].target, "Good morning.");
        assert_eq!(workspace.segments[0].status, SegmentStatus::Reviewed);
        assert_eq!(RowStatus::of(&workspace.segments[0]), RowStatus::Reviewed);
        // Confirming a confirmed, unchanged segment does nothing.
        assert_eq!(workspace.confirm(0, "Good morning."), Ok(false));

        let conn = fixture.db.get().unwrap();
        let operations: i64 = conn
            .query_row("SELECT COUNT(*) FROM operations", [], |row| row.get(0))
            .unwrap();
        assert_eq!(operations, 1);

        assert_eq!(workspace.next_untranslated(0), Some(1));
        assert_eq!(workspace.next_untranslated(2), Some(1));
        workspace.confirm(1, "Thank you.").unwrap();
        workspace.confirm(2, "Goodbye.").unwrap();
        assert_eq!(workspace.next_untranslated(0), None);
        assert_eq!(
            workspace.progress(),
            Progress {
                total: 3,
                reviewed: 3,
                ..Progress::default()
            }
        );
    }

    #[test]
    fn an_edit_over_a_segment_changed_elsewhere_is_a_conflict_and_reloads_the_row() {
        let fixture = fixture(&["おはよう。"]);
        let mut first = opened(&fixture);
        let mut second = opened(&fixture);

        assert_eq!(first.set_target(0, "Good morning."), Ok(true));
        // `second` still holds the old revision.
        assert_eq!(second.set_target(0, "Morning!"), Err(EditProblem::Conflict));
        // Its row now shows what is stored, and the stored text is the first edit.
        assert_eq!(second.segments[0].target, "Good morning.");
        let stored = SegmentRepository::new(&fixture.db)
            .get_segment(&first.segments[0].id)
            .unwrap()
            .unwrap();
        assert_eq!(stored.target, "Good morning.");
        // After the reload the same translator can try again and succeed.
        assert_eq!(second.set_target(0, "Morning!"), Ok(true));
    }

    #[test]
    fn the_action_form_sends_each_kind_of_argument_as_the_registry_takes_it() {
        use housecat_core::services::actions::ParamKind;
        use serde_json::json;

        assert_eq!(Workspace::typed_value(ParamKind::Integer, "20"), json!(20));
        assert_eq!(Workspace::typed_value(ParamKind::Integer, "-1"), json!(-1));
        for (typed, value) in [("true", true), ("Yes", true), ("false", false), ("no", false)] {
            assert_eq!(Workspace::typed_value(ParamKind::Boolean, typed), json!(value), "{typed}");
        }
        assert_eq!(Workspace::typed_value(ParamKind::TextList, "a, b\nc"), json!(["a", "b", "c"]));
        assert_eq!(Workspace::typed_value(ParamKind::UuidList, "x y"), json!(["x", "y"]));
        assert_eq!(
            Workspace::typed_value(ParamKind::Object, r#"{"target": {"set": "Hello"}}"#),
            json!({ "target": { "set": "Hello" } })
        );
        assert_eq!(
            Workspace::typed_value(ParamKind::ObjectList, r#"[{"a": 1}, {"b": 2}]"#),
            json!([{ "a": 1 }, { "b": 2 }])
        );
        assert_eq!(Workspace::typed_value(ParamKind::Text, "20"), json!("20"));
        assert_eq!(Workspace::typed_value(ParamKind::AnyText, "yes"), json!("yes"));
        // What does not parse goes as typed, and the registry says why.
        assert_eq!(Workspace::typed_value(ParamKind::Integer, "many"), json!("many"));
        assert_eq!(Workspace::typed_value(ParamKind::Boolean, "maybe"), json!("maybe"));
        assert_eq!(Workspace::typed_value(ParamKind::Object, "[1]"), json!("[1]"));

        // Through a real action: a typed limit reaches the registry as a
        // number, and one that is not a number is refused in its words.
        let fixture = fixture(&["おはよう。", "またね。"]);
        let mut workspace = opened(&fixture);
        let listed = workspace
            .run_action_with("segment_list", &[("limit".to_string(), "1".to_string())], false)
            .unwrap();
        assert_eq!(listed["count"], 1, "{listed}");
        assert_eq!(listed["total"], 2);
        let refused = workspace
            .run_action_with("segment_list", &[("limit".to_string(), "many".to_string())], false)
            .unwrap_err();
        assert!(refused.contains("`limit` must be a whole number"), "{refused}");

        // The calls only a program makes are not in the palette.
        let ids: Vec<&str> = Workspace::palette_actions().iter().map(|spec| spec.id).collect();
        assert!(ids.contains(&"segment_list") && ids.contains(&"project_stats"), "{ids:?}");
        for id in ["segment_edit_v2", "segment_update", "segment_confirm", "segment_batch_v2"] {
            assert!(!ids.contains(&id), "{id} takes an operation id; it is not a palette entry");
        }
    }

    /// The Characters view supplies every argument of a card action itself.
    #[test]
    fn a_screen_can_run_a_registry_action_with_its_own_arguments() {
        let fixture = fixture(&["おはよう。"]);
        let workspace = opened(&fixture);
        let project = workspace.current_project().unwrap().id;
        let ids: Vec<&str> = Workspace::palette_actions().iter().map(|spec| spec.id).collect();
        assert!(ids.contains(&"card_create") && ids.contains(&"card_import"), "{ids:?}");
        assert!(!ids.contains(&"card_save") && !ids.contains(&"card_export"), "a card id is not typed by hand");
        let import: Vec<&str> = Workspace::form_fields("card_import").iter().map(|field| field.name).collect();
        assert_eq!(import, ["path"], "the open project is not asked for");

        let made = workspace
            .action("card_create", serde_json::json!({ "project_id": project, "name": "Mika" }))
            .unwrap();
        assert_eq!(made["revision"], 1);
        let saved = workspace
            .action("card_save", serde_json::json!({ "card_id": made["id"], "personality": "Brash.", "note": "first" }))
            .unwrap();
        assert_eq!(saved["revision"], 2);
        assert_eq!(saved["changed_fields"], serde_json::json!(["personality"]));
        let refused = workspace.action("card_save", serde_json::json!({ "card_id": made["id"], "name": "" })).unwrap_err();
        assert!(refused.contains("`name`"), "{refused}");
        assert_eq!(workspace.segments.len(), 1, "the grid's segments are untouched");
    }

    #[test]
    fn palette_actions_come_from_the_registry_and_run_on_the_open_file() {
        let ids: Vec<&str> = Workspace::palette_actions().iter().map(|spec| spec.id).collect();
        assert!(ids.contains(&"file_set_aside") && ids.contains(&"file_restore_removed"), "{ids:?}");
        // Every registry action is offered; one that needs a path asks for
        // it in the action form, and one the window can fill in asks nothing.
        assert!(ids.contains(&"kit_import") && ids.contains(&"file_export"), "{ids:?}");
        assert!(Workspace::form_fields("file_set_aside").is_empty());
        let export: Vec<&str> = Workspace::form_fields("file_export").iter().map(|field| field.name).collect();
        assert_eq!(export, ["output_path", "format"], "the open file is not asked for");
        assert_eq!(Workspace::form_fields("file_export")[1].label, "format (optional)");

        let fixture = fixture(&["おはよう。"]);
        let mut closed = Workspace::new(fixture.db.clone()).unwrap();
        assert_eq!(closed.run_action("file_set_aside").unwrap_err(), "Open a file first.");

        let mut workspace = opened(&fixture);
        assert_eq!(
            workspace.run_action("file_set_aside").unwrap(),
            "Show segments set aside by reimport: 0."
        );
        assert_eq!(
            workspace.run_action("file_restore_removed").unwrap(),
            "Restore segments set aside by reimport: nothing to restore."
        );
        assert_eq!(workspace.run_action("kit_list").unwrap(), "List imported Byron kits: 0.");
        assert_eq!(workspace.segments.len(), 1, "the grid's segments are still loaded");
    }

    #[test]
    fn the_action_form_previews_then_runs_an_action_with_what_was_typed() {
        let fixture = fixture(&["おはよう。"]);
        let mut workspace = opened(&fixture);
        let out = fixture._dir.path().join("out.txt");
        let typed = vec![
            ("output_path".to_string(), format!("  {}  ", out.display())),
            ("format".to_string(), String::new()),
        ];

        let preview = workspace.run_action_with("file_export", &typed, true).unwrap();
        assert_eq!(preview["dry_run"], true);
        assert!(!out.exists(), "a preview wrote the file");

        let done = workspace.run_action_with("file_export", &typed, false).unwrap();
        assert_eq!(done["changed"], true);
        assert!(out.is_file());
        let said = describe_result(&done);
        assert!(said.contains("segment count: 1") && said.contains("changed: yes"), "{said}");

        // A refusal comes back as the registry's error and next step.
        let refused = workspace
            .run_action_with("file_export", &[("output_path".into(), String::new())], false)
            .unwrap_err();
        assert!(refused.contains("needs `output_path`") && refused.contains("Add `output_path`"), "{refused}");
    }

    #[test]
    fn a_locked_segment_refuses_the_edit_with_the_services_reason() {
        let fixture = fixture(&["おはよう。"]);
        let mut workspace = opened(&fixture);
        SegmentRepository::new(&fixture.db)
            .set_segment_locked(&workspace.segments[0].id, true)
            .unwrap();
        workspace.open_file(0).unwrap();
        let problem = workspace.set_target(0, "Good morning.").unwrap_err();
        assert!(
            matches!(problem, EditProblem::Rejected { .. }),
            "{problem:?}"
        );
        assert_eq!(workspace.segments[0].target, "");
    }

    /// H-15 and H-16 through the workspace: the glossary's terms, a confirm
    /// refused on a blocking finding, and an ignored finding still ignored by
    /// a workspace opened afresh on the same database.
    #[test]
    fn a_blocking_finding_refuses_the_confirm_and_an_override_outlives_the_workspace() {
        use housecat_core::db::GlossaryRepository;
        use housecat_core::models::{Glossary, GlossaryEntry};

        let fixture = fixture(&["提灯を灯した。", "港は静かだった。"]);
        let glossary = Glossary::new("Client".into(), LanguageCode::new_unchecked("ja"), LanguageCode::new_unchecked("en"));
        GlossaryRepository::new(&fixture.db).create_glossary(&glossary).unwrap();
        let mut entry = GlossaryEntry::new(glossary.id, "提灯".into(), "lantern".into());
        entry.forbidden_terms = vec!["lamp".into()];
        GlossaryRepository::new(&fixture.db).add_entry(&entry).unwrap();
        housecat_core::services::project_resources::link_glossary(&fixture.db, &fixture.project_id, &glossary.id, None)
            .unwrap();

        let mut workspace = opened(&fixture);
        let terms = workspace.terms("提灯を灯した。", Some("I lit the lamp.")).unwrap().unwrap();
        assert_eq!(terms.source_hits.len(), 1);
        assert_eq!(terms.entries[0].target_term, "lantern");

        let refused = workspace.confirm(0, "I lit the lamp.").unwrap_err();
        assert!(matches!(&refused, EditProblem::Blocked(messages) if messages.iter().any(|m| m.contains("lamp"))), "{refused:?}");
        assert_eq!(workspace.segments[0].status, SegmentStatus::Draft);
        assert_eq!(workspace.segments[0].revision, 0, "a refused confirm writes nothing");
        assert_eq!(workspace.confirm(0, "I lit the lantern."), Ok(true));

        // A warning (no closing full stop) does not block; ignore it.
        assert_eq!(workspace.confirm(1, "The harbour was quiet"), Ok(true));
        workspace.check_file().unwrap();
        let index = workspace
            .findings
            .iter()
            .position(|finding| finding.rule_id == "ending_punctuation")
            .expect("the missing full stop is found");
        workspace.toggle_finding(index, "House style for captions").unwrap();

        let mut reopened = opened(&fixture);
        reopened.check_file().unwrap();
        let finding = reopened.findings.iter().find(|finding| finding.rule_id == "ending_punctuation").unwrap();
        assert_eq!(finding.ignored.as_ref().map(|o| o.reason.as_str()), Some("House style for captions"));
        assert_eq!(finding.ignored.as_ref().map(|o| o.actor_id.as_str()), Some(ACTOR));
        assert_eq!(reopened.row_of(finding), Some(1));
    }

    #[test]
    fn row_status_shows_an_empty_draft_as_untranslated() {
        let mut segment = Segment::new(Uuid::new_v4(), Uuid::new_v4(), 0, "s".into());
        assert_eq!(RowStatus::of(&segment), RowStatus::Untranslated);
        segment.target = "t".into();
        assert_eq!(RowStatus::of(&segment), RowStatus::Draft);
        segment.status = SegmentStatus::Approved;
        assert_eq!(RowStatus::of(&segment), RowStatus::Reviewed);
        segment.status = SegmentStatus::Rejected;
        assert_eq!(RowStatus::of(&segment), RowStatus::Rejected);
    }

    #[test]
    fn describe_result_renders_character_draft_candidates_and_rationales() {
        let report = serde_json::json!({
            "changed": false,
            "provider": "ollama",
            "drafts": [
                { "text": "考えすぎだって！", "rationale": "Keeps Mika's casual tone." },
                { "text": "気にしすぎじゃん！" }
            ]
        });
        let text = describe_result(&report);
        assert!(text.contains("drafts (2):"), "unexpected output: {text}");
        assert!(text.contains("1. 考えすぎだって！ — Keeps Mika's casual tone."), "{text}");
        assert!(text.contains("2. 気にしすぎじゃん！"), "{text}");
    }
}
