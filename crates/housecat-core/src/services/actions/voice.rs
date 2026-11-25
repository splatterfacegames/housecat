//! The voice model: narrative characters, their phases, who speaks each
//! line, and where a character's phase changes.
//!
//! These read and write the **narrative characters** (`characters`,
//! `character_phases`, `character_aliases`, `character_phase_boundaries`). They
//! are not the character cards of the Characters view (`card_*`), which are a
//! separate store.
//!
//! The descriptions are read by a model that then acts on them, so they state
//! the rules of the voice model, not just the arguments. HouseCat never
//! infers a speaker or a phase boundary from text: those are judgements a
//! caller records explicitly, justifies, and can reverse.
//!
//! The services behind the writes are several statements with no transaction
//! of their own, so a dry run runs them on a rollback view of the database
//! ([`super::previewing`]): the real code, with nothing kept.

use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{
    from_context, optional, optional_from_context, previewing, read, require_project, required,
    storage_failure, to_value, write, Action, Args, Context, Db, Failure, ParamKind, NEXT_PROJECT,
    NEXT_RETRY, PROJECT,
};
use crate::db::{Database, SegmentRepository, VoiceRepository};
use crate::models::{AttributionSource, DecidedBy, VoiceScope};
use crate::services::character::{self, CardImport, CharacterServiceError};
use crate::services::voice::{self, MarkPhaseBoundary, VoiceError};

const CHARACTER: &str = "Character UUID (from voice_list_characters)";

