//! Byron kits: importing one, comparing it with a newer one, and the
//! translator's notes that go back to the author.

use serde_json::{json, Value};

use super::{
    from_context, object, optional, required, to_value, Action, Args, Context, Db, Failure,
    ParamKind, Spec, PROJECT,
};
use crate::services::byron_kit::{self, ByronKitError, NoteTarget};
use crate::services::byron_kit_ext;

const KIT: &str = "The imported kit's UUID (from kit_import or kit_list)";

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: Spec {
            id: "kit_import",
            title: "Import a Byron kit",
            about: "Import a Byron kit folder into a project: its scenes become files and \
                    segments bound to Byron chunk ids, its glossary and character phases come \
                    with it. The kit folder is only read. Returns `kit_id`. Importing a kit that \
                    is already imported succeeds with `changed: false` and the existing `kit_id`.",
            journey: Some("H-35"),
            writes: true,
            palette: true,
            params: &[
                from_context("project_id", Context::Project, PROJECT),
                required("path", ParamKind::Path, "The kit folder Byron exported (kit_export's `path`)"),
            ],
        },
        run: kit_import,
    },
    Action {
        spec: Spec {
            id: "kit_list",
            title: "List imported Byron kits",
            about: "List the Byron kits imported into a project, with their ids, labels, scope \
                    and the folder each was read from.",
            journey: Some("H-35"),
            writes: false,
            palette: true,
            params: &[from_context("project_id", Context::Project, PROJECT)],
        },
        run: kit_list,
    },
    Action {
        spec: Spec {
            id: "kit_diff",
            title: "Compare an imported kit with a newer one",
            about: "Compare the kit a project imported with a newer kit folder and list the \
                    delivered segments the author's changes affect, each with its Byron chunk id \
                    and the reason. Reads both; changes nothing.",
            journey: Some("H-36"),
            writes: false,
            palette: true,
            params: &[
                required("kit_id", ParamKind::Uuid, KIT),
                required("new", ParamKind::Path, "The newer kit folder (a later kit_export's `path`)"),
            ],
        },
        run: kit_diff,
    },
    Action {
        spec: Spec {
            id: "kit_note_add",
            title: "Add a note for the author",
            about: "Record a translator's note for the author about one fact or one chunk of an \
                    imported kit. Give exactly one of `fact`, `chunk` or `segment_id` (a segment \
                    stands for the chunk it came from). Returns the note with its stable `id`. \
                    Adding the same note text to the same target again returns the existing note \
                    with `changed: false`.",
            journey: Some("H-37"),
            writes: true,
            palette: true,
            params: &[
                required("kit_id", ParamKind::Uuid, KIT),
                required("text", ParamKind::Text, "The note, in the translator's words"),
                optional("fact", ParamKind::Text, "A Byron fact id from the kit"),
                optional("chunk", ParamKind::Text, "A Byron chunk id from the kit"),
                optional("segment_id", ParamKind::Uuid, "A HouseCat segment that came from the kit"),
            ],
        },
        run: kit_note_add,
    },
    Action {
        spec: Spec {
            id: "kit_note_list",
            title: "List notes for the author",
            about: "List the translator's notes recorded in a project, across its kits.",
            journey: Some("H-37"),
            writes: false,
            palette: true,
            params: &[from_context("project_id", Context::Project, PROJECT)],
        },
        run: kit_note_list,
    },
    Action {
        spec: Spec {
            id: "kit_note_delete",
            title: "Delete a note for the author",
            about: "Delete one translator's note by id. Deleting a note that does not exist \
                    succeeds with `changed: false`.",
            journey: Some("H-37"),
            writes: true,
            palette: true,
            params: &[required("note_id", ParamKind::Text, "The note's id (`hc-...`, from kit_note_list)")],
        },
        run: kit_note_delete,
    },
    Action {
        spec: Spec {
            id: "returns_export",
            title: "Export notes for the author",
            about: "Write a kit's notes as a Byron translator-returns file (JSONL) at `out` and \
                    return its absolute `path`, to hand to Byron's returns_import. `out` must not \
                    be inside a Byron folder. Exporting again with nothing new rewrites the same \
                    bytes and reports `changed: false`.",
            journey: Some("H-37"),
            writes: true,
            palette: true,
            params: &[
                required("kit_id", ParamKind::Uuid, KIT),
                required("out", ParamKind::Path, "The file to write, outside any `.byron` folder"),
            ],
        },
        run: returns_export,
    },
    Action {
        spec: Spec {
            id: "kit_segment_list",
            title: "List a kit's segments and chunk ids",
            about: "List the segments an imported kit produced, each with the Byron chunk id, \
                    scene and position it came from and its status. Use a `chunk_id` or a \
                    `segment_id` from here as the target of kit_note_add.",
            journey: Some("H-37"),
            writes: false,
            palette: true,
            params: &[required("kit_id", ParamKind::Uuid, KIT)],
        },
        run: kit_segment_list,
    },
    Action {
        spec: Spec {
            id: "kit_record_list",
            title: "List a kit's entities and facts",
            about: "List the entities, aliases and facts an imported kit delivered, each with \
                    its `kind`, its Byron `id` and the row as Byron wrote it. Use a fact's `id` \
                    as the `fact` of kit_note_add.",
            journey: Some("H-37"),
            writes: false,
            palette: true,
            params: &[required("kit_id", ParamKind::Uuid, KIT)],
        },
        run: kit_record_list,
    },
    Action {
        spec: Spec {
            id: "kit_story_lines",
            title: "Show Story Lines for a Byron kit",
            about: "Project an imported Byron kit into structured Story Lines data for ThreadMap \
                    rendering: scenes, threads, spans, beats, shared scenes, kit bound label, \
                    withheld labels and load-bearing/foreshadow notes. Reads only; never modifies \
                    the kit folder.",
            journey: Some("X-01"),
            writes: false,
            palette: true,
            params: &[required("kit_id", ParamKind::Uuid, KIT)],
        },
        run: kit_story_lines,
    },
    Action {
        spec: Spec {
            id: "kit_upgrade",
            title: "Carry translations to a newer Byron kit",
            about: "Import a newer Byron kit folder read-only and carry translations, statuses, \
                    locks, speaker attributions and notes across unchanged Byron chunk IDs. \
                    Translations whose chunks are affected by kit changes are preserved and \
                    flagged for review (`rejected` with a note). Leaves all kit folders \
                    byte-identical. Safe to repeat (`changed: false` when already imported).",
            journey: Some("H-36"),
            writes: true,
            palette: true,
            params: &[
                required("kit_id", ParamKind::Uuid, KIT),
                required("new", ParamKind::Path, "The newer kit folder Byron exported"),
            ],
        },
        run: kit_upgrade,
    },
    Action {
        spec: Spec {
            id: "kit_qa_check",
            title: "Run Byron kit QA checks",
            about: "Run Byron-kit domain QA checks on an imported kit's translated segments: \
                    kit glossary compliance (byron#83), alias visibility windows (byron#84), \
                    register consistency from register.yaml (byron#85) and marker coverage \
                    (byron#86). Returns `total_findings`, `by_check` and `findings`. Reads only.",
            journey: Some("H-35"),
            writes: false,
            palette: true,
            params: &[required("kit_id", ParamKind::Uuid, KIT)],
        },
        run: kit_qa_check,
    },
    Action {
        spec: Spec {
            id: "kit_relocate",
            title: "Point an imported kit at its folder on this machine",
            about: "Update the stored folder path of an imported Byron kit after restoring a \
                    project archive on another machine or moving the kit folder. Refuses unless \
                    the folder's tree SHA-256 matches the hash recorded at import. Returns the \
                    updated kit record.",
            journey: Some("H-29"),
            writes: true,
            palette: true,
            params: &[
                required("kit_id", ParamKind::Uuid, KIT),
                required("folder", ParamKind::Path, "Path to the hash-identical copy of the kit folder"),
            ],
        },
        run: kit_relocate,
    },
    Action {
        spec: Spec {
            id: "kit_deliver_byron",
            title: "Deliver translated prose in Byron's layout",
            about: "Export an imported Byron kit's translated segments into a clean, fresh \
                    Byron-shaped manuscript folder (`prose/book-XX/ch-XXXXXX/scene-XXXX.md` plus \
                    `delivery-manifest.json`). Never writes into any `.byron` or imported kit \
                    folder. Untranslated segments fall back to source text and are counted in \
                    `untranslated_segments`. Safe to repeat (`changed: false` when identical).",
            journey: Some("H-38"),
            writes: true,
            palette: true,
            params: &[
                required("kit_id", ParamKind::Uuid, KIT),
                required(
                    "output_dir",
                    ParamKind::Path,
                    "Fresh destination folder for the delivered Byron manuscript layout (outside any `.byron` folder)",
                ),
            ],
        },
        run: kit_deliver_byron,
    },
];

