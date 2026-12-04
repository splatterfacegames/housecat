//! `--selftest <dir> [journey ids]`: the real window, driven through
//! HouseCat's user journeys against scratch data.
//!
//! The shape is Byron's (`byron-studio --selftest`), so one way of reading a
//! report serves both apps. Each step belongs to one journey from the journey
//! list (`H-08` "Translate a line and confirm it", `H-31` "How much is left",
//! ...). A journey passes when every one of its steps passes. Steps run on a
//! timer so the window renders between them; each writes a line to
//! `<dir>/report.txt` and a screenshot beside it, then the journeys are
//! listed, and the process exits 0 only if every journey that ran passed.
//!
//! Keys are injected into this process's own window
//! (`Window::dispatch_event`), so a run needs no input lock and types into
//! nothing else. That is also its limit: it does not go through the operating
//! system, so it says nothing about the real IME or a screen reader. Those are
//! checked on Windows by `checks/ime-check.sh` and `checks/nvda-check.sh`.
//!
//! Everything a run reads or writes is under `<dir>`, which must be empty and
//! must not be inside the real application's data folders: the database, the
//! project folder and the report. Where the window cannot do something yet
//! (create a project, import a file), the step says "seeded" and does it
//! through the same core service the window will call.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use housecat_core::db::{Database, ProjectRepository, SegmentRepository};
use housecat_core::models::{
    ActorId, EditSegmentRequest, FieldChange, LanguageCode, OperationId, Project, RevisionToken,
    Segment, SegmentPatch, SegmentStatus,
};
use housecat_core::services::file_io::{self, OutsidePlacement};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model, SharedString, Timer, TimerMode};

use crate::App;

/// A step that fails with this prefix is tried again on the next tick, up to
/// [`MAX_WAITS`] times, before it counts as failed. Such a step must only
/// read: a step that presses keys and then waits would press them again.
pub(crate) const WAIT: &str = "WAIT: ";
const MAX_WAITS: usize = 12;
const TICK: Duration = Duration::from_millis(450);

/// Four lines of a visual-novel scene, as a translator receives them.
const SCENE: &str = "「おはよう。」\nブリッジは静かだった。\nHalcyon号は夜明け前に出航する。\n彼女は答えなかった。\n";
const SCENE_LINES: usize = 4;

/// A game's string table: nested keys, a value that is not a string, and an
/// indentation a translator's tool has no business changing.
const STRINGS: &str = "{\n    \"menu\": {\n        \"start\": \"はじめる\",\n        \"quit\": \"やめる\"\n    },\n    \"build\": 3\n}\n";
/// UI strings with inline markup and placeholders, as in the H-09 storyboard.
const UI_STRINGS: &str = "{\n  \"hint\": \"Press <b>{key}</b> to light the lantern.\",\n  \"found\": \"You found {count} lanterns.\"\n}\n";

/// What the game must get back after one string is translated: the same
/// bytes with that one value replaced.
const STRINGS_DELIVERED: &str = "{\n    \"menu\": {\n        \"start\": \"Start\",\n        \"quit\": \"やめる\"\n    },\n    \"build\": 3\n}\n";

#[derive(Clone, Copy)]
pub(crate) struct Step {
    journey: &'static str,
    name: &'static str,
    run: fn(&App, &Path) -> Result<String, String>,
}

impl Step {
    pub(crate) const fn new(journey: &'static str, name: &'static str, run: fn(&App, &Path) -> Result<String, String>) -> Step {
        Step { journey, name, run }
    }
}

const fn step(journey: &'static str, name: &'static str, run: fn(&App, &Path) -> Result<String, String>) -> Step {
    Step { journey, name, run }
}

/// The journeys this binary can run, with the name the journey list gives
/// each. A journey is listed only when the window can take it from start to
/// finish; the rest arrive with the slices that build their screens.
const JOURNEY_NAMES: &[(&str, &str)] = &[
    ("H-08", "Translate a line and confirm it"),
    ("H-31", "How much is left"),
    ("H-04", "Hand back files the engine still loads"),
    ("H-09", "Don't let me break tags and placeholders"),
    ("H-03", "Bring the game's text files in"),
    ("H-05", "Update the source without losing my work"),
    ("H-19", "Keep a card for each character"),
    ("H-11", "Show me what I translated before"),
    ("H-12", "Teach the TM when I confirm"),
    ("H-15", "Use the client's glossary"),
    ("H-16", "Catch my mistakes before delivery"),
    // The Kits view (kits.rs).
    ("H-35", "Open the author's Byron kit without touching it"),
    ("H-36", "A newer kit arrived: what changed in delivered lines"),
    ("H-37", "Send my notes back to the author"),
    ("H-22", "Say who speaks each line, and in which phase"),
    ("H-20", "Tie speakers to cards and check the voice"),
    ("H-23", "Mark where a character's voice changes"),
    ("H-21", "Show which lines a card revision made stale"),
    ("H-24", "Don't reuse a line said in a different voice"),
    ("H-06", "Import my old TMX; keep my career TM separate"),
    ("H-17", "Get an MT draft that knows who's speaking"),
    ("H-02", "Start a project for this game"),
    ("H-10", "Translate every plural form"),
    ("H-42", "Set the editor up and store keys once"),
    ("H-26", "Checkpoint and go back"),
    ("H-14", "Find that line and fix it everywhere"),
    ("H-13", "Pre-fill the file and fill repeats"),
    ("H-30", "Give me my work back after a crash"),
    ("H-01", "Show me how this works the first time"),
];

/// Every step, in the order it runs. Later journeys rely on the state earlier
/// ones leave behind, so a filtered run still executes the steps of earlier
/// journeys and reports only the ones asked for.
const STEPS: &[Step] = &[
    step("H-08", "the seeded project is listed and opens with its file", open_project),
    step("H-08", "arrow keys move through the grid and Enter starts editing", walk_grid),
    step("H-08", "typing reaches the target editor and is marked unsaved", type_translation),
    step("H-08", "the text is saved as a draft at revision 1", draft_is_saved),
    step("H-08", "Ctrl+Enter confirms and moves to the next untranslated line", confirm_line),
    step("H-08", "the confirmed line is reviewed at revision 2, by this shell", confirmed_in_database),
    step("H-08", "a line changed elsewhere is not overwritten", stale_edit_is_refused),
    step("H-08", "the other writer's text is kept and shown", stale_edit_kept_theirs),
    step("H-31", "the status bar counts match the database", counts_match_database),
    step("H-31", "the counts follow a status change", counts_follow_a_confirm),
    step("H-04", "the string table opens and one string is translated", translate_one_string),
    step("H-04", "Ctrl+K opens the command palette", open_palette),
    step("H-04", "typing finds the export command", find_export_command),
    step("H-04", "Enter opens the export form, asking only for where to write", open_export_form),
    step("H-04", "the path is typed and a preview writes nothing", preview_export),
    step("H-04", "Enter in the form writes the file", run_export),
    step("H-04", "the delivered file differs from the source only by the translation", delivered_bytes),
    step("H-04", "Escape closes the form", close_export_form),
    step("H-09", "the source's tags are counted and the target needs all three", tags_are_counted),
    step("H-09", "F9 inserts the source's tags in order", insert_tags_by_key),
    step("H-09", "the caret steps over a tag and typing cannot land inside one", caret_steps_over_a_tag),
    step("H-09", "Backspace removes a tag whole and Ctrl+Z puts it back", backspace_takes_a_tag_whole),
    step("H-09", "the confirmed line has every tag, and QA finds nothing", tagged_line_is_clean),
    step("H-09", "a line confirmed without its placeholder is counted short and flagged by QA", missing_placeholder_is_flagged),
    step("H-09", "inserting the placeholder clears the count and the finding", inserting_it_fixes_the_line),
    step("H-09", "the exported file has the markup whole", exported_markup_is_whole),
    step("H-03", "Ctrl+K opens the command palette", open_palette),
    step("H-03", "typing finds the import command", find_import_command),
    step("H-03", "Enter opens the import form, asking only for the file", open_import_form),
    step("H-03", "a gettext file comes in with every string", import_po),
    step("H-03", "a subtitle file comes in with every cue", import_srt),
    step("H-03", "an XLIFF file comes in with every unit", import_xliff),
    step("H-03", "a file that is not there is refused with what to do", import_missing_file),
    step("H-03", "Escape closes the form and the three files are listed", close_import_form),
    step("H-05", "two lines of the XLIFF file are translated and confirmed", translate_two_units),
    step("H-05", "the game's source file changes on disk", change_the_source),
    step("H-05", "Ctrl+K opens the command palette", open_palette),
    step("H-05", "typing finds the reimport command", find_reimport_command),
    step("H-05", "Enter reimports the open file", run_reimport),
    step("H-05", "untouched work is kept, a changed line is flagged, a removed line is set aside", reimport_kept_the_work),
    step("H-05", "Ctrl+K opens the command palette", open_palette),
    step("H-05", "typing finds the restore command", find_restore_command),
    step("H-05", "Enter restores what was set aside", run_restore),
    step("H-05", "the removed line is back with its translation and status", restored_line_is_whole),
    step("H-19", "Ctrl+Shift+C opens the Characters view on the project's cards", open_characters),
    step("H-19", "Ctrl+K opens the command palette over the view", open_palette_in_view),
    step("H-19", "typing finds the card import command", find_card_import_command),
    step("H-19", "Enter opens the import form, asking only for the file", open_card_import_form),
    step("H-19", "a SillyTavern V2 card comes in by its typed path, with what HouseCat does not use", import_json_card),
    step("H-19", "Escape closes the form and the card list has the keyboard", close_card_form),
    step("H-19", "exported before any edit, the card is the imported file byte for byte", export_untouched_card),
    step("H-19", "Enter opens the card and Tab reaches Personality, which is edited by keys", edit_personality),
    step("H-19", "Tab walks the other fields to the save note; Enter there saves", save_with_a_note),
    step("H-19", "the save is revision 2 with its note, in the list and in the database", revision_two_is_stored),
    step("H-19", "saving again with nothing changed makes no revision", saving_nothing_makes_no_revision),
    step("H-19", "Enter on a revision compares it with the one before: one field differs", compare_shows_the_edit),
    step("H-19", "the edited card exports as the imported file with only that value changed", export_edited_card),
    step("H-19", "Tab from the card list reaches Import card, and Enter opens the import form", open_import_from_the_button),
    step("H-19", "a PNG card comes in by its typed path, with its image as the avatar", import_png_card),
    step("H-19", "Escape closes the form and the view stays", close_card_form_from_the_button),
    step("H-19", "the keyboard is back on Import card: Shift+Tab twice is the card list", focus_returned_to_the_button),
    step("H-19", "exported before any edit, the PNG card is the imported file byte for byte", export_untouched_png),
    step("H-19", "an edited PNG card keeps every image chunk and carries the edit", export_edited_png),
    step("H-19", "Escape is refused while a card has unsaved edits, then returns to the translation", escape_returns_to_translation),
    step("H-11", "seeded: a master memory and a project memory, linked; a file the memory has seen", seed_memories),
    step("H-11", "a line seen in the same context is offered first, as a 102% context match from the master TM", context_match_comes_first),
    step("H-11", "a close line is offered as a fuzzy match, labelled with its score and origin", close_line_is_a_labelled_fuzzy_match),
    step("H-11", "Ctrl+1 puts the first match in the target and confirms nothing", ctrl_digit_inserts_a_match),
    step("H-12", "Ctrl+Enter confirms and teaches the project memory exactly one unit", confirm_teaches_one_unit),
    step("H-12", "a confirmed line comes back for its repeat, from the project memory", repeat_is_offered_from_the_project_memory),
    step("H-12", "the repeat is its own unit, and confirming a line again adds nothing", confirming_a_known_line_teaches_nothing_new),
    // H-15 and H-16 (the review column). Appended so the journeys before
    // them see the project they always saw.
    step("H-15", "a file with the client's term and the client's TBX file are seeded", seed_harbour),
    step("H-15", "Ctrl+K opens the command palette", open_palette),
    step("H-15", "typing finds the glossary create command", find_glossary_create),
    step("H-15", "Enter opens the create form, asking for a name and two languages", open_glossary_create_form),
    step("H-15", "the form takes a name and two languages by keys, and the glossary is stored", create_glossary_by_form),
    step("H-15", "Escape closes the form", close_export_form),
    step("H-15", "Ctrl+K opens the command palette", open_palette),
    step("H-15", "typing finds the TBX import command", find_tbx_import),
    step("H-15", "Enter opens the import form, asking for the glossary and the file", open_tbx_import_form),
    step("H-15", "the TBX file comes in by its typed path, forbidden form and all", import_tbx_by_form),
    step("H-15", "Escape closes the form", close_export_form),
    step("H-15", "Ctrl+K opens the command palette", open_palette),
    step("H-15", "typing finds the glossary link command", find_glossary_link),
    step("H-15", "Enter opens the link form, asking for the glossary", open_glossary_link_form),
    step("H-15", "the glossary is linked to the project by its typed id", link_glossary_by_form),
    step("H-15", "the term is marked in the source and listed with its target, as core recognises it", term_is_marked),
    step("H-15", "a target without the term is flagged by QA", missing_term_is_found),
    step("H-15", "F8 inserts the term at the caret as one undo step", insert_term_by_key),
    step("H-15", "with the term inserted, the confirmed line has no glossary finding", inserted_term_clears_the_finding),
    step("H-16", "a confirm with a forbidden term is refused and the finding is listed as blocking", blocking_finding_stops_the_confirm),
    step("H-16", "the line fixed by keys confirms", fixed_line_confirms),
    step("H-16", "a warning does not block, and QA runs on the confirm", warning_does_not_block),
    step("H-16", "F7 checks the file; arrows and Enter move to a finding's line", move_to_a_finding),
    step("H-16", "I and a typed reason ignore a finding, stored with its reason", ignore_a_finding),
    step("H-16", "after Ctrl+Shift+O reopens the project, the finding is still ignored", ignored_after_reopen),
    step("H-16", "the target editor marks a misspelling when the system has a spell checker", misspelling_is_marked),
    // The Kits view (kits.rs). H-35's last step comes after H-37's: the kit
    // must be unchanged after the whole session.
    step("H-35", "Byron's exporter writes the author's kit, its revision and an Author archive; every file is hashed", export_kits),
    step("H-35", "Ctrl+Shift+B opens the Kits view on a project with no kits", open_kits_view),
    step("H-35", "an Author archive typed as the kit folder is refused with the core's reason and next step", archive_is_refused),
    step("H-35", "the kit folder typed there is imported, and the kit folder only read", import_kit_by_keys),
    step("H-35", "the kit's segments are listed with their chunk ids, as Byron and the database have them", kit_segments_are_listed),
    step("H-35", "the kit's facts, entities and aliases are listed, as Byron delivered them", kit_records_are_listed),
    step("H-35", "Enter again on the same folder imports nothing", reimport_writes_nothing),
    step("H-36", "Enter on the kit's first segment opens it in the translation; it is typed and confirmed", deliver_first_kit_line),
    step("H-36", "Ctrl+Shift+B, Tab, End and Enter open the kit's last segment; it is typed but left a draft", draft_last_kit_line),
    step("H-36", "the newer kit folder is compared by keys; the database and both kits are unchanged", compare_with_newer_kit),
    step("H-36", "the list is exactly the delivered segments Byron's comparison says changed, each with its chunk id", changed_delivered_are_listed),
    step("H-37", "Enter on a fact goes to the note; Enter there adds a note on that fact", note_on_a_fact),
    step("H-37", "a note typed after choosing a segment is on that segment's chunk", note_on_a_segment),
    step("H-37", "Right in What it is about chooses the chunk; the note is on that chunk", note_on_a_chunk),
    step("H-37", "Delete in the notes list deletes the note", delete_a_note),
    step("H-37", "a returns path inside the kit folder is refused, and nothing is written there", returns_inside_the_kit_are_refused),
    step("H-37", "the notes are written outside the kit and parse as Byron translator returns v1", returns_are_written),
    step("H-37", "Escape returns to the translation", kits_escape_returns),
    step("H-35", "Ctrl+Shift+G opens Story Lines for the imported kit and Escape returns to the translation", open_storylines_view),
    step("H-35", "Ctrl+K opens the command palette to launch Story Lines", open_palette),
    step("H-35", "typing finds Story Lines in the command palette", find_storylines_command),
    step("H-35", "Enter opens Story Lines from the palette with immediate keyboard focus and Escape returns", open_storylines_from_palette),
    step("H-35", "after the whole session every file of the three Byron folders is byte-identical, none added or removed", kits_are_untouched),
    // The cast (cast.rs).
    step("H-22", "a scene with speakers and two cards are seeded", seed_cast),
    step("H-22", "Ctrl+Shift+S opens the project's speaker tags", open_speakers),
    step("H-22", "every tag is listed with its line count, unattributed", speakers_are_listed),
    step("H-22", "Enter on a tag and Enter on a character map it; its lines are hers, the unknown tag still waits", map_hana_by_keys),
    step("H-22", "Escape closes the list and each row shows its speaker", grid_shows_the_speaker),
    step("H-22", "Ctrl+Shift+W on the unknown voice's line opens the cast", open_set_speaker),
    step("H-22", "choosing a character sets the line's speaker by hand", set_ren_by_hand),
    step("H-20", "Ctrl+Shift+V on a translated line gives an advisory verdict, named for its model, and changes nothing", check_voice_on_a_line),
    step("H-23", "a second phase is seeded for the character", seed_second_phase),
    step("H-23", "Ctrl+Shift+M on a line opens the character's phases", open_mark_phase),
    step("H-23", "choosing a phase marks the change at that line, decided by a human, and says what it restamped", mark_after_the_fire),
    step("H-23", "marking the same point again changes nothing, and the row shows the new phase", marking_again_changes_nothing),
    step("H-21", "a line is translated and the card is saved as a new revision", card_edit_makes_lines_stale),
    step("H-21", "Ctrl+Shift+L lists the lines the card revision made stale", open_stale_lines),
    step("H-21", "Enter queues them for rework; again, nothing is queued twice; no line changes", stale_lines_are_queued_once),
    step("H-24", "Ctrl+K opens the command palette", open_palette),
    step("H-24", "typing finds the voice switch", find_voice_switch),
    step("H-24", "Enter opens its form", open_voice_switch_form),
    step("H-24", "true and Enter turn voice-aware matching on", turn_voice_on),
    step("H-24", "the same words said in an earlier phase are labelled out of voice", out_of_voice_is_labelled),
    step("H-24", "Ctrl+K opens the command palette", open_palette),
    step("H-24", "typing finds pretranslation", find_pretranslate),
    step("H-24", "pretranslation leaves the line whose only exact match is out of voice empty", pretranslate_leaves_it_empty),
    step("H-06", "an old TMX of the translator's career is seeded", seed_career_tmx),
    step("H-06", "Ctrl+K opens the command palette", open_palette),
    step("H-06", "typing finds the memory create command", find_tm_create),
    step("H-06", "Enter opens the create form", open_tm_create_form),
    step("H-06", "the career memory is created as a master memory by keys", create_career_memory_by_form),
    step("H-06", "Escape closes the form", close_export_form),
    step("H-06", "Ctrl+K opens the command palette", open_palette),
    step("H-06", "typing finds the TMX import command", find_tmx_import),
    step("H-06", "Enter opens the import form", open_tmx_import_form),
    step("H-06", "the old TMX goes straight into the master memory, counted", import_career_tmx_by_form),
    step("H-06", "importing it again adds nothing and says so", import_again_adds_nothing),
    step("H-06", "Ctrl+K opens the command palette", open_palette),
    step("H-06", "typing finds the TMX export command", find_tmx_export),
    step("H-06", "Enter opens the export form", open_tmx_export_form),
    step("H-06", "exporting the master memory is refused and writes no file", master_export_is_refused),
    step("H-06", "Ctrl+K opens the command palette", open_palette),
    step("H-06", "typing finds the memory create command", find_tm_create),
    step("H-06", "Enter opens the create form", open_tm_create_form),
    step("H-06", "the client's memory is created as a client memory", create_client_memory_by_form),
    step("H-06", "Escape closes the form", close_export_form),
    step("H-06", "Ctrl+K opens the command palette", open_palette),
    step("H-06", "typing finds the memory link command", find_tm_link),
    step("H-06", "Enter opens the link form", open_tm_link_form),
    step("H-06", "the client's memory is linked read-only by keys", link_client_memory_by_form),
    step("H-06", "a match from the client's memory is labelled client TM (quarantined)", client_match_is_quarantined),
    step("H-06", "confirming the line writes neither the client's nor the career memory", a_confirm_never_writes_the_client_memory),
    step("H-17", "Ctrl+Shift+T on a line offers a draft with or without the speaker's card", open_mt_draft),
    step("H-17", "with the card, the card goes to the provider; a reply that echoes the line is flagged and never inserted", a_flagged_draft_is_never_inserted),
    step("H-17", "another try gives a clean draft, named for its provider and card, put in the editor unconfirmed", a_clean_draft_goes_in_as_a_draft),
    step("H-02", "Ctrl+K opens the command palette", open_palette),
    step("H-02", "typing finds the start-a-project command", find_project_start),
    step("H-02", "Enter opens the form, asking for name, languages, folder and a master memory", open_project_start_form),
    step("H-02", "the project is started by keys: stored, the master linked read-only, its own memory, a first checkpoint", start_project_by_form),
    step("H-02", "Escape and Ctrl+O read the projects again, as a restart would, and the new one is listed", started_project_is_listed),
    step("H-10", "a plural string opens as its forms, named as English names them", plural_entry_opens_as_forms),
    step("H-10", "each form is saved on its own; a general form without the number is flagged", plural_forms_are_saved_and_checked),
    step("H-10", "with the number back the entry is ready, and the preview picks the right form per count", plural_preview_with_counts),
    step("H-10", "the check is in the palette and export writes every form back", plural_check_and_export),
    step("H-10", "an ICU message opens as its branches, edits on its own and exports as ICU", icu_branches_edit_and_export),
    step("H-42", "Ctrl+, opens Settings on the stored settings, with no key stored", settings_open_by_key),
    step("H-42", "Save puts a typed key in the credential store, never in the settings, and applies the theme", settings_store_a_key),
    step("H-42", "Cancel discards a typed key", settings_cancel_discards),
    step("H-42", "a key is never a setting, and Test says when a provider does not answer", settings_refuse_and_test),
    step("H-26", "a checkpoint is saved with a note from the Checkpoints list", save_a_checkpoint),
    step("H-26", "after a change, the checkpoint compares line by line with now", compare_a_checkpoint),
    step("H-26", "roll back puts the line back and saves where you were first; nothing is lost", roll_back_a_checkpoint),
    step("H-14", "Ctrl+F finds a word in source and translation across the project, and Enter goes to the line", find_across_the_project),
    step("H-14", "Replace all fixes every copy, with a preview first, as one batch", replace_everywhere),
    step("H-14", "the replace is one entry in History and one undo puts every line back", undo_the_replace),
    step("H-13", "fill repeats copies one line's translation to its repeats as one batch", fill_the_repeats),
    step("H-13", "pretranslate fills empty lines from the memory as drafts, as one batch", pretranslate_the_file),
    step("H-13", "undo puts every line back exactly, untranslated where it was untranslated", undo_restores_exactly),
    step("H-30", "what is typed is kept as it is typed, and offered back on the next open", typed_work_is_kept),
    step("H-30", "Enter restores the kept draft to its line; Delete discards one", restore_and_discard_drafts),
    step("H-01", "the welcome shows only when there is no project; it sets up a Master TM", first_run_master_tm),
    step("H-01", "the first project is created with the Master TM linked read-only, its own TM and a first checkpoint", first_run_project),
    step("H-10", "saving an ICU branch writes a pending whole-message draft first instead of letting autosave overwrite the branch", icu_branch_save_flushes_pending_draft),
];


const PLURAL_PO: &str = "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\"Plural-Forms: nplurals=2; plural=(n != 1);\\n\"\n\nmsgid \"%d 個の提灯を見つけた\"\nmsgid_plural \"%d 個の提灯を見つけた\"\nmsgstr[0] \"\"\nmsgstr[1] \"\"\n";

const ICU_JSON: &str = "{\n  \"lanterns\": \"{count, plural, one {# lantern} other {# lanterns}}\"\n}\n";

fn icu_branches_edit_and_export(app: &App, dir: &Path) -> Result<String, String> {
    let db = database(app);
    let project = app.workspace.borrow().current_project().cloned().ok_or("no project is open")?;
    let file = project.path.join("lanterns.json");
    std::fs::write(&file, ICU_JSON).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &file, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    let index = app.window.get_current_project().max(0);
    app.window.invoke_project_chosen(index);
    open_named_file(app, "lanterns.json")?;
    app.window.invoke_row_selected(0);

    let forms: Vec<String> = app.window.get_plural_forms().iter().map(|form| form.label.to_string()).collect();
    check(forms == ["count · one", "count · other"], format!("the ICU branches shown are {forms:?}"))?;
    let sources: Vec<String> = app.window.get_plural_forms().iter().map(|form| form.source.to_string()).collect();
    check(sources == ["# lantern", "# lanterns"], format!("the branch sources are {sources:?}"))?;
    check(plural_notes(app).iter().any(|note| note.contains("missing")), "empty target branches are not flagged")?;

    save_form(app, 0, "one lantern");
    let editor = app.window.get_target_text().to_string();
    check(editor == "{count, plural, one {one lantern} other {}}", format!("the target editor holds {editor:?}"))?;
    let notes = plural_notes(app);
    check(notes.iter().any(|note| note.contains("other") && note.contains("empty")), "the empty other branch is not flagged: {notes:?}")?;

    save_form(app, 1, "# lanterns");
    let notes = plural_notes(app);
    check(notes.first().is_some_and(|note| note.starts_with("Every form")), "the branches are not ready: {notes:?}")?;
    for wanted in ["count 0: 0 lanterns", "count 1: one lantern", "count 5: 5 lanterns"] {
        check(notes.iter().any(|note| note == wanted), format!("no {wanted:?} in {notes:?}"))?;
    }

    let file_id = app.workspace.borrow().current_file().map(|file| file.id).ok_or("no file open")?;
    let out = dir.join("lanterns.en.json");
    app.workspace
        .borrow()
        .action("file_export", serde_json::json!({ "file_id": file_id, "output_path": out }))?;
    let written = std::fs::read_to_string(&out).map_err(|error| error.to_string())?;
    let exported: serde_json::Value = serde_json::from_str(&written).map_err(|error| error.to_string())?;
    let message = exported["lanterns"].as_str().ok_or("the export has no lanterns message")?;
    check(
        message == "{count, plural, one {one lantern} other {# lanterns}}",
        format!("the exported ICU is {message:?}"),
    )?;
    let blocks = housecat_core::core::icu::parse_icu(message).map_err(|error| error.to_string())?;
    check(blocks.len() == 1 && blocks[0].branches.len() == 2, format!("the export parses as {blocks:?}"))?;
    Ok(format!("{forms:?}; {notes:?}; exported {message}"))
}

