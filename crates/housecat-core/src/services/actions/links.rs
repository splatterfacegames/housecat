//! Which memories and glossaries a project has.
//!
//! `project_tm_links` and `project_glossary_links` are the authority; the
//! `tm_ids` and `glossary_ids` in a project's settings are a mirror the same
//! service rewrites in the same transaction. Every write here is the service's
//! own transaction, rolled back for a dry run.

use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    from_context, optional, read, required, to_value, write, Action, Args, Context, Db, Failure,
    ParamKind, NEXT_PROJECT, NEXT_RETRY, PROJECT,
};
use crate::db::Commit;
use crate::services::project_resources::{self as resources, ProjectResourceError};

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: read(
            "project_tm_links",
            "List a project's memories",
            "List the memories linked to a project, in priority order, each with its \
             `tm_id`, `priority`, `read_only` and `tm_type`. Returns `links`.",
            "H-12",
            &[from_context("project_id", Context::Project, PROJECT)],
        ),
        run: project_tm_links,
    },
    Action {
        spec: write(
            "project_tm_link",
            "Link a memory to a project",
            "Link a translation memory to a project. `project_tm_links` is the authority \
             for which memories a project has; ProjectSettings.tm_ids is a mirror the same \
             service rewrites in the same transaction. Returns the project's `links`. Linking \
             a memory that is already linked the same way succeeds with `changed: false`; \
             linking it with a different `priority` or `read_only` is refused in favour of \
             project_tm_relink, and a memory that does not exist is refused.",
            "H-12",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("tm_id", ParamKind::Uuid, "TM UUID to link"),
                optional("priority", ParamKind::Integer, "Search priority, lower first; defaults to appended"),
                optional("read_only", ParamKind::Boolean, "The project may search this memory but must never write to it. A read-only link is never a confirm destination."),
            ],
        ),
        run: project_tm_link,
    },
    Action {
        spec: write(
            "project_tm_unlink",
            "Unlink a memory from a project",
            "Unlink a translation memory from a project. The memory itself is untouched. \
             Returns the project's remaining `links`; unlinking a memory that is not linked \
             succeeds with `changed: false`.",
            "H-12",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("tm_id", ParamKind::Uuid, "TM UUID to unlink"),
            ],
        ),
        run: project_tm_unlink,
    },
    Action {
        spec: write(
            "project_tm_relink",
            "Change a project's memory link",
            "Change a project TM link's priority or its read-only flag; an omitted field \
             is left as it is. Returns the project's `links`; a call that changes nothing \
             reports `changed: false`.",
            "H-12",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("tm_id", ParamKind::Uuid, "TM UUID whose link to change"),
                optional("priority", ParamKind::Integer, "New search priority"),
                optional("read_only", ParamKind::Boolean, "New read-only flag"),
            ],
        ),
        run: project_tm_relink,
    },
    Action {
        spec: read(
            "project_glossary_links",
            "List a project's glossaries",
            "List the glossaries linked to a project, in priority order, each with its \
             `glossary_id`, `priority` and name. Returns `links`.",
            "H-15",
            &[from_context("project_id", Context::Project, PROJECT)],
        ),
        run: project_glossary_links,
    },
    Action {
        spec: write(
            "project_glossary_link",
            "Link a glossary to a project",
            "Link a glossary to a project. `project_glossary_links` is the authority for \
             which glossaries a project has; ProjectSettings.glossary_ids is a mirror the \
             same service rewrites in the same transaction. Returns the project's `links`. \
             Linking a glossary that is already linked succeeds with `changed: false` (at a \
             different `priority` it is refused in favour of project_glossary_reprioritise); \
             a glossary that does not exist is refused.",
            "H-15",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("glossary_id", ParamKind::Uuid, "Glossary UUID to link"),
                optional("priority", ParamKind::Integer, "Precedence, lower first; defaults to appended. When two linked glossaries define the same term, the lower priority wins."),
            ],
        ),
        run: project_glossary_link,
    },
    Action {
        spec: write(
            "project_glossary_unlink",
            "Unlink a glossary from a project",
            "Unlink a glossary from a project. The glossary itself is untouched. Returns the \
             project's remaining `links`; unlinking a glossary that is not linked succeeds \
             with `changed: false`.",
            "H-15",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("glossary_id", ParamKind::Uuid, "Glossary UUID to unlink"),
            ],
        ),
        run: project_glossary_unlink,
    },
    Action {
        spec: write(
            "project_glossary_reprioritise",
            "Change a project glossary's priority",
            "Change a project glossary link's priority, which decides which glossary wins \
             when two define the same term. Returns the project's `links`; the priority it \
             already has reports `changed: false`.",
            "H-15",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("glossary_id", ParamKind::Uuid, "Glossary UUID whose link to change"),
                required("priority", ParamKind::Integer, "New precedence, lower first"),
            ],
        ),
        run: project_glossary_reprioritise,
    },
];