fn kit_failure(error: ByronKitError) -> Failure {
    let next = match &error {
        ByronKitError::ProjectNotFound(_) => {
            "List projects with project_list, or create one with project_create, and pass its id as `project_id`.".to_string()
        }
        ByronKitError::KitNotFound(_) => {
            "List the project's kits with kit_list and pass one of those ids as `kit_id`; import the kit with kit_import if it is not there.".to_string()
        }
        ByronKitError::Kit(_) => {
            "Check that the path is the kit folder Byron's kit_export returned, and export it again if it is incomplete.".to_string()
        }
        ByronKitError::KitMutated { .. } | ByronKitError::ImportedKitChanged { .. } => {
            "Do not edit a kit folder. Export the kit again from Byron and use the new folder.".to_string()
        }
        ByronKitError::DestinationInsideByron(_) => {
            "Choose a path outside every `.byron` folder and outside the kit folder, for example next to the HouseCat project.".to_string()
        }
        ByronKitError::UnknownTarget { kind, .. } => format!(
            "Use a {kind} id that is in this kit: kit_record_list lists the kit's facts, and kit_segment_list lists its chunk ids."
        ),
        ByronKitError::SegmentNotFromKit(_) => {
            "Pass a segment that came from this kit (kit_segment_list lists them), or name the `chunk` or `fact` directly.".to_string()
        }
        ByronKitError::NoteLength { max, .. } => {
            format!("Shorten the note to at most {max} bytes of UTF-8, or split it into several notes.")
        }
        ByronKitError::NoteNotFound(_) => "List notes with kit_note_list and use one of those ids.".to_string(),
        ByronKitError::AlreadyImported(_) => "Use the existing kit; kit_list shows it.".to_string(),
        ByronKitError::Io { .. } => "Check that the path exists and is readable and writable, then try again.".to_string(),
        _ => "Try again; if it fails the same way, report it with the action id and arguments.".to_string(),
    };
    Failure::new(error.to_string(), next)
}

