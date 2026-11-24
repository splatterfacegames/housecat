//! Character cards kept as files in a project's folder.

use std::path::PathBuf;

use serde_json::Value;

use super::{
    optional, optional_from_context, read, require_project, required, to_value, Action, Args,
    Context, Db, Failure, ParamKind,
};
use crate::character::CharacterCardManager;

const FOLDER: &str = "Project directory; leave out to use the project's own folder";
const PROJECT: &str = "The project whose folder holds the cards, when `project_path` is left out";

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: read(
            "character_list",
            "List character cards",
            "List the character cards kept in a project's folder, each with its short `id`, \
             name and voice notes. Name the folder with `project_path`, or the project with \
             `project_id`. Returns a JSON array.",
            "H-40",
            &[
                optional("project_path", ParamKind::Path, FOLDER).aliases(&["path"]),
                optional_from_context("project_id", Context::Project, PROJECT),
            ],
        ),
        run: character_list,
    },
    Action {
        spec: read(
            "character_get",
            "Show a character card",
            "Get one character card from a project's folder by its short `id` (from \
             character_list). Returns the card.",
            "H-40",
            &[
                required("id", ParamKind::Text, "Character card short ID"),
                optional("project_path", ParamKind::Path, FOLDER).aliases(&["path"]),
                optional_from_context("project_id", Context::Project, PROJECT),
            ],
        ),
        run: character_get,
    },
];

/// The folder the cards are read from: the one named, or the project's own.
fn folder(db: &Db, args: &Args<'_>) -> Result<PathBuf, Failure> {
    if args.text("project_path").is_some() {
        return Ok(args.path("project_path"));
    }
    match args.opt_uuid("project_id") {
        Some(id) => Ok(require_project(db, id)?.path),
        None => Err(Failure::new(
            "No project folder was named.",
            "Pass `project_path` (the project's directory) or `project_id` (project_list lists \
             the projects).",
        )),
    }
}

fn card_failure(error: String) -> Failure {
    Failure::new(
        format!("The character cards could not be read: {error}."),
        "Check that the folder is a HouseCat project folder that can be read; character_list \
         shows the cards it holds.",
    )
}

fn character_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let cards = CharacterCardManager::new(&folder(db, args)?).list_cards(None).map_err(card_failure)?;
    to_value(&cards)
}

fn character_get(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let id = args.text("id").unwrap_or_default();
    let card = CharacterCardManager::new(&folder(db, args)?)
        .get_card(id)
        .map_err(card_failure)?
        .ok_or_else(|| {
            Failure::new(
                format!("There is no character card `{id}` in that folder."),
                "List the cards with character_list and pass one of their ids as `id`.",
            )
        })?;
    to_value(&card)
}
