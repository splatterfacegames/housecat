//! Local review workflow & structured LQA/MQM scoring actions (journey H-28).

use serde_json::{json, Value};

use super::{
    from_context, optional, read, required, to_value, write, Action, Args, Context, Db, Failure,
    ParamKind, NEXT_PROJECT, NEXT_RETRY, PROJECT,
};
use crate::services::lqa::{self, LqaCategory, LqaError, LqaSeverity};

fn review_status_schema() -> Value {
    json!({ "type": "string", "enum": ["reviewed", "approved", "rejected", "translated"] })
}

fn lqa_category_schema() -> Value {
    json!({ "type": "string", "enum": ["accuracy", "fluency", "terminology", "style", "locale", "voice", "other"] })
}

fn lqa_severity_schema() -> Value {
    json!({ "type": "string", "enum": ["minor", "major", "critical"] })
}

fn report_format_schema() -> Value {
    json!({ "type": "string", "enum": ["json", "csv"] })
}

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: write(
            "segment_review_set",
            "Set review status on a segment",
            "Update a segment's review state (`reviewed`, `approved`, `rejected`, or `translated` \
             to send back) and optionally attach a review comment note. Idempotent (`changed: \
             false` when already in that state with no new comment). Supports `dry_run`.",
            "H-28",
            &[
                from_context("segment_id", Context::Segment, "The segment being reviewed"),
                required("status", ParamKind::Text, "Review state: reviewed, approved, rejected, or translated")
                    .schema(review_status_schema),
                optional("comment", ParamKind::Text, "Optional review comment to attach as a segment note"),
                optional("author", ParamKind::Text, "Reviewer name recorded on the note (defaults to actor)"),
            ],
        ),
        run: segment_review_set,
    },
    Action {
        spec: write(
            "lqa_issue_add",
            "Record an LQA/MQM issue on a segment",
            "Record a structured MQM/LQA issue on a segment with category (`accuracy`, `fluency`, \
             `terminology`, `style`, `locale`, `voice`, `other`), severity (`minor` = 1 pt, \
             `major` = 5 pts, `critical` = 25 pts), and reviewer comment. Idempotent on identical \
             open issues. Supports `dry_run`.",
            "H-28",
            &[
                from_context("segment_id", Context::Segment, "The segment with the LQA issue"),
                required("category", ParamKind::Text, "MQM category: accuracy, fluency, terminology, style, locale, voice, or other")
                    .schema(lqa_category_schema),
                required("severity", ParamKind::Text, "Severity: minor (1 pt), major (5 pts), or critical (25 pts)")
                    .schema(lqa_severity_schema),
                required("comment", ParamKind::Text, "Reviewer explanation of the issue"),
                optional("author", ParamKind::Text, "Reviewer name recorded on the issue"),
            ],
        ),
        run: lqa_issue_add,
    },
    Action {
        spec: write(
            "lqa_issue_resolve",
            "Resolve or reopen an LQA issue",
            "Mark a recorded LQA/MQM issue on a segment as resolved (default true) or reopen it \
             (`resolved: false`). Idempotent (`changed: false` when already in the requested state). \
             Supports `dry_run`.",
            "H-28",
            &[
                from_context("segment_id", Context::Segment, "The segment owning the issue"),
                required("issue_id", ParamKind::Uuid, "The LQA issue UUID (from lqa_issue_add or lqa_report)"),
                optional("resolved", ParamKind::Boolean, "Set true to resolve, false to reopen (default true)"),
            ],
        ),
        run: lqa_issue_resolve,
    },
    Action {
        spec: read(
            "lqa_report",
            "Compute LQA/MQM score report",
            "Compute a deterministic MQM/LQA quality score and issue breakdown for a project or \
             single file, including open/resolved issue counts, weighted penalty points, pass/fail \
             against `pass_threshold` (default 95), and category/severity/review-status tallies.",
            "H-28",
            &[
                from_context("project_id", Context::Project, PROJECT),
                optional("file_id", ParamKind::Uuid, "Limit the LQA report to one file in the project"),
                optional("pass_threshold", ParamKind::Integer, "Minimum passing MQM score from 0 to 100 (default 95)"),
            ],
        )
        .for_programs(),
        run: lqa_report,
    },
    Action {
        spec: write(
            "lqa_report_export",
            "Export LQA/MQM report file",
            "Export the project or file LQA/MQM report as `json` or `csv` to `output_path`. \
             Refuses `.byron` destinations and symlinks. Safe to repeat (`changed: false` when \
             identical). Supports `dry_run`.",
            "H-28",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("output_path", ParamKind::Path, "Destination path for the JSON or CSV report (outside any `.byron` folder)"),
                optional("file_id", ParamKind::Uuid, "Limit the exported report to one file"),
                optional("format", ParamKind::Text, "Output format: json or csv (default json)")
                    .schema(report_format_schema),
                optional("pass_threshold", ParamKind::Integer, "Minimum passing MQM score from 0 to 100 (default 95)"),
            ],
        ),
        run: lqa_report_export,
    },
];

