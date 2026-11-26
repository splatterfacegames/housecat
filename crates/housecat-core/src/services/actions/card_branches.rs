//! Alternative character card variant branch actions (journey H-27).

use serde_json::json;
use serde_json::Value;

use super::{
    optional, read, required, to_value, write, Action, Args, Db, Failure, ParamKind, NEXT_RETRY,
};
use crate::services::card_branches::{self, CardBranchError};
use crate::services::cards::CardEdit;

const CARD: &str = "The parent character card's UUID (from card_list)";
const BRANCH_CARD: &str = "The variant branch card's UUID (from card_branch_create or card_branch_list)";

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: write(
            "card_branch_create",
            "Create a character voice variant branch",
            "Fork a character card into a named alternative voice variant (for example `polite` \
             vs `rough-take`) with optional immediate field overrides. Stored as a real card \
             linked to its parent card and base revision. Idempotent (`changed: false` if that \
             branch name already exists on the parent). Supports `dry_run`.",
            "H-27",
            &[
                required("card_id", ParamKind::Uuid, CARD),
                required("branch_name", ParamKind::Text, "Short label for the alternative voice variant (e.g. `rough-take`)"),
                optional("description", ParamKind::AnyText, "Optional description override on the variant"),
                optional("personality", ParamKind::AnyText, "Optional personality/voice override on the variant"),
                optional("scenario", ParamKind::AnyText, "Optional scenario override on the variant"),
                optional("mes_example", ParamKind::AnyText, "Optional dialogue examples override on the variant"),
                optional("creator_notes", ParamKind::AnyText, "Optional translator notes override on the variant"),
                optional("system_prompt", ParamKind::AnyText, "Optional system prompt override on the variant"),
            ],
        )
        .for_programs(),
        run: card_branch_create,
    },
    Action {
        spec: read(
            "card_branch_list",
            "List variant branches of a character card",
            "List all alternative voice variant branches created from `card_id`, with each \
             branch's UUID, label, base revision, and current revision.",
            "H-27",
            &[required("card_id", ParamKind::Uuid, CARD)],
        )
        .for_programs(),
        run: card_branch_list,
    },
    Action {
        spec: read(
            "card_branch_diff",
            "Compare a variant branch with its parent card",
            "Compute a side-by-side field-level diff between a variant branch card and its \
             parent character card, reporting `parent_advanced` if the parent card moved past \
             the branch's base revision.",
            "H-27",
            &[required("branch_card_id", ParamKind::Uuid, BRANCH_CARD)],
        )
        .for_programs(),
        run: card_branch_diff,
    },
    Action {
        spec: write(
            "card_branch_merge",
            "Merge a variant branch into its parent card",
            "Merge changed fields (or an explicit `fields` subset) from `branch_card_id` back \
             into its parent character card as a new saved revision with an audit note. Keeps \
             the parent's canonical name unless `name` is explicitly requested. Idempotent \
             (`changed: false` when parent already matches). Supports `dry_run`.",
            "H-27",
            &[
                required("branch_card_id", ParamKind::Uuid, BRANCH_CARD),
                optional("fields", ParamKind::TextList, "Optional list of card fields to merge (defaults to all voice/content fields except `name`)"),
                optional("note", ParamKind::Text, "Optional revision note recorded on the parent card"),
            ],
        )
        .for_programs(),
        run: card_branch_merge,
    },
];

fn branch_failure(error: CardBranchError) -> Failure {
    let next = match &error {
        CardBranchError::CardNotFound(_) => {
            "List the project's cards with card_list and pass a valid card UUID."
        }
        CardBranchError::NotABranch(_) => {
            "List variant branches with card_branch_list and pass one of those `branch_card_id` values."
        }
        CardBranchError::EmptyBranchName => "Pass a non-empty `branch_name` such as `rough-take`.",
        CardBranchError::UnknownField(_) => {
            "Pass valid SillyTavern card field names (description, personality, scenario, mes_example, creator_notes, system_prompt, tags, etc.)."
        }
        CardBranchError::MergeConflict(_) => {
            "Inspect the differences with card_branch_diff, then call card_branch_merge with an explicit `fields` list naming which branch fields should win."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(error.to_string(), next)
}

fn card_branch_create(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let edit = CardEdit {
        description: args.text("description").map(str::to_string),
        personality: args.text("personality").map(str::to_string),
        scenario: args.text("scenario").map(str::to_string),
        mes_example: args.text("mes_example").map(str::to_string),
        creator_notes: args.text("creator_notes").map(str::to_string),
        system_prompt: args.text("system_prompt").map(str::to_string),
        ..CardEdit::default()
    };
    let report = card_branches::create_card_branch(
        db,
        args.uuid("card_id"),
        args.text("branch_name").unwrap_or_default(),
        &edit,
        args.dry_run,
    )
    .map_err(branch_failure)?;
    to_value(&report)
}

fn card_branch_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let branches =
        card_branches::list_card_branches(db, args.uuid("card_id")).map_err(branch_failure)?;
    Ok(json!({
        "parent_card_id": args.uuid("card_id"),
        "count": branches.len(),
        "branches": to_value(&branches)?,
    }))
}

fn card_branch_diff(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let report =
        card_branches::diff_card_branch(db, args.uuid("branch_card_id")).map_err(branch_failure)?;
    to_value(&report)
}

fn card_branch_merge(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let fields: Option<Vec<String>> = args
        .values
        .get("fields")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        });
    let report = card_branches::merge_card_branch(
        db,
        args.uuid("branch_card_id"),
        fields.as_deref(),
        args.text("note"),
        args.dry_run,
    )
    .map_err(branch_failure)?;
    to_value(&report)
}
