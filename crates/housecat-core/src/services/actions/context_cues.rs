//! Segment game/media context cue actions (journey H-34).

use serde_json::Value;

use super::{
    from_context, optional, read, to_value, write, Action, Args, Context, Db, Failure, ParamKind,
    NEXT_RETRY,
};
use crate::services::context_cues::{self, ContextCueError, ContextCuePatch};

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: read(
            "segment_context_cues",
            "Show game context cues for a line",
            "Read visual/screenshot, audio/voice-clip, scene reference, speaker pose, UI region, \
             and context notes metadata attached to a segment (including parser-imported cue \
             properties), resolving relative attachment paths safely inside the project root and \
             reporting whether each file exists on disk.",
            "H-34",
            &[from_context("segment_id", Context::Segment, "The segment to inspect")],
        )
        .for_programs(),
        run: segment_context_cues,
    },
    Action {
        spec: write(
            "segment_context_cue_set",
            "Attach game context cues to a line",
            "Attach or update per-segment game context cues (`screenshot`, `audio`, `scene_ref`, \
             `speaker_pose`, `ui_region`, `notes`). Attachment paths must be relative to the \
             project folder without `..` traversal; pass an empty string to clear a cue. \
             Idempotent (`changed: false` when unchanged) and supports `dry_run`.",
            "H-34",
            &[
                from_context("segment_id", Context::Segment, "The segment to annotate"),
                optional("screenshot", ParamKind::AnyText, "Relative path inside project folder to a screenshot/image (empty string clears)"),
                optional("audio", ParamKind::AnyText, "Relative path inside project folder to a voice clip/audio file (empty string clears)"),
                optional("scene_ref", ParamKind::AnyText, "In-game scene or room identifier (empty string clears)"),
                optional("speaker_pose", ParamKind::AnyText, "Character expression or portrait pose (empty string clears)"),
                optional("ui_region", ParamKind::AnyText, "HUD/UI region or screen name (empty string clears)"),
                optional("notes", ParamKind::AnyText, "Context notes explaining where the line appears (empty string clears)"),
            ],
        )
        .for_programs(),
        run: segment_context_cue_set,
    },
];

fn cue_failure(error: ContextCueError) -> Failure {
    let next = match &error {
        ContextCueError::SegmentNotFound(_) => {
            "List segments with segment_list and pass a valid `segment_id`."
        }
        ContextCueError::PathEscape(_) => {
            "Pass `screenshot` and `audio` as paths relative to the project folder without `..` or drive prefixes."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(error.to_string(), next)
}

fn segment_context_cues(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let cues = context_cues::get_segment_context_cues(db, args.uuid("segment_id"))
        .map_err(cue_failure)?;
    to_value(&cues)
}

fn segment_context_cue_set(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let patch = ContextCuePatch {
        screenshot: args.text("screenshot").map(str::to_string),
        audio: args.text("audio").map(str::to_string),
        scene_ref: args.text("scene_ref").map(str::to_string),
        speaker_pose: args.text("speaker_pose").map(str::to_string),
        ui_region: args.text("ui_region").map(str::to_string),
        notes: args.text("notes").map(str::to_string),
    };
    let report =
        context_cues::set_segment_context_cues(db, args.uuid("segment_id"), &patch, args.dry_run)
            .map_err(cue_failure)?;
    to_value(&report)
}