fn link_failure(error: ProjectResourceError) -> Failure {
    let next = match &error {
        ProjectResourceError::ProjectNotFound(_) => NEXT_PROJECT,
        ProjectResourceError::TmNotFound(_) => {
            "List memories with tm_list, or create one with tm_create, and pass its id as `tm_id`."
        }
        ProjectResourceError::GlossaryNotFound(_) => {
            "List glossaries with glossary_list, or create one with glossary_create, and pass its id as `glossary_id`."
        }
        ProjectResourceError::AlreadyLinked { .. } => {
            "The memory is linked with a different priority or read-only flag (project_tm_links shows it). Change the link with project_tm_relink."
        }
        ProjectResourceError::NotLinked { .. } => {
            "Link the memory first with project_tm_link; project_tm_links shows what is linked."
        }
        ProjectResourceError::GlossaryAlreadyLinked { .. } => {
            "The glossary is linked at a different priority (project_glossary_links shows it). Change it with project_glossary_reprioritise."
        }
        ProjectResourceError::GlossaryNotLinked { .. } => {
            "Link the glossary first with project_glossary_link; project_glossary_links shows what is linked."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(format!("{error}."), next)
}

fn priority(args: &Args<'_>) -> Result<Option<i32>, Failure> {
    Ok(args
        .integer_in("priority", i64::from(i32::MIN), i64::from(i32::MAX))?
        .map(|value| value as i32))
}

/// `{ links, changed }`, comparing what the service left with what was there.
fn links_result<T: Serialize>(before: &[T], after: &[T]) -> Result<Value, Failure> {
    let (before, after) = (to_value(&before)?, to_value(&after)?);
    let changed = before != after;
    Ok(json!({ "links": after, "changed": changed }))
}

fn project_tm_links(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let links = resources::list_tm_links(db, &args.uuid("project_id")).map_err(link_failure)?;
    Ok(json!({ "links": to_value(&links)? }))
}

fn project_tm_link(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let (project_id, tm_id) = (args.uuid("project_id"), args.uuid("tm_id"));
    let priority = priority(args)?;
    let read_only = args.boolean("read_only").unwrap_or(false);
    let before = resources::list_tm_links(db, &project_id).map_err(link_failure)?;
    let commit = Commit::for_dry_run(args.dry_run);
    match resources::link_tm_with(db, &project_id, &tm_id, priority, read_only, commit) {
        Ok(after) => links_result(&before, &after),
        // Already linked the way this call asks: the repeat of a link.
        Err(ProjectResourceError::AlreadyLinked { .. })
            if before.iter().any(|link| {
                link.tm_id == tm_id
                    && link.read_only == read_only
                    && priority.is_none_or(|priority| priority == link.priority)
            }) =>
        {
            links_result(&before, &before)
        }
        Err(error) => Err(link_failure(error)),
    }
}

fn project_tm_unlink(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let (project_id, tm_id) = (args.uuid("project_id"), args.uuid("tm_id"));
    let before = resources::list_tm_links(db, &project_id).map_err(link_failure)?;
    let commit = Commit::for_dry_run(args.dry_run);
    match resources::unlink_tm_with(db, &project_id, &tm_id, commit) {
        Ok(after) => links_result(&before, &after),
        Err(ProjectResourceError::NotLinked { .. }) => links_result(&before, &before),
        Err(error) => Err(link_failure(error)),
    }
}

fn project_tm_relink(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let (project_id, tm_id) = (args.uuid("project_id"), args.uuid("tm_id"));
    let priority = priority(args)?;
    let before = resources::list_tm_links(db, &project_id).map_err(link_failure)?;
    let after = resources::set_tm_link_with(
        db,
        &project_id,
        &tm_id,
        priority,
        args.boolean("read_only"),
        Commit::for_dry_run(args.dry_run),
    )
    .map_err(link_failure)?;
    links_result(&before, &after)
}

fn project_glossary_links(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let links =
        resources::list_glossary_links(db, &args.uuid("project_id")).map_err(link_failure)?;
    Ok(json!({ "links": to_value(&links)? }))
}

fn glossary_ids(args: &Args<'_>) -> (Uuid, Uuid) {
    (args.uuid("project_id"), args.uuid("glossary_id"))
}

fn project_glossary_link(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let (project_id, glossary_id) = glossary_ids(args);
    let priority = priority(args)?;
    let before = resources::list_glossary_links(db, &project_id).map_err(link_failure)?;
    let commit = Commit::for_dry_run(args.dry_run);
    match resources::link_glossary_with(db, &project_id, &glossary_id, priority, commit) {
        Ok(after) => links_result(&before, &after),
        Err(ProjectResourceError::GlossaryAlreadyLinked { .. })
            if before.iter().any(|link| {
                link.glossary_id == glossary_id
                    && priority.is_none_or(|priority| priority == link.priority)
            }) =>
        {
            links_result(&before, &before)
        }
        Err(error) => Err(link_failure(error)),
    }
}

fn project_glossary_unlink(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let (project_id, glossary_id) = glossary_ids(args);
    let before = resources::list_glossary_links(db, &project_id).map_err(link_failure)?;
    let commit = Commit::for_dry_run(args.dry_run);
    match resources::unlink_glossary_with(db, &project_id, &glossary_id, commit) {
        Ok(after) => links_result(&before, &after),
        Err(ProjectResourceError::GlossaryNotLinked { .. }) => links_result(&before, &before),
        Err(error) => Err(link_failure(error)),
    }
}

fn project_glossary_reprioritise(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let (project_id, glossary_id) = glossary_ids(args);
    let priority = priority(args)?.unwrap_or_default();
    let before = resources::list_glossary_links(db, &project_id).map_err(link_failure)?;
    let after = resources::set_glossary_link_priority_with(
        db,
        &project_id,
        &glossary_id,
        priority,
        Commit::for_dry_run(args.dry_run),
    )
    .map_err(link_failure)?;
    links_result(&before, &after)
}