fn kit_import(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let path = args.path("path");
    let preview = byron_kit::preview_import_kit(db, project_id, &path).map_err(kit_failure)?;
    if let Some(kit_id) = preview.already_imported {
        let mut result = object(to_value(&preview)?);
        result.insert("kit_id".into(), json!(kit_id));
        result.insert("path".into(), json!(path));
        result.insert("changed".into(), json!(false));
        return Ok(Value::Object(result));
    }
    if args.dry_run {
        let mut result = object(to_value(&preview)?);
        result.insert("path".into(), json!(path));
        result.insert("would_import".into(), json!(true));
        return Ok(Value::Object(result));
    }
    let report = byron_kit::import_kit(db, project_id, &path).map_err(kit_failure)?;
    let mut result = object(to_value(&report)?);
    result.insert("path".into(), json!(path));
    result.insert("changed".into(), json!(true));
    Ok(Value::Object(result))
}

fn kit_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let kits = byron_kit::list_kits(db, args.uuid("project_id")).map_err(kit_failure)?;
    Ok(json!({ "count": kits.len(), "kits": to_value(&kits)? }))
}

fn kit_diff(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let report =
        byron_kit::diff_kit(db, args.uuid("kit_id"), &args.path("new")).map_err(kit_failure)?;
    to_value(&report)
}

fn note_target(args: &Args<'_>) -> Result<NoteTarget, Failure> {
    let given: Vec<NoteTarget> = [
        args.text("fact").map(|id| NoteTarget::Fact(id.to_string())),
        args.text("chunk").map(|id| NoteTarget::Chunk(id.to_string())),
        args.opt_uuid("segment_id").map(NoteTarget::Segment),
    ]
    .into_iter()
    .flatten()
    .collect();
    match <[NoteTarget; 1]>::try_from(given) {
        Ok([target]) => Ok(target),
        Err(given) => Err(Failure::new(
            format!(
                "A note is about exactly one thing, and {} were given.",
                if given.is_empty() { "none".to_string() } else { given.len().to_string() }
            ),
            "Pass exactly one of `fact`, `chunk` or `segment_id`.",
        )),
    }
}

fn kit_note_add(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    let text = args.text("text").unwrap_or_default();
    let target = note_target(args)?;
    let max = byron_formats::returns::MAX_NOTE_BYTES;
    if text.len() > max {
        return Err(kit_failure(ByronKitError::NoteLength { got: text.len(), max }));
    }
    let (kind, id) = byron_kit::check_note_target(db, kit_id, &target).map_err(kit_failure)?;
    let kit = byron_kit::get_kit(db, kit_id).map_err(kit_failure)?;
    let existing = byron_kit::list_notes(db, kit.project_id)
        .map_err(kit_failure)?
        .into_iter()
        .find(|note| {
            note.kit_id == kit_id && note.target_kind == kind && note.target_id == id && note.note == text
        });
    if let Some(note) = existing {
        return Ok(json!({ "note": to_value(&note)?, "changed": false }));
    }
    if args.dry_run {
        return Ok(json!({ "would_add": { "kit_id": kit_id, "target_kind": kind, "target_id": id, "note": text } }));
    }
    let note = byron_kit::add_note(db, kit_id, &target, text).map_err(kit_failure)?;
    Ok(json!({ "note": to_value(&note)?, "changed": true }))
}

