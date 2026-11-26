//! Alternative character card versions (branching, diff, merge — journey H-27).
//!
//! Stores each variant branch as a real `CharacterCard` in the same project
//! with branch provenance inside `data.extensions["housecat"]["branch"]`:
//! `{ parent_card_id, branch_name, base_revision, created_at }`.
//! Zero DDL/schema changes and 100% preserved across format-3 archive backup/restore.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use thiserror::Error;
use uuid::Uuid;

use crate::db::{CharacterCardRepository, Database, DbError};
use crate::models::{CharacterCard, CharacterCardData};
use crate::services::cards::{self, CardEdit};

#[derive(Debug, Error)]
pub enum CardBranchError {
    #[error("database error: {0}")]
    Database(#[from] DbError),
    #[error("card {0} not found")]
    CardNotFound(Uuid),
    #[error("card {0} is not a variant branch of another card")]
    NotABranch(Uuid),
    #[error("branch name must not be empty")]
    EmptyBranchName,
    #[error("unknown card field `{0}`")]
    UnknownField(String),
    #[error("merge conflict on fields edited on both parent and branch: {0}")]
    MergeConflict(String),
    #[error("card service error: {0}")]
    CardService(String),
}

pub type Result<T> = std::result::Result<T, CardBranchError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchMeta {
    pub parent_card_id: Uuid,
    pub branch_name: String,
    pub base_revision: u32,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchSummary {
    pub branch_card_id: Uuid,
    pub parent_card_id: Uuid,
    pub branch_name: String,
    pub base_revision: u32,
    pub branch_revision: u32,
    pub name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchCreateReport {
    pub branch: BranchSummary,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchFieldDiff {
    pub field: String,
    pub parent_value: Value,
    pub branch_value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchDiffReport {
    pub parent_card_id: Uuid,
    pub branch_card_id: Uuid,
    pub branch_name: String,
    pub base_revision: u32,
    pub parent_revision: u32,
    pub branch_revision: u32,
    pub parent_advanced: bool,
    pub difference_count: usize,
    pub differences: Vec<BranchFieldDiff>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchMergeReport {
    pub parent_card_id: Uuid,
    pub branch_card_id: Uuid,
    pub branch_name: String,
    pub parent_revision_before: u32,
    pub parent_revision_after: u32,
    pub merged_fields: Vec<String>,
    pub stale_segment_count: Option<u32>,
    pub changed: bool,
}

pub fn read_branch_meta(card: &CharacterCard) -> Option<BranchMeta> {
    let raw = card
        .data
        .extensions
        .get("housecat")?
        .get("branch")?
        .clone();
    serde_json::from_value(raw).ok()
}

fn write_branch_meta(data: &mut CharacterCardData, meta: &BranchMeta) {
    let hc = data
        .extensions
        .entry("housecat".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !hc.is_object() {
        *hc = Value::Object(Map::new());
    }
    if let Some(obj) = hc.as_object_mut() {
        if let Ok(val) = serde_json::to_value(meta) {
            obj.insert("branch".to_string(), val);
        }
    }
}

/// Create a named variant branch of `parent_card_id` (e.g. `polite-take` vs `rough-take`).
/// Idempotent: if `(parent_card_id, branch_name)` already exists, returns it with `changed: false`.
pub fn create_card_branch(
    db: &Database,
    parent_card_id: Uuid,
    branch_name: &str,
    overrides: &CardEdit,
    dry_run: bool,
) -> Result<BranchCreateReport> {
    let clean_name = branch_name.trim();
    if clean_name.is_empty() {
        return Err(CardBranchError::EmptyBranchName);
    }

    let repo = CharacterCardRepository::new(db);
    let parent = repo
        .get_card(&parent_card_id)?
        .ok_or(CardBranchError::CardNotFound(parent_card_id))?;

    // Check idempotency: existing branch with the same (parent_card_id, branch_name).
    let existing = cards::list_cards(db, &parent.project_id)
        .map_err(|e| CardBranchError::CardService(e.to_string()))?
        .into_iter()
        .find_map(|c| {
            let meta = read_branch_meta(&c)?;
            if meta.parent_card_id == parent_card_id
                && meta.branch_name.eq_ignore_ascii_case(clean_name)
            {
                Some((c, meta))
            } else {
                None
            }
        });

    if let Some((card, meta)) = existing {
        return Ok(BranchCreateReport {
            branch: BranchSummary {
                branch_card_id: card.id,
                parent_card_id: meta.parent_card_id,
                branch_name: meta.branch_name,
                base_revision: meta.base_revision,
                branch_revision: card.revision,
                name: card.data.name,
                created_at: meta.created_at,
            },
            changed: false,
        });
    }

    let created_at = Utc::now().to_rfc3339();
    let meta = BranchMeta {
        parent_card_id,
        branch_name: clean_name.to_string(),
        base_revision: parent.revision,
        created_at: created_at.clone(),
    };

    let mut branch_card = CharacterCard::new(
        parent.project_id,
        format!("{} ({clean_name})", parent.data.name),
    );
    let mut data = parent.data.clone();
    data.name = overrides
        .name
        .clone()
        .unwrap_or_else(|| format!("{} ({clean_name})", parent.data.name));
    apply_edit_to_data(&mut data, overrides, false);
    write_branch_meta(&mut data, &meta);
    branch_card.data = data;
    branch_card.avatar_path = parent.avatar_path.clone();

    if !dry_run {
        repo.create_card(&branch_card)?;
    }

    Ok(BranchCreateReport {
        branch: BranchSummary {
            branch_card_id: branch_card.id,
            parent_card_id,
            branch_name: meta.branch_name,
            base_revision: meta.base_revision,
            branch_revision: branch_card.revision,
            name: branch_card.data.name,
            created_at,
        },
        changed: !dry_run,
    })
}

/// List all variant branches rooted at `parent_card_id`.
pub fn list_card_branches(db: &Database, parent_card_id: Uuid) -> Result<Vec<BranchSummary>> {
    let repo = CharacterCardRepository::new(db);
    let parent = repo
        .get_card(&parent_card_id)?
        .ok_or(CardBranchError::CardNotFound(parent_card_id))?;

    let mut out: Vec<BranchSummary> = cards::list_cards(db, &parent.project_id)
        .map_err(|e| CardBranchError::CardService(e.to_string()))?
        .into_iter()
        .filter_map(|c| {
            let meta = read_branch_meta(&c)?;
            if meta.parent_card_id == parent_card_id {
                Some(BranchSummary {
                    branch_card_id: c.id,
                    parent_card_id: meta.parent_card_id,
                    branch_name: meta.branch_name,
                    base_revision: meta.base_revision,
                    branch_revision: c.revision,
                    name: c.data.name,
                    created_at: meta.created_at,
                })
            } else {
                None
            }
        })
        .collect();
    out.sort_by(|a, b| a.branch_name.cmp(&b.branch_name));
    Ok(out)
}

/// Side-by-side field-level diff between a variant branch card and its parent card.
pub fn diff_card_branch(db: &Database, branch_card_id: Uuid) -> Result<BranchDiffReport> {
    let repo = CharacterCardRepository::new(db);
    let branch = repo
        .get_card(&branch_card_id)?
        .ok_or(CardBranchError::CardNotFound(branch_card_id))?;
    let meta = read_branch_meta(&branch).ok_or(CardBranchError::NotABranch(branch_card_id))?;
    let parent = repo
        .get_card(&meta.parent_card_id)?
        .ok_or(CardBranchError::CardNotFound(meta.parent_card_id))?;

    let differences = compute_field_diffs(&parent.data, &branch.data);
    Ok(BranchDiffReport {
        parent_card_id: parent.id,
        branch_card_id: branch.id,
        branch_name: meta.branch_name,
        base_revision: meta.base_revision,
        parent_revision: parent.revision,
        branch_revision: branch.revision,
        parent_advanced: parent.revision > meta.base_revision,
        difference_count: differences.len(),
        differences,
    })
}

/// Merge changed fields (or a specific `fields` subset) from `branch_card_id`
/// cleanly back onto its parent card as a new revision using 3-way merge
/// against the recorded `base_revision`:
///
/// - When `fields` is omitted, ONLY fields that the branch modified relative
///   to `base_revision` are considered, so parent-only edits made after the
///   fork are never reverted. If both parent and branch modified the same field
///   differently, returns [`CardBranchError::MergeConflict`] naming those
///   fields so the caller can pass `fields` explicitly to resolve them.
/// - When `fields` is supplied explicitly, each listed field is taken from the
///   branch when it differs from the parent.
/// - `name` is excluded by default unless explicitly listed in `fields`, so
///   merging `"Kestrel (rough-take)"` into `"Kestrel"` keeps the parent's canonical name.
pub fn merge_card_branch(
    db: &Database,
    branch_card_id: Uuid,
    fields: Option<&[String]>,
    note: Option<&str>,
    dry_run: bool,
) -> Result<BranchMergeReport> {
    let repo = CharacterCardRepository::new(db);
    let branch = repo
        .get_card(&branch_card_id)?
        .ok_or(CardBranchError::CardNotFound(branch_card_id))?;
    let meta = read_branch_meta(&branch).ok_or(CardBranchError::NotABranch(branch_card_id))?;
    let parent = repo
        .get_card(&meta.parent_card_id)?
        .ok_or(CardBranchError::CardNotFound(meta.parent_card_id))?;

    let base_data: CharacterCardData = repo
        .list_revisions(&parent.id)?
        .into_iter()
        .find(|r| r.revision == meta.base_revision)
        .map(|r| r.data)
        .unwrap_or_else(|| parent.data.clone());

    let explicit_fields = fields.is_some_and(|list| !list.is_empty());
    let candidate_fields: Vec<String> = match fields {
        Some(list) if !list.is_empty() => {
            for f in list {
                if !is_mergeable_field(f) {
                    return Err(CardBranchError::UnknownField(f.clone()));
                }
            }
            list.to_vec()
        }
        _ => DEFAULT_MERGE_FIELDS.iter().map(|s| (*s).to_string()).collect(),
    };

    let mut merged_data = parent.data.clone();
    let mut merged_fields = Vec::new();
    let mut conflicts = Vec::new();
    for field in &candidate_fields {
        if explicit_fields {
            if copy_field_if_different(field, &branch.data, &mut merged_data) {
                merged_fields.push(field.clone());
            }
        } else {
            let branch_changed = field_value(field, &branch.data) != field_value(field, &base_data);
            if !branch_changed {
                // Branch did not touch this field — keep parent's current value untouched!
                continue;
            }
            let parent_changed = field_value(field, &parent.data) != field_value(field, &base_data);
            let same_result = field_value(field, &branch.data) == field_value(field, &parent.data);
            if parent_changed && !same_result {
                conflicts.push(field.clone());
            } else if copy_field_if_different(field, &branch.data, &mut merged_data) {
                merged_fields.push(field.clone());
            }
        }
    }

    if !conflicts.is_empty() {
        return Err(CardBranchError::MergeConflict(conflicts.join(", ")));
    }

    if merged_fields.is_empty() {
        return Ok(BranchMergeReport {
            parent_card_id: parent.id,
            branch_card_id: branch.id,
            branch_name: meta.branch_name,
            parent_revision_before: parent.revision,
            parent_revision_after: parent.revision,
            merged_fields,
            stale_segment_count: None,
            changed: false,
        });
    }

    if dry_run {
        return Ok(BranchMergeReport {
            parent_card_id: parent.id,
            branch_card_id: branch.id,
            branch_name: meta.branch_name,
            parent_revision_before: parent.revision,
            parent_revision_after: parent.revision + 1,
            merged_fields,
            stale_segment_count: None,
            changed: false,
        });
    }

    let default_note = format!("Merged variant branch '{}'", meta.branch_name);
    let save_note = note
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&default_note);
    let saved = cards::save_card(
        db,
        &parent.project_id,
        &parent.id,
        &merged_data,
        parent.avatar_path.as_deref(),
        Some(save_note),
    )
    .map_err(|e| CardBranchError::CardService(e.to_string()))?;

    Ok(BranchMergeReport {
        parent_card_id: parent.id,
        branch_card_id: branch.id,
        branch_name: meta.branch_name,
        parent_revision_before: parent.revision,
        parent_revision_after: saved.card.revision,
        merged_fields,
        stale_segment_count: saved.stale_segment_count,
        changed: true,
    })
}

const DEFAULT_MERGE_FIELDS: &[&str] = &[
    "description",
    "personality",
    "scenario",
    "first_mes",
    "mes_example",
    "creator_notes",
    "system_prompt",
    "post_history_instructions",
    "creator",
    "character_version",
    "tags",
];

fn is_mergeable_field(field: &str) -> bool {
    field == "name" || DEFAULT_MERGE_FIELDS.contains(&field)
}

fn field_value(field: &str, data: &CharacterCardData) -> Value {
    match field {
        "name" => json!(data.name),
        "description" => json!(data.description),
        "personality" => json!(data.personality),
        "scenario" => json!(data.scenario),
        "first_mes" => json!(data.first_mes),
        "mes_example" => json!(data.mes_example),
        "creator_notes" => json!(data.creator_notes),
        "system_prompt" => json!(data.system_prompt),
        "post_history_instructions" => json!(data.post_history_instructions),
        "creator" => json!(data.creator),
        "character_version" => json!(data.character_version),
        "tags" => json!(data.tags),
        _ => Value::Null,
    }
}

fn apply_edit_to_data(data: &mut CharacterCardData, edit: &CardEdit, include_name: bool) {
    if include_name {
        if let Some(ref v) = edit.name {
            data.name = v.clone();
        }
    }
    if let Some(ref v) = edit.description {
        data.description = v.clone();
    }
    if let Some(ref v) = edit.personality {
        data.personality = v.clone();
    }
    if let Some(ref v) = edit.scenario {
        data.scenario = v.clone();
    }
    if let Some(ref v) = edit.first_mes {
        data.first_mes = v.clone();
    }
    if let Some(ref v) = edit.mes_example {
        data.mes_example = v.clone();
    }
    if let Some(ref v) = edit.creator_notes {
        data.creator_notes = v.clone();
    }
    if let Some(ref v) = edit.system_prompt {
        data.system_prompt = v.clone();
    }
    if let Some(ref v) = edit.post_history_instructions {
        data.post_history_instructions = v.clone();
    }
    if let Some(ref v) = edit.creator {
        data.creator = v.clone();
    }
    if let Some(ref v) = edit.character_version {
        data.character_version = v.clone();
    }
    if let Some(ref v) = edit.tags {
        data.tags = v.clone();
    }
}

fn copy_field_if_different(
    field: &str,
    src: &CharacterCardData,
    dst: &mut CharacterCardData,
) -> bool {
    match field {
        "name" if dst.name != src.name => {
            dst.name = src.name.clone();
            true
        }
        "description" if dst.description != src.description => {
            dst.description = src.description.clone();
            true
        }
        "personality" if dst.personality != src.personality => {
            dst.personality = src.personality.clone();
            true
        }
        "scenario" if dst.scenario != src.scenario => {
            dst.scenario = src.scenario.clone();
            true
        }
        "first_mes" if dst.first_mes != src.first_mes => {
            dst.first_mes = src.first_mes.clone();
            true
        }
        "mes_example" if dst.mes_example != src.mes_example => {
            dst.mes_example = src.mes_example.clone();
            true
        }
        "creator_notes" if dst.creator_notes != src.creator_notes => {
            dst.creator_notes = src.creator_notes.clone();
            true
        }
        "system_prompt" if dst.system_prompt != src.system_prompt => {
            dst.system_prompt = src.system_prompt.clone();
            true
        }
        "post_history_instructions"
            if dst.post_history_instructions != src.post_history_instructions =>
        {
            dst.post_history_instructions = src.post_history_instructions.clone();
            true
        }
        "creator" if dst.creator != src.creator => {
            dst.creator = src.creator.clone();
            true
        }
        "character_version" if dst.character_version != src.character_version => {
            dst.character_version = src.character_version.clone();
            true
        }
        "tags" if dst.tags != src.tags => {
            dst.tags = src.tags.clone();
            true
        }
        _ => false,
    }
}

fn compute_field_diffs(
    parent: &CharacterCardData,
    branch: &CharacterCardData,
) -> Vec<BranchFieldDiff> {
    let mut diffs = Vec::new();
    let pairs: [(&str, &str, &str); 11] = [
        ("name", &parent.name, &branch.name),
        ("description", &parent.description, &branch.description),
        ("personality", &parent.personality, &branch.personality),
        ("scenario", &parent.scenario, &branch.scenario),
        ("first_mes", &parent.first_mes, &branch.first_mes),
        ("mes_example", &parent.mes_example, &branch.mes_example),
        ("creator_notes", &parent.creator_notes, &branch.creator_notes),
        ("system_prompt", &parent.system_prompt, &branch.system_prompt),
        (
            "post_history_instructions",
            &parent.post_history_instructions,
            &branch.post_history_instructions,
        ),
        ("creator", &parent.creator, &branch.creator),
        (
            "character_version",
            &parent.character_version,
            &branch.character_version,
        ),
    ];
    for (field, p, b) in pairs {
        if p != b {
            diffs.push(BranchFieldDiff {
                field: field.to_string(),
                parent_value: json!(p),
                branch_value: json!(b),
            });
        }
    }
    if parent.tags != branch.tags {
        diffs.push(BranchFieldDiff {
            field: "tags".to_string(),
            parent_value: json!(parent.tags),
            branch_value: json!(branch.tags),
        });
    }
    diffs
}