fn icu_branch_save_flushes_pending_draft(app: &App, _dir: &Path) -> Result<String, String> {
    let db = database(app);
    let project = app.workspace.borrow().current_project().cloned().ok_or("no project is open")?;
    let file = project.path.join("pending.json");
    std::fs::write(&file, ICU_JSON).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &file, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    let index = app.window.get_current_project().max(0);
    app.window.invoke_project_chosen(index);
    open_named_file(app, "pending.json")?;
    app.window.invoke_row_selected(0);

    app.window.invoke_plural_form_edited(0, "one lantern".into());
    let row = app.current_real_row().ok_or("no open row")?;
    *app.pending.borrow_mut() = Some((
        row,
        "{count, plural, one {typed one} other {typed other}}".to_string(),
    ));
    app.window.invoke_plural_form_saved(0);

    let target = app
        .workspace
        .borrow()
        .segments
        .first()
        .map(|segment| segment.target.clone())
        .unwrap_or_default();
    check(
        target == "{count, plural, one {one lantern} other {typed other}}",
        format!("the saved target is {target:?}"),
    )?;
    check(app.pending.borrow().is_none(), "the stale whole-message draft is still queued")?;
    let forms: Vec<String> = app
        .window
        .get_plural_forms()
        .iter()
        .map(|form| form.text.to_string())
        .collect();
    check(
        forms == ["one lantern", "typed other"],
        format!("the forms hold {forms:?}"),
    )?;
    Ok(target)
}

fn plural_notes(app: &App) -> Vec<String> {
    app.window.get_plural_notes().iter().map(|note| note.to_string()).collect()
}

fn plural_entry_opens_as_forms(app: &App, _dir: &Path) -> Result<String, String> {
    let db = database(app);
    let project = app.workspace.borrow().current_project().cloned().ok_or("no project is open")?;
    let file = project.path.join("lanterns.po");
    std::fs::write(&file, PLURAL_PO).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &file, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    let index = app.window.get_current_project().max(0);
    app.window.invoke_project_chosen(index);
    open_named_file(app, "lanterns.po")?;
    app.window.invoke_row_selected(0);
    let forms: Vec<String> = app.window.get_plural_forms().iter().map(|form| form.label.to_string()).collect();
    check(forms == ["Form 0, one", "Form 1, other"], format!("the forms shown are {forms:?}"))?;
    let summary = app.window.get_plural_summary().to_string();
    check(summary.starts_with("English uses 2 forms"), format!("the pane says {summary:?}"))?;
    check(plural_notes(app).iter().any(|note| note.contains("empty")), "an empty form is not flagged")?;
    Ok(format!("{summary}; {forms:?}"))
}

fn save_form(app: &App, index: i32, text: &str) {
    app.window.invoke_plural_form_edited(index, text.into());
    app.window.invoke_plural_form_saved(index);
}

fn plural_forms_are_saved_and_checked(app: &App, _dir: &Path) -> Result<String, String> {
    save_form(app, 0, "You found one lantern.");
    save_form(app, 1, "You found lanterns.");
    let texts: Vec<String> = app.window.get_plural_forms().iter().map(|form| form.text.to_string()).collect();
    check(texts == ["You found one lantern.", "You found lanterns."], format!("the forms hold {texts:?}"))?;
    let notes = plural_notes(app);
    check(notes.iter().any(|note| note.contains("no number placeholder")), format!("the check says {notes:?}"))?;
    // Form 0 is the line's target in the grid too.
    let target = app.workspace.borrow().segments.first().map(|segment| segment.target.clone()).unwrap_or_default();
    check(target == "You found one lantern.", format!("the grid's target is {target:?}"))?;
    Ok(notes.join(" | "))
}

fn plural_preview_with_counts(app: &App, _dir: &Path) -> Result<String, String> {
    save_form(app, 1, "You found %d lanterns.");
    let notes = plural_notes(app);
    check(notes.first().is_some_and(|note| note.starts_with("Every form")), format!("the check says {notes:?}"))?;
    for wanted in ["count 0: You found 0 lanterns.", "count 1: You found one lantern.", "count 5: You found 5 lanterns."] {
        check(notes.iter().any(|note| note == wanted), format!("no {wanted:?} in {notes:?}"))?;
    }
    Ok(notes.join(" | "))
}

fn plural_check_and_export(app: &App, dir: &Path) -> Result<String, String> {
    let listed = crate::workspace::Workspace::palette_actions().iter().any(|spec| spec.id == "file_plural_check");
    check(listed, "the plural check is not in the palette")?;
    let summary = app.workspace.borrow_mut().run_action("file_plural_check")?;
    let file_id = app.workspace.borrow().current_file().map(|file| file.id).ok_or("no file open")?;
    let out = dir.join("lanterns.en.po");
    app.workspace
        .borrow()
        .action("file_export", serde_json::json!({ "file_id": file_id, "output_path": out }))?;
    let written = std::fs::read_to_string(&out).map_err(|error| error.to_string())?;
    for form in ["msgstr[0] \"You found one lantern.\"", "msgstr[1] \"You found %d lanterns.\""] {
        check(written.contains(form), format!("the export has no {form}: {written}"))?;
    }
    Ok(format!("{summary}; exported both forms"))
}

const SELFTEST_KEY: &str = "hc-selftest-not-a-real-key-42";

fn settings_open_by_key(app: &App, _dir: &Path) -> Result<String, String> {
    check(housecat_core::secrets::is_isolated(), "the self-test is not on an isolated credential service")?;
    if !app.window.get_settings_open() {
        chord(app, Key::Control, ",");
    }
    check(app.window.get_settings_open(), format!("{WAIT}Ctrl+, did not open Settings"))?;
    let theme = app.window.get_settings_theme().to_string();
    let stored = housecat_core::services::settings::get(&database(app)).map_err(|error| error.to_string())?;
    check(theme == stored.theme, format!("the dialog shows theme {theme:?}, the settings say {:?}", stored.theme))?;
    check(app.window.get_settings_deepl_state() == "not stored", "a DeepL key is already stored")?;
    Ok(format!("theme {theme}; DeepL key not stored"))
}

fn settings_store_a_key(app: &App, _dir: &Path) -> Result<String, String> {
    let w = &app.window;
    w.set_settings_theme("light".into());
    w.set_settings_deepl_key(SELFTEST_KEY.into());
    w.invoke_settings_save();
    let result = w.get_settings_result().to_string();
    check(!w.get_settings_failed(), format!("Save failed: {result}"))?;
    let stored = housecat_core::secrets::get_secret_blocking("deepl_api_key").map_err(|error| error.to_string())?;
    check(stored.as_deref() == Some(SELFTEST_KEY), "the key is not in the credential store")?;
    check(w.get_settings_deepl_key().is_empty(), "the typed key is still in the window")?;
    check(w.get_settings_deepl_state() == "stored", "the dialog does not say the key is stored")?;
    let record = housecat_core::services::settings::get(&database(app)).map_err(|error| error.to_string())?;
    let json = serde_json::to_string(&record).map_err(|error| error.to_string())?;
    check(!json.contains(SELFTEST_KEY), "the key reached the settings record")?;
    check(record.theme == "light" && !app.dark.get(), "the theme was not saved and applied")?;
    // The CLI and MCP read the same: settings_get says a key is stored.
    let read = app.workspace.borrow().action("settings_get", serde_json::json!({}))?;
    check(read["keys_stored"]["deepl"] == true, format!("settings_get says {}", read["keys_stored"]))?;
    check(!read.to_string().contains(SELFTEST_KEY), "settings_get returned the key")?;
    Ok(result)
}

fn settings_cancel_discards(app: &App, _dir: &Path) -> Result<String, String> {
    let w = &app.window;
    w.set_settings_openai_key("typed-then-cancelled".into());
    w.invoke_settings_cancel();
    check(!w.get_settings_open(), "Cancel did not close Settings")?;
    let stored = housecat_core::secrets::get_secret_blocking("openai_api_key").map_err(|error| error.to_string())?;
    check(stored.is_none(), "a cancelled key was stored")?;
    check(w.get_settings_openai_key().is_empty(), "the cancelled key is still in the window")?;
    Ok("cancelled; nothing stored".into())
}

fn settings_refuse_and_test(app: &App, _dir: &Path) -> Result<String, String> {
    let refused = app
        .workspace
        .borrow()
        .action("settings_set", serde_json::json!({ "name": "deepl_api_key", "value": "x" }));
    check(refused.as_ref().is_err_and(|e| e.contains("keys are never settings")), format!("settings_set took a key: {refused:?}"))?;
    let w = &app.window;
    app.open_settings();
    // Nothing listens on port 9, so the provider cannot answer.
    w.set_settings_ollama_endpoint("http://127.0.0.1:9".into());
    w.invoke_settings_save();
    w.invoke_settings_test("ollama".into());
    let said = w.get_settings_result().to_string();
    check(w.get_settings_failed() && said.contains("did not answer"), format!("Test said {said:?}"))?;
    w.invoke_settings_cancel();
    Ok(said)
}



fn fill_form(app: &App, values: &[(&str, &str)]) -> Result<(), String> {
    let names: Vec<String> = app.window.get_action_form_fields().iter().map(|field| field.name.to_string()).collect();
    for (name, value) in values {
        let index = names.iter().position(|field| field == name).ok_or_else(|| format!("the form has no {name}: {names:?}"))?;
        app.window.invoke_action_form_edited(index as i32, (*value).into());
    }
    Ok(())
}

fn submit_form(app: &App, dry_run: bool) -> Result<String, String> {
    app.window.invoke_action_form_submitted(dry_run);
    let said = app.window.get_action_form_result().to_string();
    if app.window.get_action_form_failed() {
        return Err(said);
    }
    Ok(said)
}

fn close_form(app: &App) {
    app.window.set_action_form_open(false);
    app.window.invoke_action_form_closed();
}

fn job_titles(app: &App) -> Vec<String> {
    app.window.get_jobs_entries().iter().map(|entry| format!("{} | {}", entry.title, entry.detail)).collect()
}

fn line(app: &App, row: usize) -> Result<Segment, String> {
    stored(app)?.get(row).cloned().ok_or_else(|| format!("no line {row}"))
}

fn save_a_checkpoint(app: &App, _dir: &Path) -> Result<String, String> {
    open_named_file(app, "memory.txt")?;
    app.open_jobs(crate::jobs::Mode::Checkpoints);
    check(app.window.get_jobs_open() && app.window.get_jobs_title() == "Checkpoints", "Checkpoints did not open")?;
    app.window.invoke_jobs_primary();
    check(app.window.get_action_form_open(), "Save a checkpoint did not open its form")?;
    fill_form(app, &[("note", "Before the tone pass")])?;
    let said = submit_form(app, false)?;
    close_form(app);
    app.open_jobs(crate::jobs::Mode::Checkpoints);
    let titles = job_titles(app);
    check(titles.iter().any(|t| t.starts_with("Before the tone pass")), format!("the list is {titles:?}"))?;
    Ok(said.lines().last().unwrap_or_default().to_string())
}

fn compare_a_checkpoint(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.set_jobs_open(false);
    let before = line(app, 0)?;
    app.workspace.borrow_mut().set_target(0, "Changed after the checkpoint.").map_err(|e| e.to_string())?;
    app.open_jobs(crate::jobs::Mode::Checkpoints);
    let index = job_titles(app).iter().position(|t| t.starts_with("Before the tone pass")).ok_or("the checkpoint is gone")?;
    app.window.set_jobs_current(index as i32);
    app.window.invoke_jobs_chosen(index as i32);
    check(app.window.get_jobs_title() == "Compare with now", "Enter did not compare")?;
    let lines = job_titles(app);
    check(
        lines.len() == 1 && lines[0].contains("now: Changed after the checkpoint.") && lines[0].contains(&format!("then: {}", before.target)),
        format!("the comparison is {lines:?}"),
    )?;
    Ok(lines.join(" / "))
}

fn roll_back_a_checkpoint(app: &App, _dir: &Path) -> Result<String, String> {
    let primary = app.window.get_jobs_primary_label().to_string();
    check(primary.starts_with("Roll back"), format!("the button is {primary:?}"))?;
    app.window.invoke_jobs_primary();
    let note = app.window.get_jobs_note().to_string();
    check(!app.window.get_jobs_note_failed() && note.starts_with("Rolled back"), format!("roll back said {note:?}"))?;
    let back = line(app, 0)?;
    check(back.target != "Changed after the checkpoint.", "the line was not put back")?;
    // Where the project was is a checkpoint now: nothing is lost.
    app.open_jobs(crate::jobs::Mode::Checkpoints);
    let titles = job_titles(app);
    check(titles.iter().any(|t| t.starts_with("Before rollback")), format!("no 'Before rollback' checkpoint: {titles:?}"))?;
    // No git words on screen.
    let shown = titles.join(" ").to_lowercase() + &note.to_lowercase();
    for word in ["commit", "branch", "git", "revert", "head"] {
        check(!shown.contains(word), format!("the screen says {word:?}"))?;
    }
    app.window.set_jobs_open(false);
    Ok(note)
}

fn find_across_the_project(app: &App, _dir: &Path) -> Result<String, String> {
    for row in [1, 3] {
        app.workspace.borrow_mut().set_target(row, "The kettle sang.").map_err(|e| e.to_string())?;
    }
    app.model.notify.reset();
    chord(app, Key::Control, "f");
    check(app.window.get_jobs_open() && app.window.get_jobs_has_query(), format!("{WAIT}Ctrl+F did not open Find"))?;
    app.window.set_jobs_query("kettle".into());
    app.window.invoke_jobs_query_edited("kettle".into());
    let hits = job_titles(app);
    check(hits.len() == 2, format!("the hits are {hits:?}"))?;
    app.window.set_jobs_current(1);
    app.window.invoke_jobs_chosen(1);
    check(!app.window.get_jobs_open() && app.window.get_current_row() == 3, format!("Enter went to row {}", app.window.get_current_row()))?;
    Ok(hits.join(" / "))
}

fn replace_everywhere(app: &App, _dir: &Path) -> Result<String, String> {
    app.open_jobs(crate::jobs::Mode::Find);
    app.window.invoke_jobs_primary();
    check(app.window.get_action_form_open(), "Replace all did not open its form")?;
    let fields: Vec<(String, String)> = app.window.get_action_form_fields().iter().map(|f| (f.name.to_string(), f.value.to_string())).collect();
    check(fields.iter().any(|(n, v)| n == "find" && v == "kettle"), format!("the form is {fields:?}"))?;
    fill_form(app, &[("replace", "teapot")])?;
    let preview = submit_form(app, true)?;
    check(line(app, 1)?.target == "The kettle sang.", "the preview wrote")?;
    let done = submit_form(app, false)?;
    close_form(app);
    let lines: Vec<String> = [1, 3].iter().map(|row| line(app, *row).map(|s| s.target)).collect::<Result<_, _>>()?;
    check(lines.iter().all(|t| t == "The teapot sang."), format!("the lines are {lines:?}"))?;
    Ok(format!("{} / {}", preview.lines().next().unwrap_or_default(), done.lines().next().unwrap_or_default()))
}

fn undo_the_replace(app: &App, _dir: &Path) -> Result<String, String> {
    app.open_jobs(crate::jobs::Mode::History);
    let batches = job_titles(app);
    check(batches.first().is_some_and(|b| b.contains("teapot") && b.contains("2 line")), format!("the history is {batches:?}"))?;
    app.window.set_jobs_current(0);
    app.window.invoke_jobs_chosen(0);
    let note = app.window.get_jobs_note().to_string();
    check(!app.window.get_jobs_note_failed(), format!("undo said {note:?}"))?;
    let lines: Vec<String> = [1, 3].iter().map(|row| line(app, *row).map(|s| s.target)).collect::<Result<_, _>>()?;
    check(lines.iter().all(|t| t == "The kettle sang."), format!("after undo the lines are {lines:?}"))?;
    app.window.set_jobs_open(false);
    Ok(note)
}

const REPEATS: &str = "鐘が鳴った。\n誰もいない。\n鐘が鳴った。\nまた明日。\n鐘が鳴った。\n";

fn fill_the_repeats(app: &App, _dir: &Path) -> Result<String, String> {
    let db = database(app);
    let project = app.workspace.borrow().current_project().cloned().ok_or("no project is open")?;
    let file = project.path.join("repeats.txt");
    std::fs::write(&file, REPEATS).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &file, OutsidePlacement::ReferenceInPlace, "desktop:import").map_err(|e| e.to_string())?;
    let index = app.window.get_current_project().max(0);
    app.window.invoke_project_chosen(index);
    app.window.set_jobs_open(false);
    open_named_file(app, "repeats.txt")?;
    app.window.invoke_select_row(0);
    app.workspace.borrow_mut().set_target(0, "The bell rang.").map_err(|e| e.to_string())?;
    let said = app.workspace.borrow_mut().run_action("segment_fill_repeats")?;
    let lines = stored(app)?;
    check(lines[2].target == "The bell rang." && lines[4].target == "The bell rang.", format!("the repeats hold {:?} and {:?}", lines[2].target, lines[4].target))?;
    check(!lines[1].target_present, "a line that is not a repeat was filled")?;
    Ok(said)
}

fn pretranslate_the_file(app: &App, _dir: &Path) -> Result<String, String> {
    let said = app.workspace.borrow_mut().run_action("file_pretranslate")?;
    let lines = stored(app)?;
    check(lines[3].target_present && lines[3].target == "See you tomorrow.", format!("line 4 holds {:?}", lines[3].target))?;
    check(lines[3].status == housecat_core::models::SegmentStatus::Draft, "a pretranslated line is not a draft")?;
    Ok(said)
}

fn undo_restores_exactly(app: &App, _dir: &Path) -> Result<String, String> {
    app.open_jobs(crate::jobs::Mode::History);
    let batches = job_titles(app);
    // Newest first: pretranslate, then fill repeats.
    app.window.invoke_jobs_primary();
    app.window.invoke_jobs_primary();
    let lines = stored(app)?;
    check(!lines[3].target_present && !lines[2].target_present && !lines[4].target_present, format!("after two undos: {:?}", lines.iter().map(|l| (l.target_present, l.target.clone())).collect::<Vec<_>>()))?;
    check(lines[0].target == "The bell rang.", "the line typed by hand was undone too")?;
    app.window.set_jobs_open(false);
    Ok(batches.into_iter().take(2).collect::<Vec<_>>().join(" / "))
}

fn typed_work_is_kept(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_select_row(1);
    app.window.invoke_focus_target();
    type_text(app, "Nobody");
    // The machine goes down before the autosave: nothing was saved.
    app.autosave.stop();
    app.pending.borrow_mut().take();
    check(!line(app, 1)?.target_present, "the typing was saved, so there is nothing to recover")?;
    // The next launch opens the project and says what was kept, before
    // anything else: what a launch does, without the relaunch.
    let project = app.workspace.borrow().current_project().map(|p| p.id).ok_or("no project")?;
    app.offered.borrow_mut().remove(&project);
    let index = app.window.get_current_project().max(0);
    app.window.invoke_project_chosen(index);
    check(app.window.get_jobs_open() && app.window.get_jobs_title() == "Recovered work", "opening the project did not offer the kept work")?;
    let kept = job_titles(app);
    check(kept.iter().any(|k| k.contains("Nobody")), format!("kept: {kept:?}"))?;
    Ok(kept.join(" / "))
}

fn restore_and_discard_drafts(app: &App, _dir: &Path) -> Result<String, String> {
    let index = job_titles(app).iter().position(|k| k.contains("Nobody")).ok_or("the draft is gone")?;
    app.window.set_jobs_current(index as i32);
    app.window.invoke_jobs_chosen(index as i32);
    check(!app.window.get_jobs_note_failed(), format!("restore said {}", app.window.get_jobs_note()))?;
    open_named_file(app, "repeats.txt")?;
    check(line(app, 1)?.target == "Nobody", format!("the line holds {:?}", line(app, 1)?.target))?;
    // A second draft, discarded: the line keeps what was saved.
    app.window.set_jobs_open(false);
    app.window.invoke_select_row(3);
    app.window.invoke_focus_target();
    type_text(app, "Later");
    app.autosave.stop();
    app.pending.borrow_mut().take();
    app.open_jobs(crate::jobs::Mode::Recovered);
    let index = job_titles(app).iter().position(|k| k.contains("Later")).ok_or("the second draft was not kept")?;
    app.window.set_jobs_current(index as i32);
    app.window.invoke_jobs_removed(index as i32);
    check(!line(app, 3)?.target_present, "discarding wrote the draft")?;
    check(!job_titles(app).iter().any(|k| k.contains("Later")), "the discarded draft is still offered")?;
    app.window.set_jobs_open(false);
    Ok("restored one draft, discarded another".into())
}

fn first_run_master_tm(app: &App, _dir: &Path) -> Result<String, String> {
    let empty = app.workspace.borrow().projects.is_empty();
    check(app.window.get_first_run() == empty, "the welcome does not follow whether a project exists")?;
    app.first_run_step("master");
    check(app.window.get_action_form_open(), "Set up your Master TM did not open its form")?;
    fill_form(app, &[("source_lang", "ja"), ("target_lang", "en")])?;
    let said = submit_form(app, false)?;
    close_form(app);
    Ok(said.lines().last().unwrap_or_default().to_string())
}

fn first_run_project(app: &App, dir: &Path) -> Result<String, String> {
    app.first_run_step("project");
    check(app.window.get_action_form_open(), "Create your first project did not open its form")?;
    let fields: Vec<(String, String)> = app.window.get_action_form_fields().iter().map(|f| (f.name.to_string(), f.value.to_string())).collect();
    check(fields.iter().any(|(n, v)| n == "master_tm_id" && !v.is_empty()), format!("the Master TM is not filled in: {fields:?}"))?;
    let folder = dir.join("lantern-street");
    fill_form(app, &[("name", "Lantern Street"), ("source_lang", "ja"), ("target_lang", "en"), ("path", folder.to_string_lossy().as_ref())])?;
    let said = submit_form(app, false)?;
    close_form(app);
    let project = app.workspace.borrow().projects.iter().find(|p| p.name == "Lantern Street").cloned().ok_or("the project is not listed")?;
    let links = ProjectRepository::new(&database(app)).get_project_tm_links(&project.id).map_err(|e| e.to_string())?;
    check(links.len() >= 2, format!("the project has {} memory link(s)", links.len()))?;
    let checkpoints = app.workspace.borrow().action("checkpoint_list", serde_json::json!({ "project_id": project.id }))?;
    check(checkpoints.to_string().contains("Project created"), format!("no first checkpoint: {checkpoints}"))?;
    Ok(said.lines().last().unwrap_or_default().to_string())
}

pub(crate) fn check(condition: bool, what: impl Into<String>) -> Result<(), String> {
    if condition { Ok(()) } else { Err(what.into()) }
}

fn key_event(app: &App, text: SharedString, pressed: bool) {
    let event = if pressed {
        WindowEvent::KeyPressed { text }
    } else {
        WindowEvent::KeyReleased { text }
    };
    app.window.window().dispatch_event(event);
}

pub(crate) fn press(app: &App, key: Key) {
    let text: SharedString = key.into();
    key_event(app, text.clone(), true);
    key_event(app, text, false);
}

pub(crate) fn type_text(app: &App, text: &str) {
    for ch in text.chars() {
        let text: SharedString = ch.to_string().into();
        key_event(app, text.clone(), true);
        key_event(app, text, false);
    }
}

/// Hold `modifier`, press `key`, release both.
///
/// A Control chord is recorded by [`foreground`]: whether this window owned
/// the foreground, how often that changed since the previous Control chord,
/// and, if the editor or the grid saw the key (a key they reject still goes
/// on to the shell's shortcuts), whether Control was set on it as they saw
/// it. Control not set there is the lost-Ctrl defect, and is logged on
/// stderr at once.
pub(crate) fn chord(app: &App, modifier: Key, key: impl Into<SharedString>) {
    let is_control = modifier == Key::Control;
    let modifier: SharedString = modifier.into();
    let key: SharedString = key.into();
    let seen_before = app.window.get_last_key_count();
    key_event(app, modifier.clone(), true);
    key_event(app, key.clone(), true);
    if is_control {
        let reached = app.window.get_last_key_count() != seen_before;
        let control = reached.then(|| app.window.get_last_key_control());
        foreground::record_control_chord(&key, reached, control);
    }
    key_event(app, key, false);
    key_event(app, modifier, false);
}

/// Whether this process's window is the foreground one, watched for the
/// length of a self-test run. On a shared desktop another program can take
/// the foreground mid-run, and Slint forgets the held modifiers when its
/// window is deactivated, so a Control chord can arrive as a plain key. This
/// is what lets a report say so instead of a bare "Ctrl+S did nothing".
mod foreground {
    use std::cell::RefCell;

    #[derive(Default)]
    struct Watch {
        /// What the last poll saw; `None` before the first, or where it
        /// cannot be known (not Windows).
        last: Option<bool>,
        /// Changes of foreground seen since the run started.
        changes: u32,
        /// `changes` at the previous Control chord.
        changes_at_last_chord: u32,
        /// The last Control chord, as a sentence for a failure report.
        last_chord: Option<String>,
        /// Control chords whose key arrived with Control not set.
        lost: u32,
    }

    thread_local! {
        static WATCH: RefCell<Watch> = RefCell::new(Watch::default());
    }

    /// This process owns the foreground window. `None` where that cannot be
    /// asked.
    #[cfg(windows)]
    pub fn owns_foreground() -> Option<bool> {
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        // SAFETY: GetForegroundWindow takes nothing; GetWindowThreadProcessId
        // writes one u32 through a pointer to a local and accepts any handle.
        unsafe {
            let window = GetForegroundWindow();
            if window.is_null() {
                return Some(false);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, &mut pid);
            Some(pid == GetCurrentProcessId())
        }
    }

    #[cfg(not(windows))]
    pub fn owns_foreground() -> Option<bool> {
        None
    }

