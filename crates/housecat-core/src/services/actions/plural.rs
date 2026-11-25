//! Plural forms (H-10): check a file's plural entries against the target
//! language. Editing a form is `segment_variant_edit`.

use serde_json::Value;

use super::{from_context, read, to_value, Action, Args, Context, Db, Failure, NEXT_RETRY};
use crate::services::plurals::{self, PluralError};

pub(super) const ACTIONS: &[Action] = &[Action {
    spec: read(
        "file_plural_check",
        "Check plural forms",
        "Check every plural entry of a file against the project's target language: how many \
         forms the language uses and what each is called, each entry's forms (`variant_id`, \
         `index`, `name`, `text`, `revision`), and what is wrong with it: an empty form, a \
         form the language never uses that is filled, too few forms, or a general form that \
         drops the source's number placeholder. Each entry also has a preview for counts 0, \
         1, 2 and 5. Edit a form with segment_variant_edit. Reads only.",
        "H-10",
        &[from_context("file_id", Context::File, "The file's UUID (from project_files)")],
    ),
    run: file_plural_check,
}];

fn file_plural_check(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let file_id = args.uuid("file_id");
    let report = plurals::check_file(db, file_id).map_err(|error| match error {
        PluralError::NoFile(id) => Failure::new(
            format!("There is no file {id}."),
            "List the project's files with project_files and pass one of those ids as `file_id`.",
        ),
        other => Failure::new(format!("The plural check failed: {other}."), NEXT_RETRY),
    })?;
    to_value(&report)
}
