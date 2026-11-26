//! Project files: bringing one in, reading it again, writing it out, and the
//! segments a reimport set aside.

use serde_json::{json, Value};

use super::{
    from_context, object, optional, read, required, storage_failure, to_value, write, Action, Args,
    Context, Db, Failure, ParamKind, Spec, PROJECT,
};
use crate::db::{Commit, ProjectRepository, SegmentRepository};
use crate::models::FileFormat;
use crate::services::docx_delivery::DocxDeliveryError;
use crate::services::file_io::{self, FileIoError, ImportOutcome, OutsidePlacement};
use crate::services::reconcile::{ReconcileError, ReconcileReceipt};
use crate::services::segmentation::{self, SegmentationError};

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: write(
            "file_import",
            "Import a file",
            "Import a bilingual or localization file into a project as segments and return \
             its `file_id` and `segment_count`. The file stays where it is. A path the project \
             already holds is reconciled against the stored segments instead of replacing \
             them (the receipt is under `reconciled`), so importing the same unchanged file \
             again reports `changed: false`. A Word document is registered through the \
             preserved DOCX service; it has no dry run and a second import of it is refused.",
            "H-40",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("file_path", ParamKind::Path, "Path to the file to import"),
            ],
        ),
        run: file_import,
    },
    Action {
        spec: write(
            "file_reimport",
            "Reimport a file",
            "Reimport a project file from disk, reconciling it against the stored segments \
             instead of replacing them. Incoming units are matched by the parser-supplied \
             external id where the format gives a stable one, then by exact source text, then \
             by position; an unchanged unit keeps its identity, target presence pair, status, \
             notes, lock, speaker, phase and revision history; a unit whose source changed \
             keeps its translation and is flagged `rejected` for review; a unit that left the \
             source and carried work is set aside (file_set_aside lists them). One \
             transaction, one ledger operation. Returns the receipt: `preserved`, \
             `changed_source`, `added`, `removed_retained`, `removed_empty`, `rows_changed`. \
             `changed` is true when any segment row was written (a unit added, removed, \
             re-sourced, moved, or given new metadata); a file that has not changed reports \
             `changed: false`. A preserved DOCX is refused: a second \
             import is a new document epoch.",
            "H-05",
            &[from_context("file_id", Context::File, "Project file UUID (from project_files or file_import)")],
        ),
        run: file_reimport,
    },
    Action {
        spec: Spec {
            id: "file_export",
            title: "Export this file",
            about: "Write a project file with its translations to `output_path`, in the file's \
                    own format unless `format` names another. This is the export the desktop \
                    app runs: untranslated strings keep their source and everything that is not \
                    a translation is written back as it was imported. A Word document is \
                    rebuilt from its imported package by the preserved DOCX engine. Returns the \
                    absolute `path`. Exporting again with nothing new rewrites the same bytes and \
                    reports `changed: false`.",
            journey: Some("H-04"),
            writes: true,
            palette: true,
            params: &[
                from_context("file_id", Context::File, "The project file's UUID (from project_files or file_import)"),
                required("output_path", ParamKind::Path, "The file to write"),
                optional("format", ParamKind::Text, "A format id or extension (`srt`, `po`, `android_xml`, ...); defaults to the file's own"),
            ],
        },
        run: file_export,
    },
    Action {
        spec: Spec {
            id: "file_set_aside",
            title: "Show segments set aside by reimport",
            about: "List the worked segments that reimports removed from a file and that can be \
                    restored, each with the reimport that removed it and its full record.",
            journey: Some("H-05"),
            writes: false,
            palette: true,
            params: &[from_context("file_id", Context::File, "The project file's UUID")],
        },
        run: file_set_aside,
    },
    Action {
        spec: Spec {
            id: "file_restore_removed",
            title: "Restore segments set aside by reimport",
            about: "Put back segments a reimport set aside, with the id, translation, status, \
                    lock, notes and revision history they had, appended to the end of the file. \
                    Restores all of them unless `segment_ids` names some. Calling it again \
                    reports `changed: false`.",
            journey: Some("H-05"),
            writes: true,
            palette: true,
            params: &[
                from_context("file_id", Context::File, "The project file's UUID"),
                optional("segment_ids", ParamKind::UuidList, "Segments to restore; leave out to restore all"),
            ],
        },
        run: file_restore_removed,
    },
    Action {
        spec: write(
            "file_export_preserved",
            "Export a preserved Word document",
            "Export a preserved DOCX through the accepted engine: the translated package is \
             rendered from the committed target pairs of every segment under an export lease \
             and published atomically; an untouched import exports byte-identical to the \
             original. Refuses a legacy DOCX project (no preserved epoch) with `legacy_project`, \
             naming its explicit conversion entry. Never falls back to the string writer. With \
             `dry_run`, verifies the file and its preserved epoch without writing. Returns \
             `path`, `changed_paragraph_count`, `witnesses` and `changed`.",
            "H-04",
            &[
                from_context("file_id", Context::File, "Project file UUID (from project_files or file_import)"),
                required("output_path", ParamKind::Path, "Path to write; untouched on any failure"),
            ],
        ),
        run: file_export_preserved,
    },
    Action {
        spec: read(
            "segmentation_preview",
            "Preview sentence segmentation",
            "Show the sentence boundaries a project's segmentation rules would produce for a \
             text, without changing anything. Use it to check an abbreviation exception before \
             it rewrites a file. Returns the segments and their boundaries.",
            "H-40",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("text", ParamKind::Text, "The text to segment"),
            ],
        ),
        run: segmentation_preview,
    },
];

