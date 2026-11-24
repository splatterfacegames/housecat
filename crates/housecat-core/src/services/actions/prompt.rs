//! Versioned translation prompts: what there is, and one rendered for a line.

use serde_json::{json, Value};

use super::{
    optional, read, required, storage_failure, Action, Args, Db, Failure, ParamKind,
};
use crate::db::PromptRepository;
use crate::models::PromptContext;

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: read(
            "prompt_list",
            "List translation prompts",
            "List the versioned translation prompts, the latest version of each by name, each \
             with its `id`, `name`, `version`, `model_target` and `updated_at`. Returns a JSON \
             array ordered by name.",
            "H-40",
            &[],
        ),
        run: prompt_list,
    },
    Action {
        spec: read(
            "prompt_render",
            "Render a translation prompt",
            "Render a translation prompt's template for one line: `source` and, where the \
             template uses them, the existing `target`, a `character` voice note and the \
             source lines before and after. Returns `system_prompt` and `rendered_prompt`.",
            "H-40",
            &[
                required("id", ParamKind::Uuid, "Prompt UUID (from prompt_list)"),
                required("source", ParamKind::Text, "Source text"),
                optional("target", ParamKind::Text, "Existing target"),
                optional("character", ParamKind::Text, "Character voice context"),
                optional("context_before", ParamKind::Text, "Preceding source"),
                optional("context_after", ParamKind::Text, "Following source"),
            ],
        ),
        run: prompt_render,
    },
];

fn prompt_list(db: &Db, _args: &Args<'_>) -> Result<Value, Failure> {
    // The repository returns the latest version of each named prompt.
    let mut prompts: Vec<_> = PromptRepository::new(db)
        .list_prompts()
        .map_err(storage_failure)?
        .into_iter()
        .filter(|prompt| !prompt.is_deleted)
        .collect();
    prompts.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Value::Array(
        prompts
            .iter()
            .map(|prompt| {
                json!({
                    "id": prompt.id,
                    "name": prompt.name,
                    "version": prompt.version,
                    "model_target": prompt.model_target,
                    "updated_at": prompt.updated_at,
                })
            })
            .collect(),
    ))
}

fn prompt_render(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let id = args.uuid("id");
    let prompt = PromptRepository::new(db).get_prompt(&id).map_err(storage_failure)?.ok_or_else(
        || {
            Failure::new(
                format!("There is no prompt {id}."),
                "List prompts with prompt_list and pass one of those ids as `id`.",
            )
        },
    )?;
    let text = |name: &str| args.text(name).map(str::to_string);
    let context = PromptContext::new(args.text("source").unwrap_or_default().to_string())
        .with_target(text("target").unwrap_or_default())
        .with_character(text("character").unwrap_or_default())
        .with_context(text("context_before"), text("context_after"));
    Ok(json!({
        "system_prompt": prompt.system_prompt,
        "rendered_prompt": prompt.render_template(&context),
    }))
}