    fn describe(value: Option<bool>) -> &'static str {
        match value {
            Some(true) => "yes",
            Some(false) => "no",
            None => "unknown",
        }
    }

    /// Look once and count a change. Called by a fast timer for the whole
    /// run, and around each Control chord.
    pub fn poll() {
        let now = owns_foreground();
        WATCH.with(|watch| {
            let mut watch = watch.borrow_mut();
            if let (Some(before), Some(after)) = (watch.last, now) {
                if before != after {
                    watch.changes += 1;
                }
            }
            if now.is_some() {
                watch.last = now;
            }
        });
    }

    pub fn record_control_chord(key: &str, reached_element: bool, control: Option<bool>) {
        poll();
        let codes: Vec<String> = key.chars().map(|c| format!("U+{:04X}", c as u32)).collect();
        WATCH.with(|watch| {
            let mut watch = watch.borrow_mut();
            let since = watch.changes - watch.changes_at_last_chord;
            watch.changes_at_last_chord = watch.changes;
            let delivery = match control {
                None => "was not seen by the editor or grid",
                Some(true) => "was seen by the editor or grid with control set",
                Some(false) => "was seen by the editor or grid with control NOT set",
            };
            let line = format!(
                "Ctrl+{} {delivery}; window in the foreground: {}; foreground changes since the previous Ctrl chord: {since}, in the run: {}",
                codes.join(" "),
                describe(watch.last),
                watch.changes,
            );
            if reached_element && control == Some(false) {
                watch.lost += 1;
                eprintln!("housecat-slint: ctrl-loss: {line}");
            }
            watch.last_chord = Some(line);
        });
    }

    /// For the end of the report: whether the window had the foreground at
    /// the end, how often that changed, and whether Control was ever lost.
    pub fn summary() -> String {
        poll();
        WATCH.with(|watch| {
            let watch = watch.borrow();
            format!(
                "Foreground: {} at the end, {} change(s) in the run, {} Ctrl chord(s) that lost Control",
                describe(watch.last),
                watch.changes,
                watch.lost
            )
        })
    }

    /// For a failed step: the last Control chord and the foreground now.
    pub fn note() -> String {
        poll();
        WATCH.with(|watch| {
            let watch = watch.borrow();
            format!(
                " [foreground now: {}, changes in the run: {}, Ctrl chords that lost Control: {}; last Ctrl chord: {}]",
                describe(watch.last),
                watch.changes,
                watch.lost,
                watch.last_chord.as_deref().unwrap_or("none"),
            )
        })
    }
}

// ---------------------------------------------------------------------------
// H-11: show me what I translated before; H-12: teach the TM when I confirm
// ---------------------------------------------------------------------------

/// A file whose second line the master memory has seen in the same context,
/// whose fourth is close to a line it has seen, and whose fifth repeats the
/// third.
const MEMORY_SCENE: &str = "扉が開いた。\nありがとう。\nまた明日。\nありがとうございます。\nまた明日。\n";
const PROJECT_MEMORY: &str = "Self-test project memory";

/// A unit as the test reads it back from the database.
struct StoredUnit {
    source: String,
    target: String,
    origin: Option<String>,
    created_by: Option<String>,
    context_prev: Option<String>,
}

fn memory_units(app: &App, name: &str) -> Result<Vec<StoredUnit>, String> {
    let db = database(app);
    let conn = db.get().map_err(|error| error.to_string())?;
    let mut statement = conn
        .prepare(
            "SELECT u.source, u.target, u.origin, u.created_by, u.context_prev
             FROM translation_units u JOIN translation_memories m ON m.id = u.tm_id
             WHERE m.name = ?1 ORDER BY u.created_at",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([name], |row| {
            Ok(StoredUnit {
                source: row.get(0)?,
                target: row.get(1)?,
                origin: row.get(2)?,
                created_by: row.get(3)?,
                context_prev: row.get(4)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
}

fn match_titles(app: &App) -> Vec<String> {
    app.window.get_tm_matches().iter().map(|found| found.title.to_string()).collect()
}

fn seed_memories(app: &App, _dir: &Path) -> Result<String, String> {
    use housecat_core::db::TmRepository;
    use housecat_core::models::{TmType, TranslationMemory, TranslationUnit};
    let db = database(app);
    let project = app.workspace.borrow().current_project().cloned().ok_or("no project is open")?;
    let lang = |code: &str| LanguageCode::new(code).map_err(|error| error.to_string());
    let repo = TmRepository::new(&db);

    let master = TranslationMemory::new_master("Career".into(), lang("ja")?, lang("en")?);
    repo.create_tm(&master).map_err(|error| error.to_string())?;
    let mut seen = TranslationUnit::new(master.id, lang("ja")?, lang("en")?, "ありがとう。".into(), "Thank you.".into());
    seen.set_context(Some("扉が開いた。".into()), Some("また明日。".into()));
    repo.add_tu(&seen).map_err(|error| error.to_string())?;
    let close = TranslationUnit::new(master.id, lang("ja")?, lang("en")?, "ありがとうございました。".into(), "Thank you very much.".into());
    repo.add_tu(&close).map_err(|error| error.to_string())?;

    let mut working = TranslationMemory::new_master(PROJECT_MEMORY.into(), lang("ja")?, lang("en")?);
    working.tm_type = TmType::Project;
    repo.create_tm(&working).map_err(|error| error.to_string())?;
    let projects = ProjectRepository::new(&db);
    // The career corpus is read-only in a project; the project memory is
    // the one a confirm may teach.
    projects.link_tm(&project.id, &master.id, 1, true).map_err(|error| error.to_string())?;
    projects.link_tm(&project.id, &working.id, 0, false).map_err(|error| error.to_string())?;

    let file = project.path.join("memory.txt");
    std::fs::write(&file, MEMORY_SCENE).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &file, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    let index = app.window.get_current_project().max(0);
    app.window.invoke_project_chosen(index);
    open_named_file(app, "memory.txt")?;
    Ok("seeded: a master memory (read-only here) with two lines, an empty project memory, both linked; memory.txt imported".into())
}

fn context_match_comes_first(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_focus_grid();
    press(app, Key::DownArrow);
    check(app.window.get_current_row() == 1, format!("row {} is selected", app.window.get_current_row()))?;
    let titles = match_titles(app);
    let first = app.window.get_tm_matches().row_data(0).ok_or_else(|| format!("no matches shown: {titles:?}"))?;
    check(first.title == "1. 102% context match · master TM", format!("the first match is {:?}", first.title))?;
    check(first.target == "Thank you.", format!("it offers {:?}", first.target))?;
    let said = app.window.get_tm_announcement().to_string();
    check(said.contains("best 102% context match from the master TM"), format!("a screen reader is told {said:?}"))?;
    Ok(format!("{} match(es); first {:?}; announced {said:?}", titles.len(), first.title))
}

fn close_line_is_a_labelled_fuzzy_match(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::DownArrow);
    press(app, Key::DownArrow);
    check(app.window.get_current_row() == 3, format!("row {} is selected", app.window.get_current_row()))?;
    let titles = match_titles(app);
    let fuzzy = app
        .window
        .get_tm_matches()
        .iter()
        .find(|found| found.target == "Thank you very much.")
        .ok_or_else(|| format!("the close line is not offered: {titles:?}"))?;
    check(
        fuzzy.title.ends_with("fuzzy match · master TM") && fuzzy.title.starts_with("1. "),
        format!("it is labelled {:?}", fuzzy.title),
    )?;
    check(!titles.iter().any(|title| title.contains("100%") || title.contains("context")), format!("an exact match was claimed: {titles:?}"))?;
    Ok(format!("offered as {:?}", fuzzy.title))
}

fn ctrl_digit_inserts_a_match(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::UpArrow);
    press(app, Key::UpArrow);
    check(app.window.get_current_row() == 1, format!("row {} is selected", app.window.get_current_row()))?;
    chord(app, Key::Control, "1");
    check(app.window.get_target_text() == "Thank you.", format!("the target is {:?}", app.window.get_target_text()))?;
    check(app.window.get_target_focused(), "the keyboard is not in the target editor")?;
    let row = &stored(app)?[1];
    check(row.status != SegmentStatus::Reviewed, "inserting a match confirmed the line")?;
    Ok("Ctrl+1 put the 102% match in the target; nothing confirmed".into())
}

fn confirm_teaches_one_unit(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, Key::Return);
    let stored = stored(app)?;
    check(stored[1].status == SegmentStatus::Reviewed && stored[1].target == "Thank you.", format!("line 2 is {:?}", stored[1].target))?;
    let units = memory_units(app, PROJECT_MEMORY)?;
    check(units.len() == 1, format!("the project memory holds {} units", units.len()))?;
    let unit = &units[0];
    check(
        unit.source == "ありがとう。" && unit.target == "Thank you." && unit.origin.as_deref() == Some("confirm")
            && unit.created_by.as_deref() == Some(crate::workspace::ACTOR),
        format!("the unit is {:?} -> {:?}, origin {:?}, by {:?}", unit.source, unit.target, unit.origin, unit.created_by),
    )?;
    check(unit.context_prev.as_deref() == Some("扉が開いた。"), "the unit lost its context")?;
    check(memory_units(app, "Career")?.len() == 2, "the read-only master memory was written to")?;
    let said = app.window.get_tm_learned().to_string();
    check(said.contains("learned this line"), format!("the pane says {said:?}"))?;
    check(app.window.get_current_row() == 2, format!("confirming moved to row {}", app.window.get_current_row()))?;
    let ops = ledger(app, &stored[1])?;
    check(ops.len() == 1, format!("{} ledger operations for the line; insert and confirm are one", ops.len()))?;
    Ok(format!("one unit in the project memory, one operation for the line; {said:?}"))
}

fn repeat_is_offered_from_the_project_memory(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "See you tomorrow.");
    chord(app, Key::Control, Key::Return);
    check(memory_units(app, PROJECT_MEMORY)?.len() == 2, "the second confirm did not teach its line")?;
    app.window.invoke_focus_grid();
    press(app, Key::End);
    check(app.window.get_current_row() == 4, format!("row {} is selected", app.window.get_current_row()))?;
    let first = app.window.get_tm_matches().row_data(0).ok_or("no match for the repeated line")?;
    check(first.title == "1. 100% match · project TM", format!("the repeat is offered as {:?}", first.title))?;
    check(first.target == "See you tomorrow.", format!("it offers {:?}", first.target))?;
    Ok(format!("the fifth line is offered {:?} -> {:?}", first.title, first.target))
}

fn confirming_a_known_line_teaches_nothing_new(app: &App, _dir: &Path) -> Result<String, String> {
    // The repeat is a line of its own: inserting the match and confirming it
    // teaches one unit for it, as every confirmed line does.
    chord(app, Key::Control, "1");
    chord(app, Key::Control, Key::Return);
    let stored = stored(app)?;
    check(stored[4].status == SegmentStatus::Reviewed && stored[4].target == "See you tomorrow.", format!("line 5 is {:?}", stored[4].target))?;
    check(memory_units(app, PROJECT_MEMORY)?.len() == 3, "confirming the repeat did not teach its line")?;
    // Confirming the same line again adds nothing, and the pane says so.
    app.window.invoke_focus_grid();
    press(app, Key::End);
    check(app.window.get_current_row() == 4, format!("row {} is selected", app.window.get_current_row()))?;
    chord(app, Key::Control, Key::Return);
    let units = memory_units(app, PROJECT_MEMORY)?;
    check(units.len() == 3, format!("the project memory holds {} units: the confirmed line was added again", units.len()))?;
    let said = app.window.get_tm_learned().to_string();
    check(said.contains("nothing new was learned"), format!("the pane says {said:?}"))?;
    Ok(format!("one unit per confirmed line (3); confirming line 5 again added none; {said:?}"))
}

fn database(app: &App) -> std::sync::Arc<Database> {
    app.workspace.borrow().database()
}

/// The open file's segments as the database holds them now.
fn stored(app: &App) -> Result<Vec<Segment>, String> {
    let workspace = app.workspace.borrow();
    let file = workspace.current_file().ok_or("no file is open")?;
    SegmentRepository::new(&workspace.database())
        .list_segments_by_file(&file.id)
        .map_err(|error| error.to_string())
}

fn status_bar(app: &App) -> Vec<String> {
    app.window.get_status_items().iter().map(|item| item.to_string()).collect()
}

fn ledger(app: &App, segment: &Segment) -> Result<Vec<(String, String)>, String> {
    let db = database(app);
    let conn = db.get().map_err(|error| error.to_string())?;
    let mut statement = conn
        .prepare(
            "SELECT o.kind, o.actor_id FROM operations o \
             JOIN operation_changes c ON c.operation_id = o.id \
             WHERE c.entity_id = ?1 ORDER BY o.committed_at, o.id",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([segment.id.to_string()], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// H-08: translate a line and confirm it
// ---------------------------------------------------------------------------

fn open_project(app: &App, _dir: &Path) -> Result<String, String> {
    let projects = app.window.get_projects();
    check(projects.row_count() == 1, format!("{} projects listed, expected the seeded one", projects.row_count()))?;
    check(app.window.get_current_project() == -1, "a project was open before one was chosen")?;
    app.window.invoke_project_chosen(0);
    check(app.window.get_current_project() == 0, "choosing the project did not open it")?;
    check(app.window.get_files().row_count() == 3, "the project's three files are not listed")?;
    let scene = app
        .window
        .get_files()
        .iter()
        .position(|entry| entry.title == "scene.txt")
        .ok_or("scene.txt is not in the file list")?;
    app.window.invoke_file_chosen(scene as i32);
    check(app.window.get_current_file() == scene as i32, "scene.txt was not opened")?;
    let rows = app.window.get_segments().row_count();
    check(rows == SCENE_LINES, format!("{rows} rows in the grid, expected {SCENE_LINES}"))?;
    let first = app.window.get_segments().row_data(0).ok_or("the grid has no first row")?;
    check(first.source_plain == "「おはよう。」", format!("first source is {:?}", first.source_plain))?;
    Ok(format!("1 project, 3 files, {rows} rows in scene.txt (project and files seeded: the window cannot create or import yet)"))
}

fn walk_grid(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_focus_grid();
    press(app, Key::DownArrow);
    press(app, Key::DownArrow);
    check(app.window.get_current_row() == 2, format!("two Down presses left row {}", app.window.get_current_row()))?;
    check(
        app.window.get_source_text() == "Halcyon号は夜明け前に出航する。",
        format!("the source pane shows {:?}", app.window.get_source_text()),
    )?;
    press(app, Key::Home);
    check(app.window.get_current_row() == 0, "Home did not return to the first row")?;
    press(app, Key::Return);
    check(app.window.get_target_focused(), "Enter in the grid did not focus the target editor")?;
    Ok("Down, Down, Home, Enter".into())
}

fn type_translation(app: &App, _dir: &Path) -> Result<String, String> {
    check(app.window.get_target_focused(), "the target editor lost focus")?;
    type_text(app, "Good morning.");
    check(
        app.window.get_target_text() == "Good morning.",
        format!("the editor holds {:?}", app.window.get_target_text()),
    )?;
    check(status_bar(app).iter().any(|item| item == "Unsaved"), format!("no Unsaved marker in {:?}", status_bar(app)))?;
    let before = &stored(app)?[0];
    check(before.target.is_empty() && before.revision == 0, "the text was written before the autosave delay")?;
    Ok("13 key presses".into())
}

fn draft_is_saved(app: &App, _dir: &Path) -> Result<String, String> {
    let segment = &stored(app)?[0];
    if segment.revision == 0 {
        return Err(format!("{WAIT}the autosave has not run yet"));
    }
    check(segment.target == "Good morning.", format!("stored target is {:?}", segment.target))?;
    check(segment.target_present, "the stored target is not marked present")?;
    check(segment.status == SegmentStatus::Draft, format!("typing changed the status to {:?}", segment.status))?;
    check(segment.revision == 1, format!("revision {} after one save", segment.revision))?;
    check(!status_bar(app).iter().any(|item| item == "Unsaved"), "still marked Unsaved after the save")?;
    let row = app.window.get_segments().row_data(0).ok_or("no first row")?;
    check(row.target == "Good morning.", format!("the grid row shows {:?}", row.target))?;
    Ok("draft, revision 1".into())
}

fn confirm_line(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, Key::Return);
    let row = app.window.get_current_row();
    check(row == 1, format!("after confirming, the current row is {row}, expected the next untranslated line (1)"))?;
    check(app.window.get_target_text().is_empty(), "the editor still holds the confirmed line's text")?;
    Ok("Ctrl+Enter".into())
}

fn confirmed_in_database(app: &App, _dir: &Path) -> Result<String, String> {
    let segments = stored(app)?;
    let segment = &segments[0];
    check(segment.status == SegmentStatus::Reviewed, format!("status is {:?}", segment.status))?;
    check(segment.target == "Good morning.", format!("stored target is {:?}", segment.target))?;
    check(segment.revision == 2, format!("revision {} after save and confirm", segment.revision))?;
    let operations = ledger(app, segment)?;
    check(
        operations.len() == 2 && operations.iter().all(|(_, actor)| actor == crate::workspace::ACTOR),
        format!("ledger for the line: {operations:?}"),
    )?;
    check(segments[1..].iter().all(|other| other.revision == 0), "another line was written")?;
    Ok(format!("reviewed, revision 2, {} ledger operations by {}", operations.len(), crate::workspace::ACTOR))
}

/// The revision check: another writer changes line 2 after the window loaded
/// it; what is typed in the window afterwards must not replace their text.
fn stale_edit_is_refused(app: &App, _dir: &Path) -> Result<String, String> {
    let theirs = stored(app)?[1].clone();
    let outcome = housecat_core::services::edit::apply_edit(
        &database(app),
        &EditSegmentRequest {
            operation_id: OperationId(uuid::Uuid::new_v4()),
            actor_id: ActorId("selftest:other-writer".into()),
            segment_id: theirs.id,
            expected_revision: RevisionToken(theirs.revision),
            patch: SegmentPatch {
                target: FieldChange::Set("The bridge was quiet.".into()),
                ..SegmentPatch::default()
            },
            draft_key: None,
        },
    )
    .map_err(|error| error.to_string())?;
    check(
        matches!(outcome, housecat_core::models::ApplyOutcome::Applied { .. }),
        "the other writer's edit did not apply",
    )?;
    check(app.window.get_current_row() == 1, "the window is not on line 2")?;
    app.window.invoke_focus_target();
    type_text(app, "Overwritten");
    // If the keys did not arrive there is nothing to refuse, and the next
    // step would pass for the wrong reason.
    check(
        app.window.get_target_text() == "Overwritten",
        format!("the typing did not reach the editor: {:?}", app.window.get_target_text()),
    )?;
    check(status_bar(app).iter().any(|item| item == "Unsaved"), "the typed text is not pending")?;
    chord(app, Key::Control, "s");
    // Ctrl+S saves at once; the refusal is immediate, not left to autosave.
    check(
        !status_bar(app).iter().any(|item| item == "Unsaved"),
        format!(
            "Ctrl+S did not attempt the save (still marked Unsaved); keyboard focus: {}; modal depth {}, palette open {}, editor {:?}",
            // An element reports focus only while its window is the active
            // one, so "nothing" also covers a window that lost the foreground.
            if app.window.get_target_focused() {
                "the target editor"
            } else if app.window.get_grid_focused() {
                "the grid"
            } else {
                "nothing (no element has it, or the window is not active)"
            },
            app.window.global::<crate::ShellRuntime>().get_modal_depth(),
            app.window.global::<crate::ShellCommands>().get_palette_open(),
            app.window.get_target_text(),
        ),
    )?;
    Ok("typed over a line another writer had changed, then Ctrl+S".into())
}

fn stale_edit_kept_theirs(app: &App, _dir: &Path) -> Result<String, String> {
    let segment = &stored(app)?[1];
    check(
        segment.target == "The bridge was quiet.",
        format!("the stale edit replaced the other writer's text with {:?}", segment.target),
    )?;
    check(segment.revision == 1, format!("revision {} after a refused edit", segment.revision))?;
    let row = app.window.get_segments().row_data(1).ok_or("no second row")?;
    if row.target != "The bridge was quiet." {
        // The refusal reloads the row when the save is attempted. On a busy
        // machine that has been seen to land a tick late, so this waits.
        return Err(format!("{WAIT}the grid row was not reloaded: {:?}", row.target));
    }
    let operations = ledger(app, segment)?;
    check(
        operations.iter().filter(|(_, actor)| actor == "selftest:other-writer").count() == 1,
        format!("ledger for the line: {operations:?}"),
    )?;
    Ok("their text is stored and shown; nothing of the stale edit was written".into())
}

// ---------------------------------------------------------------------------
// H-31: how much is left
// ---------------------------------------------------------------------------

/// The counts line the status bar must show for what the database holds.
fn expected_counts(app: &App) -> Result<(usize, String), String> {
    let segments = stored(app)?;
    let count = |wanted: fn(&Segment) -> bool| segments.iter().filter(|segment| wanted(segment)).count();
    let reviewed = count(|s| matches!(s.status, SegmentStatus::Reviewed | SegmentStatus::Approved));
    let translated = count(|s| s.status == SegmentStatus::Translated);
    let draft = count(|s| s.status == SegmentStatus::Draft && !s.target.is_empty());
    let untranslated = count(|s| s.status == SegmentStatus::Draft && s.target.is_empty());
    Ok((
        segments.len(),
        format!("{reviewed} reviewed · {translated} translated · {draft} draft · {untranslated} untranslated"),
    ))
}

fn counts_match_database(app: &App, _dir: &Path) -> Result<String, String> {
    // Leave the editor, so nothing is pending, and reread the row.
    press(app, Key::Escape);
    app.window.invoke_select_row(1);
    let (total, counts) = expected_counts(app)?;
    let bar = status_bar(app);
    check(bar.contains(&counts), format!("status bar {bar:?} does not show {counts:?}"))?;
    let position = format!("Segment 2 of {total}");
    check(bar.contains(&position), format!("status bar {bar:?} does not show {position:?}"))?;
    check(counts == "1 reviewed · 0 translated · 1 draft · 2 untranslated", format!("unexpected counts {counts:?}"))?;
    Ok(counts)
}

fn counts_follow_a_confirm(app: &App, _dir: &Path) -> Result<String, String> {
    // Confirm line 2 as it stands (the other writer's text).
    app.window.invoke_focus_target();
    chord(app, Key::Control, Key::Return);
    let (_, counts) = expected_counts(app)?;
    let bar = status_bar(app);
    check(bar.contains(&counts), format!("status bar {bar:?} does not show {counts:?}"))?;
    check(counts == "2 reviewed · 0 translated · 0 draft · 2 untranslated", format!("unexpected counts {counts:?}"))?;
    let second = &stored(app)?[1];
    check(
        second.status == SegmentStatus::Reviewed && second.target == "The bridge was quiet.",
        format!("line 2 is {:?} with {:?}", second.status, second.target),
    )?;
    Ok(counts)
}

// ---------------------------------------------------------------------------
// H-04: hand back files the engine still loads
// ---------------------------------------------------------------------------

fn delivered_path(dir: &Path) -> PathBuf {
    dir.join("delivered").join("strings.json")
}

fn translate_one_string(app: &App, _dir: &Path) -> Result<String, String> {
    let files = app.window.get_files();
    let index = files
        .iter()
        .position(|entry| entry.title == "strings.json")
        .ok_or("strings.json is not in the file list")?;
    app.window.invoke_file_chosen(index as i32);
    let rows = app.window.get_segments().row_count();
    check(rows == 2, format!("{rows} rows for the string table, expected 2"))?;
    let first = app.window.get_segments().row_data(0).ok_or("no first row")?;
    check(first.source_plain == "はじめる", format!("first string is {:?}", first.source_plain))?;
    app.window.invoke_focus_grid();
    press(app, Key::Return);
    type_text(app, "Start");
    chord(app, Key::Control, Key::Return);
    let stored = stored(app)?;
    check(
        stored[0].target == "Start" && stored[0].status == SegmentStatus::Reviewed,
        format!("the first string is {:?} / {:?}", stored[0].target, stored[0].status),
    )?;
    check(stored[1].target.is_empty(), "the second string was touched")?;
    Ok("\"はじめる\" confirmed as \"Start\"; \"やめる\" left untranslated".into())
}

pub(crate) fn open_palette(app: &App, _dir: &Path) -> Result<String, String> {
    // Leave the editor first: the palette is a window-level shortcut.
    press(app, Key::Escape);
    chord(app, Key::Control, "k");
    Ok("Ctrl+K".into())
}

pub(crate) fn find_export_command(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Export this file");
    Ok("typed the command's name".into())
}

fn open_export_form(app: &App, dir: &Path) -> Result<String, String> {
    if !app.window.get_action_form_open() {
        // Once only: the palette needs a tick to list the match before Enter
        // can choose it, and a retry must not press Enter into the form.
        if !app.selftest_flag.replace(true) {
            press(app, Key::Return);
        }
        if !app.window.get_action_form_open() {
            return Err(format!("{WAIT}the export form has not opened"));
        }
    }
    app.selftest_flag.set(false);
    check(app.window.get_action_form_title() == "Export this file", "the form is titled for another action")?;
    let fields: Vec<String> =
        app.window.get_action_form_fields().iter().map(|field| field.name.to_string()).collect();
    check(fields == ["output_path", "format"], format!("the form asks for {fields:?}"))?;
    check(app.window.get_action_form_writes(), "the form offers no preview for an action that writes")?;
    std::fs::create_dir_all(dir.join("delivered")).map_err(|error| error.to_string())?;
    Ok("fields: output path, format (optional); the open file is not asked for".into())
}

fn preview_export(app: &App, dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    let out = delivered_path(dir);
    // The first field has the keyboard when the form opens.
    type_text(app, &out.to_string_lossy());
    // The Preview button's own handler; the pointer is not simulated.
    app.window.invoke_action_form_submitted(true);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed(), format!("the preview was refused: {said}"))?;
    check(said.starts_with("Preview (nothing was written)"), format!("the form says {said:?}"))?;
    check(said.contains("segment count: 2"), format!("the preview does not count the strings: {said:?}"))?;
    check(!out.exists(), "the preview wrote the file")?;
    Ok(format!("typed {} characters of path; preview reports 2 strings, no file", out.to_string_lossy().chars().count()))
}

fn run_export(app: &App, dir: &Path) -> Result<String, String> {
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed(), format!("the export was refused: {said}"))?;
    check(said.starts_with("Done"), format!("the form says {said:?}"))?;
    check(delivered_path(dir).is_file(), "no file was written")?;
    Ok("Enter".into())
}

fn delivered_bytes(app: &App, dir: &Path) -> Result<String, String> {
    let _ = app;
    let delivered = std::fs::read_to_string(delivered_path(dir)).map_err(|error| error.to_string())?;
    check(
        delivered == STRINGS_DELIVERED,
        format!("the delivered file is not the source with one value replaced:\n{delivered}"),
    )?;
    let source = std::fs::read_to_string(dir.join("project").join("strings.json")).map_err(|error| error.to_string())?;
    check(source == STRINGS, "the project's source file was changed by the export")?;
    Ok(format!("{} bytes; one value differs from the source", delivered.len()))
}

fn close_export_form(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Escape);
        }
        if app.window.get_action_form_open() {
            return Err(format!("{WAIT}the form is still open"));
        }
    }
    app.selftest_flag.set(false);
    Ok("Escape".into())
}

// ---------------------------------------------------------------------------
// H-09: don't let me break tags and placeholders
// ---------------------------------------------------------------------------