fn kit_note_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let notes = byron_kit::list_notes(db, args.uuid("project_id")).map_err(kit_failure)?;
    Ok(json!({ "count": notes.len(), "notes": to_value(&notes)? }))
}

fn kit_note_delete(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let note_id = args.text("note_id").unwrap_or_default();
    if args.dry_run {
        // The same answer the delete gives: a note that is not there is
        // nothing to delete.
        return Ok(if byron_kit::note_exists(db, note_id).map_err(kit_failure)? {
            json!({ "would_delete": note_id })
        } else {
            json!({ "would_delete": Value::Null, "deleted": Value::Null })
        });
    }
    match byron_kit::delete_note(db, note_id) {
        Ok(()) => Ok(json!({ "deleted": note_id, "changed": true })),
        Err(ByronKitError::NoteNotFound(_)) => Ok(json!({ "deleted": Value::Null, "changed": false })),
        Err(error) => Err(kit_failure(error)),
    }
}

fn returns_export(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    let out = args.path("out");
    if args.dry_run {
        let preview = byron_kit::preview_translator_returns(db, kit_id, &out).map_err(kit_failure)?;
        let mut result = object(to_value(&preview)?);
        result.insert("path".into(), json!(out));
        result.insert("exists".into(), json!(out.is_file()));
        return Ok(Value::Object(result));
    }
    let before = std::fs::read(&out).ok();
    let report = byron_kit::export_translator_returns(db, kit_id, &out).map_err(kit_failure)?;
    let after = std::fs::read(&out).ok();
    let mut result = object(to_value(&report)?);
    result.insert("path".into(), json!(out));
    result.insert("changed".into(), json!(before != after));
    Ok(Value::Object(result))
}

fn kit_segment_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    byron_kit::get_kit(db, kit_id).map_err(kit_failure)?;
    let segments = byron_kit::list_kit_segments(db, kit_id).map_err(kit_failure)?;
    Ok(json!({ "kit_id": kit_id, "count": segments.len(), "segments": to_value(&segments)? }))
}

fn kit_record_list(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    let records = byron_kit::list_kit_records(db, kit_id).map_err(kit_failure)?;
    Ok(json!({ "kit_id": kit_id, "count": records.len(), "records": to_value(&records)? }))
}

fn kit_story_lines(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    let projection = byron_kit_ext::kit_story_lines(db, kit_id).map_err(kit_failure)?;
    to_value(&projection)
}

fn kit_upgrade(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    let new_path = args.path("new");
    let report =
        byron_kit_ext::upgrade_kit(db, kit_id, &new_path, args.dry_run).map_err(kit_failure)?;
    to_value(&report)
}

fn kit_qa_check(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    let report = byron_kit_ext::check_kit_qa(db, kit_id).map_err(kit_failure)?;
    to_value(&report)
}

fn kit_relocate(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    let folder = args.path("folder");
    let current = byron_kit::get_kit(db, kit_id).map_err(kit_failure)?;
    if args.dry_run {
        if !folder.is_dir() {
            return Err(kit_failure(ByronKitError::KitFolderMissing {
                kit_id,
                path: folder.display().to_string(),
                stored: current.tree_sha256,
            }));
        }
        let hash = byron_kit::tree_sha256(&folder).map_err(kit_failure)?;
        if hash != current.tree_sha256 {
            return Err(kit_failure(ByronKitError::ImportedKitChanged {
                path: folder.display().to_string(),
                stored: current.tree_sha256,
                current: hash,
            }));
        }
        let would_change = current.kit_path != folder.to_string_lossy();
        return Ok(json!({
            "kit_id": kit_id,
            "folder": folder,
            "would_relocate": would_change,
            "changed": false,
        }));
    }
    let before_path = current.kit_path;
    let updated = byron_kit::relocate_kit(db, kit_id, &folder).map_err(kit_failure)?;
    let changed = updated.kit_path != before_path;
    let mut result = object(to_value(&updated)?);
    result.insert("changed".into(), json!(changed));
    Ok(Value::Object(result))
}

fn kit_deliver_byron(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let kit_id = args.uuid("kit_id");
    let output_dir = args.path("output_dir");
    let report = byron_kit_ext::deliver_byron_layout(db, kit_id, &output_dir, args.dry_run)
        .map_err(kit_failure)?;
    to_value(&report)
}