fn lqa_failure(error: LqaError) -> Failure {
    let next = match &error {
        LqaError::ProjectNotFound(_) => NEXT_PROJECT,
        LqaError::FileNotFound(_) => "List project files with project_files and pass a valid `file_id`.",
        LqaError::SegmentNotFound(_) => "List segments with segment_list and pass a valid `segment_id`.",
        LqaError::IssueNotFound(_, _) => "List open issues with lqa_report and pass a valid `issue_id`.",
        LqaError::InvalidEnum { .. } => "Pass one of the documented enum values and call the action again.",
        LqaError::ByronGuard(_) | LqaError::SymlinkDestination(_) => {
            "Choose a real output path outside every `.byron` folder and imported kit folder."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(error.to_string(), next)
}

fn segment_review_set(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let segment_id = args.uuid("segment_id");
    let status = lqa::parse_review_status(args.text("status").unwrap_or_default())
        .map_err(lqa_failure)?;
    let comment = args.text("comment");
    let author = args.text("author").or(Some(args.actor));
    let report =
        lqa::set_segment_review(db, segment_id, status, comment, author, args.dry_run)
            .map_err(lqa_failure)?;
    to_value(&report)
}

fn lqa_issue_add(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let segment_id = args.uuid("segment_id");
    let category = LqaCategory::parse(args.text("category").unwrap_or_default())
        .map_err(lqa_failure)?;
    let severity = LqaSeverity::parse(args.text("severity").unwrap_or_default())
        .map_err(lqa_failure)?;
    let comment = args.text("comment").unwrap_or_default();
    let author = args.text("author").or(Some(args.actor));
    let report = lqa::add_lqa_issue(
        db,
        segment_id,
        category,
        severity,
        comment,
        author,
        args.dry_run,
    )
    .map_err(lqa_failure)?;
    to_value(&report)
}

fn lqa_issue_resolve(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let segment_id = args.uuid("segment_id");
    let issue_id = args.uuid("issue_id");
    let resolved = args.boolean("resolved").unwrap_or(true);
    let report = lqa::resolve_lqa_issue(db, segment_id, issue_id, resolved, args.dry_run)
        .map_err(lqa_failure)?;
    to_value(&report)
}

fn lqa_report(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let file_id = args.opt_uuid("file_id");
    let pass_threshold = args.integer_in("pass_threshold", 0, 100)?.map(|v| v as f64);
    let report = lqa::compute_lqa_report(db, project_id, file_id, pass_threshold)
        .map_err(lqa_failure)?;
    to_value(&report)
}

fn lqa_report_export(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let file_id = args.opt_uuid("file_id");
    let output_path = args.path("output_path");
    let format = args.text("format").unwrap_or("json");
    let pass_threshold = args.integer_in("pass_threshold", 0, 100)?.map(|v| v as f64);
    let report = lqa::export_lqa_report(
        db,
        project_id,
        file_id,
        &output_path,
        format,
        pass_threshold,
        args.dry_run,
    )
    .map_err(lqa_failure)?;
    to_value(&report)
}