/// The rule ids QA raised for the stored segment at `row` of the open file
/// that concern tags or placeholders.
fn markup_findings(app: &App, row: usize) -> Result<Vec<String>, String> {
    let segment = stored(app)?.into_iter().nth(row).ok_or("no such row")?;
    let result = housecat_core::services::qa::run_segment_qa(&database(app), &segment.id, None)
        .map_err(|error| error.to_string())?;
    Ok(result
        .issues
        .iter()
        .map(|issue| issue.rule_id.clone())
        .filter(|rule| rule.contains("tag") || rule.contains("placeholder") || rule.contains("printf") || rule.contains("messageformat"))
        .collect())
}

fn tags_are_counted(app: &App, _dir: &Path) -> Result<String, String> {
    let index = app
        .window
        .get_files()
        .iter()
        .position(|entry| entry.title == "ui.json")
        .ok_or("ui.json is not in the file list")?;
    app.window.invoke_file_chosen(index as i32);
    let hint = app
        .window
        .get_segments()
        .iter()
        .position(|row| row.source_plain == "Press <b>{key}</b> to light the lantern.")
        .ok_or("the hint string is not in the grid")?;
    app.window.invoke_select_row(hint as i32);
    check(app.window.get_tag_counter() == "Tags 0 of 3", format!("the counter says {:?}", app.window.get_tag_counter()))?;
    check(!app.window.get_tags_complete(), "an empty target is shown as complete")?;
    Ok("Tags 0 of 3".into())
}

fn insert_tags_by_key(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_focus_target();
    for expected in ["<b>", "<b>{key}", "<b>{key}</b>"] {
        press(app, Key::F9);
        check(
            app.window.get_target_text() == expected,
            format!("after inserting, the target is {:?}, expected {expected:?}", app.window.get_target_text()),
        )?;
    }
    check(app.window.get_tag_counter() == "Tags 3 of 3", format!("the counter says {:?}", app.window.get_tag_counter()))?;
    check(app.window.get_tags_complete(), "all three are placed but the counter is not marked complete")?;
    type_text(app, "を押して提灯を灯す");
    check(
        app.window.get_target_text() == "<b>{key}</b>を押して提灯を灯す",
        format!("the target is {:?}", app.window.get_target_text()),
    )?;
    let decorations = app.window.get_target_decorations();
    check(
        decorations.row_count() == 3 && decorations.iter().all(|mark| mark.atomic),
        format!("{} marks in the editor, expected 3 atomic ones", decorations.row_count()),
    )?;
    Ok("<b>, {key}, </b> inserted by three key presses, then the sentence typed".into())
}

fn caret_steps_over_a_tag(app: &App, _dir: &Path) -> Result<String, String> {
    // Home, then Right once: the caret must be after "<b>", not inside it.
    chord(app, Key::Control, Key::Home);
    press(app, Key::RightArrow);
    let caret = app.window.get_target_cursor();
    check(caret == 3, format!("one Right from the start put the caret at byte {caret}, expected 3 (after <b>)"))?;
    type_text(app, "X");
    check(
        app.window.get_target_text() == "<b>X{key}</b>を押して提灯を灯す",
        format!("typing landed inside a tag: {:?}", app.window.get_target_text()),
    )?;
    Ok("Right from the start lands after <b>; a typed letter goes between the tags".into())
}

fn backspace_takes_a_tag_whole(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Backspace);
    check(app.window.get_target_text() == "<b>{key}</b>を押して提灯を灯す", "Backspace did not remove the typed letter")?;
    press(app, Key::Backspace);
    check(
        app.window.get_target_text() == "{key}</b>を押して提灯を灯す",
        format!("Backspace after a tag left {:?}", app.window.get_target_text()),
    )?;
    check(app.window.get_tag_counter() == "Tags 2 of 3", format!("the counter says {:?}", app.window.get_tag_counter()))?;
    chord(app, Key::Control, "z");
    check(
        app.window.get_target_text() == "<b>{key}</b>を押して提灯を灯す",
        format!("Ctrl+Z gave {:?}", app.window.get_target_text()),
    )?;
    check(app.window.get_tag_counter() == "Tags 3 of 3", "the counter did not follow the undo")?;
    Ok("one Backspace removed <b> whole (Tags 2 of 3); Ctrl+Z restored it".into())
}

fn tagged_line_is_clean(app: &App, _dir: &Path) -> Result<String, String> {
    let row = app.window.get_current_row().max(0) as usize;
    chord(app, Key::Control, Key::Return);
    let segment = stored(app)?.into_iter().nth(row).ok_or("no such row")?;
    check(
        segment.target == "<b>{key}</b>を押して提灯を灯す" && segment.status == SegmentStatus::Reviewed,
        format!("stored {:?} / {:?}", segment.target, segment.status),
    )?;
    let findings = markup_findings(app, row)?;
    check(findings.is_empty(), format!("QA raised {findings:?} on a line with every tag"))?;
    Ok("stored with all three; no tag or placeholder finding".into())
}

fn missing_placeholder_is_flagged(app: &App, _dir: &Path) -> Result<String, String> {
    let found = app
        .window
        .get_segments()
        .iter()
        .position(|row| row.source_plain == "You found {count} lanterns.")
        .ok_or("the second string is not in the grid")?;
    app.window.invoke_select_row(found as i32);
    app.window.invoke_focus_target();
    type_text(app, "提灯を見つけた");
    check(app.window.get_tag_counter() == "Tags 0 of 1", format!("the counter says {:?}", app.window.get_tag_counter()))?;
    chord(app, Key::Control, "s");
    let findings = markup_findings(app, found)?;
    check(!findings.is_empty(), "QA raised nothing for a line that lost {count}")?;
    Ok(format!("Tags 0 of 1; QA: {}", findings.join(", ")))
}

fn inserting_it_fixes_the_line(app: &App, _dir: &Path) -> Result<String, String> {
    let row = app.window.get_current_row().max(0) as usize;
    press(app, Key::F9);
    check(
        app.window.get_target_text() == "提灯を見つけた{count}",
        format!("the target is {:?}", app.window.get_target_text()),
    )?;
    check(app.window.get_tag_counter() == "Tags 1 of 1" && app.window.get_tags_complete(), "the counter is not complete")?;
    chord(app, Key::Control, Key::Return);
    let findings = markup_findings(app, row)?;
    check(findings.is_empty(), format!("QA still raises {findings:?}"))?;
    Ok("{count} inserted at the caret; Tags 1 of 1; QA clean".into())
}

fn exported_markup_is_whole(app: &App, dir: &Path) -> Result<String, String> {
    let out = dir.join("delivered").join("ui.json");
    let typed = vec![("output_path".to_string(), out.to_string_lossy().to_string())];
    app.workspace.borrow_mut().run_action_with("file_export", &typed, false)?;
    let delivered = std::fs::read_to_string(&out).map_err(|error| error.to_string())?;
    let expected = UI_STRINGS
        .replace("Press <b>{key}</b> to light the lantern.", "<b>{key}</b>を押して提灯を灯す")
        .replace("You found {count} lanterns.", "提灯を見つけた{count}");
    check(delivered == expected, format!("the delivered file is:\n{delivered}"))?;
    Ok("the delivered JSON has <b>{key}</b> and {count} as typed (exported through the registry action, not the form)".into())
}

// ---------------------------------------------------------------------------
// H-03: bring the game's text files in
// ---------------------------------------------------------------------------

const INCOMING_PO: &str = "msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n#: menu.c:12\nmsgid \"New game\"\nmsgstr \"\"\n\n#: menu.c:13\nmsgid \"Load game\"\nmsgstr \"\"\n\n#: menu.c:14\nmsgid \"Quit\"\nmsgstr \"\"\n";
const INCOMING_SRT: &str = "1\n00:00:01,000 --> 00:00:03,000\nおはよう。\n\n2\n00:00:04,000 --> 00:00:06,500\nブリッジは静かだった。\n";
const INCOMING_XLIFF: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n  <file source-language=\"ja\" target-language=\"en\" datatype=\"plaintext\" original=\"chapter.txt\">\n    <body>\n      <trans-unit id=\"a\"><source>港に着いた。</source></trans-unit>\n      <trans-unit id=\"b\"><source>誰も迎えに来なかった。</source></trans-unit>\n      <trans-unit id=\"c\"><source>雨が降っていた。</source></trans-unit>\n    </body>\n  </file>\n</xliff>\n";
/// The same file after the developer's update: `a` is gone, `b` is reworded,
/// `c` is untouched and `d` is new.
const UPDATED_XLIFF: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n  <file source-language=\"ja\" target-language=\"en\" datatype=\"plaintext\" original=\"chapter.txt\">\n    <body>\n      <trans-unit id=\"b\"><source>誰一人、迎えに来なかった。</source></trans-unit>\n      <trans-unit id=\"c\"><source>雨が降っていた。</source></trans-unit>\n      <trans-unit id=\"d\"><source>傘はなかった。</source></trans-unit>\n    </body>\n  </file>\n</xliff>\n";

fn incoming(dir: &Path, name: &str) -> PathBuf {
    dir.join("project").join(name)
}

/// The sources of a project file as the database holds them, in order.
fn stored_sources(app: &App, filename: &str) -> Result<Vec<String>, String> {
    let workspace = app.workspace.borrow();
    let file = workspace
        .files
        .iter()
        .find(|file| file.filename == filename)
        .ok_or_else(|| format!("{filename} is not in the project"))?;
    Ok(SegmentRepository::new(&workspace.database())
        .list_segments_by_file(&file.id)
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|segment| segment.source)
        .collect())
}

pub(crate) fn find_import_command(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Import a file");
    Ok("typed the command's name".into())
}

/// Wait for the form titled `title` to be open, pressing Enter once to
/// choose the palette's match.
/// Wait until the open action form's first field has the keyboard. Its
/// field takes it from a timer once the form is on screen, and keys typed
/// before then go to whatever had the focus before. Reads only, so a step may
/// call it first and be retried.
pub(crate) fn form_ready(app: &App) -> Result<(), String> {
    check(app.window.get_action_form_open(), "the form is not open")?;
    if !app.window.get_action_form_ready() {
        return Err(format!("{WAIT}the form's first field does not have the keyboard yet"));
    }
    Ok(())
}

pub(crate) fn form_opens(app: &App, title: &str) -> Result<(), String> {
    if !app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Return);
        }
        if !app.window.get_action_form_open() {
            return Err(format!("{WAIT}the form has not opened"));
        }
    }
    app.selftest_flag.set(false);
    check(app.window.get_action_form_title() == title, format!("the form is titled {:?}", app.window.get_action_form_title()))
}

fn open_import_form(app: &App, dir: &Path) -> Result<String, String> {
    form_opens(app, "Import a file")?;
    let fields: Vec<String> =
        app.window.get_action_form_fields().iter().map(|field| field.name.to_string()).collect();
    check(fields == ["file_path"], format!("the form asks for {fields:?}"))?;
    std::fs::write(incoming(dir, "menu.po"), INCOMING_PO).map_err(|error| error.to_string())?;
    std::fs::write(incoming(dir, "intro.srt"), INCOMING_SRT).map_err(|error| error.to_string())?;
    std::fs::write(incoming(dir, "chapter.xlf"), INCOMING_XLIFF).map_err(|error| error.to_string())?;
    Ok("one field: file path (the open project is not asked for)".into())
}

/// Replace the form's field with `path` by keys and press Enter; the form
/// must say it is done and the file must hold exactly `expected`.
fn import_by_form(app: &App, dir: &Path, name: &str, expected: &[&str]) -> Result<String, String> {
    form_ready(app)?;
    chord(app, Key::Control, "a");
    type_text(app, &incoming(dir, name).to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed(), format!("the import was refused: {said}"))?;
    check(said.starts_with("Done"), format!("the form says {said:?}"))?;
    let sources = stored_sources(app, name)?;
    check(sources == expected, format!("{name} holds {sources:?}, expected {expected:?}"))?;
    let listed = app
        .window
        .get_files()
        .iter()
        .find(|entry| entry.title == name)
        .map(|entry| entry.detail.to_string())
        .ok_or_else(|| format!("{name} is not in the file list"))?;
    check(listed == format!("{} segments", expected.len()), format!("the file list says {listed:?}"))?;
    Ok(format!("{} strings, in file order", expected.len()))
}

fn import_po(app: &App, dir: &Path) -> Result<String, String> {
    import_by_form(app, dir, "menu.po", &["New game", "Load game", "Quit"])
}

fn import_srt(app: &App, dir: &Path) -> Result<String, String> {
    import_by_form(app, dir, "intro.srt", &["おはよう。", "ブリッジは静かだった。"])
}

fn import_xliff(app: &App, dir: &Path) -> Result<String, String> {
    import_by_form(app, dir, "chapter.xlf", &["港に着いた。", "誰も迎えに来なかった。", "雨が降っていた。"])
}

fn import_missing_file(app: &App, dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    let before = app.window.get_files().row_count();
    chord(app, Key::Control, "a");
    type_text(app, &incoming(dir, "not-there.po").to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(app.window.get_action_form_failed(), format!("a missing file was accepted: {said}"))?;
    check(!said.trim().is_empty(), "the refusal says nothing")?;
    check(app.window.get_files().row_count() == before, "a refused import added a file")?;
    Ok(said.lines().next().unwrap_or_default().chars().take(160).collect())
}

fn close_import_form(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Escape);
        }
        if app.window.get_action_form_open() {
            return Err(format!("{WAIT}the form is still open"));
        }
    }
    app.selftest_flag.set(false);
    let titles: Vec<String> = app.window.get_files().iter().map(|entry| entry.title.to_string()).collect();
    for name in ["menu.po", "intro.srt", "chapter.xlf"] {
        check(titles.iter().any(|title| title == name), format!("{name} is missing from {titles:?}"))?;
    }
    check(titles.len() == 6, format!("{} files listed, expected 6", titles.len()))?;
    Ok(format!("{} files in the project", titles.len()))
}

// ---------------------------------------------------------------------------
// H-05: update the source without losing my work
// ---------------------------------------------------------------------------

pub(crate) fn open_named_file(app: &App, name: &str) -> Result<(), String> {
    let index = app
        .window
        .get_files()
        .iter()
        .position(|entry| entry.title == name)
        .ok_or_else(|| format!("{name} is not in the file list"))?;
    app.window.invoke_file_chosen(index as i32);
    Ok(())
}

fn translate_two_units(app: &App, _dir: &Path) -> Result<String, String> {
    open_named_file(app, "chapter.xlf")?;
    app.window.invoke_select_row(0);
    app.window.invoke_focus_target();
    type_text(app, "We reached the harbour.");
    chord(app, Key::Control, Key::Return);
    check(app.window.get_current_row() == 1, "confirming did not move to the second line")?;
    type_text(app, "Nobody came to meet us.");
    chord(app, Key::Control, Key::Return);
    let stored = stored(app)?;
    check(
        stored[0].target == "We reached the harbour." && stored[0].status == SegmentStatus::Reviewed,
        format!("line 1 is {:?} / {:?}", stored[0].target, stored[0].status),
    )?;
    check(
        stored[1].target == "Nobody came to meet us." && stored[1].status == SegmentStatus::Reviewed,
        format!("line 2 is {:?} / {:?}", stored[1].target, stored[1].status),
    )?;
    check(stored[2].target.is_empty(), "line 3 was touched")?;
    Ok("lines a and b reviewed; c untranslated".into())
}

fn change_the_source(app: &App, dir: &Path) -> Result<String, String> {
    press(app, Key::Escape);
    std::fs::write(incoming(dir, "chapter.xlf"), UPDATED_XLIFF).map_err(|error| error.to_string())?;
    Ok("a removed, b reworded, c untouched, d added (written by the test, as the game's developer would)".into())
}

fn find_reimport_command(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Reimport a file");
    Ok("typed the command's name".into())
}

fn run_reimport(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Return);
    Ok("Enter".into())
}

fn reimport_kept_the_work(app: &App, _dir: &Path) -> Result<String, String> {
    let segments = stored(app)?;
    let sources: Vec<&str> = segments.iter().map(|segment| segment.source.as_str()).collect();
    if sources.contains(&"港に着いた。") {
        return Err(format!("{WAIT}the reimport has not run yet"));
    }
    check(
        sources == ["誰一人、迎えに来なかった。", "雨が降っていた。", "傘はなかった。"],
        format!("after the reimport the file holds {sources:?}"),
    )?;
    let reworded = &segments[0];
    check(
        reworded.target == "Nobody came to meet us.",
        format!("the reworded line lost its translation: {:?}", reworded.target),
    )?;
    check(
        reworded.status == SegmentStatus::Rejected,
        format!("the reworded line is {:?}, expected it flagged for review", reworded.status),
    )?;
    check(segments[1].target.is_empty() && segments[1].status == SegmentStatus::Draft, "the untouched line changed")?;
    check(segments[2].target.is_empty(), "the new line arrived with a translation")?;
    let rows = app.window.get_segments().row_count();
    check(rows == 3, format!("the grid shows {rows} rows"))?;
    check(
        status_bar(app).iter().any(|item| item == "1 to review"),
        format!("the status bar does not say a line needs review: {:?}", status_bar(app)),
    )?;
    let set_aside = file_io::list_set_aside(&database(app), reworded.file_id).map_err(|error| error.to_string())?;
    check(set_aside.len() == 1, format!("{} segments set aside, expected the removed line", set_aside.len()))?;
    Ok("b kept its translation and is flagged; c untouched; d new; a set aside, not lost".into())
}

fn find_restore_command(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Restore segments set aside by reimport");
    Ok("typed the command's name".into())
}

fn run_restore(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Return);
    Ok("Enter".into())
}

fn restored_line_is_whole(app: &App, _dir: &Path) -> Result<String, String> {
    let segments = stored(app)?;
    if segments.len() < 4 {
        return Err(format!("{WAIT}the restore has not run yet"));
    }
    check(segments.len() == 4, format!("{} segments after the restore", segments.len()))?;
    let back = segments.last().ok_or("no last segment")?;
    check(back.source == "港に着いた。", format!("the last line is {:?}", back.source))?;
    check(
        back.target == "We reached the harbour." && back.status == SegmentStatus::Reviewed,
        format!("it came back as {:?} / {:?}", back.target, back.status),
    )?;
    let rows = app.window.get_segments().row_count();
    check(rows == 4, format!("the grid shows {rows} rows"))?;
    let row = app.window.get_segments().row_data(3).ok_or("no fourth row")?;
    check(row.target == "We reached the harbour.", format!("the grid shows {:?}", row.target))?;
    let left = file_io::list_set_aside(&database(app), back.file_id).map_err(|error| error.to_string())?;
    check(left.is_empty(), "the line is still listed as set aside")?;
    Ok("back at the end of the file, reviewed, with its translation".into())
}

// ---------------------------------------------------------------------------
// H-19: keep a card for each character
// ---------------------------------------------------------------------------

/// A V2 card as SillyTavern writes one: the fields repeated at the top level
/// for V1 readers, four-space indentation, and things HouseCat has no field
/// for: `extensions`, a `character_book`, unknown keys in and beside `data`,
/// an escape and a number written the long way.
const MIKA_CARD: &str = r#"{
    "name": "Mika",
    "description": "Second-year. Sora's oldest friend.",
    "personality": "Brash, quick, teases Sora.",
    "mes_example": "<START>\n{{char}}: 考えすぎだって！",
    "fav": false,
    "talkativeness": "0.5",
    "spec": "chara_card_v2",
    "spec_version": "2.0",
    "data": {
        "name": "Mika",
        "description": "Second-year. Sora's oldest friend.",
        "personality": "Brash, quick, teases Sora.",
        "mes_example": "<START>\n{{char}}: 考えすぎだって！",
        "creator_notes": "café scenes only",
        "tags": ["lantern-street", "lead"],
        "extensions": {
            "depth_prompt": { "depth": 4, "prompt": "Stay terse.", "role": "system" },
            "world": "Lantern Street"
        },
        "character_book": {
            "name": "Lantern Street",
            "entries": [
                { "keys": ["Sora"], "content": "Mika's oldest friend.", "enabled": true, "insertion_order": 100 },
                { "keys": ["festival"], "content": "Held on the last night of summer.", "enabled": true, "insertion_order": 1.0e2 }
            ]
        },
        "x_studio_build": 7,
        "nickname": null
    }
}
"#;
const MIKA_PERSONALITY: &str = "Brash, quick, teases Sora.";
const MIKA_ADDED: &str = " Avoids keigo, uses じゃん.";
const MIKA_NOTE: &str = "Added: avoids keigo, uses じゃん.";
/// The card inside the PNG fixture.
const SORA_CARD: &str = r#"{"spec":"chara_card_v2","spec_version":"2.0","data":{"name":"Sora","description":"Quiet first-year.","personality":"Soft-spoken, drops sentence endings.","extensions":{"depth_prompt":{"depth":2,"prompt":"Trail off."}},"x_studio_build":7}}"#;
const SORA_ADDED: &str = " Reads on the roof.";

fn cards_dir(dir: &Path) -> PathBuf {
    dir.join("cards")
}

/// Hold Control and Shift, press `key`, release all three.
pub(crate) fn control_shift(app: &App, key: &str) {
    let control: SharedString = Key::Control.into();
    let shift: SharedString = Key::Shift.into();
    let seen_before = app.window.get_last_key_count();
    key_event(app, control.clone(), true);
    key_event(app, shift.clone(), true);
    key_event(app, key.into(), true);
    let reached = app.window.get_last_key_count() != seen_before;
    let control_seen = reached.then(|| app.window.get_last_key_control());
    foreground::record_control_chord(&format!("Shift+{key}"), reached, control_seen);
    key_event(app, key.into(), false);
    key_event(app, shift, false);
    key_event(app, control, false);
}

fn view_focus(app: &App) -> String {
    app.window.get_characters_focus().to_string()
}

/// Press Tab until the view's control called `wanted` has the keyboard, at
/// most `limit` times. Returns the named controls passed on the way,
/// `wanted` included; a stop with no name (a button) is recorded as "".
fn tab_to(app: &App, wanted: &str, limit: usize) -> Result<Vec<String>, String> {
    let mut passed = Vec::new();
    for _ in 0..limit {
        press(app, Key::Tab);
        passed.push(view_focus(app));
        if passed.last().is_some_and(|name| name == wanted) {
            return Ok(passed);
        }
    }
    Err(format!("{limit} Tab presses did not reach {wanted}; they passed {passed:?}"))
}

/// The self-test project's cards as the database holds them.
fn stored_cards(app: &App) -> Result<Vec<housecat_core::models::CharacterCard>, String> {
    let workspace = app.workspace.borrow();
    let project = workspace.current_project().ok_or("no project is open")?;
    housecat_core::db::CharacterCardRepository::new(&workspace.database())
        .list_cards(&project.id)
        .map_err(|error| error.to_string())
}

fn stored_card(app: &App, name: &str) -> Result<housecat_core::models::CharacterCard, String> {
    stored_cards(app)?
        .into_iter()
        .find(|card| card.data.name == name)
        .ok_or_else(|| format!("no card named {name} is stored"))
}

fn stored_revisions(app: &App, name: &str) -> Result<Vec<(u32, Option<String>)>, String> {
    let card = stored_card(app, name)?;
    Ok(housecat_core::db::CharacterCardRepository::new(&database(app))
        .list_revisions(&card.id)
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|revision| (revision.revision, revision.note))
        .collect())
}

/// Focus the export field by its shortcut, replace what is in it with `path`
/// and press Enter. Returns what the view said.
fn export_by_keys(app: &App, path: &Path) -> Result<String, String> {
    chord(app, Key::Control, "e");
    check(view_focus(app) == "export-path", format!("Ctrl+E left the keyboard on {:?}", view_focus(app)))?;
    chord(app, Key::Control, "a");
    type_text(app, &path.to_string_lossy());
    check(
        app.window.get_card_export_path() == path.to_string_lossy().as_ref(),
        format!("the export field holds {:?}", app.window.get_card_export_path()),
    )?;
    press(app, Key::Return);
    let said = app.window.get_card_export_result().to_string();
    check(!app.window.get_card_export_failed(), format!("the export was refused: {said}"))?;
    check(path.is_file(), format!("no file was written; the view says {said:?}"))?;
    Ok(said)
}

fn open_characters(app: &App, _dir: &Path) -> Result<String, String> {
    // Leave the target editor first, as a person would.
    press(app, Key::Escape);
    check(!app.window.get_characters_open(), "the Characters view was open before it was asked for")?;
    control_shift(app, "C");
    check(app.window.get_characters_open(), "Ctrl+Shift+C did not open the Characters view")?;
    check(app.window.get_cards().row_count() == 0, "a project with no cards lists some")?;
    check(stored_cards(app)?.is_empty(), "the database already holds cards")?;
    check(view_focus(app) == "cards", format!("the keyboard is on {:?}, expected the card list", view_focus(app)))?;
    Ok("an empty card list with the keyboard on it".into())
}

fn open_palette_in_view(app: &App, _dir: &Path) -> Result<String, String> {
    // No Escape first: in this view Escape goes back to the translation.
    chord(app, Key::Control, "k");
    Ok("Ctrl+K".into())
}

fn find_card_import_command(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Import a character card");
    Ok("typed the command's name".into())
}

fn open_card_import_form(app: &App, dir: &Path) -> Result<String, String> {
    form_opens(app, "Import a character card")?;
    let fields: Vec<String> =
        app.window.get_action_form_fields().iter().map(|field| field.name.to_string()).collect();
    check(fields == ["path"], format!("the form asks for {fields:?}"))?;
    std::fs::create_dir_all(cards_dir(dir)).map_err(|error| error.to_string())?;
    std::fs::write(cards_dir(dir).join("mika.json"), MIKA_CARD).map_err(|error| error.to_string())?;
    Ok("one field: path (the open project is not asked for)".into())
}

fn import_json_card(app: &App, dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    type_text(app, &cards_dir(dir).join("mika.json").to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed(), format!("the import was refused: {said}"))?;
    check(said.starts_with("Done"), format!("the form says {said:?}"))?;
    let card = stored_card(app, "Mika")?;
    check(card.revision == 1, format!("the imported card is at revision {}", card.revision))?;
    check(card.data.personality == MIKA_PERSONALITY, format!("stored personality {:?}", card.data.personality))?;
    check(card.data.creator_notes == "café scenes only", format!("stored notes {:?}", card.data.creator_notes))?;
    check(
        card.data.extensions.contains_key("depth_prompt") && card.data.extra.contains_key("character_book"),
        "the extensions or the character book were not stored",
    )?;
    check(app.window.get_characters_open(), "the Characters view is not showing after the import")?;
    check(app.card_names() == ["Mika"], format!("the view lists {:?}", app.card_names()))?;
    let row = app.window.get_cards().row_data(0).ok_or("no card row")?;
    check(row.detail == "r1 · imported from JSON", format!("the card row says {:?}", row.detail))?;
    check(app.window.get_card_fields().personality == MIKA_PERSONALITY, "the editor does not show the card")?;
    let kept = app.window.get_card_kept().to_string();
    check(
        kept == "extensions.depth_prompt · extensions.world · character_book (2 entries) · 2 unknown keys",
        format!("the view says it keeps {kept:?}"),
    )?;
    Ok(format!("Mika, r1; kept as imported: {kept}"))
}