fn file_failure(error: FileIoError) -> Failure {
    let next = match &error {
        FileIoError::FileNotFound | FileIoError::Reconcile(ReconcileError::FileNotFound(_)) => {
            "List the project's files with project_files and pass one of those ids as `file_id`."
        }
        FileIoError::Reconcile(ReconcileError::NotSetAside { .. }) => {
            "List what can be restored with file_set_aside and pass only those segment ids, or leave `segment_ids` out to restore all."
        }
        FileIoError::Parser(_) | FileIoError::Export(_) => {
            "This file cannot be written that way. Leave `format` out to write the file's own format (a Word document is rebuilt from its imported package that way)."
        }
        FileIoError::ProjectNotFound => {
            "List projects with project_list and pass one of those ids as `project_id`."
        }
        _ => "Try again; if it fails the same way, report it with the action id and arguments.",
    };
    Failure::new(error.to_string(), next)
}

fn file_export(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let file_id = args.uuid("file_id");
    let out = args.path("output_path");
    let file = ProjectRepository::new(db)
        .get_file(&file_id)
        .map_err(storage_failure)?
        .ok_or_else(|| file_failure(FileIoError::FileNotFound))?;
    let own_format = file.format.as_str();
    let format = args.text("format").unwrap_or(own_format);
    let known = |format: &str| {
        FileFormat::from_id(format) != FileFormat::Unknown
            || FileFormat::from_extension(format) != FileFormat::Unknown
    };
    if !known(format) {
        return Err(Failure::new(
            format!("`{format}` is not a format HouseCat writes."),
            format!("Leave `format` out to write the file's own format (`{own_format}`), or pass a format id or file extension such as `xliff`, `po`, `srt`, `json`."),
        ));
    }
    // A Word document in its own format is delivered by the preserved DOCX
    // engine (the package is rebuilt from the imported original), never by
    // the string writer.
    let docx = file.format == FileFormat::Docx
        && (format == own_format
            || FileFormat::from_id(format) == FileFormat::Docx
            || FileFormat::from_extension(format) == FileFormat::Docx);
    if args.dry_run {
        let segments = SegmentRepository::new(db)
            .list_segments_by_file(&file_id)
            .map_err(storage_failure)?;
        return Ok(json!({
            "would_export": true,
            "path": out,
            "exists": out.is_file(),
            "format": format,
            "segment_count": segments.len(),
        }));
    }
    if docx {
        use crate::db::archive_store::AssetStore;
        use crate::services::docx_delivery::{export_docx_preserved, DocxExportRequest};
        let store = AssetStore::for_database(db);
        let before = std::fs::read(&out).ok();
        let receipt = export_docx_preserved(
            db,
            &store,
            &DocxExportRequest { file_id, destination: &out, expected_revisions: &[] },
        )
        .map_err(|error| {
            let next = if error.code() == "legacy_project" {
                "A Word document imported before the preserved engine has no original package to rebuild: convert it as the error says, or pass `format: xliff` to export it as XLIFF."
            } else {
                "A translated line does not fit the document's structure: keep the source's tags, in the source's order (F9 puts each one back), with the text inside them; confirm it, and export again."
            };
            Failure::new(format!("{}: {error}", error.code()), next)
        })?;
        return Ok(json!({
            "path": out,
            "exported": out,
            "format": "docx",
            "segment_count": receipt.witnesses.len(),
            "changed_paragraph_count": receipt.changed_paragraph_count,
            "changed": before != std::fs::read(&out).ok(),
        }));
    }
    let before = std::fs::read(&out).ok();
    let exported = file_io::export_file(db, file_id, &out, format).map_err(file_failure)?;
    let after = std::fs::read(&out).ok();
    Ok(json!({
        "path": out,
        "exported": out,
        "format": format,
        "segment_count": exported.segment_count,
        "changed": before != after,
    }))
}

