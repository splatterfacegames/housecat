//! Projects: listing them, creating one, and what one holds.

use serde_json::{json, Value};

use super::{
    from_context, language, object, optional, read, require_project, required, storage_failure, to_value,
    write, Action, Args, Context, Db, Failure, ParamKind, NEXT_RETRY, PROJECT,
};
use crate::db::{Commit, ProjectRepository};
use crate::services::project::{self, ProjectError};

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: write(
            "project_start",
            "Start a project for this game",
            "Start a translation project the way the first-run walkthrough does: create it (the folder is made if missing), link the career master memory `master_tm_id` for lookup only (read-only: a confirm never writes to it and it is never delivered), give the job its own project memory, and save a first checkpoint, \"Project created\". Each step already done is skipped, so starting the same project again returns it with `changed: false`. Returns `project`, `project_tm_id`, `master_linked` and `checkpoint_id`.",
            "H-02",
            &[
                required("name", ParamKind::Text, "Project name"),
                required("source_lang", ParamKind::Text, "Source language code (e.g. ja)"),
                required("target_lang", ParamKind::Text, "Target language code (e.g. en)"),
                required("path", ParamKind::Path, "Folder for the project"),
                optional("master_tm_id", ParamKind::Uuid, "The career master memory to look things up in (tm_list); leave out for none"),
            ],
        ),
        run: project_start,
    },
    Action {
        spec: read(
            "project_list",
            "List projects",
            "List every translation project, each with its `id`, name, language pair, folder \
             and settings. Returns a JSON array.",
            "H-40",
            &[],
        ),
        run: project_list,
    },
    Action {
        spec: read(
            "project_get",
            "Show a project",
            "Get one project by id, with its statistics counted from its segments as they are \
             now. Returns the project object.",
            "H-40",
            &[from_context("id", Context::Project, PROJECT).aliases(&["project_id"])],
        ),
        run: project_get,
    },
    Action {
        spec: write(
            "project_create",
            "Create a project",
            "Create a translation project in the folder `path`: the folder is made if it is \
             missing and becomes a git repository if it is not one. Returns the project with \
             its `id`. Creating the same project again (same folder, name and languages) \
             returns the existing one with `changed: false`; a folder that already belongs to \
             a different project is refused.",
            "H-40",
            &[
                required("name", ParamKind::Text, "Project name"),
                required("source_lang", ParamKind::Text, "Source language code (e.g. ja-JP)"),
                required("target_lang", ParamKind::Text, "Target language code (e.g. en-US)"),
                required("path", ParamKind::Path, "Directory path for the project"),
            ],
        ),
        run: project_create,
    },
    Action {
        spec: read(
            "project_stats",
            "Count a project's segments",
            "Count a project's segments as they are now: `total_segments`, `translated` (a \
             target is present), `draft`, `reviewed`, `approved`, `locked`, source word counts \
             and `segment_progress` as a percentage.",
            "H-40",
            &[from_context("project_id", Context::Project, PROJECT)],
        ),
        run: project_stats,
    },
    Action {
        spec: read(
            "project_files",
            "List a project's files",
            "List the files imported into a project, each with its `id` (the `file_id` other \
             tools take), name, format and stored path. Returns a JSON array.",
            "H-40",
            &[from_context("project_id", Context::Project, PROJECT)],
        ),
        run: project_files,
    },
];

fn project_failure(error: ProjectError) -> Failure {
    let next = match &error {
        ProjectError::NotFound => super::NEXT_PROJECT.to_string(),
        ProjectError::FolderTaken { id, .. } => format!(
            "Use the existing project (`project_id` {id}), or pass a `path` no project uses yet."
        ),
        ProjectError::NotAFolder(_) => {
            "Pass `path` as a folder: one that exists, or a new one to be created.".to_string()
        }
        ProjectError::CreateDirectory(_) | ProjectError::GitInit(_) => {
            "Check that `path` can be created and written to, then call project_create again."
                .to_string()
        }
        ProjectError::Database(_) => NEXT_RETRY.to_string(),
    };
    let failure = Failure::new(format!("{error}."), next);
    match error {
        ProjectError::FolderTaken { id, .. } => failure.with("project_id", id),
        _ => failure,
    }
}

fn project_list(db: &Db, _args: &Args<'_>) -> Result<Value, Failure> {
    to_value(&ProjectRepository::new(db).list_projects().map_err(storage_failure)?)
}

fn project_get(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let id = args.uuid("id");
    let project = ProjectRepository::new(db)
        .get_project_with_live_stats(&id)
        .map_err(storage_failure)?
        .ok_or_else(|| super::no_such_project(id))?;
    to_value(&project)
}

fn project_create(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let name = args.text("name").unwrap_or_default().to_string();
    let source = language(args, "source_lang")?;
    let target = language(args, "target_lang")?;
    let path = args.path("path");
    let outcome = project::create_project_with(
        db,
        name,
        source,
        target,
        path,
        Commit::for_dry_run(args.dry_run),
    )
    .map_err(project_failure)?;
    if args.dry_run && outcome.created {
        let project = &outcome.project;
        return Ok(json!({ "would_create": {
            "name": project.name,
            "source_lang": project.source_lang,
            "target_lang": project.target_lang,
            "path": project.path,
            "folder_exists": project.path.is_dir(),
        }}));
    }
    let mut result = object(to_value(&outcome.project)?);
    result.insert("changed".into(), json!(outcome.created));
    Ok(Value::Object(result))
}

fn project_stats(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    to_value(&project::project_statistics(db, args.uuid("project_id")).map_err(project_failure)?)
}

fn project_files(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let id = args.uuid("project_id");
    require_project(db, id)?;
    to_value(&ProjectRepository::new(db).list_files(&id).map_err(storage_failure)?)
}

fn project_start(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    use crate::services::onboarding::{self, StartError};
    let started = onboarding::start_project(
        db,
        args.text("name").unwrap_or_default().to_string(),
        language(args, "source_lang")?,
        language(args, "target_lang")?,
        args.path("path"),
        args.opt_uuid("master_tm_id"),
        Commit::for_dry_run(args.dry_run),
    )
    .map_err(|error| match error {
        StartError::NoMemory(id) => Failure::new(
            format!("There is no translation memory {id}."),
            "Pass a `master_tm_id` from tm_list, or leave it out.",
        ),
        StartError::NotMaster(id) => Failure::new(
            format!("Memory {id} is not a master memory."),
            "Pass the id of a memory whose type is master (tm_create with tm_type master), or leave it out.",
        ),
        StartError::WrongLanguages { id, found, wanted } => Failure::new(
            format!("Memory {id} is {found}; this project is {wanted}."),
            "Pass a master memory in the project's language pair, or leave `master_tm_id` out.",
        ),
        StartError::Project(message) => Failure::new(
            format!("The project could not be created: {message}."),
            "Choose an empty folder or one that is not another project's, and try again.",
        ),
        other => storage_failure(other),
    })?;
    let changed = started.changed();
    let mut value = to_value(&started)?;
    value["changed"] = json!(changed);
    Ok(value)
}