fn close_card_form(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Escape);
        }
        if app.window.get_action_form_open() {
            return Err(format!("{WAIT}the form is still open"));
        }
    }
    app.selftest_flag.set(false);
    check(app.window.get_characters_open(), "closing the form also closed the Characters view")?;
    if view_focus(app) != "cards" {
        return Err(format!("{WAIT}the keyboard is on {:?}, not the card list", view_focus(app)));
    }
    Ok("Escape; the view stays, with the keyboard on the card list".into())
}

/// The form was opened from the Import card button, so closing it gives the
/// keyboard back to that button, not to the list.
fn close_card_form_from_the_button(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Escape);
        }
        if app.window.get_action_form_open() {
            return Err(format!("{WAIT}the form is still open"));
        }
    }
    app.selftest_flag.set(false);
    check(app.window.get_characters_open(), "closing the form also closed the Characters view")?;
    Ok("Escape".into())
}

fn focus_returned_to_the_button(app: &App, _dir: &Path) -> Result<String, String> {
    check(view_focus(app).is_empty(), format!("the keyboard is on {:?}, expected a button", view_focus(app)))?;
    press(app, Key::Backtab);
    check(view_focus(app).is_empty(), format!("one Shift+Tab landed on {:?}, expected New card", view_focus(app)))?;
    press(app, Key::Backtab);
    check(view_focus(app) == "cards", format!("two Shift+Tabs landed on {:?}, expected the card list", view_focus(app)))?;
    Ok("Shift+Tab, Shift+Tab: New card, then the card list".into())
}

fn export_untouched_card(app: &App, dir: &Path) -> Result<String, String> {
    let out = cards_dir(dir).join("mika-untouched.json");
    let said = export_by_keys(app, &out)?;
    let written = std::fs::read(&out).map_err(|error| error.to_string())?;
    check(
        written == MIKA_CARD.as_bytes(),
        format!("the export is not the imported file ({} bytes against {})", written.len(), MIKA_CARD.len()),
    )?;
    let source = std::fs::read(cards_dir(dir).join("mika.json")).map_err(|error| error.to_string())?;
    check(source == MIKA_CARD.as_bytes(), "the import or the export changed the source file")?;
    check(said.contains("byte for byte"), format!("the view says {said:?}"))?;
    Ok(format!("{} bytes, identical to the source; the view says: {said}", written.len()))
}

fn edit_personality(app: &App, _dir: &Path) -> Result<String, String> {
    control_shift(app, "C");
    check(view_focus(app) == "cards", format!("Ctrl+Shift+C left the keyboard on {:?}", view_focus(app)))?;
    press(app, Key::Return);
    check(view_focus(app) == "name", format!("Enter on the card left the keyboard on {:?}", view_focus(app)))?;
    let passed = tab_to(app, "personality", 6)?;
    check(passed == ["tags", "description", "personality"], format!("Tab from Name passed {passed:?}"))?;
    chord(app, Key::Control, Key::End);
    type_text(app, MIKA_ADDED);
    let shown = app.window.get_card_fields().personality.to_string();
    check(shown == format!("{MIKA_PERSONALITY}{MIKA_ADDED}"), format!("the field holds {shown:?}"))?;
    let card = stored_card(app, "Mika")?;
    check(card.revision == 1 && card.data.personality == MIKA_PERSONALITY, "the edit was stored before it was saved")?;
    Ok("Enter, Tab ×3, Ctrl+End, then the sentence typed".into())
}

fn save_with_a_note(app: &App, _dir: &Path) -> Result<String, String> {
    let passed = tab_to(app, "note", 14)?;
    let expected = [
        "mes_example",
        "creator_notes",
        "scenario",
        "first_mes",
        "system_prompt",
        "post_history_instructions",
        "creator",
        "character_version",
        "note",
    ];
    check(passed == expected, format!("Tab from Personality passed {passed:?}"))?;
    check(app.window.get_card_save_label() == "Save as r2", format!("the button says {:?}", app.window.get_card_save_label()))?;
    type_text(app, MIKA_NOTE);
    check(app.window.get_card_save_note() == MIKA_NOTE, format!("the note field holds {:?}", app.window.get_card_save_note()))?;
    press(app, Key::Return);
    let said = app.window.get_card_save_result().to_string();
    check(!app.window.get_card_save_failed(), format!("the save was refused: {said}"))?;
    check(said.starts_with("Saved as r2"), format!("the view says {said:?}"))?;
    Ok(format!("{} Tab stops, the note typed, Enter: {said}", passed.len()))
}

fn revision_two_is_stored(app: &App, _dir: &Path) -> Result<String, String> {
    let card = stored_card(app, "Mika")?;
    check(card.revision == 2, format!("the card is at revision {}", card.revision))?;
    check(
        card.data.personality == format!("{MIKA_PERSONALITY}{MIKA_ADDED}"),
        format!("stored personality {:?}", card.data.personality),
    )?;
    check(
        card.data.extensions.contains_key("depth_prompt")
            && card.data.extra.get("x_studio_build") == Some(&serde_json::json!(7))
            && card.data.tags == ["lantern-street", "lead"],
        "the save lost a field it was not asked to change",
    )?;
    let revisions = stored_revisions(app, "Mika")?;
    check(
        revisions == [(2, Some(MIKA_NOTE.to_string())), (1, None)],
        format!("the stored revisions are {revisions:?}"),
    )?;
    let listed: Vec<String> = app.window.get_card_revisions().iter().map(|entry| entry.title.to_string()).collect();
    check(
        listed == [format!("r2  {MIKA_NOTE}"), "r1  First revision".to_string()],
        format!("the revision list shows {listed:?}"),
    )?;
    check(app.window.get_card_revision() == "r2", format!("the title says {:?}", app.window.get_card_revision()))?;
    check(app.window.get_card_save_label() == "Save as r3", format!("the button says {:?}", app.window.get_card_save_label()))?;
    check(app.window.get_card_save_note().is_empty(), "the note field was not cleared")?;
    let row = app.window.get_cards().row_data(0).ok_or("no card row")?;
    check(row.detail == "r2 · imported from JSON", format!("the card row says {:?}", row.detail))?;
    Ok(format!("r2 \"{MIKA_NOTE}\" above r1; every other field as imported"))
}

fn saving_nothing_makes_no_revision(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, "s");
    let said = app.window.get_card_save_result().to_string();
    check(said.starts_with("Nothing has changed since r2"), format!("the view says {said:?}"))?;
    let revisions = stored_revisions(app, "Mika")?;
    check(revisions.len() == 2, format!("{} revisions after saving nothing", revisions.len()))?;
    Ok(format!("Ctrl+S: {said}"))
}

fn compare_shows_the_edit(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, "r");
    check(view_focus(app) == "revisions", format!("Ctrl+R left the keyboard on {:?}", view_focus(app)))?;
    check(app.window.get_current_card_revision() == 0, "the newest revision is not the one selected")?;
    check(
        app.window.get_card_compare_label() == "Compare r1 and r2",
        format!("the button says {:?}", app.window.get_card_compare_label()),
    )?;
    // Down and back up: the selection moves by keys, and r1 has nothing before it.
    press(app, Key::DownArrow);
    check(app.window.get_current_card_revision() == 1, "Down did not move to r1")?;
    check(app.window.get_card_compare_label().is_empty(), "r1 offers a compare with nothing")?;
    press(app, Key::UpArrow);
    press(app, Key::Return);
    let rows: Vec<(String, String, String)> = app
        .window
        .get_card_differences()
        .iter()
        .map(|row| (row.field.to_string(), row.before.to_string(), row.after.to_string()))
        .collect();
    check(
        rows == [("personality".to_string(), MIKA_PERSONALITY.to_string(), format!("{MIKA_PERSONALITY}{MIKA_ADDED}"))],
        format!("the compare shows {rows:?}"),
    )?;
    let title = app.window.get_card_compare_title().to_string();
    check(title == "r1 → r2: 1 field differs", format!("the compare is titled {title:?}"))?;
    Ok(format!("{title}: personality"))
}

fn export_edited_card(app: &App, dir: &Path) -> Result<String, String> {
    let out = cards_dir(dir).join("mika-edited.json");
    let said = export_by_keys(app, &out)?;
    let written = std::fs::read_to_string(&out).map_err(|error| error.to_string())?;
    // The imported text with the one value replaced, in `data` and in its
    // top-level copy. Everything else is the other tool's bytes.
    let was = format!("\"{MIKA_PERSONALITY}\"");
    let now = format!("\"{MIKA_PERSONALITY}{MIKA_ADDED}\"");
    check(MIKA_CARD.matches(&was).count() == 2, "the fixture does not hold the value twice")?;
    check(
        written == MIKA_CARD.replace(&was, &now),
        format!("the edited export is not the source with one value replaced:\n{written}"),
    )?;
    // The same, as values: only `personality` differs, and nothing HouseCat
    // does not know was dropped or added.
    let source: serde_json::Value = serde_json::from_str(MIKA_CARD).map_err(|error| error.to_string())?;
    let exported: serde_json::Value = serde_json::from_str(&written).map_err(|error| error.to_string())?;
    let mut expected = source.clone();
    expected["personality"] = serde_json::json!(format!("{MIKA_PERSONALITY}{MIKA_ADDED}"));
    expected["data"]["personality"] = expected["personality"].clone();
    check(exported == expected, "the edited export differs from the source in more than the edited field")?;
    for kept in ["extensions", "character_book", "x_studio_build", "nickname"] {
        check(exported["data"].get(kept) == source["data"].get(kept), format!("{kept} was not kept"))?;
    }
    check(
        exported["fav"] == source["fav"] && exported["talkativeness"] == source["talkativeness"],
        "a top-level key was not kept",
    )?;
    check(!written.contains("housecat"), "HouseCat's own record leaked into the export")?;
    check(said.contains("only the edited fields changed"), format!("the view says {said:?}"))?;
    Ok(format!("{} bytes: the source with \"personality\" replaced in both places; {said}", written.len()))
}

/// A card PNG: a real 2×2 image with a comment chunk, and the card embedded
/// by the same core function a PNG export uses.
fn write_png_card(path: &Path) -> Result<Vec<u8>, String> {
    let mut plain = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut plain, 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .add_text_chunk("Comment".to_string(), "painted in a hurry".to_string())
            .map_err(|error| error.to_string())?;
        let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
        writer
            .write_image_data(&[200, 80, 60, 255, 60, 200, 80, 255, 80, 60, 200, 255, 20, 20, 20, 255])
            .map_err(|error| error.to_string())?;
    }
    let card = housecat_core::parser::parse_card_json(SORA_CARD).map_err(|error| error.to_string())?;
    let bytes = housecat_core::parser::embed_card_in_png(&plain, &card).map_err(|error| error.to_string())?;
    std::fs::write(path, &bytes).map_err(|error| error.to_string())?;
    Ok(bytes)
}

/// The chunks of a PNG that are not a character card: type and data.
fn image_chunks(png: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut at = 8;
    while at + 12 <= png.len() {
        let length = u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]) as usize;
        if at + 12 + length > png.len() {
            break;
        }
        let kind = String::from_utf8_lossy(&png[at + 4..at + 8]).to_string();
        let data = png[at + 8..at + 8 + length].to_vec();
        if !(kind == "tEXt" && (data.starts_with(b"chara\0") || data.starts_with(b"ccv3\0"))) {
            found.push((kind, data));
        }
        at += 12 + length;
    }
    found
}

/// Tab from the card list to the Import card button and press Enter. The
/// path is typed in the next step, once the form's field has the keyboard.
fn open_import_from_the_button(app: &App, dir: &Path) -> Result<String, String> {
    let source = cards_dir(dir).join("sora.png");
    if !app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            write_png_card(&source)?;
            control_shift(app, "C");
            check(view_focus(app) == "cards", format!("the keyboard is on {:?}", view_focus(app)))?;
            // New card, then Import card: two stops after the list.
            press(app, Key::Tab);
            press(app, Key::Tab);
            check(
                view_focus(app).is_empty(),
                format!("two Tabs from the list landed on {:?}, expected a button", view_focus(app)),
            )?;
            press(app, Key::Return);
        }
        if !app.window.get_action_form_open() {
            return Err(format!("{WAIT}the import form has not opened"));
        }
    }
    if !app.selftest_flag.replace(false) {
        return Err("the import form was open before Import card was pressed".into());
    }
    check(
        app.window.get_action_form_title() == "Import a character card",
        format!("Enter on the second button opened {:?}", app.window.get_action_form_title()),
    )?;
    Ok("Tab, Tab, Enter: the import form".into())
}

fn import_png_card(app: &App, dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    let source = cards_dir(dir).join("sora.png");
    type_text(app, &source.to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed(), format!("the import was refused: {said}"))?;
    check(said.starts_with("Done"), format!("the form says {said:?}"))?;
    let card = stored_card(app, "Sora")?;
    check(card.revision == 1, format!("the PNG card is at revision {}", card.revision))?;
    check(
        card.avatar_path.as_deref() == Some(source.to_string_lossy().as_ref()),
        format!("the card's avatar is {:?}", card.avatar_path),
    )?;
    check(card.data.extra.contains_key("x_studio_build"), "the PNG card's unknown key was not stored")?;
    check(app.card_names() == ["Mika", "Sora"], format!("the view lists {:?}", app.card_names()))?;
    check(app.window.get_card_title() == "Sora", format!("the editor shows {:?}", app.window.get_card_title()))?;
    let row = app.window.get_cards().row_data(1).ok_or("no second card row")?;
    check(row.detail == "r1 · imported from PNG", format!("the card row says {:?}", row.detail))?;
    Ok("the path typed, Enter: Sora, r1, its file as the avatar".into())
}

fn export_untouched_png(app: &App, dir: &Path) -> Result<String, String> {
    let out = cards_dir(dir).join("sora-untouched.png");
    let said = export_by_keys(app, &out)?;
    let source = std::fs::read(cards_dir(dir).join("sora.png")).map_err(|error| error.to_string())?;
    let written = std::fs::read(&out).map_err(|error| error.to_string())?;
    check(
        written == source,
        format!("the PNG export is not the imported file ({} bytes against {})", written.len(), source.len()),
    )?;
    check(said.contains("byte for byte"), format!("the view says {said:?}"))?;
    Ok(format!("{} bytes, identical to the source", written.len()))
}

fn export_edited_png(app: &App, dir: &Path) -> Result<String, String> {
    control_shift(app, "C");
    press(app, Key::Return);
    let passed = tab_to(app, "description", 4)?;
    check(passed == ["tags", "description"], format!("Tab from Name passed {passed:?}"))?;
    chord(app, Key::Control, Key::End);
    type_text(app, SORA_ADDED);
    chord(app, Key::Control, "s");
    let saved = app.window.get_card_save_result().to_string();
    check(!app.window.get_card_save_failed() && saved.starts_with("Saved as r2"), format!("the view says {saved:?}"))?;
    let revisions = stored_revisions(app, "Sora")?;
    check(revisions == [(2, None), (1, None)], format!("the stored revisions are {revisions:?}"))?;

    let out = cards_dir(dir).join("sora-edited.png");
    let said = export_by_keys(app, &out)?;
    let source = std::fs::read(cards_dir(dir).join("sora.png")).map_err(|error| error.to_string())?;
    let written = std::fs::read(&out).map_err(|error| error.to_string())?;
    check(written != source, "the edited PNG is the unedited file")?;
    let kept = image_chunks(&written);
    check(kept == image_chunks(&source), "a chunk that is not the card changed")?;
    let kinds: Vec<&str> = kept.iter().map(|(kind, _)| kind.as_str()).collect();
    check(
        kinds.first() == Some(&"IHDR") && kinds.contains(&"IDAT") && kinds.contains(&"tEXt") && kinds.last() == Some(&"IEND"),
        format!("the image chunks are {kinds:?}"),
    )?;
    let held = housecat_core::parser::extract_card_from_png(&written).map_err(|error| error.to_string())?;
    check(
        held.description == format!("Quiet first-year.{SORA_ADDED}"),
        format!("the PNG holds description {:?}", held.description),
    )?;
    check(
        held.personality == "Soft-spoken, drops sentence endings."
            && held.extensions.get("depth_prompt").and_then(|prompt| prompt.get("prompt"))
                == Some(&serde_json::json!("Trail off."))
            && held.extra.get("x_studio_build") == Some(&serde_json::json!(7))
            && !held.extensions.contains_key("housecat"),
        "the PNG's card lost a field, or carries HouseCat's own record",
    )?;
    Ok(format!(
        "chunks {} kept byte for byte; the card inside has the edit and its unknown fields; {said}",
        kinds.join(" ")
    ))
}

fn escape_returns_to_translation(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_characters_open() {
        if !app.selftest_flag.replace(true) {
            control_shift(app, "C");
            press(app, Key::Return);
            check(view_focus(app) == "name", format!("the keyboard is on {:?}", view_focus(app)))?;
            press(app, Key::End);
            type_text(app, "x");
            press(app, Key::Escape);
            check(app.window.get_characters_open(), "Escape left the view with an unsaved edit")?;
            let said = app.window.get_card_save_result().to_string();
            check(app.window.get_card_save_failed() && said.contains("not saved"), format!("the view says {said:?}"))?;
            press(app, Key::Backspace);
            press(app, Key::Escape);
        }
        if app.window.get_characters_open() {
            return Err(format!("{WAIT}the Characters view is still open"));
        }
    }
    app.selftest_flag.set(false);
    let card = stored_card(app, "Sora")?;
    check(card.revision == 2 && card.data.name == "Sora", "the refused Escape or the undone edit changed the card")?;
    if !app.window.get_grid_focused() {
        return Err(format!("{WAIT}the segment grid does not have the keyboard"));
    }
    Ok("refused with one unsaved letter; after Backspace, Escape goes back to the grid".into())
}

// ---------------------------------------------------------------------------
// H-15: use the client's glossary
// H-16: catch my mistakes before delivery
// ---------------------------------------------------------------------------

/// Three lines about a harbour at night. 提灯 is the client's term.
const HARBOUR: &str = "提灯を灯した。\n提灯は消えた。\n港は静かだった。\n";
const HARBOUR_LINES: usize = 3;
/// The client's termbase: 提灯 is "lantern", and "lamp" is forbidden for it.
const CLIENT_TBX: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tbx type=\"TBX-Basic\">\n  <body>\n    <termEntry>\n      <langSet xml:lang=\"ja\"><tig><term>提灯</term></tig></langSet>\n      <langSet xml:lang=\"en\">\n        <tig><term>lantern</term><termNote type=\"administrativeStatus\">preferredTerm-admn-sts</termNote></tig>\n        <tig><term>lamp</term><termNote type=\"administrativeStatus\">forbiddenTerm-admn-sts</termNote></tig>\n      </langSet>\n    </termEntry>\n  </body>\n</tbx>\n";
const IGNORE_REASON: &str = "House style: captions take no full stop";

fn tbx_path(dir: &Path) -> PathBuf {
    dir.join("glossary").join("client.tbx")
}

/// The one glossary the self-test made, from the database.
fn client_glossary(app: &App) -> Result<housecat_core::models::Glossary, String> {
    let glossaries = housecat_core::db::GlossaryRepository::new(&database(app))
        .list_glossaries()
        .map_err(|error| error.to_string())?;
    glossaries.into_iter().find(|glossary| glossary.name == "Client").ok_or_else(|| "no glossary named Client in the database".to_string())
}

/// What core finds on the stored line at `row` of the open file.
fn stored_findings(app: &App, row: usize) -> Result<Vec<housecat_core::services::qa_review::Finding>, String> {
    let segment = stored(app)?.into_iter().nth(row).ok_or("no such row")?;
    housecat_core::services::qa_review::segment_findings(&database(app), &segment.id, None).map_err(|error| error.to_string())
}

fn seed_harbour(app: &App, dir: &Path) -> Result<String, String> {
    let project = app.workspace.borrow().current_project().map(|project| project.id).ok_or("no project is open")?;
    let path = dir.join("project").join("harbour.txt");
    std::fs::write(&path, HARBOUR).map_err(|error| error.to_string())?;
    file_io::import_file(&database(app), project, &path, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    std::fs::create_dir_all(dir.join("glossary")).map_err(|error| error.to_string())?;
    std::fs::write(tbx_path(dir), CLIENT_TBX).map_err(|error| error.to_string())?;
    // Choosing the open project again reads its files, the new one included.
    app.window.invoke_project_chosen(app.window.get_current_project());
    open_named_file(app, "harbour.txt")?;
    let rows = app.window.get_segments().row_count();
    check(rows == HARBOUR_LINES, format!("{rows} rows in harbour.txt, expected {HARBOUR_LINES}"))?;
    check(app.window.get_glossary_terms().row_count() == 0, "terms are listed before any glossary is linked")?;
    app.window.invoke_focus_grid();
    Ok("harbour.txt and the client's TBX file (seeded: the window cannot import a file by itself yet)".into())
}

fn find_glossary_create(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Create a glossary");
    Ok("typed the command's name".into())
}

/// Wait for the form titled `title` and check what it asks for. The typing
/// is the next step: the first field takes the keyboard a tick after the
/// form is on screen.
fn form_asks(app: &App, title: &str, wanted: &[&str]) -> Result<String, String> {
    form_opens(app, title)?;
    let fields: Vec<String> = app.window.get_action_form_fields().iter().map(|field| field.name.to_string()).collect();
    check(fields == wanted, format!("the form asks for {fields:?}"))?;
    Ok(format!("Enter: the form asks for {}", wanted.join(", ")))
}

fn open_glossary_create_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_asks(app, "Create a glossary", &["name", "source_lang", "target_lang"])
}

fn open_tbx_import_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_asks(app, "Import a TBX file into a glossary", &["glossary_id", "file_path"])
}

fn open_glossary_link_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_asks(app, "Link a glossary to a project", &["glossary_id", "priority"])
}

fn create_glossary_by_form(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Client");
    press(app, Key::Tab);
    type_text(app, "ja");
    press(app, Key::Tab);
    type_text(app, "en");
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    let glossary = client_glossary(app)?;
    check(
        glossary.source_lang.as_str() == "ja" && glossary.target_lang.as_str() == "en",
        format!("the glossary is {} → {}", glossary.source_lang.as_str(), glossary.target_lang.as_str()),
    )?;
    Ok(format!("name, Tab, ja, Tab, en, Enter: glossary {} in the database", glossary.id))
}

fn find_tbx_import(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Import a TBX file into a glossary");
    Ok("typed the command's name".into())
}

fn import_tbx_by_form(app: &App, dir: &Path) -> Result<String, String> {
    let glossary = client_glossary(app)?;
    // The id is the one the create form showed; a name alone never
    // identifies a glossary.
    type_text(app, &glossary.id.to_string());
    press(app, Key::Tab);
    type_text(app, &tbx_path(dir).to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    let entries = housecat_core::db::GlossaryRepository::new(&database(app))
        .list_entries(&glossary.id)
        .map_err(|error| error.to_string())?;
    check(
        entries.len() == 1
            && entries[0].source_term == "提灯"
            && entries[0].target_term == "lantern"
            && entries[0].forbidden_terms == ["lamp"],
        format!("the glossary holds {:?}", entries.iter().map(|e| (&e.source_term, &e.target_term, &e.forbidden_terms)).collect::<Vec<_>>()),
    )?;
    Ok("1 entry: 提灯 → lantern, lamp forbidden".into())
}

fn find_glossary_link(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Link a glossary to a project");
    Ok("typed the command's name".into())
}

fn link_glossary_by_form(app: &App, _dir: &Path) -> Result<String, String> {
    let glossary = client_glossary(app)?;
    type_text(app, &glossary.id.to_string());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    let project = app.workspace.borrow().current_project().map(|project| project.id).ok_or("no project is open")?;
    let db = database(app);
    let conn = db.get().map_err(|error| error.to_string())?;
    let linked = housecat_core::services::project_resources::project_glossary_ids(&conn, &project)
        .map_err(|error| error.to_string())?;
    drop(conn);
    check(linked == [glossary.id], format!("the project's glossaries are {linked:?}"))?;
    Ok("the glossary is linked to the project".into())
}

fn term_is_marked(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_action_form_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Escape);
        }
        if app.window.get_action_form_open() {
            return Err(format!("{WAIT}the form is still open"));
        }
    }
    app.selftest_flag.set(false);
    chord(app, Key::Control, "g");
    press(app, Key::Home);
    check(app.window.get_current_row() == 0, "Home did not go to the first line")?;
    let source = app.window.get_source_text().to_string();
    check(source == "提灯を灯した。", format!("the source pane shows {source:?}"))?;
    let marks = app.review.source_marks.borrow().clone();
    let marked: Vec<&str> = marks.iter().map(|mark| &source[mark.range.clone()]).collect();
    check(marked == ["提灯"], format!("the source pane marks {marked:?}"))?;
    let terms: Vec<String> = app.window.get_glossary_terms().iter().map(|entry| entry.title.to_string()).collect();
    check(terms == ["提灯 → lantern"], format!("the glossary panel lists {terms:?}"))?;
    check(app.window.get_glossary_note() == "Terms 0 of 1", format!("the panel says {:?}", app.window.get_glossary_note()))?;
    // The same recogniser QA uses: the stored line, untranslated, has the
    // term and no target for it yet.
    let db = database(app);
    let segment = stored(app)?.into_iter().next().ok_or("no first line")?;
    let recognised = housecat_core::services::terminology::recognize_project_text(&db, &segment.project_id, &segment.source, None)
        .map_err(|error| error.to_string())?;
    let spans: Vec<(usize, usize)> = recognised.source_hits.iter().map(|hit| (hit.span.start, hit.span.end)).collect();
    let shown: Vec<(usize, usize)> = marks.iter().map(|mark| (mark.range.start, mark.range.end)).collect();
    check(spans == shown, format!("core recognises {spans:?}, the window marks {shown:?}"))?;
    Ok("Ctrl+G, Home: 提灯 marked in the source; the panel lists 提灯 → lantern, Terms 0 of 1".into())
}

fn missing_term_is_found(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Return);
    check(app.window.get_target_focused(), "Enter did not reach the editor")?;
    type_text(app, "I lit the ");
    chord(app, Key::Control, "s");
    let findings = stored_findings(app, 0)?;
    check(
        findings.iter().any(|finding| finding.rule_id == "missing_terminology"),
        format!("QA finds {:?} on a line without the term", findings.iter().map(|f| &f.rule_id).collect::<Vec<_>>()),
    )?;
    Ok("typed \"I lit the \", Ctrl+S; QA: missing_terminology".into())
}