fn file_set_aside(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let file_id = args.uuid("file_id");
    let set_aside = file_io::list_set_aside(db, file_id).map_err(file_failure)?;
    Ok(json!({ "file_id": file_id, "count": set_aside.len(), "set_aside": to_value(&set_aside)? }))
}

fn file_restore_removed(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let ids = args.uuid_list("segment_ids");
    let outcome = file_io::restore_set_aside(
        db,
        args.uuid("file_id"),
        ids.as_deref(),
        &format!("{}:restore", args.actor.split(':').next().unwrap_or("local")),
        args.dry_run,
    )
    .map_err(file_failure)?;
    to_value(&outcome)
}

/// Refusals an import or a reimport can give, beyond what an export can.
fn import_failure(error: FileIoError) -> Failure {
    let next = match &error {
        FileIoError::Parser(_) | FileIoError::Segmentation(_) | FileIoError::Reconcile(ReconcileError::Parse(_)) => {
            "Check that `file_path` is a file HouseCat reads (XLIFF, PO, SRT, JSON, CSV, a \
             Word document, ...) and that it is complete, then import it again."
        }
        FileIoError::Reconcile(ReconcileError::SourceUnavailable(_)) => {
            "Put the file back at that path, or import its new location with file_import."
        }
        FileIoError::Reconcile(ReconcileError::DocxEpoch(_) | ReconcileError::DocxInconsistent(_)) => {
            "A Word document is not reimported. Deliver the one in the project with \
             file_export_preserved; a revised document is a new file."
        }
        FileIoError::Docx(DocxDeliveryError::AlreadyImported { .. }) => {
            "This Word document is already in the project: use the `file_id` given here. A \
             revised document must be imported from a different path."
        }
        FileIoError::Docx(_) => {
            "Check that `file_path` is a complete .docx document, then import it again."
        }
        FileIoError::FormatChanged { .. } => {
            "The project holds this path in another format. Import the file from a different \
             path, or keep working on the stored one (project_files lists it)."
        }
        FileIoError::NoPreview(_) => {
            "Call file_import again without `dry_run`; the import is one transaction and a \
             document that cannot be read is refused without writing anything."
        }
        _ => return file_failure(error),
    };
    let failure = Failure::new(format!("{error}."), next);
    match &error {
        FileIoError::Docx(DocxDeliveryError::AlreadyImported { file_id, .. }) => {
            failure.with("file_id", file_id)
        }
        _ => failure,
    }
}

/// Whether a reconciliation wrote any segment row: a unit added, removed or
/// re-sourced, or a preserved one that moved or took new metadata.
fn reconciliation_changed(receipt: &ReconcileReceipt) -> bool {
    receipt.rows_changed > 0
}