/// The wording here is a correctness concern, not polish: a model reads it and
/// acts. It states the one rule that cannot be recovered from the schema —
/// HouseCat never infers a boundary — and asks for the justification and the
/// report-back that make an agent-marked boundary reviewable.
const MARK_PHASE_BOUNDARY: &str = "Explicitly record that a character enters a \
     narrative phase beginning at a given segment. HouseCat never infers phase boundaries \
     from text — this is a narrative judgment you must make deliberately and justify in \
     `note`. Returns the exact segment range restamped, which you should report to the user. \
     Reversible with `voice_clear_phase_boundary`. Marking the same point with the same \
     phase again changes nothing. With `dry_run` the range is computed and nothing is \
     recorded.";

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: read(
            "voice_list_characters",
            "List narrative characters",
            "List characters in the voice library. Defaults to the characters linked to \
             the project; pass `all: true` for every character in the library. Characters \
             are library-global, so the same character can appear across projects. These \
             are the narrative characters the voice model matches by, not the character \
             cards of the Characters view (card_list). Returns a JSON array.",
            "H-22",
            &[
                optional_from_context("project_id", Context::Project, PROJECT),
                optional("all", ParamKind::Boolean, "List the whole library instead of one project's characters"),
            ],
        ),
        run: list_characters,
    },
    Action {
        spec: write(
            "voice_create_character",
            "Create a narrative character",
            "Create a character. `key` is a portable slug (e.g. `tokimeki-4/miyako`) that \
             translation units carry forever, so choose it deliberately and reuse it across \
             projects in the same series; it must be unique. Use `is_placeholder` for \
             stand-ins such as `???` or `Crowd` that will be rebound once the reveal lands. \
             A character has no narrative phases until you import a card or a phase is \
             created for it. Returns `character` and `linked_to_project`. Creating a \
             character whose `key` and `name` already exist returns that character (and \
             links it, if it was not linked); a `key` that belongs to a character with \
             another name is refused.",
            "H-22",
            &[
                required("key", ParamKind::Text, "Portable unique slug, e.g. tokimeki-4/miyako"),
                required("name", ParamKind::Text, "Display name"),
                optional("series", ParamKind::Text, "Work the character belongs to"),
                optional("description", ParamKind::Text, "Free-text description"),
                optional("notes", ParamKind::Text, "Translator notes"),
                optional("is_placeholder", ParamKind::Boolean, "True for stand-ins such as ???, Voice, Crowd"),
                optional_from_context("project_id", Context::Project, PROJECT),
                optional("link_project", ParamKind::Boolean, "Link the character into the project (default true)"),
            ],
        ),
        run: create_character,
    },
    Action {
        spec: read(
            "voice_list_phases",
            "List a character's phases",
            "List a character's narrative phases in narrative order. A phase is a distinct \
             voice of one character (\"Miyako, act 1\" vs \"Miyako, act 3\"); phases are \
             deliberately not interchangeable for exact matching. Returns a JSON array.",
            "H-22",
            &[required("character_id", ParamKind::Uuid, CHARACTER)],
        ),
        run: list_phases,
    },
    Action {
        spec: write(
            "voice_import_card",
            "Import a card as a narrative phase",
            "Import a SillyTavern character card as a narrative phase, from a file `path` \
             or from raw `json`. The card is stored byte for byte and never rewritten; a \
             distilled voice spec is derived from it. Importing a second card for an \
             existing character adds another phase rather than forking the character, so \
             pass `character_id` or `character_key` when the character already exists; \
             without either, a card whose name is already a character's is refused (a \
             name alone does not identify a character). \
             Returns `character`, `phase` and `created_character`. Importing exactly the \
             same card text for the same character again returns the phase it already \
             made, with `changed: false`. (This makes a narrative phase for the voice \
             model; card_import is what adds a card to the Characters view.)",
            "H-22",
            &[
                optional("path", ParamKind::Path, "Path to a card JSON (or PNG-adjacent JSON) file"),
                optional("json", ParamKind::JsonText, "Raw card JSON, as an alternative to `path`"),
                optional("character_id", ParamKind::Uuid, "Attach to this existing character (UUID)"),
                optional("character_key", ParamKind::Text, "Portable key of the character to reuse or create"),
                optional("character_name", ParamKind::Text, "Display name (defaults to the card's own name)"),
                optional("phase_key", ParamKind::Text, "Portable key of the new phase (default \"default\")"),
                optional("phase_name", ParamKind::Text, "Display name of the new phase"),
                optional("phase_index", ParamKind::Integer, "Narrative order, 0-based"),
                // Deliberately not `from_context`: no open project may stand
                // in for this one.
                optional(
                    "project_id",
                    ParamKind::Uuid,
                    "Link the character into this project AND make the imported phase \
                     that project's default phase for it. Deliberately not taken from \
                     the session project: it repoints the voice used wherever no \
                     boundary applies, so say so explicitly",
                ),
                optional("set_as_default_phase", ParamKind::Boolean, "Make this the phase used where no boundary applies"),
            ],
        ),
        run: import_card,
    },
    Action {
        spec: write(
            "voice_mark_phase_boundary",
            "Mark where a character's phase changes",
            MARK_PHASE_BOUNDARY,
            "H-22",
            // `decided_by` is deliberately not a parameter: who decided is
            // what the front end is, never what a caller says.
            &[
                from_context("project_id", Context::Project, PROJECT),
                required("character_id", ParamKind::Uuid, "Character UUID whose phase changes"),
                required("phase_id", ParamKind::Uuid, "Phase UUID that takes effect. Explicit, always"),
                required("file_id", ParamKind::Uuid, "Project file UUID the boundary applies within"),
                required(
                    "from_segment_id",
                    ParamKind::Uuid,
                    "Segment UUID the transition starts at. The boundary is anchored to \
                     this segment and follows it if the file is re-imported",
                ),
                optional(
                    "note",
                    ParamKind::Text,
                    "Why you judged the phase to change here. Optional to the schema, \
                     expected of you: this is the audit trail a human reviews",
                ),
            ],
        ),
        run: mark_phase_boundary,
    },
    Action {
        spec: read(
            "voice_list_boundaries",
            "List phase boundaries",
            "List recorded phase boundaries with the health of each anchor. A boundary \
             whose anchor segment no longer exists is reported as `needs_reanchor` and is \
             excluded from materialization until a human re-marks it — it is never silently \
             applied at a stale position. `decided_by` says whether a human or an agent \
             recorded it. Give `file_id` for one file, or `project_id` for the project. \
             Returns a JSON array.",
            "H-22",
            &[
                optional_from_context("project_id", Context::Project, PROJECT),
                optional("file_id", ParamKind::Uuid, "Narrow to one project file (UUID)"),
            ],
        ),
        run: list_boundaries,
    },
    Action {
        spec: write(
            "voice_clear_phase_boundary",
            "Remove a phase boundary",
            "Remove a phase boundary and re-project the file it was in. Segments do not \
             keep a phase they only had because of the removed boundary: they fall back to \
             the previous boundary, then to the character's default phase, then to none. \
             This is the reverse of `voice_mark_phase_boundary`. Returns `boundary_id`, \
             `existed` and `segments_restamped`; a boundary that is not there gives \
             `changed: false`.",
            "H-22",
            &[required("boundary_id", ParamKind::Uuid, "Boundary UUID (from voice_list_boundaries)")],
        ),
        run: clear_phase_boundary,
    },
    Action {
        spec: read(
            "voice_unattributed_speakers",
            "List speaker tags nobody resolves",
            "List speaker tags found in imported files that no alias resolves to a \
             character, with occurrence counts — the attribution work queue. HouseCat never \
             invents a character from a tag; resolve them with `voice_add_alias` (for a \
             recurring tag) or `voice_set_speaker` (for one segment). Give `file_id` for \
             one file, or `project_id` for the project. Returns `total_tags`, \
             `total_segments` and `tags`.",
            "H-22",
            &[
                optional_from_context("project_id", Context::Project, PROJECT),
                optional("file_id", ParamKind::Uuid, "Narrow to one project file (UUID)"),
            ],
        ),
        run: unattributed_speakers,
    },
    Action {
        spec: write(
            "voice_set_speaker",
            "Say who speaks a segment",
            "Attribute one segment to a character, or clear its attribution by omitting \
             `character_id`. Recorded with source `manual`, which outranks alias resolution \
             and is not overwritten by later passes. The segment's file is re-projected \
             afterwards so the segment picks up whichever phase governs its position. \
             Returns `speaker_id`, `cleared`, `phases_restamped` and \
             `boundaries_needing_reanchor`; setting the speaker it already has by hand \
             gives `changed: false`.",
            "H-22",
            &[
                required("segment_id", ParamKind::Uuid, "Segment UUID"),
                optional("character_id", ParamKind::Uuid, "Character UUID; omit to clear the attribution"),
            ],
        ),
        run: set_speaker,
    },
    Action {
        spec: write(
            "voice_add_alias",
            "Map a speaker tag to a character",
            "Map a raw speaker tag to a character, then re-run alias resolution over the \
             project. One tag resolves to at most one character. Aliases are project-scoped \
             by default; pass `global: true` to make the tag resolve in every project. \
             Matching is exact on the normalized tag — no fuzzy matching, no guessing. \
             Returns `alias`, `scope` and `resolved`. A tag already mapped to this \
             character in this scope is returned as it is; a tag mapped to another \
             character is refused.",
            "H-22",
            &[
                required("character_id", ParamKind::Uuid, "Character UUID the tag resolves to"),
                required("alias", ParamKind::Text, "The raw speaker tag, exactly as it appears in the file"),
                optional_from_context("project_id", Context::Project, PROJECT),
                optional("global", ParamKind::Boolean, "Make the alias apply in every project"),
                optional("resolve", ParamKind::Boolean, "Re-run resolution over the project afterwards (default true)"),
            ],
        ),
        run: add_alias,
    },
    Action {
        spec: read(
            "voice_few_shot",
            "Find examples in a character's voice",
            "Retrieve past translations in one character's voice, to use as few-shot \
             examples when translating. Give a `segment_id` to use that segment's own voice \
             scope and source text, or state `character_key` (and optionally `phase_key`) \
             with `text`. Only translation units stored in that exact voice are returned; \
             it never falls back to voice-neutral examples, because a neutral example \
             teaches neutral voice. Fewer results than requested — including none — is a \
             correct answer, not an error. Returns `scope`, `count` and `examples`.",
            "H-22",
            &[
                from_context("project_id", Context::Project, PROJECT),
                optional("segment_id", ParamKind::Uuid, "Segment UUID to take the voice scope and text from"),
                optional("character_key", ParamKind::Text, "Character key, when no segment_id is given"),
                optional("phase_key", ParamKind::Text, "Phase key, narrowing to one phase of that character"),
                optional("text", ParamKind::Text, "Source text to rank examples against"),
                optional("n", ParamKind::Integer, "Maximum examples (capped by the project's few_shot_count)"),
            ],
        ),
        run: few_shot,
    },
];