fn insert_term_by_key(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::F8);
    check(app.window.get_target_text() == "I lit the lantern", format!("after F8 the target is {:?}", app.window.get_target_text()))?;
    check(app.window.get_glossary_note() == "Terms 1 of 1" && app.window.get_glossary_complete(), "the panel does not count the term")?;
    // One undo step: Ctrl+Z takes the whole term back out.
    chord(app, Key::Control, "z");
    check(app.window.get_target_text() == "I lit the ", format!("Ctrl+Z left {:?}", app.window.get_target_text()))?;
    press(app, Key::F8);
    type_text(app, ".");
    check(app.window.get_target_text() == "I lit the lantern.", format!("the target is {:?}", app.window.get_target_text()))?;
    Ok("F8 inserted \"lantern\" at the caret; Ctrl+Z removed it in one step; F8 again, then \".\"".into())
}

fn inserted_term_clears_the_finding(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, Key::Return);
    let line = stored(app)?.into_iter().next().ok_or("no first line")?;
    check(
        line.target == "I lit the lantern." && line.status == SegmentStatus::Reviewed,
        format!("line 1 is {:?} / {:?}", line.target, line.status),
    )?;
    let findings = stored_findings(app, 0)?;
    check(
        !findings.iter().any(|finding| finding.category == housecat_core::models::QaCategory::Terminology),
        format!("QA still finds {:?}", findings.iter().map(|f| &f.rule_id).collect::<Vec<_>>()),
    )?;
    check(app.window.get_current_row() == 1, format!("the confirm left row {}", app.window.get_current_row()))?;
    Ok("Ctrl+Enter: reviewed, no terminology finding".into())
}

fn blocking_finding_stops_the_confirm(app: &App, _dir: &Path) -> Result<String, String> {
    check(app.window.get_target_focused(), "the editor does not have the keyboard")?;
    type_text(app, "The lamp went out.");
    let before = stored(app)?[1].clone();
    chord(app, Key::Control, Key::Return);
    let after = stored(app)?[1].clone();
    check(after.status != SegmentStatus::Reviewed, format!("the line was confirmed with a forbidden term: {:?}", after.status))?;
    check(app.window.get_current_row() == 1, format!("the refused confirm moved to row {}", app.window.get_current_row()))?;
    check(app.window.get_target_text() == "The lamp went out.", format!("the editor holds {:?}", app.window.get_target_text()))?;
    check(after.revision <= before.revision + 1 && after.target == "The lamp went out.", format!("stored {:?} at revision {}", after.target, after.revision))?;
    let blocking: Vec<String> = app
        .workspace
        .borrow()
        .findings
        .iter()
        .filter(|finding| finding.blocking)
        .map(|finding| finding.rule_id.clone())
        .collect();
    check(blocking == ["forbidden_terminology"], format!("the QA list's blocking findings are {blocking:?}"))?;
    check(app.window.get_qa_summary().contains("1 block a confirm"), format!("the QA panel says {:?}", app.window.get_qa_summary()))?;
    Ok(format!("Ctrl+Enter refused; stored as a draft ({:?}), not reviewed; the QA list shows the forbidden term as blocking", after.status))
}

fn fixed_line_confirms(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, "a");
    type_text(app, "The lantern went out.");
    chord(app, Key::Control, Key::Return);
    let line = stored(app)?[1].clone();
    check(
        line.target == "The lantern went out." && line.status == SegmentStatus::Reviewed,
        format!("line 2 is {:?} / {:?}", line.target, line.status),
    )?;
    check(!app.workspace.borrow().findings.iter().any(|finding| finding.blocking), "a blocking finding is still listed")?;
    Ok("Ctrl+A, the preferred term typed, Ctrl+Enter: reviewed".into())
}

fn warning_does_not_block(app: &App, _dir: &Path) -> Result<String, String> {
    check(app.window.get_current_row() == 2, format!("row {} is current, expected the third line", app.window.get_current_row()))?;
    type_text(app, "The harbour was quiet");
    chord(app, Key::Control, Key::Return);
    let line = stored(app)?[2].clone();
    check(line.status == SegmentStatus::Reviewed, format!("a warning stopped the confirm: {:?}", line.status))?;
    let listed: Vec<String> = app
        .workspace
        .borrow()
        .findings
        .iter()
        .filter(|finding| finding.segment_index == 2)
        .map(|finding| finding.rule_id.clone())
        .collect();
    check(listed.contains(&"ending_punctuation".to_string()), format!("line 3's findings after the confirm: {listed:?}"))?;
    Ok("confirmed with a warning (no full stop); QA ran on the confirm and lists it".into())
}

/// Index of line 3's missing-full-stop finding in the QA list.
fn punctuation_finding(app: &App) -> Result<usize, String> {
    app.workspace
        .borrow()
        .findings
        .iter()
        .position(|finding| finding.segment_index == 2 && finding.rule_id == "ending_punctuation")
        .ok_or_else(|| "line 3's ending punctuation finding is not in the QA list".to_string())
}

fn move_to_a_finding(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, "g");
    press(app, Key::Home);
    press(app, Key::F7);
    check(app.window.get_qa_findings_focused(), "F7 did not put the keyboard on the QA list")?;
    check(app.workspace.borrow().findings_checked, "F7 did not check the file")?;
    let wanted = punctuation_finding(app)?;
    press(app, Key::Home);
    for _ in 0..wanted {
        press(app, Key::DownArrow);
    }
    check(app.window.get_current_finding() == wanted as i32, format!("the list is on finding {}", app.window.get_current_finding()))?;
    press(app, Key::Return);
    check(app.window.get_current_row() == 2, format!("Enter on the finding went to row {}", app.window.get_current_row()))?;
    check(app.window.get_target_focused(), "Enter on the finding did not put the keyboard in the editor")?;
    Ok(format!("F7, Home, Down ×{wanted}, Enter: line 3, in the editor"))
}

fn ignore_a_finding(app: &App, _dir: &Path) -> Result<String, String> {
    if !app.window.get_qa_reason_focused() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::F7);
            let wanted = punctuation_finding(app)?;
            press(app, Key::Home);
            for _ in 0..wanted {
                press(app, Key::DownArrow);
            }
            type_text(app, "i");
        }
        if !app.window.get_qa_reason_focused() {
            return Err(format!("{WAIT}the reason field does not have the keyboard"));
        }
    }
    app.selftest_flag.set(false);
    type_text(app, IGNORE_REASON);
    press(app, Key::Return);
    check(!app.window.get_qa_reason_open(), "the reason field is still open")?;
    let db = database(app);
    let project = app.workspace.borrow().current_project().map(|project| project.id).ok_or("no project is open")?;
    let overrides = housecat_core::services::qa_review::project_overrides(&db, &project).map_err(|error| error.to_string())?;
    check(
        overrides.len() == 1
            && overrides[0].rule_id == "ending_punctuation"
            && overrides[0].reason == IGNORE_REASON
            && overrides[0].actor_id == crate::workspace::ACTOR,
        format!("the database holds {overrides:?}"),
    )?;
    let index = punctuation_finding(app)?;
    let listed = app.window.get_qa_findings().row_data(index).ok_or("the finding is not listed")?;
    check(listed.detail.starts_with("Ignored: "), format!("the list says {:?}", listed.detail))?;
    Ok("F7, Down to the finding, I, the reason typed, Enter: stored with its reason by desktop:local".into())
}

fn ignored_after_reopen(app: &App, _dir: &Path) -> Result<String, String> {
    if !app.selftest_flag.replace(true) {
        press(app, Key::Escape);
        control_shift(app, "O");
        check(!app.workspace.borrow().findings_checked, "the project was not reopened (the QA list is still the old one)")?;
        press(app, Key::F7);
    }
    if !app.workspace.borrow().findings_checked {
        return Err(format!("{WAIT}the reopened file has not been checked"));
    }
    app.selftest_flag.set(false);
    check(app.window.get_files().iter().any(|file| file.title == "harbour.txt"), "the reopened project lost harbour.txt")?;
    let index = punctuation_finding(app)?;
    let workspace = app.workspace.borrow();
    let finding = &workspace.findings[index];
    check(
        finding.ignored.as_ref().is_some_and(|ignored| ignored.reason == IGNORE_REASON) && !finding.blocking,
        format!("after reopening, the finding is {:?}", finding.ignored),
    )?;
    drop(workspace);
    let listed = app.window.get_qa_findings().row_data(index).ok_or("the finding is not listed")?;
    check(listed.detail.starts_with(&format!("Ignored: {IGNORE_REASON}")), format!("the list says {:?}", listed.detail))?;
    Ok("Ctrl+Shift+O reopened the project from the database; F7: the finding is still ignored, with its reason".into())
}

/// The shell's spell checker, where the system has one for English: a
/// misspelled word typed into the target is a squiggle, and taking it out
/// takes the squiggle with it. Where there is none (a bare Linux runner) the
/// step says so and checks that nothing is marked.
fn misspelling_is_marked(app: &App, _dir: &Path) -> Result<String, String> {
    chord(app, Key::Control, "g");
    press(app, Key::Home);
    press(app, Key::Return);
    check(app.window.get_target_text() == "I lit the lantern.", format!("line 1 holds {:?}", app.window.get_target_text()))?;
    chord(app, Key::Control, Key::End);
    type_text(app, " Teh lantrn");
    let squiggles: Vec<(i32, i32)> = app
        .window
        .get_target_decorations()
        .iter()
        .filter(|mark| mark.style == crate::MarkStyle::Squiggle)
        .map(|mark| (mark.start, mark.end))
        .collect();
    let language = app.spell_language();
    for _ in 0..11 {
        press(app, Key::Backspace);
    }
    check(app.window.get_target_text() == "I lit the lantern.", format!("Backspace left {:?}", app.window.get_target_text()))?;
    let left = app.window.get_target_decorations().iter().filter(|mark| mark.style == crate::MarkStyle::Squiggle).count();
    check(left == 0, format!("{left} squiggles remain on a correctly spelled line"))?;
    match language {
        Some(language) => {
            check(!squiggles.is_empty(), format!("the {language} checker marked nothing in \"Teh lantrn\""))?;
            check(squiggles.iter().all(|(start, _)| *start >= "I lit the lantern.".len() as i32), format!("a correct word was marked: {squiggles:?}"))?;
            Ok(format!("{language}: {} squiggle(s) on \"Teh lantrn\"; none after Backspace", squiggles.len()))
        }
        None => {
            check(squiggles.is_empty(), "squiggles without a spell checker")?;
            Ok("this system has no spell checker for en; nothing is marked".into())
        }
    }
}

// ---------------------------------------------------------------------------
// H-35, H-36, H-37: the Kits view
// ---------------------------------------------------------------------------

/// The three Byron folders of the kit journeys. Byron writes them; nothing
/// in this run may.
fn kits_dir(dir: &Path) -> PathBuf {
    dir.join("kits")
}

fn author_kit(dir: &Path) -> PathBuf {
    kits_dir(dir).join("lantern.byron")
}

fn revised_kit(dir: &Path) -> PathBuf {
    kits_dir(dir).join("lantern-r2.byron")
}

fn author_archive(dir: &Path) -> PathBuf {
    kits_dir(dir).join("archive.byron")
}

thread_local! {
    /// Every file of the three Byron folders and its SHA-256, taken right
    /// after Byron wrote them.
    static KIT_HASHES: RefCell<std::collections::BTreeMap<PathBuf, String>> = RefCell::new(Default::default());
}

/// Every file under `roots`, with its SHA-256.
fn hash_tree(roots: &[PathBuf]) -> Result<std::collections::BTreeMap<PathBuf, String>, String> {
    use sha2::{Digest, Sha256};
    fn walk(path: &Path, out: &mut std::collections::BTreeMap<PathBuf, String>) -> Result<(), String> {
        let meta = std::fs::symlink_metadata(path).map_err(|error| format!("{}: {error}", path.display()))?;
        if meta.is_dir() {
            let mut entries: Vec<PathBuf> = std::fs::read_dir(path)
                .map_err(|error| error.to_string())?
                .map(|entry| entry.map(|entry| entry.path()).map_err(|error| error.to_string()))
                .collect::<Result<_, _>>()?;
            entries.sort();
            for entry in entries {
                walk(&entry, out)?;
            }
        } else {
            let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
            let digest = Sha256::digest(&bytes);
            out.insert(path.to_path_buf(), digest.iter().map(|byte| format!("{byte:02x}")).collect());
        }
        Ok(())
    }
    let mut out = std::collections::BTreeMap::new();
    for root in roots {
        walk(root, &mut out)?;
    }
    Ok(out)
}

fn kit_roots(dir: &Path) -> Vec<PathBuf> {
    vec![author_kit(dir), revised_kit(dir), author_archive(dir)]
}

/// The three Byron folders hash exactly as Byron left them.
fn kits_unchanged(dir: &Path) -> Result<usize, String> {
    let now = hash_tree(&kit_roots(dir))?;
    let before = KIT_HASHES.with(|hashes| hashes.borrow().clone());
    check(!before.is_empty(), "the kit files were never hashed")?;
    for (path, hash) in &before {
        match now.get(path) {
            None => return Err(format!("{} was removed", path.display())),
            Some(current) if current != hash => return Err(format!("{} changed", path.display())),
            Some(_) => {}
        }
    }
    if let Some(added) = now.keys().find(|path| !before.contains_key(*path)) {
        return Err(format!("{} was added inside a Byron folder", added.display()));
    }
    Ok(now.len())
}

fn kits_focus(app: &App) -> String {
    app.window.get_kits_focus().to_string()
}

/// Press Tab until the Kits view's control called `wanted` has the keyboard.
fn kits_tab_to(app: &App, wanted: &str, limit: usize) -> Result<(), String> {
    let limit = limit.max(50);
    let mut passed = Vec::new();
    for _ in 0..limit {
        if kits_focus(app) == wanted {
            return Ok(());
        }
        press(app, Key::Tab);
        passed.push(kits_focus(app));
    }
    check(kits_focus(app) == wanted, format!("{limit} Tab presses did not reach {wanted}; they passed {passed:?}"))
}

fn project_id(app: &App) -> Result<uuid::Uuid, String> {
    app.workspace.borrow().current_project().map(|project| project.id).ok_or_else(|| "no project is open".to_string())
}

fn stored_kits(app: &App) -> Result<Vec<housecat_core::services::byron_kit::ImportedKit>, String> {
    housecat_core::services::byron_kit::list_kits(&database(app), project_id(app)?).map_err(|error| error.to_string())
}

fn the_kit(app: &App) -> Result<uuid::Uuid, String> {
    let kits = stored_kits(app)?;
    check(kits.len() == 1, format!("{} kits are stored, expected one", kits.len()))?;
    Ok(kits[0].kit_id)
}

fn stored_kit_segments(app: &App) -> Result<Vec<housecat_core::services::byron_kit::KitSegment>, String> {
    housecat_core::services::byron_kit::list_kit_segments(&database(app), the_kit(app)?).map_err(|error| error.to_string())
}

fn stored_notes(app: &App) -> Result<Vec<housecat_core::services::byron_kit::TranslatorNote>, String> {
    housecat_core::services::byron_kit::list_notes(&database(app), project_id(app)?).map_err(|error| error.to_string())
}

/// What the database holds that a kit action could write, as text.
fn kit_tables(app: &App) -> Result<Vec<String>, String> {
    let db = database(app);
    let conn = db.get().map_err(|error| error.to_string())?;
    let mut out = Vec::new();
    for query in [
        "SELECT id || kit_path || tree_sha256 FROM byron_kits ORDER BY id",
        "SELECT segment_id || chunk_id FROM byron_segment_chunks ORDER BY segment_id",
        "SELECT kit_id || kind || record_id FROM byron_kit_records ORDER BY kit_id, kind, record_id",
        "SELECT id || note FROM byron_notes ORDER BY id",
        "SELECT id || filename FROM project_files ORDER BY id",
        "SELECT id || status || target || edit_revision FROM segments ORDER BY id",
        "SELECT CAST(COUNT(*) AS TEXT) FROM operations",
    ] {
        let mut statement = conn.prepare(query).map_err(|error| format!("{query}: {error}"))?;
        let rows = statement
            .query_map([], |row| row.get::<_, Option<String>>(0))
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        out.extend(rows.into_iter().map(|text| text.unwrap_or_else(|| "null".into())));
    }
    Ok(out)
}

/// Type `text` into the focused field, replacing what is there, and press
/// Enter.
fn replace_and_enter(app: &App, text: &str) {
    chord(app, Key::Control, "a");
    type_text(app, text);
    press(app, Key::Return);
}

fn export_kits(app: &App, dir: &Path) -> Result<String, String> {
    let _ = app;
    std::fs::create_dir_all(kits_dir(dir)).map_err(|error| error.to_string())?;
    byron_formats::fixture::export_fixture_kit_pair(&author_kit(dir), &revised_kit(dir))
        .map_err(|error| format!("Byron's fixture exporter failed: {error:#}"))?;
    // An Author archive: the same series exported at Author scope, which
    // Byron writes with its private lanes and without a kit.json.
    let store = byron_formats::fixture::seed_fixture_store().map_err(|error| format!("{error:#}"))?;
    byron_formats::export_series(&store, &byron_core::Scope::Author, &author_archive(dir))
        .map_err(|error| format!("Byron's archive export failed: {error:#}"))?;
    check(!author_archive(dir).join("kit.json").exists(), "Byron wrote a kit.json into the Author archive")?;
    let hashes = hash_tree(&kit_roots(dir))?;
    let count = hashes.len();
    KIT_HASHES.with(|stored| *stored.borrow_mut() = hashes);
    Ok(format!("{count} files hashed in three folders (seeded by Byron's own exporter: HouseCat never writes a kit)"))
}

fn open_kits_view(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Escape);
    check(!app.window.get_kits_open(), "the Kits view was open before it was asked for")?;
    control_shift(app, "B");
    check(app.window.get_kits_open(), "Ctrl+Shift+B did not open the Kits view")?;
    check(app.window.get_kit_entries().row_count() == 0, "a project with no kits lists some")?;
    check(stored_kits(app)?.is_empty(), "the database already holds a kit")?;
    check(kits_focus(app) == "kits", format!("the keyboard is on {:?}, expected the kit list", kits_focus(app)))?;
    Ok("an empty kit list with the keyboard on it".into())
}

fn archive_is_refused(app: &App, dir: &Path) -> Result<String, String> {
    let files = ProjectRepository::new(&database(app)).list_files(&project_id(app)?).map_err(|error| error.to_string())?.len();
    let before = kit_tables(app)?;
    kits_tab_to(app, "kit-path", 30)?;
    replace_and_enter(app, &author_archive(dir).to_string_lossy());
    let said = app.window.get_kit_import_result().to_string();
    check(app.window.get_kit_import_failed(), format!("the archive was accepted: {said}"))?;
    check(said.contains("not a kit"), format!("the refusal does not give Byron's reason: {said:?}"))?;
    check(said.contains("Check that the path is the kit folder"), format!("the refusal has no next step: {said:?}"))?;
    check(kit_tables(app)? == before, "the refused import wrote to the database")?;
    let after = ProjectRepository::new(&database(app)).list_files(&project_id(app)?).map_err(|error| error.to_string())?.len();
    check(after == files, "the refused import added files")?;
    check(app.window.get_kit_entries().row_count() == 0, "the refused kit is listed")?;
    Ok(said.chars().take(160).collect())
}

fn import_kit_by_keys(app: &App, dir: &Path) -> Result<String, String> {
    let files_before = ProjectRepository::new(&database(app)).list_files(&project_id(app)?).map_err(|error| error.to_string())?.len();
    replace_and_enter(app, &author_kit(dir).to_string_lossy());
    let said = app.window.get_kit_import_result().to_string();
    check(!app.window.get_kit_import_failed(), format!("the import was refused: {said}"))?;
    let kits = stored_kits(app)?;
    check(kits.len() == 1, format!("{} kits are stored after the import", kits.len()))?;
    check(
        Path::new(&kits[0].kit_path).ends_with("lantern.byron"),
        format!("the kit was read from {}", kits[0].kit_path),
    )?;
    let kit = byron_formats::read_kit(&author_kit(dir)).map_err(|error| format!("{error:#}"))?;
    let files = ProjectRepository::new(&database(app)).list_files(&project_id(app)?).map_err(|error| error.to_string())?.len();
    check(files == files_before + kit.scenes.len(), format!("{files} files, expected {} + {} scenes", files_before, kit.scenes.len()))?;
    check(app.window.get_kit_entries().row_count() == 1, "the view does not list the kit")?;
    check(app.window.get_current_kit() == 0, "the imported kit is not the one shown")?;
    kits_unchanged(dir)?;
    Ok(said)
}

fn kit_segments_are_listed(app: &App, dir: &Path) -> Result<String, String> {
    let shown: Vec<String> = app.kits_state().segments.iter().map(|row| row.chunk_id.clone()).collect();
    let stored: Vec<String> = stored_kit_segments(app)?.into_iter().map(|segment| segment.chunk_id).collect();
    let kit = byron_formats::read_kit(&author_kit(dir)).map_err(|error| format!("{error:#}"))?;
    let byron: Vec<String> = kit.scenes.iter().flat_map(|scene| scene.chunks.iter().map(|chunk| chunk.id.clone())).collect();
    check(!byron.is_empty(), "Byron's kit has no chunks")?;
    check(shown == stored, format!("the view lists {shown:?}, the database holds {stored:?}"))?;
    check(shown == byron, format!("the view lists {shown:?}, Byron's kit has {byron:?}"))?;
    let rows = app.window.get_kit_segments();
    check(rows.row_count() == byron.len(), "the list has another number of rows")?;
    for (index, chunk) in byron.iter().enumerate() {
        let row = rows.row_data(index).ok_or("a row is missing")?;
        check(row.detail.contains(chunk.as_str()), format!("row {index} does not show chunk {chunk}: {:?}", row.detail))?;
        let text = &kit.scenes.iter().flat_map(|scene| scene.chunks.iter()).nth(index).ok_or("no chunk")?.text;
        check(!row.title.is_empty() && text.contains(row.title.split(" ⏎ ").next().unwrap_or_default()), format!("row {index} shows {:?}", row.title))?;
    }
    Ok(format!("{} segments, each with its chunk id, in kit order", byron.len()))
}

fn kit_records_are_listed(app: &App, dir: &Path) -> Result<String, String> {
    let shown = app.kits_state().records.clone();
    let stored: Vec<(String, String)> = housecat_core::services::byron_kit::list_kit_records(&database(app), the_kit(app)?)
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|record| (record.kind, record.id))
        .collect();
    check(shown == stored, format!("the view lists {shown:?}, the database holds {stored:?}"))?;
    let kit = byron_formats::read_kit(&author_kit(dir)).map_err(|error| format!("{error:#}"))?;
    let mut facts: Vec<String> = kit.facts.iter().map(|fact| fact.id.clone()).collect();
    facts.sort();
    let shown_facts: Vec<String> = shown.iter().filter(|(kind, _)| kind == "fact").map(|(_, id)| id.clone()).collect();
    check(shown_facts == facts, format!("the view's facts {shown_facts:?}, Byron's kit has {facts:?}"))?;
    check(!facts.is_empty(), "Byron's kit has no facts")?;
    Ok(format!("{} rows, {} of them facts", shown.len(), facts.len()))
}

fn reimport_writes_nothing(app: &App, dir: &Path) -> Result<String, String> {
    let before = kit_tables(app)?;
    check(kits_focus(app) == "kit-path", format!("the keyboard is on {:?}, not the kit folder field", kits_focus(app)))?;
    press(app, Key::Return);
    let said = app.window.get_kit_import_result().to_string();
    check(!app.window.get_kit_import_failed(), format!("the second import was refused: {said}"))?;
    check(said.contains("already imported"), format!("the view says {said:?}"))?;
    check(kit_tables(app)? == before, "the second import wrote to the database")?;
    kits_unchanged(dir)?;
    Ok(said)
}

const KIT_FIRST_LINE: &str = "Mira boarded the Halcyon before dawn.";
const KIT_LAST_LINE: &str = "Mira took her time answering. The Halcyon hummed beneath her boots.";

/// Enter on the kit segment the keys have chosen: it opens in the
/// translation; `text` is typed and confirmed with Ctrl+Enter.
fn deliver_chosen_kit_line(app: &App, row: usize, text: &str) -> Result<String, String> {
    let wanted = stored_kit_segments(app)?.get(row).cloned().ok_or("no such kit segment")?;
    check(app.window.get_current_kit_segment() == row as i32, format!("row {} is chosen, expected {row}", app.window.get_current_kit_segment()))?;
    press(app, Key::Return);
    check(!app.window.get_kits_open(), "Enter on a segment did not open the translation")?;
    check(app.window.get_target_focused(), "the target editor does not have the keyboard")?;
    let current = app.workspace.borrow().segments.get(app.window.get_current_row().max(0) as usize).map(|segment| segment.id);
    check(current == Some(wanted.segment_id), "the grid is on another segment")?;
    type_text(app, text);
    chord(app, Key::Control, Key::Return);
    let stored = SegmentRepository::new(&database(app))
        .get_segment(&wanted.segment_id)
        .map_err(|error| error.to_string())?
        .ok_or("the segment is gone")?;
    check(
        stored.target == text && stored.status == SegmentStatus::Reviewed,
        format!("the segment is {:?} / {:?}", stored.target, stored.status),
    )?;
    Ok(format!("chunk {} reviewed", wanted.chunk_id))
}

fn deliver_first_kit_line(app: &App, _dir: &Path) -> Result<String, String> {
    kits_tab_to(app, "segments", 30)?;
    press(app, Key::Home);
    deliver_chosen_kit_line(app, 0, KIT_FIRST_LINE)
}

/// The last line is typed but not confirmed: a draft is not delivered work,
/// so the compare must leave it out.
fn draft_last_kit_line(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Escape);
    control_shift(app, "B");
    check(app.window.get_kits_open(), "Ctrl+Shift+B did not open the Kits view")?;
    check(kits_focus(app) == "kits", format!("the keyboard is on {:?}", kits_focus(app)))?;
    kits_tab_to(app, "segments", 30)?;
    press(app, Key::End);
    let segments = stored_kit_segments(app)?;
    let last = segments.len() - 1;
    check(last > 0, "the kit has one segment")?;
    let wanted = segments[last].clone();
    check(app.window.get_current_kit_segment() == last as i32, "End did not choose the last segment")?;
    press(app, Key::Return);
    check(!app.window.get_kits_open(), "Enter on a segment did not open the translation")?;
    check(app.window.get_target_focused(), "the target editor does not have the keyboard")?;
    type_text(app, KIT_LAST_LINE);
    // Escape leaves the editor; Ctrl+Shift+B saves the typing before the
    // view opens, as every view change does.
    press(app, Key::Escape);
    control_shift(app, "B");
    check(app.window.get_kits_open(), "Ctrl+Shift+B did not open the Kits view again")?;
    let stored = SegmentRepository::new(&database(app))
        .get_segment(&wanted.segment_id)
        .map_err(|error| error.to_string())?
        .ok_or("the segment is gone")?;
    check(
        stored.target == KIT_LAST_LINE && stored.status == SegmentStatus::Draft,
        format!("the segment is {:?} / {:?}", stored.target, stored.status),
    )?;
    Ok(format!("chunk {} is a draft", wanted.chunk_id))
}