fn file_import(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let outcome = file_io::import_file_with(
        db,
        args.uuid("project_id"),
        &args.path("file_path"),
        OutsidePlacement::ReferenceInPlace,
        &format!("{}:reimport", args.surface()),
        Commit::for_dry_run(args.dry_run),
    )
    .map_err(import_failure)?;
    let mut result = object(file_io::import_outcome_json(&outcome).map_err(storage_failure)?);
    let changed = match &outcome {
        ImportOutcome::Reconciled(receipt) => reconciliation_changed(receipt),
        ImportOutcome::New(_) | ImportOutcome::PreservedDocx(_) => true,
    };
    if args.dry_run {
        if matches!(outcome, ImportOutcome::New(_)) {
            // The id in a preview names nothing: no file was stored.
            result.insert("file_id".into(), Value::Null);
        }
        result.insert("would_import".into(), json!(changed));
    }
    result.insert("changed".into(), json!(changed));
    Ok(Value::Object(result))
}

fn file_reimport(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let receipt = file_io::reimport_file_with(
        db,
        args.uuid("file_id"),
        &format!("{}:reimport", args.surface()),
        Commit::for_dry_run(args.dry_run),
    )
    .map_err(import_failure)?;
    let mut result = object(file_io::reimport_json(&receipt).map_err(storage_failure)?);
    let changed = reconciliation_changed(&receipt);
    if args.dry_run {
        result.insert("would_change".into(), json!(changed));
    }
    result.insert("changed".into(), json!(changed));
    Ok(Value::Object(result))
}

fn file_export_preserved(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    use crate::db::archive_store::AssetStore;
    use crate::services::docx_delivery::{export_docx_preserved, DocxExportRequest};

    let file_id = args.uuid("file_id");
    let out = args.path("output_path");
    let file = ProjectRepository::new(db)
        .get_file(&file_id)
        .map_err(storage_failure)?
        .ok_or_else(|| file_failure(FileIoError::FileNotFound))?;
    if file.format != FileFormat::Docx {
        return Err(Failure::new(
            format!("File {file_id} is {}, not a preserved DOCX document.", file.format.as_str()),
            "Use file_export for non-DOCX files, or pass a DOCX `file_id` from project_files.",
        ));
    }

    let store = AssetStore::for_database(db);
    if args.dry_run {
        // Verify preserved epoch exists without writing to `out`.
        let conn = db.get().map_err(storage_failure)?;
        let has_epoch: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM preserved_documents WHERE file_id = ?1)",
                [file_id.to_string()],
                |row| row.get(0),
            )
            .map_err(storage_failure)?;
        if !has_epoch {
            return Err(Failure::new(
                format!("legacy_project: DOCX file {file_id} has no preserved document epoch."),
                "Convert the legacy DOCX project explicitly, or use file_export with `format: xliff`.",
            ));
        }
        let segments = SegmentRepository::new(db)
            .list_segments_by_file(&file_id)
            .map_err(storage_failure)?;
        return Ok(json!({
            "would_export": true,
            "file_id": file_id,
            "path": out,
            "exists": out.is_file(),
            "segment_count": segments.len(),
            "changed": false,
        }));
    }

    let before = std::fs::read(&out).ok();
    let receipt = export_docx_preserved(
        db,
        &store,
        &DocxExportRequest {
            file_id,
            destination: &out,
            expected_revisions: &[],
        },
    )
    .map_err(|error| {
        let next = if error.code() == "legacy_project" {
            "A Word document imported before the preserved engine has no original package to rebuild: convert it as the error says, or pass `format: xliff` to file_export."
        } else {
            "A translated line does not fit the document's structure: keep the source's tags, in the source's order, then confirm and export again."
        };
        Failure::new(format!("{}: {error}", error.code()), next)
    })?;
    let mut result = object(to_value(&receipt)?);
    result.insert("path".into(), json!(out));
    result.insert("changed".into(), json!(before != std::fs::read(&out).ok()));
    Ok(Value::Object(result))
}

fn segmentation_preview(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let preview = segmentation::preview_for_project(
        db,
        args.uuid("project_id"),
        args.text("text").unwrap_or_default(),
    )
    .map_err(|error| {
        let next = match &error {
            SegmentationError::ProjectNotFound(_) => super::NEXT_PROJECT,
            _ => {
                "Check the project's segmentation rules (project_get shows them under \
                 `settings.segmentation`); a rule that is not a valid pattern is named in the \
                 error."
            }
        };
        Failure::new(format!("{error}."), next)
    })?;
    to_value(&preview)
}