const NEXT_CHARACTER: &str = "List characters with voice_list_characters (`all: true` for the \
                              whole library) and pass one of those ids as `character_id`, or \
                              create one with voice_create_character.";
const NEXT_SEGMENT: &str = "List the project's segments with segment_list and pass one of those ids.";

fn character_failure(error: CharacterServiceError) -> Failure {
    let next = match &error {
        CharacterServiceError::CharacterNotFound(_) => NEXT_CHARACTER,
        CharacterServiceError::PhaseNotFound(_) => {
            "List the character's phases with voice_list_phases and pass one of those ids."
        }
        CharacterServiceError::InvalidJson(_) => {
            "Pass a SillyTavern character card (V1, V2 or V3) as JSON in `json`, or the path of \
             a .json card file in `path`."
        }
        CharacterServiceError::CardHasNoName => {
            "The card has no name: pass `character_name`, or `character_id` / `character_key` \
             of the character it belongs to."
        }
        CharacterServiceError::Io { .. } => {
            "Check that `path` is a card file that exists and can be read."
        }
        CharacterServiceError::Database(_) => NEXT_RETRY,
    };
    Failure::new(format!("{error}."), next)
}

fn voice_failure(error: VoiceError) -> Failure {
    let next = match &error {
        VoiceError::AnchorSegmentNotFound(_) => NEXT_SEGMENT,
        VoiceError::AnchorOutsideFile { .. } => {
            "Pass as `from_segment_id` a segment of the file named by `file_id`, in this project \
             (segment_get shows a segment's `file_id`)."
        }
        VoiceError::CharacterNotFound(_) => NEXT_CHARACTER,
        VoiceError::PhaseNotFound(_) | VoiceError::PhaseCharacterMismatch { .. } => {
            "List the character's phases with voice_list_phases and pass one of those ids as \
             `phase_id`; a phase belongs to exactly one character."
        }
        VoiceError::BoundaryNotFound(_) => {
            "List boundaries with voice_list_boundaries and pass one of those ids."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(format!("{error}."), next)
}

fn require_character(db: &Database, id: Uuid) -> Result<crate::models::Character, Failure> {
    character::get_character(db, &id)
        .map_err(character_failure)?
        .ok_or_else(|| character_failure(CharacterServiceError::CharacterNotFound(id)))
}

/// What a write left, as JSON, so a before and an after can be compared.
fn snapshot<T: Serialize>(value: &T) -> Result<Value, Failure> {
    to_value(value)
}

// ---- reads ---------------------------------------------------------------

fn list_characters(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let characters = match (args.boolean("all").unwrap_or(false), args.opt_uuid("project_id")) {
        (false, Some(project_id)) => {
            require_project(db, project_id)?;
            character::list_characters_for_project(db, &project_id)
        }
        _ => character::list_characters(db),
    }
    .map_err(character_failure)?;
    to_value(&characters)
}

fn list_phases(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let character_id = args.uuid("character_id");
    require_character(db, character_id)?;
    to_value(&character::list_phases(db, &character_id).map_err(character_failure)?)
}

/// `file_id`, or failing that the project: what two of the reads take.
enum Scope {
    File(Uuid),
    Project(Uuid),
}

fn scope(db: &Db, args: &Args<'_>) -> Result<Scope, Failure> {
    if let Some(file_id) = args.opt_uuid("file_id") {
        let known = crate::db::ProjectRepository::new(db).get_file(&file_id).map_err(storage_failure)?;
        if known.is_none() {
            return Err(Failure::new(
                format!("There is no file {file_id}."),
                "List the project's files with project_files and pass one of those ids as `file_id`.",
            ));
        }
        return Ok(Scope::File(file_id));
    }
    match args.opt_uuid("project_id") {
        Some(project_id) => {
            require_project(db, project_id)?;
            Ok(Scope::Project(project_id))
        }
        None => Err(Failure::new(
            "Neither a file nor a project was named.",
            "Pass `file_id` for one file (project_files lists them) or `project_id` for the whole project.",
        )),
    }
}

fn list_boundaries(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let boundaries = match scope(db, args)? {
        Scope::File(file_id) => voice::list_phase_boundaries_for_file(db, &file_id),
        Scope::Project(project_id) => voice::list_phase_boundaries(db, &project_id),
    }
    .map_err(voice_failure)?;
    to_value(&boundaries)
}

fn unattributed_speakers(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let repo = VoiceRepository::new(db);
    let queue = match scope(db, args)? {
        Scope::File(file_id) => repo.list_unattributed_speakers_in_file(&file_id),
        Scope::Project(project_id) => repo.list_unattributed_speakers(&project_id),
    }
    .map_err(storage_failure)?;
    Ok(json!({
        "total_tags": queue.len(),
        "total_segments": queue.iter().map(|tag| tag.count as u64).sum::<u64>(),
        "tags": to_value(&queue)?,
    }))
}

fn few_shot(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project = require_project(db, args.uuid("project_id"))?;
    let n = args.integer_in("n", 0, 1000)?.map(|value| value as usize);
    let (scope, text) = match args.opt_uuid("segment_id") {
        Some(segment_id) => {
            let segment = SegmentRepository::new(db)
                .get_segment(&segment_id)
                .map_err(storage_failure)?
                .ok_or_else(|| Failure::new(format!("There is no segment {segment_id}."), NEXT_SEGMENT))?;
            let scope = voice::scope_for_segment(db, &segment).map_err(voice_failure)?;
            let text = args.text("text").map_or_else(|| segment.source.clone(), str::to_string);
            (scope, text)
        }
        None => {
            let need = |name: &str| {
                args.text(name).map(str::to_string).ok_or_else(|| {
                    Failure::new(
                        format!("`voice_few_shot` needs `{name}` when no `segment_id` is given."),
                        "Pass `segment_id` (its voice and source text are used), or `character_key` \
                         with `text` (voice_list_characters shows each character's `key`).",
                    )
                })
            };
            let scope = VoiceScope {
                character_key: Some(need("character_key")?),
                phase_key: args.text("phase_key").map(str::to_string),
            };
            (scope, need("text")?)
        }
    };
    let examples =
        voice::few_shot_examples(db, &project, &scope, &text, n).map_err(voice_failure)?;
    Ok(json!({ "scope": to_value(&scope)?, "count": examples.len(), "examples": to_value(&examples)? }))
}

// ---- writes --------------------------------------------------------------

fn create_character(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let key = args.text("key").unwrap_or_default();
    let name = args.text("name").unwrap_or_default();
    let text = |field: &str| args.text(field).map(str::to_string);
    let (series, description, notes) = (text("series"), text("description"), text("notes"));
    let is_placeholder = args.boolean("is_placeholder");
    let project_id = match (args.boolean("link_project").unwrap_or(true), args.opt_uuid("project_id")) {
        (true, Some(id)) => {
            require_project(db, id)?;
            Some(id)
        }
        _ => None,
    };

    previewing(db, args.dry_run, |db| {
        let existing = character::get_character_by_key(db, key).map_err(character_failure)?;
        let (mut created, mut changed) = match existing {
            Some(existing) if existing.name == name => (existing, false),
            Some(existing) => {
                return Err(Failure::new(
                    format!("The key `{key}` already belongs to the character `{}`.", existing.name),
                    "A key names one character for ever. Use that character (its id is given \
                     here), or choose another `key` for a different one.",
                )
                .with("character_id", existing.id))
            }
            None => (character::create_character(db, key, name).map_err(character_failure)?, true),
        };
        // Only what was given is set; on an existing character that is a
        // change only if it differs.
        if series.is_some() || description.is_some() || notes.is_some() || is_placeholder.is_some() {
            let before = snapshot(&created)?;
            if series.is_some() {
                created.series = series.clone();
            }
            if description.is_some() {
                created.description = description.clone();
            }
            if notes.is_some() {
                created.notes = notes.clone();
            }
            if let Some(flag) = is_placeholder {
                created.is_placeholder = flag;
            }
            if snapshot(&created)? != before {
                character::update_character(db, &created).map_err(character_failure)?;
                changed = true;
            }
        }
        // Characters are library-global; the link is what makes one show up
        // in a project's character list.
        let linked = match project_id {
            Some(project_id) => {
                let already = character::list_characters_for_project(db, &project_id)
                    .map_err(character_failure)?
                    .iter()
                    .any(|linked| linked.id == created.id);
                if !already {
                    character::link_to_project(db, &project_id, &created.id, None)
                        .map_err(character_failure)?;
                    changed = true;
                }
                Some(project_id.to_string())
            }
            None => None,
        };
        Ok(json!({
            "character": to_value(&created)?,
            "linked_to_project": linked,
            "changed": changed,
        }))
    })
}

fn import_card(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let text = |field: &str| args.text(field).map(str::to_string);
    let opts = CardImport {
        character_id: args.opt_uuid("character_id"),
        character_key: text("character_key"),
        character_name: text("character_name"),
        phase_key: text("phase_key"),
        phase_name: text("phase_name"),
        phase_index: args
            .integer_in("phase_index", 0, i64::from(i32::MAX))?
            .map(|value| value as i32),
        // Explicit only: linking here also repoints the project's default
        // phase for this character, which changes the voice every unbounded
        // segment of that character is matched in.
        project_id: args.opt_uuid("project_id"),
        set_as_default_phase: args.boolean("set_as_default_phase").unwrap_or(false),
    };
    let raw = match (args.text("path"), args.text("json")) {
        (Some(_), _) => {
            let path = args.path("path");
            std::fs::read_to_string(&path).map_err(|source| {
                character_failure(CharacterServiceError::Io { action: "reading", path, source })
            })?
        }
        (None, Some(json)) => json.to_string(),
        (None, None) => {
            return Err(Failure::new(
                "No card was given.",
                "Pass the card as JSON in `json`, or the path of a .json card file in `path`.",
            ))
        }
    };
    if let Some(project_id) = opts.project_id {
        require_project(db, project_id)?;
    }

    previewing(db, args.dry_run, |db| {
        let (imported, changed) = match character::find_imported_card(db, &raw, &opts)
            .map_err(character_failure)?
        {
            // The same card text on the same character: the phase it made.
            Some(existing) => (existing, false),
            None => {
                // A name alone never identifies a character: attaching a phase
                // to whichever character happens to share the card's name would
                // change that character's voice on a guess.
                if let Some(existing) = character::character_matched_by_name_only(db, &raw, &opts)
                    .map_err(character_failure)?
                {
                    return Err(Failure::new(
                        format!(
                            "A character named `{}` already exists (key `{}`), and a name alone does not say \
                             the card is theirs.",
                            existing.name, existing.key
                        ),
                        "Pass `character_id` (or `character_key`) of that character to add the card as \
                         another of its phases, or a new `character_key` to make a different character.",
                    )
                    .with("character_id", existing.id));
                }
                (
                    character::import_sillytavern_card(db, &raw, &opts).map_err(character_failure)?,
                    true,
                )
            }
        };
        Ok(json!({
            "character": to_value(&imported.character)?,
            "phase": to_value(&imported.phase)?,
            "created_character": imported.created_character,
            "changed": changed,
        }))
    })
}

fn mark_phase_boundary(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    // Who decided is what the front end is, never what the caller says: a
    // person at the desktop window is a human; everything else that can call
    // this (a model over MCP, a script on the command line) is recorded as an
    // agent, so an agent's guess can never be laundered into a human decision.
    let decided_by = if args.surface() == "desktop" { DecidedBy::Human } else { DecidedBy::Agent };
    let request = MarkPhaseBoundary {
        project_id: args.uuid("project_id"),
        character_id: args.uuid("character_id"),
        phase_id: args.uuid("phase_id"),
        file_id: args.uuid("file_id"),
        from_segment_id: args.uuid("from_segment_id"),
        note: args.text("note").map(str::to_string),
        decided_by,
    };
    previewing(db, args.dry_run, |db| {
        let boundaries = |db: &Database| {
            snapshot(&VoiceRepository::new(db).list_boundaries_for_file(&request.file_id).map_err(storage_failure)?)
        };
        let before = boundaries(db)?;
        let result = voice::mark_phase_boundary(db, &request).map_err(voice_failure)?;
        let changed = result.segments_changed_in_file > 0 || boundaries(db)? != before;
        let mut value = super::object(to_value(&result)?);
        // Restated in the payload so the caller reports the truth: who this
        // boundary is attributed to, and that it is undoable.
        value.insert("decided_by".into(), json!(if decided_by == DecidedBy::Human { "human" } else { "agent" }));
        value.insert(
            "reverse_with".into(),
            json!({ "tool": "voice_clear_phase_boundary", "boundary_id": result.boundary_id.to_string() }),
        );
        value.insert("changed".into(), json!(changed));
        Ok(Value::Object(value))
    })
}

fn clear_phase_boundary(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let boundary_id = args.uuid("boundary_id");
    previewing(db, args.dry_run, |db| {
        let result = voice::clear_phase_boundary(db, &boundary_id).map_err(voice_failure)?;
        let mut value = super::object(to_value(&result)?);
        value.insert("changed".into(), json!(result.existed));
        Ok(Value::Object(value))
    })
}

fn set_speaker(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let segment_id = args.uuid("segment_id");
    let character_id = args.opt_uuid("character_id");
    previewing(db, args.dry_run, |db| {
        let repo = SegmentRepository::new(db);
        let segment = repo
            .get_segment(&segment_id)
            .map_err(storage_failure)?
            .ok_or_else(|| Failure::new(format!("There is no segment {segment_id}."), NEXT_SEGMENT))?;
        if let Some(character_id) = character_id {
            require_character(db, character_id)?;
        }
        let already = segment.speaker_id == character_id
            && (character_id.is_none() || segment.speaker_source == Some(AttributionSource::Manual));
        repo.set_speaker(&segment_id, character_id.as_ref(), Some(AttributionSource::Manual))
            .map_err(storage_failure)?;
        // Attribution is what makes a phase applicable, so the file's phases
        // are re-projected; the materializer is idempotent and leaves
        // manually set phases alone.
        let pass = voice::rematerialize_file(db, &segment.project_id, &segment.file_id)
            .map_err(voice_failure)?;
        Ok(json!({
            "segment_id": segment_id.to_string(),
            "speaker_id": character_id.map(|id| id.to_string()),
            "speaker_source": "manual",
            "cleared": character_id.is_none(),
            "phases_restamped": pass.segments_restamped,
            "boundaries_needing_reanchor": pass
                .boundaries_needing_reanchor
                .iter()
                .map(Uuid::to_string)
                .collect::<Vec<_>>(),
            "changed": !already || pass.segments_restamped > 0,
        }))
    })
}

fn add_alias(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let character_id = args.uuid("character_id");
    let alias = args.text("alias").unwrap_or_default();
    let global = args.boolean("global").unwrap_or(false);
    let project_id = args.opt_uuid("project_id");
    if let Some(project_id) = project_id {
        require_project(db, project_id)?;
    }
    let scope = if global {
        None
    } else {
        Some(project_id.ok_or_else(|| {
            Failure::new(
                "A project-scoped alias needs a project.",
                format!("Pass `project_id`, or pass `global: true` to make the tag resolve in every project. {NEXT_PROJECT}"),
            )
        })?)
    };
    let resolve = args.boolean("resolve").unwrap_or(true);

    previewing(db, args.dry_run, |db| {
        require_character(db, character_id)?;
        let existing = character::find_alias(db, scope, alias).map_err(character_failure)?;
        let (record, added) = match existing {
            Some(existing) if existing.character_id == character_id => (existing, false),
            Some(existing) => {
                return Err(Failure::new(
                    format!("The tag `{alias}` already resolves to another character in this scope."),
                    "One tag resolves to at most one character. Use voice_set_speaker for the \
                     segments that are the exception, or map a different tag.",
                )
                .with("character_id", existing.character_id))
            }
            None => (
                character::add_alias(db, &character_id, scope, alias).map_err(character_failure)?,
                true,
            ),
        };
        // A new alias is inert until resolution runs, so run it; a caller
        // that wants the alias recorded without touching segments passes
        // `resolve: false`.
        let resolved = match (resolve, project_id) {
            (true, Some(project_id)) => {
                Some(voice::resolve_speakers(db, &project_id).map_err(voice_failure)?)
            }
            _ => None,
        };
        let touched = resolved.as_ref().is_some_and(|pass| pass.segments_resolved > 0);
        // Attribution is what makes a phase applicable: newly attributed
        // lines get the phase their character is in there (a marked
        // boundary, or the default). Manually set phases are left alone.
        let phases = match (touched, project_id) {
            (true, Some(project_id)) => {
                Some(voice::rematerialize_phases(db, &project_id).map_err(voice_failure)?.segments_restamped)
            }
            _ => None,
        };
        Ok(json!({
            "alias": to_value(&record)?,
            "scope": if global { "global" } else { "project" },
            "resolved": to_value(&resolved)?,
            "phases_restamped": phases,
            "changed": added || touched,
        }))
    })
}