fn compare_with_newer_kit(app: &App, dir: &Path) -> Result<String, String> {
    let before = kit_tables(app)?;
    kits_tab_to(app, "newer-path", 30)?;
    replace_and_enter(app, &revised_kit(dir).to_string_lossy());
    let said = app.window.get_kit_diff_summary().to_string();
    check(!app.window.get_kit_diff_failed(), format!("the compare was refused: {said}"))?;
    check(kit_tables(app)? == before, "the compare wrote to the database")?;
    kits_unchanged(dir)?;
    Ok(said.chars().take(140).collect())
}

fn changed_delivered_are_listed(app: &App, dir: &Path) -> Result<String, String> {
    // What should be listed, from Byron's own comparison of the two kits and
    // the statuses the database holds.
    let old = byron_formats::read_kit(&author_kit(dir)).map_err(|error| format!("{error:#}"))?;
    let new = byron_formats::read_kit(&revised_kit(dir)).map_err(|error| format!("{error:#}"))?;
    let affected = byron_formats::affected_chunks(&old, &new).map_err(|error| format!("{error:#}"))?;
    let segments = stored_kit_segments(app)?;
    let delivered = |chunk: &str| {
        segments
            .iter()
            .find(|segment| segment.chunk_id == chunk)
            .map(|segment| housecat_core::services::byron_kit::is_delivered(segment.status))
    };
    let mut expected: Vec<String> =
        affected.iter().filter(|chunk| delivered(&chunk.chunk_id) == Some(true)).map(|chunk| chunk.chunk_id.clone()).collect();
    let undelivered = affected.iter().filter(|chunk| delivered(&chunk.chunk_id) == Some(false)).count();
    check(!expected.is_empty(), "the fixture's changes touch no delivered segment, so the journey proves nothing")?;
    check(undelivered > 0, "every changed segment is delivered, so the list's filter is not shown to work")?;
    let mut shown = app.kits_state().changes.clone();
    let rows = app.window.get_kit_changes();
    check(rows.row_count() == shown.len(), "the list and the view's state disagree")?;
    for (index, chunk) in shown.iter().enumerate() {
        let row = rows.row_data(index).ok_or("a row is missing")?;
        check(row.title.contains(chunk.as_str()), format!("row {index} does not name chunk {chunk}: {:?}", row.title))?;
    }
    shown.sort();
    expected.sort();
    check(shown == expected, format!("the view lists {shown:?}, Byron's comparison and the database give {expected:?}"))?;
    Ok(format!("{} delivered segments listed; {undelivered} changed but undelivered left out", shown.len()))
}

const NOTE_ON_FACT: &str = "Is she a cadet or an ensign here? The kit says both.";
const NOTE_ON_SEGMENT: &str = "\"Before dawn\": the ship's clock or the sky?";
const NOTE_ON_CHUNK: &str = "Who is the rumour about, the Accord or Mira?";

fn note_on_a_fact(app: &App, _dir: &Path) -> Result<String, String> {
    let fact = app
        .kits_state()
        .records
        .iter()
        .position(|(kind, _)| kind == "fact")
        .ok_or("the view lists no fact")?;
    let fact_id = app.kits_state().records[fact].1.clone();
    kits_tab_to(app, "records", 30)?;
    press(app, Key::Home);
    for _ in 0..fact {
        press(app, Key::DownArrow);
    }
    check(app.window.get_current_kit_record() == fact as i32, "the fact is not chosen")?;
    press(app, Key::Return);
    check(kits_focus(app) == "note", format!("Enter on the fact left the keyboard on {:?}", kits_focus(app)))?;
    check(app.window.get_kit_note_about() == 2, "the note is not about the fact")?;
    type_text(app, NOTE_ON_FACT);
    press(app, Key::Return);
    let said = app.window.get_kit_note_result().to_string();
    check(!app.window.get_kit_note_failed(), format!("the note was refused: {said}"))?;
    let notes = stored_notes(app)?;
    check(notes.len() == 1, format!("{} notes are stored", notes.len()))?;
    check(
        notes[0].target_kind == "fact" && notes[0].target_id == fact_id && notes[0].note == NOTE_ON_FACT,
        format!("the stored note is {} {}: {:?}", notes[0].target_kind, notes[0].target_id, notes[0].note),
    )?;
    check(app.window.get_kit_note_text().is_empty(), "the note field was not cleared")?;
    Ok(format!("note {} on fact {fact_id}", notes[0].id))
}

fn note_on_a_segment(app: &App, _dir: &Path) -> Result<String, String> {
    let segment = stored_kit_segments(app)?.first().cloned().ok_or("no kit segment")?;
    kits_tab_to(app, "segments", 30)?;
    press(app, Key::Home);
    check(app.window.get_kit_note_about() == 0, "choosing a segment did not make the note about it")?;
    kits_tab_to(app, "note", 30)?;
    type_text(app, NOTE_ON_SEGMENT);
    press(app, Key::Return);
    let said = app.window.get_kit_note_result().to_string();
    check(!app.window.get_kit_note_failed(), format!("the note was refused: {said}"))?;
    let note = stored_notes(app)?.into_iter().find(|note| note.note == NOTE_ON_SEGMENT).ok_or("the note is not stored")?;
    check(
        note.target_kind == "chunk" && note.target_id == segment.chunk_id && note.segment_id == Some(segment.segment_id),
        format!("the note is on {} {} (segment {:?})", note.target_kind, note.target_id, note.segment_id),
    )?;
    Ok(format!("note {} on the chunk of segment {}", note.id, segment.position))
}

fn note_on_a_chunk(app: &App, _dir: &Path) -> Result<String, String> {
    let segment = stored_kit_segments(app)?.get(1).cloned().ok_or("the kit has one segment")?;
    kits_tab_to(app, "segments", 30)?;
    press(app, Key::DownArrow);
    check(app.window.get_current_kit_segment() == 1, "Down did not choose the second segment")?;
    kits_tab_to(app, "about", 30)?;
    press(app, Key::RightArrow);
    check(app.window.get_kit_note_about() == 1, "Right did not choose the chunk")?;
    press(app, Key::Tab);
    check(kits_focus(app) == "note", format!("Tab from the choice left the keyboard on {:?}", kits_focus(app)))?;
    type_text(app, NOTE_ON_CHUNK);
    press(app, Key::Return);
    let said = app.window.get_kit_note_result().to_string();
    check(!app.window.get_kit_note_failed(), format!("the note was refused: {said}"))?;
    let note = stored_notes(app)?.into_iter().find(|note| note.note == NOTE_ON_CHUNK).ok_or("the note is not stored")?;
    check(
        // Core records the segment a chunk came from beside a chunk note, so
        // a note on a chunk and one on its segment are stored alike.
        note.target_kind == "chunk" && note.target_id == segment.chunk_id && note.segment_id == Some(segment.segment_id),
        format!("the note is on {} {} (segment {:?})", note.target_kind, note.target_id, note.segment_id),
    )?;
    check(stored_notes(app)?.len() == 3, "three notes are not stored")?;
    Ok(format!("note {} on chunk {}", note.id, segment.chunk_id))
}

fn delete_a_note(app: &App, _dir: &Path) -> Result<String, String> {
    kits_tab_to(app, "notes", 30)?;
    let chunk_note = stored_notes(app)?.into_iter().find(|note| note.note == NOTE_ON_CHUNK).ok_or("the chunk note is gone already")?;
    let index = (0..app.window.get_kit_notes().row_count())
        .find(|index| app.window.get_kit_notes().row_data(*index).is_some_and(|row| row.title == NOTE_ON_CHUNK))
        .ok_or("the notes list does not show the chunk note")?;
    press(app, Key::Home);
    for _ in 0..index {
        press(app, Key::DownArrow);
    }
    press(app, Key::Delete);
    let notes = stored_notes(app)?;
    check(notes.len() == 2, format!("{} notes are stored after the delete", notes.len()))?;
    check(!notes.iter().any(|note| note.id == chunk_note.id), "the deleted note is still stored")?;
    check(app.window.get_kit_notes().row_count() == 2, "the list still shows three notes")?;
    Ok(format!("note {} deleted; 2 left", chunk_note.id))
}

fn returns_inside_the_kit_are_refused(app: &App, dir: &Path) -> Result<String, String> {
    let inside = author_kit(dir).join("returns.jsonl");
    kits_tab_to(app, "returns-path", 30)?;
    replace_and_enter(app, &inside.to_string_lossy());
    let said = app.window.get_kit_returns_result().to_string();
    check(app.window.get_kit_returns_failed(), format!("a returns file inside the kit was accepted: {said}"))?;
    check(said.contains("outside"), format!("the refusal has no next step: {said:?}"))?;
    check(!inside.exists(), "a file was written inside the kit")?;
    kits_unchanged(dir)?;
    Ok(said.chars().take(160).collect())
}

fn returns_are_written(app: &App, dir: &Path) -> Result<String, String> {
    let out = dir.join("returns").join("lantern-notes.jsonl");
    replace_and_enter(app, &out.to_string_lossy());
    let said = app.window.get_kit_returns_result().to_string();
    check(!app.window.get_kit_returns_failed(), format!("the export was refused: {said}"))?;
    let bytes = std::fs::read(&out).map_err(|error| format!("no returns file: {error}"))?;
    let rows = byron_formats::returns::parse_translator_notes(&bytes).map_err(|error| format!("Byron's parser refuses the file: {error:#}"))?;
    check(
        rows.iter().all(|row| row.v == byron_formats::returns::TRANSLATOR_NOTE_FORMAT_VERSION && row.v == 1),
        "a row is not translator returns v1",
    )?;
    let mut written: Vec<(String, String, String, String)> = rows
        .iter()
        .map(|row| (row.id.clone(), row.target.kind.as_str().to_string(), row.target.id.clone(), row.note.clone()))
        .collect();
    let mut stored: Vec<(String, String, String, String)> = stored_notes(app)?
        .into_iter()
        .map(|note| (note.id, note.target_kind, note.target_id, note.note))
        .collect();
    written.sort();
    stored.sort();
    check(written == stored, format!("the file holds {written:?}, the database {stored:?}"))?;
    check(written.len() == 2, format!("{} rows written", written.len()))?;
    kits_unchanged(dir)?;
    Ok(format!("{} bytes, {} rows of v1 (one on a fact, one on a chunk); nothing written in a kit", bytes.len(), rows.len()))
}

fn kits_escape_returns(app: &App, _dir: &Path) -> Result<String, String> {
    if app.window.get_kits_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Escape);
        }
        if app.window.get_kits_open() {
            return Err(format!("{WAIT}the Kits view is still open"));
        }
    }
    app.selftest_flag.set(false);
    if !app.window.get_grid_focused() {
        return Err(format!("{WAIT}the segment grid does not have the keyboard"));
    }
    Ok("Escape; the grid has the keyboard".into())
}

fn open_storylines_view(app: &App, dir: &Path) -> Result<String, String> {
    check(!app.window.get_storylines_open(), "Story Lines was already open before Ctrl+Shift+G")?;
    control_shift(app, "G");
    check(app.window.get_storylines_open(), "Ctrl+Shift+G did not open Story Lines")?;
    check(app.window.get_active_view() == "storylines", "active view did not switch to storylines")?;
    check(app.window.get_storylines_has_kit(), "Story Lines did not load the imported Byron kit")?;
    let cols = app.window.get_storylines_columns().row_count();
    check(cols > 0, "Story Lines has no chapter columns for the imported kit")?;
    press(app, Key::Escape);
    check(!app.window.get_storylines_open(), "Escape did not close Story Lines")?;
    check(app.window.get_active_view() == "editor", "Escape did not return active view to editor")?;
    check(app.window.get_grid_focused(), "Escape from Story Lines did not return focus to the segment grid")?;
    kits_unchanged(dir)?;
    Ok(format!("Ctrl+Shift+G opened Story Lines ({cols} chapter column(s)); Escape returned to grid"))
}

fn find_storylines_command(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Story Lines: Byron kit");
    Ok("typed Story Lines command name".into())
}

fn open_storylines_from_palette(app: &App, dir: &Path) -> Result<String, String> {
    if !app.window.get_storylines_open() {
        if !app.selftest_flag.replace(true) {
            press(app, Key::Return);
        }
        if !app.window.get_storylines_open() {
            return Err(format!("{WAIT}Enter in the palette did not open Story Lines"));
        }
        // Wait one tick so the deferred post-palette focus callback runs before testing Escape.
        return Err(format!("{WAIT}waiting for post-palette Story Lines focus"));
    }
    app.selftest_flag.set(false);
    check(app.window.get_storylines_has_kit(), "Story Lines from palette did not load the imported kit")?;
    press(app, Key::RightArrow);
    press(app, Key::Escape);
    check(
        !app.window.get_storylines_open(),
        "Escape did not close Story Lines opened from palette (focus was lost after palette dismissal)",
    )?;
    check(app.window.get_grid_focused(), "Escape from palette-opened Story Lines did not return focus to the grid")?;
    kits_unchanged(dir)?;
    Ok("palette Enter opened Story Lines with live keyboard focus; Right+Escape returned to grid".into())
}

fn kits_are_untouched(app: &App, dir: &Path) -> Result<String, String> {
    let _ = app;
    let files = kits_unchanged(dir)?;
    // And no other Byron folder appeared anywhere in the run's data.
    fn byron_folders(path: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(path) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.extension().is_some_and(|extension| extension == "byron") {
                    out.push(path.clone());
                }
                byron_folders(&path, out);
            }
        }
    }
    let mut found = Vec::new();
    byron_folders(dir, &mut found);
    found.sort();
    let mut expected = kit_roots(dir);
    expected.sort();
    check(found == expected, format!("Byron folders under the run: {found:?}"))?;
    Ok(format!("{files} files, every hash as Byron wrote it; no other .byron folder"))
}

// ---------------------------------------------------------------------------
// The runner
// ---------------------------------------------------------------------------

/// Create the scratch data a run works on and return the database path.
/// Refuses a folder that is not empty or that lies inside the real
/// application's data folders.
pub fn prepare(dir: &Path) -> Result<PathBuf, String> {
    if dir.exists() {
        let occupied = std::fs::read_dir(dir).map_err(|error| error.to_string())?.next().is_some();
        if occupied {
            return Err(format!("{} is not empty; a self-test needs an empty folder of its own", dir.display()));
        }
    }
    // Checked before anything is created (a refused run must not leave even
    // an empty folder in the real data), and again on the resolved path, in
    // case a link leads there.
    let real = housecat_core::init::real_data_roots();
    let refuse_real = |path: &Path| -> Result<(), String> {
        match housecat_core::init::first_path_inside(&[path.to_path_buf()], &real) {
            Some((path, root)) => Err(format!(
                "{} is inside the real data folder {}; a self-test never runs there",
                path.display(),
                root.display()
            )),
            None => Ok(()),
        }
    };
    let absolute = std::path::absolute(dir).map_err(|error| error.to_string())?;
    refuse_real(&absolute)?;
    let existed = absolute.exists();
    std::fs::create_dir_all(&absolute).map_err(|error| error.to_string())?;
    let dir = absolute.canonicalize().map_err(|error| error.to_string())?;
    if let Err(refusal) = refuse_real(&dir) {
        if !existed {
            let _ = std::fs::remove_dir(&absolute);
        }
        return Err(refusal);
    }

    let db_path = dir.join("housecat.db");
    let db = housecat_core::init::initialize_database(Some(db_path.clone())).map_err(|error| error.to_string())?;
    let project_dir = dir.join("project");
    std::fs::create_dir_all(&project_dir).map_err(|error| error.to_string())?;
    let project = Project::new(
        "Self-test".into(),
        LanguageCode::new("ja").map_err(|error| error.to_string())?,
        LanguageCode::new("en").map_err(|error| error.to_string())?,
        project_dir.clone(),
    );
    ProjectRepository::new(&db).create_project(&project).map_err(|error| error.to_string())?;
    let scene = project_dir.join("scene.txt");
    std::fs::write(&scene, SCENE).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &scene, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    let ui = project_dir.join("ui.json");
    std::fs::write(&ui, UI_STRINGS).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &ui, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    let strings = project_dir.join("strings.json");
    std::fs::write(&strings, STRINGS).map_err(|error| error.to_string())?;
    file_io::import_file(&db, project.id, &strings, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    Ok(db_path)
}

/// Whether `journey` was asked for. No ids means every journey.
fn wanted(only: &[String], journey: &str) -> bool {
    only.is_empty() || only.iter().any(|id| id.eq_ignore_ascii_case(journey))
}

/// Check the ids on the command line against the journeys this binary has.
pub fn unknown_journeys(only: &[String]) -> Vec<String> {
    only.iter()
        .filter(|id| !JOURNEY_NAMES.iter().any(|(known, _)| id.eq_ignore_ascii_case(known)))
        .cloned()
        .collect()
}

struct Run {
    lines: Vec<String>,
    /// One entry per finished step: its journey and whether it passed.
    results: Vec<(&'static str, bool)>,
    next: usize,
    waits: usize,
}

/// Run the steps on a timer and quit the event loop when they are done.
/// `failed` is set if any journey that was asked for did not pass.
pub fn run(app: Rc<App>, dir: PathBuf, only: Vec<String>, failed: Rc<Cell<bool>>) {
    // Steps stop at the last journey asked for; everything before it still
    // runs, because it builds the state that journey starts from.
    // The fixed steps, then the real-world corpus when one is given.
    let steps: Vec<Step> = STEPS
        .iter()
        .copied()
        .chain(crate::selftest_docx::steps())
        .chain(crate::selftest_corpus::steps())
        .chain(crate::selftest_live::steps())
        .collect();
    let last = steps.iter().rposition(|step| wanted(&only, step.journey)).map_or(0, |index| index + 1);
    let state = Rc::new(RefCell::new(Run { lines: Vec::new(), results: Vec::new(), next: 0, waits: 0 }));
    // Watch the foreground for the whole run; see `foreground`.
    let watch = Rc::new(Timer::default());
    foreground::poll();
    watch.start(TimerMode::Repeated, Duration::from_millis(25), foreground::poll);
    let timer = Rc::new(Timer::default());
    let keep = (timer.clone(), watch);
    timer.start(TimerMode::Repeated, TICK, move || {
        let _held = &keep;
        let mut run = state.borrow_mut();
        if run.next < last {
            let index = run.next;
            let step = steps[index];
            let outcome = (step.run)(&app, &dir);
            if let Err(message) = &outcome {
                if message.starts_with(WAIT) && run.waits < MAX_WAITS {
                    run.waits += 1;
                    return;
                }
            }
            run.waits = 0;
            let shot = dir.join(format!("{:02}-{}.png", index + 1, step.journey));
            let shot_note = match crate::write_snapshot(&app.window, &shot) {
                Ok(()) => String::new(),
                Err(error) => format!(" (no screenshot: {error})"),
            };
            let (passed, detail) = match outcome {
                Ok(detail) => (true, detail),
                Err(message) => (false, message.trim_start_matches(WAIT).to_string()),
            };
            // On a failure, say what the window last handed to the editor or
            // the grid. A chord the shell's shortcuts took never gets there;
            // one that arrived with Control not set did, and shows here as
            // "control no". That tells a dropped shortcut from a modifier the
            // window stopped believing was held.
            let key_note = if passed {
                String::new()
            } else {
                let text = app.window.get_last_key_text();
                let codes: Vec<String> = text.chars().map(|c| format!("U+{:04X}", c as u32)).collect();
                format!(
                    " [last key handed to the editor or grid: {} (control {}), {} so far; focus: {}]",
                    if codes.is_empty() { "none".to_string() } else { codes.join(" ") },
                    if app.window.get_last_key_control() { "yes" } else { "no" },
                    app.window.get_last_key_count(),
                    if app.window.get_target_focused() {
                        "target editor"
                    } else if app.window.get_grid_focused() {
                        "grid"
                    } else {
                        "neither the editor nor the grid"
                    },
                ) + &foreground::note()
            };
            run.lines.push(format!(
                "{:02} {} {} {}: {}{}{}",
                index + 1,
                if passed { "ok  " } else { "FAIL" },
                step.journey,
                step.name,
                detail,
                key_note,
                shot_note
            ));
            run.results.push((step.journey, passed));
            run.next += 1;
            // A failed step leaves the window in an unknown state: the steps
            // after it would fail for the wrong reason, so stop here and
            // report them as not run.
            if !passed {
                run.next = last.max(run.next);
                for skipped in &steps[index + 1..last] {
                    run.lines.push(format!("-- skip {} {}", skipped.journey, skipped.name));
                    run.results.push((skipped.journey, false));
                }
            }
            return;
        }

        // Done: the journeys, then the verdict.
        let mut passed_count = 0;
        let mut asked = 0;
        let mut journey_lines = Vec::new();
        for (id, name) in JOURNEY_NAMES {
            if !wanted(&only, id) {
                continue;
            }
            asked += 1;
            let steps: Vec<bool> = run.results.iter().filter(|(journey, _)| journey == id).map(|(_, ok)| *ok).collect();
            let passed = !steps.is_empty() && steps.iter().all(|ok| *ok);
            if passed {
                passed_count += 1;
            }
            journey_lines.push(format!("{id} {} {name} ({} steps)", if passed { "pass" } else { "FAIL" }, steps.len()));
        }
        let verdict = format!("{passed_count} of {asked} journeys passed");
        // How disturbed the desktop was, so a result can be read against it:
        // in an inactive window keys still arrive but focus and some shortcuts
        // behave differently (see `foreground`).
        journey_lines.push(String::new());
        journey_lines.push(foreground::summary());
        let mut report = run.lines.join("\n");
        report.push_str("\n\n");
        report.push_str(&journey_lines.join("\n"));
        report.push_str("\n\n");
        report.push_str(&verdict);
        report.push('\n');
        if let Err(error) = std::fs::write(dir.join("report.txt"), &report) {
            eprintln!("housecat-slint: could not write the report: {error}");
        }
        eprint!("{report}");
        failed.set(passed_count != asked || asked == 0);
        app.flush();
        let _ = slint::quit_event_loop();
    });
}

// ---------------------------------------------------------------------------
// H-22, H-20, H-23, H-21, H-24: the cast (cast.rs)
// ---------------------------------------------------------------------------

/// A scene with speakers, as a subtitle file carries them: Hana, Ren, an
/// unknown voice, and a line of Hana's that repeats an earlier one.
const CAST: &str = "WEBVTT\n\n1\n00:00:01.000 --> 00:00:02.000\n<v Hana>遅刻だよ！\n\n2\n00:00:02.500 --> 00:00:03.500\n<v Hana>先に行くね。\n\n3\n00:00:04.000 --> 00:00:05.000\n<v Ren>待って。\n\n4\n00:00:05.500 --> 00:00:06.500\n<v ???>鐘が鳴った。\n\n5\n00:00:07.000 --> 00:00:08.000\n<v Hana>先に行くね。\n";

fn cast_action(app: &App, id: &str, arguments: serde_json::Value) -> Result<serde_json::Value, String> {
    app.workspace.borrow().action(id, arguments)
}

fn cast_project(app: &App) -> Result<String, String> {
    app.workspace.borrow().current_project().map(|project| project.id.to_string()).ok_or_else(|| "no project is open".into())
}

/// The picker is open and its list has the keyboard.
pub(crate) fn picker_ready(app: &App) -> Result<(), String> {
    if !app.window.get_picker_open() {
        return Err(format!("{WAIT}the picker has not opened"));
    }
    if !app.window.get_picker_list_focused() {
        return Err(format!("{WAIT}the picker's list does not have the keyboard yet"));
    }
    Ok(())
}

pub(crate) fn picker_titles(app: &App) -> Vec<String> {
    app.window.get_picker_entries().iter().map(|entry| entry.title.to_string()).collect()
}

pub(crate) fn picker_details(app: &App) -> Vec<String> {
    app.window.get_picker_entries().iter().map(|entry| entry.detail.to_string()).collect()
}

/// Down to the entry whose title starts with `wanted`, by keys.
pub(crate) fn picker_go_to(app: &App, wanted: &str) -> Result<usize, String> {
    let titles = picker_titles(app);
    let index = titles.iter().position(|title| title.starts_with(wanted)).ok_or_else(|| format!("no {wanted:?} in {titles:?}"))?;
    let current = app.window.get_picker_current().max(0) as usize;
    for _ in current..index {
        press(app, Key::DownArrow);
    }
    for _ in index..current {
        press(app, Key::UpArrow);
    }
    check(app.window.get_picker_current() == index as i32, format!("the picker is on {} of {titles:?}", app.window.get_picker_current()))?;
    Ok(index)
}

pub(crate) fn cast_segments(app: &App) -> Result<Vec<Segment>, String> {
    let file = app
        .workspace
        .borrow()
        .files
        .iter()
        .find(|file| file.filename == "cast.vtt")
        .map(|file| file.id)
        .ok_or("cast.vtt is not imported")?;
    SegmentRepository::new(&database(app)).list_segments_by_file(&file).map_err(|error| error.to_string())
}

fn character_named(app: &App, name: &str) -> Result<housecat_core::models::Character, String> {
    housecat_core::services::character::list_characters(&database(app))
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|character| character.name == name)
        .ok_or_else(|| format!("no character {name}"))
}

fn seed_cast(app: &App, _dir: &Path) -> Result<String, String> {
    let project = app.workspace.borrow().current_project().cloned().ok_or("no project is open")?;
    let file = project.path.join("cast.vtt");
    std::fs::write(&file, CAST).map_err(|error| error.to_string())?;
    file_io::import_file(&database(app), project.id, &file, OutsidePlacement::ReferenceInPlace, "desktop:import")
        .map_err(|error| error.to_string())?;
    for name in ["Hana", "Ren"] {
        cast_action(app, "card_create", serde_json::json!({ "project_id": project.id, "name": name }))?;
    }
    cast_action(
        app,
        "card_save",
        serde_json::json!({ "card_id": stored_card(app, "Hana")?.id, "personality": "Brash, quick, teases Ren. Never polite.", "note": "voice" }),
    )?;
    let index = app.window.get_current_project().max(0);
    app.window.invoke_project_chosen(index);
    open_named_file(app, "cast.vtt")?;
    Ok("seeded: cast.vtt (Hana, Ren, ???), a card for Hana and for Ren".into())
}

fn open_speakers(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_focus_grid();
    control_shift(app, "S");
    Ok("Ctrl+Shift+S".into())
}

fn speakers_are_listed(app: &App, _dir: &Path) -> Result<String, String> {
    picker_ready(app)?;
    let titles = picker_titles(app);
    for tag in ["Hana · 3 lines", "Ren · 1 lines", "??? · 1 lines"] {
        check(titles.iter().any(|title| title == tag), format!("the speakers are {titles:?}"))?;
    }
    check(picker_details(app).iter().all(|detail| detail.starts_with("unattributed")), format!("{:?}", picker_details(app)))?;
    Ok(format!("{titles:?}, every tag unattributed"))
}

fn map_hana_by_keys(app: &App, _dir: &Path) -> Result<String, String> {
    picker_go_to(app, "Hana")?;
    press(app, Key::Return);
    check(app.window.get_picker_title() == "Map Hana to", format!("the picker is {:?}", app.window.get_picker_title()))?;
    picker_go_to(app, "Hana")?;
    press(app, Key::Return);
    let note = app.window.get_picker_note().to_string();
    check(!app.window.get_picker_note_failed() && note.contains("mapped"), format!("the picker says {note:?}"))?;
    let hana = character_named(app, "Hana")?;
    let segments = cast_segments(app)?;
    let attributed: Vec<u32> = segments.iter().filter(|s| s.speaker_id == Some(hana.id)).map(|s| s.index).collect();
    check(attributed == [0, 1, 4], format!("Hana speaks lines {attributed:?}"))?;
    check(segments[3].speaker_id.is_none(), "the unknown voice was attributed")?;
    let details = picker_details(app);
    check(details.iter().any(|detail| detail == "→ Hana"), format!("the list says {details:?}"))?;
    Ok("Enter on Hana, Enter on the character Hana: lines 1, 2, 5 are hers; ??? still waits".into())
}

fn grid_shows_the_speaker(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Escape);
    check(!app.window.get_picker_open(), "Escape did not close the picker")?;
    app.window.invoke_select_row(0);
    let row = app.window.get_segments().row_data(0).ok_or("no row")?;
    check(row.speaker.starts_with("Hana"), format!("line 1 shows {:?}", row.speaker))?;
    let unknown = app.window.get_segments().row_data(3).ok_or("no row")?;
    check(unknown.speaker == "???", format!("line 4 shows {:?}", unknown.speaker))?;
    Ok(format!("line 1: {:?}; line 4: {:?}", row.speaker, unknown.speaker))
}

fn open_set_speaker(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_focus_grid();
    app.window.invoke_select_row(3);
    control_shift(app, "W");
    Ok("line 4, Ctrl+Shift+W".into())
}

fn set_ren_by_hand(app: &App, _dir: &Path) -> Result<String, String> {
    picker_ready(app)?;
    picker_go_to(app, "Ren")?;
    press(app, Key::Return);
    check(!app.window.get_picker_open(), "the picker is still open")?;
    let ren = character_named(app, "Ren")?;
    let line = &cast_segments(app)?[3];
    check(line.speaker_id == Some(ren.id), format!("line 4's speaker is {:?}", line.speaker_id))?;
    check(
        line.speaker_source == Some(housecat_core::models::AttributionSource::Manual),
        format!("line 4's attribution is {:?}", line.speaker_source),
    )?;
    Ok("Down to Ren, Enter: line 4 is Ren's, set by hand".into())
}

/// A stand-in Ollama for the voice check: answers every request with
/// `reply`, on a thread, until the run ends.
fn ollama_standin(reply: &'static str) -> Result<String, String> {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
    let endpoint = format!("http://{}", listener.local_addr().map_err(|error| error.to_string())?);
    let body = serde_json::json!({ "model": "standin", "response": reply, "done": true }).to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut request = Vec::new();
            let mut buffer = [0u8; 8192];
            loop {
                let Ok(n) = stream.read(&mut buffer) else { break };
                request.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&request).to_string();
                if let Some(head) = text.find("\r\n\r\n") {
                    let length = text[..head]
                        .lines()
                        .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()))
                        .unwrap_or(0);
                    if request.len() >= head + 4 + length {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    Ok(endpoint)
}

fn check_voice_on_a_line(app: &App, _dir: &Path) -> Result<String, String> {
    let endpoint = ollama_standin("OFF VOICE\nToo polite for Hana.")?;
    // SAFETY: the self-test is single-threaded on the UI thread here, and
    // nothing else reads the variable concurrently.
    unsafe { std::env::set_var("HOUSECAT_OLLAMA_ENDPOINT", &endpoint) };
    app.window.invoke_select_row(1);
    app.window.invoke_focus_target();
    // The cue's voice span is a tag the file needs back: F9 puts it in.
    press(app, Key::F9);
    type_text(app, "I shall proceed ahead, if you would permit me.");
    chord(app, Key::Control, Key::Return);
    let before = cast_segments(app)?[1].clone();
    check(before.status == SegmentStatus::Reviewed, format!("line 2 is {:?}", before.status))?;
    app.window.invoke_select_row(1);
    app.window.invoke_focus_grid();
    control_shift(app, "V");
    let titles = picker_titles(app);
    check(titles.first().is_some_and(|title| title.starts_with("Off voice · advice only")), format!("the verdict is {titles:?}"))?;
    let detail = picker_details(app).first().cloned().unwrap_or_default();
    check(detail.contains("ollama:") && detail.contains("Hana"), format!("it says {detail:?}"))?;
    let after = cast_segments(app)?[1].clone();
    check(
        after.target == before.target && after.status == before.status && after.revision == before.revision,
        "the voice check changed the line",
    )?;
    press(app, Key::Escape);
    Ok(format!("{:?}; {detail}; the line is unchanged", titles[0]))
}

fn seed_second_phase(app: &App, _dir: &Path) -> Result<String, String> {
    let hana = character_named(app, "Hana")?;
    let card = serde_json::json!({ "spec": "chara_card_v2", "spec_version": "2.0", "data": { "name": "Hana (after the fire)", "personality": "Quiet now. After the fire she stops joking." } });
    cast_action(
        app,
        "voice_import_card",
        serde_json::json!({
            "project_id": cast_project(app)?,
            "json": card.to_string(),
            "character_id": hana.id,
            "phase_key": "after-the-fire",
            "phase_name": "After the fire",
            "phase_index": 1,
        }),
    )?;
    Ok("seeded: Hana has a second phase, After the fire".into())
}

fn open_mark_phase(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_focus_grid();
    app.window.invoke_select_row(4);
    control_shift(app, "M");
    Ok("line 5, Ctrl+Shift+M".into())
}

fn mark_after_the_fire(app: &App, _dir: &Path) -> Result<String, String> {
    picker_ready(app)?;
    let titles = picker_titles(app);
    check(titles.len() == 2, format!("Hana's phases are {titles:?}"))?;
    picker_go_to(app, "After the fire")?;
    press(app, Key::Return);
    let note = app.window.get_picker_note().to_string();
    check(!app.window.get_picker_note_failed() && note.starts_with("Boundary marked: lines 5 to 5, 1 restamped"), format!("the picker says {note:?}"))?;
    let after = housecat_core::services::character::list_phases(&database(app), &character_named(app, "Hana")?.id)
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|phase| phase.name == "After the fire")
        .ok_or("no phase")?;
    let segments = cast_segments(app)?;
    check(segments[4].phase_id == Some(after.id), "line 5 is not in After the fire")?;
    check(segments[0].phase_id != Some(after.id) && segments[1].phase_id != Some(after.id), "an earlier line was restamped")?;
    let boundaries = cast_action(app, "voice_list_boundaries", serde_json::json!({ "project_id": cast_project(app)? }))?;
    let text = boundaries.to_string();
    check(text.contains("\"human\""), format!("the boundary does not say a human decided: {text}"))?;
    Ok(format!("Down, Enter: {note}"))
}

fn marking_again_changes_nothing(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Return);
    let note = app.window.get_picker_note().to_string();
    check(note.contains("0 restamped"), format!("the picker says {note:?}"))?;
    press(app, Key::Escape);
    let row = app.window.get_segments().row_data(4).ok_or("no row")?;
    check(row.speaker == "Hana · After the fire", format!("line 5 shows {:?}", row.speaker))?;
    Ok(format!("Enter again: {note}; line 5 shows {:?}", row.speaker))
}

fn card_edit_makes_lines_stale(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_select_row(0);
    app.window.invoke_focus_target();
    press(app, Key::F9);
    type_text(app, "You're late!");
    chord(app, Key::Control, Key::Return);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    cast_action(
        app,
        "card_save",
        serde_json::json!({ "card_id": stored_card(app, "Hana")?.id, "personality": "Brash, quick; never says please.", "note": "tone pass" }),
    )?;
    Ok("line 1 translated, then (seeded) Hana's card saved as a new revision".into())
}

fn open_stale_lines(app: &App, _dir: &Path) -> Result<String, String> {
    app.window.invoke_focus_grid();
    app.window.invoke_select_row(0);
    control_shift(app, "L");
    Ok("line 1, Ctrl+Shift+L".into())
}

fn stale_lines_are_queued_once(app: &App, _dir: &Path) -> Result<String, String> {
    picker_ready(app)?;
    let before = cast_segments(app)?;
    let titles = picker_titles(app);
    check(titles.first().is_some_and(|title| title == "Queue all 2 for rework"), format!("the list is {titles:?}"))?;
    press(app, Key::Return);
    let first = app.window.get_picker_note().to_string();
    check(first.starts_with("2 queued · 0 skipped"), format!("the picker says {first:?}"))?;
    press(app, Key::Return);
    let second = app.window.get_picker_note().to_string();
    check(second.starts_with("0 queued · 2 skipped"), format!("the picker says {second:?}"))?;
    let after = cast_segments(app)?;
    check(
        before.iter().zip(&after).all(|(a, b)| a.target == b.target && a.status == b.status),
        "queueing rework changed a line",
    )?;
    press(app, Key::Escape);
    Ok(format!("{first}; again: {second}; no line changed"))
}

fn find_voice_switch(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Turn voice-aware matching on or off");
    Ok("typed the command's name".into())
}

fn open_voice_switch_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_opens(app, "Turn voice-aware matching on or off")?;
    Ok("Enter: the form asks whether it is on".into())
}

fn turn_voice_on(app: &App, _dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    type_text(app, "true");
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    let project = cast_action(app, "project_get", serde_json::json!({ "id": cast_project(app)? }))?;
    check(project["settings"]["voice"]["enabled"] == true, "voice matching is still off")?;
    press(app, Key::Escape);
    Ok("true, Enter: voice-aware matching is on".into())
}

fn out_of_voice_is_labelled(app: &App, _dir: &Path) -> Result<String, String> {
    use housecat_core::db::TmRepository;
    use housecat_core::models::{TmType, TranslationUnit};
    let db = database(app);
    let hana = character_named(app, "Hana")?;
    let phases = housecat_core::services::character::list_phases(&db, &hana.id).map_err(|error| error.to_string())?;
    let first_phase = phases.iter().find(|phase| phase.name != "After the fire").ok_or("no first phase")?;
    let memory = TmRepository::new(&db)
        .list_tms()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|tm| tm.name == PROJECT_MEMORY && tm.tm_type == TmType::Project)
        .ok_or("no project memory")?;
    let lang = |code: &str| LanguageCode::new(code).map_err(|error| error.to_string());
    let mut unit = TranslationUnit::new(memory.id, lang("ja")?, lang("en")?, "先に行くね。".into(), "I'm heading off first, okay?".into());
    unit.voice_character_key = Some(hana.key.clone());
    unit.voice_phase_key = Some(first_phase.key.clone());
    TmRepository::new(&db).add_tu(&unit).map_err(|error| error.to_string())?;
    app.window.invoke_select_row(4);
    let titles = match_titles(app);
    let labelled = titles.iter().find(|title| title.contains("same words in a different voice"));
    check(labelled.is_some(), format!("line 5's matches are {titles:?}"))?;
    Ok(format!("seeded a unit said in Hana's first phase; line 5 offers {:?}", labelled.unwrap()))
}

fn find_pretranslate(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Pre-translate from memory");
    Ok("typed the command's name".into())
}

fn pretranslate_leaves_it_empty(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Return);
    if app.window.get_action_form_open() {
        form_ready(app)?;
        press(app, Key::Return);
        press(app, Key::Escape);
    }
    let line = &cast_segments(app)?[4];
    check(!line.target_present, format!("line 5 was filled with {:?}", line.target))?;
    Ok("Enter: pretranslation ran and left line 5 empty (its only exact match is out of voice)".into())
}

// ---------------------------------------------------------------------------
// H-06: import my old TMX; keep my career TM separate
// ---------------------------------------------------------------------------

const CAREER_UNITS: usize = 2_000;
const CAREER: &str = "My career TM";
const CLIENT_TM: &str = "Kitsune Works TM";

fn career_tmx(dir: &Path) -> PathBuf {
    dir.join("career_2019-2026.tmx")
}

fn memory_named(app: &App, name: &str) -> Result<housecat_core::models::TranslationMemory, String> {
    housecat_core::db::TmRepository::new(&database(app))
        .list_tms()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|tm| tm.name == name)
        .ok_or_else(|| format!("there is no memory {name}"))
}

fn unit_count(app: &App, tm_id: uuid::Uuid) -> Result<i64, String> {
    database(app)
        .get()
        .map_err(|error| error.to_string())?
        .query_row("SELECT COUNT(*) FROM translation_units WHERE tm_id = ?1", [tm_id.to_string()], |row| row.get(0))
        .map_err(|error| error.to_string())
}

fn seed_career_tmx(_app: &App, dir: &Path) -> Result<String, String> {
    let mut tmx = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tmx version=\"1.4\">\n<header creationtool=\"selftest\" creationtoolversion=\"1\" segtype=\"sentence\" o-tmf=\"selftest\" adminlang=\"en\" srclang=\"ja\" datatype=\"plaintext\"/>\n<body>\n",
    );
    for index in 0..CAREER_UNITS {
        tmx.push_str(&format!(
            "<tu><tuv xml:lang=\"ja\"><seg>行{index}の提灯</seg></tuv><tuv xml:lang=\"en\"><seg>The lantern of line {index}</seg></tuv></tu>\n"
        ));
    }
    tmx.push_str("</body>\n</tmx>\n");
    std::fs::write(career_tmx(dir), tmx).map_err(|error| error.to_string())?;
    Ok(format!("an old TMX of {CAREER_UNITS} units, as another tool exported it"))
}

fn find_tm_create(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Create a translation memory");
    Ok("typed the command's name".into())
}

fn open_tm_create_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_asks(app, "Create a translation memory", &["name", "source_lang", "target_lang", "tm_type"])
}

fn create_memory_by_form(app: &App, name: &str, kind: &str) -> Result<String, String> {
    form_ready(app)?;
    type_text(app, name);
    press(app, Key::Tab);
    type_text(app, "ja");
    press(app, Key::Tab);
    type_text(app, "en");
    press(app, Key::Tab);
    type_text(app, kind);
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    let tm = memory_named(app, name)?;
    check(format!("{:?}", tm.tm_type).eq_ignore_ascii_case(kind), format!("{name} is {:?}", tm.tm_type))?;
    Ok(format!("{name}, ja, en, {kind}, Enter: memory {}", tm.id))
}

fn create_career_memory_by_form(app: &App, _dir: &Path) -> Result<String, String> {
    create_memory_by_form(app, CAREER, "master")
}

fn create_client_memory_by_form(app: &App, _dir: &Path) -> Result<String, String> {
    create_memory_by_form(app, CLIENT_TM, "client")
}

fn find_tmx_import(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Import a TMX file into a memory");
    Ok("typed the command's name".into())
}

fn open_tmx_import_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_asks(app, "Import a TMX file into a memory", &["tm_id", "file_path"])
}

fn import_career_tmx_by_form(app: &App, dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    let tm = memory_named(app, CAREER)?;
    type_text(app, &tm.id.to_string());
    press(app, Key::Tab);
    type_text(app, &career_tmx(dir).to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    check(said.contains(&format!("imported: {CAREER_UNITS}")), format!("the summary is {said:?}"))?;
    let units = unit_count(app, tm.id)?;
    check(units as usize == CAREER_UNITS, format!("the memory holds {units} units"))?;
    Ok(format!("{CAREER_UNITS} units in the master memory; the form counts them"))
}

fn import_again_adds_nothing(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed(), format!("the form says {said:?}"))?;
    check(said.contains(&format!("skipped: {CAREER_UNITS}")) && said.contains("imported: 0"), format!("the summary is {said:?}"))?;
    press(app, Key::Escape);
    Ok("Enter again: every unit already there, none added".into())
}

fn find_tmx_export(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Export a memory as TMX");
    Ok("typed the command's name".into())
}

fn open_tmx_export_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_asks(app, "Export a memory as TMX", &["tm_id", "output_path"])
}

fn master_export_is_refused(app: &App, dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    let tm = memory_named(app, CAREER)?;
    let out = dir.join("career-export.tmx");
    type_text(app, &tm.id.to_string());
    press(app, Key::Tab);
    type_text(app, &out.to_string_lossy());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(app.window.get_action_form_failed(), format!("a master memory was exported: {said:?}"))?;
    check(!out.exists(), "a file was written")?;
    press(app, Key::Escape);
    Ok(format!("refused, no file: {said:?}"))
}

fn find_tm_link(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Link a memory to a project");
    Ok("typed the command's name".into())
}

fn open_tm_link_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_asks(app, "Link a memory to a project", &["tm_id", "priority", "read_only"])
}

fn link_client_memory_by_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_ready(app)?;
    let tm = memory_named(app, CLIENT_TM)?;
    type_text(app, &tm.id.to_string());
    press(app, Key::Tab);
    press(app, Key::Tab);
    type_text(app, "true");
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    press(app, Key::Escape);
    Ok("the client's memory is linked to the project, read-only".into())
}

fn client_match_is_quarantined(app: &App, _dir: &Path) -> Result<String, String> {
    use housecat_core::db::TmRepository;
    use housecat_core::models::TranslationUnit;
    let client = memory_named(app, CLIENT_TM)?;
    let lang = |code: &str| LanguageCode::new(code).map_err(|error| error.to_string());
    // The client sent their own memory; one of its lines is the scene's third.
    let source = cast_segments(app)?[2].source.clone();
    TmRepository::new(&database(app))
        .add_tu(&TranslationUnit::new(client.id, lang("ja")?, lang("en")?, source, "<v Ren>Hold on.".into()))
        .map_err(|error| error.to_string())?;
    open_named_file(app, "cast.vtt")?;
    app.window.invoke_select_row(2);
    let titles = match_titles(app);
    let quarantined = titles.iter().find(|title| title.ends_with("client TM (quarantined)"));
    check(quarantined.is_some(), format!("line 3's matches are {titles:?}"))?;
    Ok(format!("seeded a client unit; line 3 offers {:?}", quarantined.unwrap()))
}

fn a_confirm_never_writes_the_client_memory(app: &App, _dir: &Path) -> Result<String, String> {
    let client = memory_named(app, CLIENT_TM)?;
    let career = memory_named(app, CAREER)?;
    let before = (unit_count(app, client.id)?, unit_count(app, career.id)?);
    app.window.invoke_focus_target();
    chord(app, Key::Control, "1");
    chord(app, Key::Control, Key::Return);
    let line = &cast_segments(app)?[2];
    check(line.status == SegmentStatus::Reviewed, format!("line 3 is {:?}", line.status))?;
    let after = (unit_count(app, client.id)?, unit_count(app, career.id)?);
    check(after == before, format!("client and career memories went from {before:?} to {after:?}"))?;
    Ok(format!("Ctrl+1, Ctrl+Enter: line 3 reviewed; the client ({}) and career ({}) memories unchanged", after.0, after.1))
}

// ---------------------------------------------------------------------------
// H-17: get an MT draft that knows who's speaking
// ---------------------------------------------------------------------------

/// What the stand-in provider has been sent, in order.
static MT_SENT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// A stand-in OpenAI-compatible provider: answers request n with
/// `replies[n]` (the last one again after that) and keeps each body.
fn openai_standin(replies: &'static [&'static str]) -> Result<String, String> {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
    let endpoint = format!("http://{}", listener.local_addr().map_err(|error| error.to_string())?);
    std::thread::spawn(move || {
        for (count, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { continue };
            let mut request = Vec::new();
            let mut buffer = [0u8; 16384];
            let mut body = String::new();
            loop {
                let Ok(n) = stream.read(&mut buffer) else { break };
                request.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&request).to_string();
                if let Some(head) = text.find("\r\n\r\n") {
                    let length = text[..head]
                        .lines()
                        .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()))
                        .unwrap_or(0);
                    if request.len() >= head + 4 + length {
                        body = text[head + 4..].to_string();
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            if let Ok(mut sent) = MT_SENT.lock() {
                sent.push(body);
            }
            let reply = replies[count.min(replies.len() - 1)];
            let content = serde_json::json!({ "translation": reply }).to_string();
            let answer = serde_json::json!({ "choices": [{ "message": { "role": "assistant", "content": content } }] }).to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                answer.len(),
                answer
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    Ok(endpoint)
}

fn open_mt_draft(app: &App, _dir: &Path) -> Result<String, String> {
    // The first reply echoes the line back (a reply the guard flags); the
    // second is a translation.
    let endpoint = openai_standin(&["<v Hana>先に行くね。", "<v Hana>I'm heading out first!"])?;
    // SAFETY: set on the UI thread before the window reads it; nothing else
    // reads these variables concurrently.
    unsafe {
        std::env::set_var("HOUSECAT_MT_PROVIDER", "openai_compatible");
        std::env::set_var("HOUSECAT_MT_ENDPOINT", &endpoint);
    }
    open_named_file(app, "cast.vtt")?;
    app.window.invoke_focus_grid();
    app.window.invoke_select_row(4);
    control_shift(app, "T");
    Ok("line 5, Ctrl+Shift+T".into())
}

fn a_flagged_draft_is_never_inserted(app: &App, _dir: &Path) -> Result<String, String> {
    picker_ready(app)?;
    let titles = picker_titles(app);
    check(titles.len() == 2 && titles[1] == "Draft with Hana (after the fire)'s card", format!("the choices are {titles:?}"))?;
    picker_go_to(app, "Draft with Hana")?;
    press(app, Key::Return);
    let draft = picker_titles(app);
    check(draft.first().is_some_and(|title| title == "Flagged: not inserted"), format!("the draft is {draft:?}"))?;
    let sent = MT_SENT.lock().map_err(|error| error.to_string())?.last().cloned().unwrap_or_default();
    check(sent.contains(r#"\"character_context\":"#) && sent.contains("Hana"), format!("the card was not sent: {sent}"))?;
    picker_go_to(app, "Flagged")?;
    press(app, Key::Return);
    check(app.window.get_picker_open(), "the flagged draft closed the picker")?;
    check(app.window.get_picker_note().to_string().starts_with("Not inserted"), "the picker does not say why")?;
    check(!cast_segments(app)?[4].target_present, "a flagged draft reached the line")?;
    Ok(format!("with the card: {:?}; Enter on it: not inserted", draft[0]))
}

fn a_clean_draft_goes_in_as_a_draft(app: &App, _dir: &Path) -> Result<String, String> {
    picker_go_to(app, "Try again")?;
    press(app, Key::Return);
    let draft = picker_titles(app);
    check(draft.first().is_some_and(|title| title == "Insert: <v Hana>I'm heading out first!"), format!("the draft is {draft:?}"))?;
    let detail = picker_details(app).first().cloned().unwrap_or_default();
    check(detail.contains("openai_compatible") && detail.contains("Hana (after the fire)'s card"), format!("it says {detail:?}"))?;
    picker_go_to(app, "Insert")?;
    press(app, Key::Return);
    check(!app.window.get_picker_open(), "the picker is still open")?;
    check(app.window.get_target_text() == "<v Hana>I'm heading out first!", format!("the editor holds {:?}", app.window.get_target_text()))?;
    check(cast_segments(app)?[4].status != SegmentStatus::Reviewed, "inserting the draft confirmed the line")?;
    let plain_sent = MT_SENT.lock().map_err(|error| error.to_string())?.len();
    check(plain_sent == 2, format!("{plain_sent} requests were sent"))?;
    Ok(format!("Try again, Enter: {:?} ({detail}) is in the editor, not confirmed", draft[0]))
}
// ---------------------------------------------------------------------------
// H-02: start a project for this game
// ---------------------------------------------------------------------------

const STARTED_PROJECT: &str = "Lantern Street";

fn find_project_start(app: &App, _dir: &Path) -> Result<String, String> {
    type_text(app, "Start a project for this game");
    Ok("typed the command's name".into())
}

fn open_project_start_form(app: &App, _dir: &Path) -> Result<String, String> {
    form_asks(app, "Start a project for this game", &["name", "source_lang", "target_lang", "path", "master_tm_id"])
}

fn start_project_by_form(app: &App, dir: &Path) -> Result<String, String> {
    use housecat_core::models::TmType;
    form_ready(app)?;
    let folder = dir.join("lantern-street");
    // The career memory H-06 created, by its id: a name alone never
    // identifies a memory.
    let master = memory_named(app, CAREER)?;
    type_text(app, STARTED_PROJECT);
    press(app, Key::Tab);
    type_text(app, "ja");
    press(app, Key::Tab);
    type_text(app, "en");
    press(app, Key::Tab);
    type_text(app, &folder.to_string_lossy());
    press(app, Key::Tab);
    type_text(app, &master.id.to_string());
    press(app, Key::Return);
    let said = app.window.get_action_form_result().to_string();
    check(!app.window.get_action_form_failed() && said.starts_with("Done"), format!("the form says {said:?}"))?;
    let db = database(app);
    let project = ProjectRepository::new(&db)
        .list_projects()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|project| project.name == STARTED_PROJECT && project.path == folder)
        .ok_or("the project is not in the database")?;
    let links = housecat_core::services::project_resources::list_tm_links(&db, &project.id).map_err(|error| error.to_string())?;
    let master_link = links.iter().find(|link| link.tm_id == master.id).ok_or("the master memory is not linked")?;
    check(master_link.read_only, "the master memory is linked writable")?;
    check(
        links.iter().any(|link| link.tm_type == TmType::Project && !link.read_only),
        "the project has no memory of its own",
    )?;
    let checkpoints = housecat_core::services::checkpoints::list(&db, project.id).map_err(|error| error.to_string())?;
    check(checkpoints.iter().any(|c| c.note == "Project created"), "no first checkpoint")?;
    check(folder.is_dir(), "the project folder was not made")?;
    Ok(format!("name, ja, en, folder, master id, Enter: project {}, master read-only, own memory, checkpoint", project.id))
}

fn started_project_is_listed(app: &App, _dir: &Path) -> Result<String, String> {
    press(app, Key::Escape);
    // Ctrl+O reads the list from the database again, as a restart would.
    chord(app, Key::Control, "o");
    let listed: Vec<String> = app.window.get_projects().iter().map(|entry| entry.title.to_string()).collect();
    check(listed.iter().any(|title| title == STARTED_PROJECT), format!("the projects listed are {listed:?}"))?;
    Ok(format!("{} projects listed after a reload, the new one among them", listed.len()))
}
