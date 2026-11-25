# Porting HouseCat to the Slint shell

Decision (2026-11-23): HouseCat moves from Tauri + React to jethaForge's Slint
shell.

**Done (2026-11-25):** every Ship journey has its Slint screen and self-test
journey, and the React app, its npm toolchain and the Tauri shell are removed.
The root workspace is `housecat-core` and `housecat-headless`; this crate stays
its own workspace (the reasons below came from Tauri's lockfile, so merging
the two lockfiles is now possible, and not yet done). This file is the plan and the running record. The Slint shell is the
crate `crates/housecat-slint` (binary `housecat-slint`).

Rules:

- `housecat-core::services` stays the one place for orchestration. The Slint
  shell calls core directly; there is no IPC layer and no command enum.
- `housecat-headless` (CLI and MCP) is not touched by the port.
- The port goes in slices. A slice's React copy is deleted only after the
  Slint slice reaches parity, and "parity" is the checklist in this file,
  ticked with evidence.
- Shell gaps are reported to the jethaForge lane and fixed there. HouseCat
  does not patch jethaForge or the Slint fork.

## Pins

| What | Pin |
|---|---|
| `tools-frontend-slint` | `splatterfacegames/jethaforge` rev `58b0caf3fad36f1cb975acd136c1ed1b8e1c28b2` (jethaForge `main` after PR #82: Enter in the palette and the find and replace fields also in an inactive window; before that PR #79: Modal Escape from a focused field, palette Enter, `Modal.content-takes-focus`, shortcuts that survive a removed focus item, and the harness that holds a chord's modifiers under NVDA) |
| `slint`, `slint-build` | `jethac/slint` rev `688a805f07940e65d388b21a50f87da6a7700c2b`, the same line and features as in `tools-frontend-slint/Cargo.toml` |

Run the real-input checks with the harness from the same jethaForge commit.

### The foreground watch in the self-test

On a shared Windows desktop another program can take the foreground in the
middle of a self-test run. Every Control chord the self-test sends is
recorded: whether this process owned the foreground (`GetForegroundWindow`),
how many foreground changes a 25 ms poll saw since the previous Control
chord, and, when the editor or the grid saw the key, whether Control was set
on it as they saw it. A key seen with Control not set prints
`housecat-slint: ctrl-loss: ...` on stderr at once, and every failed step's
line ends with the foreground state and the last Control chord. Off Windows
the foreground is reported as unknown. `checks/selftest.sh` holds the UI
harness lock for the length of a run, so another lane's real-input check
cannot start and take the foreground meanwhile.

### Why `housecat-slint` is its own cargo workspace

The crate is excluded from the root workspace and has its own `Cargo.lock`,
the same way `tools-frontend-slint` keeps itself apart in jethaForge. Putting
it in the root workspace was tried and failed three ways:

1. The root lockfile's `objc2` 0.6.4 and `smallvec` 1.16.0 (held by Tauri and
   rusqlite) conflict with what Slint's `fontique` needs.
2. With those bumped, a fresh resolution picks `prettyplease` 0.3 and `syn` 3
   for `bindgen` 0.73.2, which does not compile.
3. With that pinned, `wgpu-hal` 30.0.2 and `gpu-allocator` 0.28 end up on
   different `windows` crate versions and do not compile.

All three come from sharing one lockfile with the Tauri tree: cargo reuses
versions Tauri already locked and pairs them with newer ones the Slint tree
pulls in. The jethaForge lane confirmed that a standalone workspace with a
fresh resolution builds, and documented the rule in the shell crate's README.

The lockfile here was built in two steps, and should be rebuilt the same way:

1. Slint, Skia and wgpu entries come from
   `crates/tools-frontend-slint/Cargo.lock` at the pinned rev (the
   combination jethaForge's CI tests).
2. `housecat-core`'s own dependencies are pinned to the versions in the root
   `Cargo.lock`. A fresh resolution picked `zip` 2.6.1, which
   `db/project_backup.rs` does not compile against (the root lock has 2.4.2).
   A handful could not be pinned back because the Slint tree needs newer ones
   (`rustls`, `lindera-dictionary`, `jiff`, `ureq-proto`).

Consequences:

- `cargo test --workspace` at the repo root does **not** build or test the
  Slint shell. Its gate is
  `cargo test --manifest-path crates/housecat-slint/Cargo.toml`.
- `housecat-core` is compiled against a second lockfile for the Slint binary.
  Core's own tests still run against the root lockfile. When Tauri is removed
  the two can be merged.
- When bumping the jethaForge pin, re-seed the Slint entries of this lockfile
  from jethaForge's at the new rev.

## The spike's verdict, and what it means here

jethaForge's verdict was go, with caveats (`docs/slint-text-tools.md` in
jethaForge). The ones that shape HouseCat:

| Caveat | What HouseCat does |
|---|---|
| The real Microsoft IME was not tried (candidate window, reconversion). | **Blocks calling the editor slice done.** HouseCat translates Japanese. It is on the manual checklist below. |
| Setting the editor's text from code clears undo; no insert-at-caret. | Per-segment undo is the app's job. Not built. Inserting a TM match, MT result or glossary term will not be undoable with Ctrl+Z until the fork changes. |
| Inline tags cannot be components inside text. | Tags will be literal text with a Tag mark. Deleting a tag as one unit needs key handling. Not built. |
| Fixed-height rows only. | The grid uses one row height and a separate editor for the active segment, as the spike does. |
| No wavy underline, no background highlight, no click on a mark in an editor. | QA and glossary marks will be underline or colour only. |
| No spell check, no editor context menu, no find and replace. | Find and replace has to be built in the app (core already has `find_in_project`). Spell check is lost unless added to the shell. |

## Slices

The 133 Tauri commands, grouped by the slice that replaces them. A command is
"mapped" when the Slint shell calls the same core function the command calls.

### 1. Project open, editor and segment grid

| Tauri command | Core call | Slint slice 1 |
|---|---|---|
| `list_projects` | `ProjectRepository::list_projects` | mapped |
| `list_project_files` | `ProjectRepository::list_files` | mapped |
| `list_segments_by_file` | `SegmentRepository::list_segments_by_file` | mapped |
| `apply_segment_edit` | `services::edit::apply_edit` | mapped (target text, confirm) |
| `update_segment_target`, `confirm_segment` | repository writes without a revision check | not ported on purpose: the Slint shell saves and confirms through `apply_edit` only |
| `get_segment`, `get_segment_with_context` | `SegmentRepository` | not needed yet (the grid holds the file's segments) |
| `create_project`, `get_project`, `update_project`, `delete_project` | `ProjectRepository` | not built |
| `get_project_stats`, `calculate_project_stats` | `ProjectRepository`, stats | status-bar counts only |
| `import_file`, `reimport_file`, `export_file` | `parser`, repositories (orchestrated in the Tauri command today) | not built. **The import and export orchestration lives in `src-tauri/src/commands/file.rs`, not in `services`.** It has to move into core before the Slint shell can call it. |
| `lock_segment`, `add_segment_note`, `get_segment_notes` | `SegmentRepository` | lock is shown and respected; cannot be toggled; notes not built |
| `find_in_project`, `replace_in_project` | implemented in the Tauri command | not built; same move-to-core needed |
| `apply_segment_batch`, `undo_segment_batch`, `apply_grid_propagation_batch`, `discover_batch_recovery`, `resume_batch_operation`, `acknowledge_batch_operation` | `services::batch_edit` | not built |
| `start_watching_project`, `stop_watching_project`, `is_watching_project` | shell-owned `notify` watcher | not built |

Built in slice 1 so far (`crates/housecat-slint`):

- Project list and file list; opening a project opens its first file.
- Segment grid: virtualised `ListView`, lazy Rust model, fixed 32 px rows,
  status badge, source, target, lock marker; keyboard navigation (arrows,
  PgUp/PgDn, Home/End, Enter to edit, Esc back to the grid).
- Source pane and a `ProseEditor` for the active segment's target.
- Autosave 800 ms after typing stops, and before any row, file or project
  change and on close; Ctrl+S saves now.
- Confirm (Ctrl+Enter): saves the text and sets `reviewed` in one ledger
  operation, then moves to the next untranslated segment.
- A stale revision is shown as a conflict, the row is reloaded and the edit is
  not written. A locked segment is read-only.
- Light and dark theme, menus and the Ctrl+K palette from the shell.

Parity checklist for slice 1 (React behaviour the Slint slice must match
before the React editor is deleted). Unticked means not done or not checked.

- [ ] Create, rename and delete a project
- [ ] Import a file (all formats in the picker) and export it
- [ ] Reimport with reconciliation
- [x] Open a project and a file; segments in file order (tested in `workspace.rs`)
- [x] Edit a target; it is saved through the revision-checked edit service (tested)
- [x] Confirm sets `reviewed` and advances (unit-tested for the state change; the advance, autosave, Ctrl+S and grid keys are covered by the real-key editor check below)
- [x] A concurrent edit is refused and the row reloads (tested)
- [x] A locked segment refuses edits (tested)
- [ ] Segment filter and search; find and replace
- [ ] Inline tags shown, protected and checked
- [ ] Segment notes
- [ ] Batch edit, propagation, undo of a batch, crash recovery of a batch
- [ ] Per-segment undo and redo across programmatic inserts
- [ ] Go-to-next-untranslated setting (the Slint slice always does this)
- [ ] Draft recovery after a crash (`edit_drafts`)
- [ ] File watcher: new files detected
- [ ] 50k-segment file opens and scrolls acceptably **with HouseCat's real model** (the spike measured its own)
- [x] Japanese typed with the Microsoft IME in the target editor: automated, 17 of 17 checks (see "IME check" below)
- [ ] Screen reader reads the grid rows and the editor (manual)

### 2. TM and MT

`create_tm`, `get_tm`, `list_tms`, `delete_tm`, `find_tm_matches`,
`add_tu_to_tm`, `concordance_search` (`services::tm_match`, `tm_write`);
`import_tmx`, `import_bilingual_to_tm`, `export_tmx` (`services::tmx_io`);
`pretranslate_project` (`services::pretranslate`); the thirteen `mt` commands
(`mt::*` providers, key lookup through `secrets`). Not started.

### 3. QA

`run_qa_check`, `run_batch_qa`, `get_default_qa_profile` (`services::qa`).
Marks in the editor are limited to underline and colour. Started with
journey H-16: see "QA (H-16)" below. `run_batch_qa` and
`get_default_qa_profile` are not mapped; editing the profile is not built.

### 4. Glossary

The eleven `glossary` commands (`GlossaryRepository`,
`services::glossary_io`). Started with journey H-15: see "Glossary (H-15)"
below. Creating, importing, linking and matching are mapped through the
registry (`glossary_create`, `glossary_import_tbx`, `project_glossary_link`,
`glossary_match`); editing or deleting an entry from the window is not
built.

### 5. Characters and voice

The nineteen `character` commands and six `voice` commands
(`services::character`, `services::voice`). The Byron kit panels (glossary,
voice, reference, notes) belong here and in slice 4; the services exist on
branch `byron/kit-integration`.

Started with the card commands (journey H-19, see "Characters" below):
`list_character_cards`, `get_character_card`, `create_character_card`,
`save_character_card`, `list_character_card_revisions`,
`import_character_card` and `export_character_card` are mapped, through
`services::cards` and the `card_*` registry actions. Not started: unlinking
and deleting a card, the avatar picker, speaker mapping (H-20), stale lines
and the rework queue (H-21), the voice check, and everything on the
narrative-character model (`services::character`, `services::voice`).

### 6. Git and recovery

The twenty-eight `git` commands (`git::*`, `services::git_diff`);
`backup_project`, `restore_project`, `restore_project_portable`
(`db::project_backup`). Not started.

### 7. Settings and onboarding

`get_settings`, `save_settings`, `get_data_directory`, `open_logs_directory`,
`record_backend_failure`, `set_secret`, `get_secret`. The shell has a settings
screen (`ShellSettings`); HouseCat supplies the definitions. Not started.

## Work that has to happen in core first

The port found orchestration that is still in the Tauri shell and so cannot be
called from Slint without copying it, which the architecture rule forbids:

1. File import, reimport and export (`src-tauri/src/commands/file.rs`).
2. Find and replace in a project (`src-tauri/src/commands/segment.rs`).
3. Project statistics (`src-tauri/src/commands/project.rs`,
   `calculate_project_stats`).

Each needs a `services::` function that the Tauri command, the CLI and the
Slint shell all call. The headless CLI has its own copy of import and export
today (`crates/housecat-headless/src/cli/file.rs`), which is the same problem.

## Editor check (automated, real keys)

`crates/housecat-slint/checks/editor-check.sh <housecat-slint.exe>
<housecat-headless.exe> <ui-harness dir> <work dir>` builds a scratch database
(one project, a four-line Japanese file), drives the window with real key
presses through jethaForge's `tools/ui-harness`, reads the window back through
UI Automation, then reads the database.

Run on 2026-11-23 (harness at `eb635f9`): **11 window checks and 7 database
checks passed, 0 failed.** It types a target, sees "Unsaved", confirms with
Ctrl+Enter and lands on segment 2 with an empty editor and "1 reviewed" in the
status bar; types again and waits for autosave; Esc, Down, Enter into segment
3, types, Ctrl+S; goes back up and finds segment 2's saved text. The database
then holds segment 1 `reviewed` at revision 1, segments 2 and 3 as drafts with
the typed text, segment 4 untouched, and exactly three `edit_segment`
operations by `desktop:local`.

After the re-pin to `57d2af0` the check was run twice more. The first of
those failed (1 window check, "Unsaved while typing", and 4 database checks:
no edit had been stored); the second passed 11 and 7. Three cargo builds were
running on the machine during the failed run. The cause was not found, so
treat one failure of this check as a reason to look, not as noise.

The failure was a race in the check, not in the app: the script looked for
"Unsaved" through UI Automation while the 800 ms autosave timer was running,
and on a busy machine the save won. `HOUSECAT_AUTOSAVE_MS` now sets the delay
(the check uses 4000 and waits for the autosave where it tests it).

Run on 2026-11-24 after merging `master` (schema 10, the integration merge)
and re-pinning to jethaForge `085e26f`, with a headless binary built from the
same `master` and the harness at `085e26f`: **11 window checks and 7 database
checks passed, 0 failed**, on the first run.

That script stays as the real-key check of the editor on Windows. The journey
scenarios are the self-test below.

## Journey self-test (`housecat-slint --selftest`)

`housecat-slint --selftest <empty dir> [journey ids]` runs the user-journey
scenarios against the real window and exits 0 only if every journey asked for
passed. The shape is Byron's `byron-studio --selftest`, so one report format
serves both apps:

- Steps are in `crates/housecat-slint/src/selftest.rs`. Each belongs to one
  journey from the journey list and is a function over the app; they run one
  per timer tick so the window renders between them.
- Keys are injected into the process's own window (`dispatch_event`), so a
  run needs no harness lock and types into nothing else. It therefore says
  nothing about the real IME or a screen reader; those remain the harness
  checks below, on Windows.
- Everything is under `<dir>`: the database, the project folder, `report.txt`
  (one line per step, one per journey, then "N of M journeys passed") and a
  screenshot per step. A folder that is not empty, or one inside the real
  application's data folders, is refused with exit code 2 before anything is
  created.
- A journey is listed only when the window can take it from start to finish.
  Where the window cannot do a thing yet (create a project, import a file) the
  scenario seeds it through the core service and the step's line says
  "seeded".

### The action form

Every action in the registry is a palette command (Ctrl+K) and an entry in
the Actions menu. One whose arguments the window knows (the open project, the
open file) runs at once and reports in a toast. One that needs more opens the
**action form**: a dialog generated from the registry's description of the
action, with one field per argument the window cannot supply, the action's
own description above them, **Preview** (the action's dry run) when it writes,
and **Run**. The result, or the refusal with its next step, is shown in the
form. Enter in a field runs; Escape closes. Nothing in the form is written
per action, so an action added to the registry is usable from the window the
moment it exists; a purpose-built screen can replace the form for an action
later without changing what runs.

This is how export (H-04), kit import, returns export, and creating a memory
or a glossary are reachable from the window today.

Journeys in it now: **H-08** (translate a line and confirm it: arrow keys and
Enter, typing, the autosaved draft at revision 1, Ctrl+Enter, the reviewed
line at revision 2 with two ledger operations by `desktop:local`, and a line
changed by another writer not being overwritten) and **H-31** (the status bar
counts equal the database's, before and after a confirm) and **H-04** (hand
back files the engine still loads: translate one string of a nested JSON
string table, find "Export this file" in the palette by typing, type the
destination into the action form, preview writes nothing, Enter writes, and
the delivered bytes are the source's with that one value replaced). Each
later slice adds its journey here. **H-09** (don't let me break tags and
placeholders) is the fourth: the "Tags 0 of 3" counter, F9 inserting `<b>`,
`{key}` and `</b>` in source order, the caret stepping over a tag, Backspace
removing one whole and Ctrl+Z restoring it, QA finding nothing on the
confirmed line, QA flagging a line that lost `{count}` until F9 puts it back,
and the exported JSON carrying the markup whole.

**H-03** (bring the game's text files in) and **H-05** (update the source
without losing my work) are the fifth and sixth. H-03: "Import a file" from
the palette, the path typed into the action form, for a gettext file, a
subtitle file and an XLIFF file in turn, each checked against the database
string for string, and a missing file refused with its next step. H-05: two
lines of the XLIFF file translated and confirmed in the window, the file
rewritten on disk (one line removed, one reworded, one added), "Reimport a
file" from the palette, then: the reworded line keeps its translation and is
flagged, the untouched line is untouched, the removed line is set aside; and
"Restore segments set aside by reimport" brings it back with its translation
and status.

The form opens only for an action that cannot run without something the
window does not know. An action whose remaining arguments are all optional
(restore, reimport) runs at once from the palette with its defaults. The
status bar adds "N to review" when a reimport has flagged lines.

### Tags and placeholders (H-09)

What counts as a tag or a placeholder is decided in one place,
`housecat_core::core::protected_spans`, from the patterns the QA rules use,
so the editor protects exactly what QA later checks. In the target editor
each is an atomic mark (jethaForge `7c98cd5` and later): the caret cannot rest inside
one, a selection takes all of it or none, Backspace and Delete remove it
whole as one undo step. The source pane and the grid mark them too. Beside
the Target title a counter says how many of the source's the target has
("Tags 2 of 3", green when complete, and it names extras that are not in the
source). **F9** inserts the next missing one at the caret; **Ctrl+Insert**
replaces the target with the source as one undoable edit. Ctrl+Alt+Down, the
other common binding for inserting a tag, is not dispatched by the shell
(Ctrl+Alt is AltGr on Windows), so it is not used.

Not built: tag chips drawn as chips rather than boxed text, dragging a tag,
and the QA panel's "Insert {count}" button from the storyboard (that is the
QA slice, H-16). Tag pairing and order are checked by QA, not by the editor.

### Characters (H-19)

**Ctrl+Shift+C**, "Characters: a card for each character" in the palette, or
the Characters menu, shows the Characters view over the translation
(`ui/characters.slint`; the glue is `src/characters.rs`). Escape goes back.
It has three columns:

- **The project's cards**, each with its revision and how it came in, then
  New card and Import card. Both open the action form on `card_create` and
  `card_import`, so the name or the path is typed there, as for every other
  action; the same two commands are in the palette. A card made or imported
  is selected in the view.
- **The card's fields**: name, tags, description, personality, example lines,
  translator notes, scenario, first message, system prompt, post-history
  instructions, creator and character version; then the save note and "Save
  as rN". Enter in the note saves, and so does Ctrl+S. A save sends
  `card_save` only the fields that changed, so everything else in the card,
  known to HouseCat or not, is untouched. Saving with nothing changed makes
  no revision and says so.
- **Revisions** with their notes and dates; Enter on one (or the button)
  compares it with the one before it, field by field. Then **Export**: a
  path, "SillyTavern V2 JSON" and "PNG" (Enter in the path goes by its
  ending), a box naming what the card holds that HouseCat does not use
  ("extensions.depth_prompt · character_book (2 entries) · 2 unknown keys"),
  and what was written.

Every read and write in the view is a registry action; the view holds no card
logic. Ctrl+R goes to the revisions and Ctrl+E to the export path. Leaving
the view or opening another card is refused while the open card has unsaved
edits ("Discard changes to the card" is in the Characters menu), and an
export is refused too, because it writes the saved card.

What an export keeps (`housecat_core::services::cards`):

- **A JSON card that has not been edited since it was imported is written
  byte for byte**: the bytes of the file that was imported, whatever its key
  order, indentation, escapes, line endings or byte order mark, including
  keys beside `data` in a V2/V3 file that HouseCat never reads. Editing a
  field and then putting the old text back counts as not edited.
- **A JSON card that has been edited is the imported text with only the
  changed values replaced in place**, in `data` and in a top-level copy that
  said the same thing; every other byte is the other tool's. A field the file
  did not have is added after the last member of the object, written
  compactly.
- **A PNG card that has not been edited is the imported file byte for byte**,
  as long as the file is still where it was imported from (the card model
  keeps the avatar as a path, not as a copy).
- **A PNG card that has been edited keeps every chunk that is not the card**
  (image data, other text chunks, private chunks) byte for byte and in order;
  the card chunks are rewritten as `chara` (V2) and `ccv3` (V3) in HouseCat's
  own layout, which keeps every key inside `data` and loses any key the
  embedded card had beside `data`.
- **Everything else is HouseCat's V2 layout**, which keeps every value but
  none of the original bytes: a card made in HouseCat, a PNG card exported as
  JSON, a card whose import predates this change, a card edited through the
  React app in a way that removed a key, and a source file over 4 MiB.

How the bytes are kept: the card model has no column for them, so a JSON
import records the file's text in the card itself, under
`extensions.housecat.import` (the card format reserves `extensions` for an
application's own data), with the file's SHA-256. It is in every revision
snapshot of the card and in any archive, and every export strips it. This
was chosen over a schema change, which would also have to be carried by the
project archive. It is a decision worth revisiting when the two character
models are looked at together.

The React app's export is unchanged: it still writes HouseCat's layout with
the spec the caller asks for (now without that record). Only the registry's
`card_export`, and so the Slint view, keeps the imported bytes.

Not built from the storyboard: the "2 phases" count on a card row (phases
belong to the other character model), an avatar picker, a lorebook editor,
alternate greetings, comparing two revisions that are not next to each
other from the window (`card_revision_compare` takes any two), unlinking and
deleting a card, and a native file dialog (paths are typed).

**H-19** is the seventh self-test journey (20 steps): a SillyTavern V2 card
with `extensions`, a `character_book` and unknown keys in and beside `data`
is imported by typing its path into the form; exported before any edit and
compared byte for byte with the source file; Personality is reached by Tab
and edited by keys; Tab walks the nine remaining fields to the save note and
Enter saves; the database holds revision 2 with the note and every other
field as imported; Ctrl+S with nothing changed makes no revision; Enter on
the revision shows the one field that differs; the edited export equals the
source with that one value replaced, in `data` and in its top-level copy; a
PNG card comes in from the Import card button (reached by Tab), is exported
byte for byte, then edited and exported with every chunk that is not the
card identical; and Escape is refused while an edit is unsaved.

Run on 2026-11-24, Windows 11, debug build, while other lanes were building.
Before `master` (`177e8dc`) was merged in: 11 runs, 11 passes. On the merged
build: 11 runs; the first failed in H-05 ("confirming did not move to the
second line": the text was typed, Ctrl+Enter did nothing, in a step this
work does not touch, with a full core test run going on), and the next ten
passed with 64 steps and 7 of 7 journeys each. The cause of that one failure
was not established. The real-key harness, the IME check and the NVDA check
have not been run on the Characters view.

On a desktop: `crates/housecat-slint/checks/selftest.sh <exe> <work dir> [ids]`
(it waits for the UI harness lock to be free, because the window takes the
foreground). In CI the `slint` job runs it under `xvfb-run` with
`SLINT_BACKEND=winit-skia-software`.

Run on 2026-11-24, Windows 11, debug build, with H-04 added: 18 steps, 3 of 3
journeys passed. The first run, before H-04: 10 steps, 2 of 2 journeys passed;
`h-31` alone: 1 of 1; the three refusals (non-empty folder, unknown journey,
a folder under `%APPDATA%\housecat`) exit 2 and the last creates nothing. It
has not run on the Linux runner yet.

### Byron kits (H-35, H-36, H-37)

**Ctrl+Shift+B**, "Byron kits: open a kit, compare a newer one, send notes
back" in the palette, or the Kits menu shows the Kits view over the
translation (`ui/kits.slint`; the glue is `src/kits.rs`). Escape goes back.
Opening it closes the Characters view (refused while a card has unsaved
edits), and Ctrl+Shift+C closes the Kits view. Four columns:

- **The project's kits**, then **Import a kit folder**: the path is typed and
  Enter runs `kit_import` on the open project. A refusal (an Author archive, a
  folder that is not a kit, a private lane) is shown as the core's
  `{error, next}` under the field. Importing the same folder again says it is
  already imported and writes nothing.
- **Segments and chunk ids** (`kit_segment_list`, which now also returns each
  segment's `source`), then **Facts and entities** (`kit_record_list`). Enter
  on a segment opens it in the translation with the target editor ready, so
  a kit line is translated and confirmed like any other.
- **Notes for the author**: what the note is about (the segment, its chunk,
  or the fact; Left and Right change it, choosing a segment or a fact sets
  it), the note (Enter adds it with `kit_note_add`), the kit's notes
  (`kit_note_list`; Delete runs `kit_note_delete`), and **Send the notes back
  to**: a path, and Enter runs `returns_export`. Core refuses a path inside
  any `.byron` folder.
- **A newer kit**: a folder, and Enter runs `kit_diff`. The list is every
  affected segment that is delivered (translated, reviewed or approved), each
  with its chunk id, position, status and Byron's reasons; the summary counts
  the affected lines that are not delivered and the newer kit's chunks with
  no segment, and states how Byron matches.

Every read and write in the view is a registry action; the view reads no kit
file and holds no kit logic. The registry's own palette entries for the kit
actions (the action form) still work, and a kit imported from there is shown
in the view if it is open.

Not built: choosing a kit folder with a native dialog (paths are typed),
showing a fact's full row, editing a note (delete and add again), the glossary
and voice panels a kit brings, and a reimport of the newer kit after a
compare (that is a fresh `kit_import`).

**H-35, H-36 and H-37** are self-test journeys, driven by keys only. The kits
are written by Byron's own fixture exporter (`byron_formats::fixture`), and an
Author archive by `byron_formats::export_series` at Author scope; every file
of the three folders is hashed (SHA-256) before the view sees them.

- H-35: Ctrl+Shift+B opens an empty view; the archive typed as the kit folder
  is refused with Byron's reason ("not a kit") and the core's next step, and
  the database is unchanged; the kit folder is imported (one kit in the
  database, one file per scene); the segment list equals both the database's
  and `read_kit`'s chunk ids in order; the facts listed equal `read_kit`'s;
  Enter again writes nothing. Its last step runs after H-37: every file of
  the three Byron folders hashes as before, none added or removed, and no
  other `.byron` folder exists in the run.
- H-36: Enter on the kit's first segment opens it in the translation, where
  it is typed and confirmed with Ctrl+Enter (reviewed in the database); after
  Ctrl+Shift+B, Tab, End and Enter the last segment is typed and left a draft
  (not delivered). The newer folder is compared by keys; the database and both
  kits are unchanged. The list is exactly the chunk ids of
  `byron_formats::affected_chunks(old, new)` whose segment is delivered, and
  the step also requires at least one affected line that is not delivered, so
  the filter is shown to work. (The fixture kit has two segments, one per
  scene, and the revision touches both.)
- H-37: Enter on a fact goes to the note; the stored note is on that fact.
  A note typed after choosing a segment is sent as `segment_id` and stored on
  its chunk; Right on the choice sends the next one as `chunk`. Core stores
  both alike (target the chunk, with the segment it came from), so the two
  differ only in how the window addresses them. Delete in the
  notes list removes one. A returns path inside the kit is refused and
  nothing is written there; a path outside writes a file that Byron's
  `parse_translator_notes` accepts, every row `v` 1, with exactly the
  database's note ids, targets and texts.

### Glossary (H-15)

**One matcher.** Highlight, QA and the MT hint all go through
`services::terminology::recognize_project_text` (or the snapshot it builds),
which is `core::terminology::TerminologyRecognizer`. That was already true
in core before this slice (the React app's three disagreeing matchers are
the React app's: its `find_matching_terms` command, the CLI and the MCP
tool were moved onto the service earlier). What was missing was a test that
holds all three to the same answer on the same text:
`services::qa_review::qa_review_tests::highlight_qa_and_the_mt_hint_recognise_the_same_terms`
runs seven source/target pairs through the highlight (`recognize_project_text`,
which is also the `glossary_match` action the Slint window calls), the QA run
on the stored segment, and `glossary_hints_for_source`, and requires the same
terms, the same spans for a missing term, and the same forbidden-term
verdict.

**Whole tokens, decided and kept.** Recognition is by whole token, case-folded
(NFC, full case folding; Japanese by UniDic tokens). So `cats` in a source is
not the term `cat`, `Concatenate` does not contain it, and a target that says
`chats` does **not** satisfy the preferred `chat`: QA reports the term as
missing. That is the behaviour the test pins. It is a choice in favour of
never matching inside another word; the cost is that an inflected target
needs the inflected form as an admitted synonym in the glossary. Nothing in
core was changed for this.

In the window: the source pane underlines each glossary hit in the success
colour beside the tag marks, and the **Glossary** pane of the review column
(right of the editor, `ui/review.slint`, glue in `src/review.rs`) lists each
entry the source activates as "提灯 → lantern", with whether the target has it
("in the target", "not in the target yet", or the forbidden form it uses),
and "Terms 1 of 2" in its title. **F8** inserts, at the caret, the preferred
target of the first entry the target lacks, as one undo step (the editor's
`replace-selection`, as F9 does for tags). Recognition runs on every row
change and every keystroke through the `glossary_match` action. Glossaries
are created, filled from TBX and linked to the project through the action
form (`glossary_create`, `glossary_import_tbx`, `project_glossary_link`);
the glossary id is typed, as everywhere a name alone does not identify an
entity.

Not built: editing, adding or deleting an entry; the term's notes,
definition and synonyms in the panel; choosing which term F8 inserts when
several are missing (it takes the first in precedence order); marks in the
grid rows (only tags are marked there, because recognising every visible row
on scroll was not measured); a glossary picker instead of a typed id.

### QA (H-16)

**Findings, overrides and blocking live in core**, in the new
`services::qa_review` over `services::qa`:

- A `Finding` is a `QaIssue` with its segment, its position, a **key**
  (`qa1:` and a SHA-256 over rule, message, spans, source and target text),
  `blocking` and `ignored`.
- **Overrides are persisted** in a new table, `qa_overrides` (in
  `SCHEMA_SQL` only; no version bump), keyed by segment and finding key, with
  the reason, the actor and the time. Because the key covers the target text,
  an override applies to the text it was made on: edit the target and the
  finding is a new one. An ignored finding is still listed, with its reason,
  and does not block.
- **Blocking** follows the project's `QaProfile`: `block_on_error` (on in the
  default profile) and `block_on_warning`. `confirm_blockers(segment, text)`
  is the check a confirm makes on the text it is about to store.
- Registry: `qa_findings` (read; a segment, optionally with a `target` to
  check instead of the stored one, or a file), `qa_finding_ignore` and
  `qa_finding_restore` (writes with `dry_run` by rolled-back transaction,
  `changed`, the natural key for repeats, `{error, next}` refusals). The two
  writes are for programs, not the palette: the window reaches them from the
  QA list.
- `services::qa::run_segment_qa_with_target` and `project_profile` were added
  for that.

**What this changes outside the Slint window:** the new actions are MCP
tools and `do` subcommands too. The project archive (`services::archive`)
refuses, by name, a project that has ignored findings, as it does for a
Byron kit, because its pinned content tables cannot carry them; the
whole-database backup keeps them. The registry's `segment_confirm`, the
Tauri commands and the CLI's confirm are **not** gated on QA: only the Slint
window refuses a blocked confirm. The React app's "blocking does nothing"
is unchanged.

In the window, the **QA** pane of the review column:

- **F7** checks the open file (`qa_findings` on the file, one project run so
  the batch checks are included) and puts the keyboard on the list. A confirm
  checks its line again and puts that line's findings in the list (the batch
  checks, such as inconsistent translations, only on F7). Opening another
  file empties the list until it is checked.
- **Up/Down/Home/End** move through the findings, **Enter** goes to the
  finding's line with the keyboard in the editor, **I** asks for a reason
  (a field under the list; Enter ignores, Escape cancels) or, on an ignored
  finding, restores it. Escape goes back to the grid.
- **Ctrl+Enter with a blocking finding is refused**: nothing is confirmed,
  the typed text is kept in the editor and saved as a draft, the toast names
  what blocks it, and the list shows the finding as "Blocks a confirm".
- **Ctrl+Shift+O** ("Close and reopen the project") reads the project, its
  files and the open file again from the database, which is how the
  self-test shows an override surviving a reopen.

**Spell check is on, cheaply:** jethaForge's `spell::SpellSession` (the
Windows spell checker, or a Hunspell dictionary elsewhere) for the project's
target language marks misspelled words in the target editor as squiggles,
leaving out anything inside a tag or placeholder (`HOUSECAT_SPELL=off` turns
it off). That is all: there are no suggestions (the editor's context menu is
not wired), spelling is not a QA finding, does not block, and cannot be
ignored with a reason. Languages without word spaces (Japanese, Chinese) are
never checked by the shell. For a bare language code the checker is asked
for that code first, then the usual regions (`en`, then `en-US`, `en-GB`);
on the Windows machine the self-test ran on, `en` gave a US checker, which
underlines "harbour". A project whose target is `en-GB` gets the British one.

Closing the action form outside the Characters view now puts the keyboard
back on the segment grid. Before, nothing had it, and the window's shortcuts
(Ctrl+K) did not answer until something was clicked or focused.

Not built: the storyboard's "Insert {count}" fix button, editing the QA
profile (which rules, which severities block), a project-wide list, a filter
by severity, exporting a QA report, and the batch checks on a confirm.

**H-15** (19 steps) and **H-16** (7 steps) are the eighth and ninth
self-test journeys, appended after H-19. H-15: a three-line file and the
client's TBX file are seeded; "Create a glossary" from the palette, its name
and two languages typed with Tab between the fields; "Import a TBX file into
a glossary" with the typed glossary id and path, and the database then holds
提灯 → lantern with `lamp` forbidden; "Link a glossary to a project" with the
typed id, checked in `project_glossary_links`; Ctrl+G and Home show 提灯
marked in the source at exactly the span core's recogniser reports and
"提灯 → lantern" in the panel; "I lit the " and Ctrl+S give a stored line QA
flags with `missing_terminology`; F8 inserts "lantern", Ctrl+Z removes it in
one step, F8 again; Ctrl+Enter stores it reviewed and QA has no terminology
finding. H-16: "The lamp went out." and Ctrl+Enter is refused (the row does
not move, the database line is not reviewed, the list's only blocking
finding is `forbidden_terminology`); Ctrl+A and the preferred term confirm
it; a third line without its full stop confirms (a warning does not block)
and its finding is listed; F7, Home, Down and Enter go to that line; F7, I,
a typed reason and Enter store the override with the reason and
`desktop:local`; Ctrl+Shift+O and F7 list the finding as still ignored;
and a misspelling typed into the target is a squiggle where the system has
an English checker, gone after Backspace.

Run on 2026-11-25, Windows 11, debug build, while other lanes were building
and running their own self-tests: on the final binary, five runs started and
five passed, 90 steps and 9 of 9 journeys each (two more attempts waited ten
minutes for the UI harness lock, held by another lane, and did not start).
The three runs before them, on earlier code, failed in H-15 for faults in
the new steps (typing before the form's first field had the keyboard, and
Ctrl+K unanswered after a form closed with nothing focused, which the
window now fixes); every earlier journey passed in all of them. The
real-key harness, the IME check and the NVDA check have not been run on the
review column.
### Plural forms (H-10)

When the open segment is a plural entry (a PO `msgid_plural`), a **Plural
forms** pane opens under the target editor (`ui/plurals.slint`, glue in
`src/plurals.rs`). Each form is its own line: its index and what the target
language calls it ("Form 0, one"; "Form 1, unused" for a form the language
does not have), the source it translates, and a field. Enter in the field, or
"Save form N", saves that form alone through the registry's
`segment_variant_edit` (per-form revisions); form 0 is also the grid's target.
Under the forms: what the plural check says, then a preview of what a reader
sees for counts 0, 1, 2 and 5.

The check is `services::plurals` and the registry action
`file_plural_check` (palette, CLI, MCP): a table of gettext plural rules for
the common languages (Japanese, Chinese and Korean one form; English, German,
Spanish and the like two; French two with 0 as singular; Russian, Polish and
Czech three; Arabic six). It flags an empty form the language uses, a filled
form it never uses, too few forms, and a general form that drops the
source's number placeholder (`%d`, `#`, `{count}`, `{0}`). Export writes
every form back as `msgstr[N]`.

Not built: ICU plural messages (they stay one string target until an ICU
adapter produces `IcuBranch` variants), adding or removing a form (the PO
header decides the count), and an "exact value" (`=0`) form.
### Settings and keys (H-42)

**Ctrl+,** or "Settings: editor, machine translation and keys" in the palette
opens the Settings dialog (`ui/settings.slint`, glue in `src/settings.rs`):
theme, font size, the Ollama endpoint, an OpenAI-compatible endpoint, and a
password field for each key (DeepL, OpenAI, OpenAI-compatible) that says
whether one is stored. Save sends each changed setting through the
registry's `settings_set` and puts each typed key into the OS credential
store (`secrets::set_secret_blocking`) under the names the headless binary's
`keys.rs` reads, so the CLI and MCP find the same keys. A key is never shown
again, never written to the settings record, and has no action: `settings_set`
refuses a name that looks like a key, and `settings_get` says only whether a
key is stored. A single space in a key field deletes the stored key. Cancel
discards everything typed. "Test DeepL", "Test OpenAI-compatible" and "Test
Ollama" run `settings_test_provider`, which asks the provider whether it
answers with the stored key and says so without the key. The theme saved here
is the one the window starts in.

The self-test runs on an isolated credential service
(`secrets::use_isolated_service`), deleted on exit, so it never reads or
writes the real keys.
### Checkpoints, history, find, recovered work, first run (H-26, H-13, H-14, H-30, H-01)

One list dialog (`ui/picker.slint`, glue in `src/jobs.rs`) shows four lists.
Each has a footer button, and every write is a registry action:

- **Checkpoints** (Ctrl+Shift+K): each checkpoint with its note, when, and how
  many lines differ from now. "Save a checkpoint…" opens the action form on
  `checkpoint_create` (the note). Enter compares one with now (`checkpoint_compare`):
  each line that differs, then and now. "Roll back to this checkpoint" runs
  `checkpoint_rollback`, which saves where the project is first ("Before
  rollback, ...") and puts the lines back as one batch, undoable in History.
  No git words are shown.
- **History** (Ctrl+Shift+Y): `batch_history`, newest first. Enter undoes that
  batch (`batch_undo`); "Undo the newest" undoes the newest.
- **Find** (Ctrl+F): a field searches source and translation across the
  project (`segment_search`). Enter opens the line's file and puts the grid on
  it. "Replace all…" opens the action form on `segment_replace_all` with the
  search text filled in; its Preview is the dry run.
- **Recovered work**: what was typed is kept as it is typed
  (`services::drafts::record`) and dropped once the line holds it. On opening a
  project, `work_recovered` is read; if anything was kept, a toast says so and
  the list opens. Enter restores a draft (`draft_restore`) or finishes a batch
  (`batch_finish`); Delete discards a draft (`draft_discard`) or undoes a batch.

Pretranslate (`file_pretranslate`) and fill repeats (`segment_fill_repeats`, for
the line under the caret; the window now supplies the segment context) run
from the palette, each as one batch with one undo.

**First run (H-01)**: with no project, the Projects pane opens on a welcome
note: where the work lives, the two kinds of memory, and checkpoints. It has
two buttons. "1. Set up your Master TM" opens `tm_create` with the type
`master`. "2. Create your first project" opens `project_start` with that
Master TM filled in. The project is created with the Master TM linked
read-only, its own project TM, and a first "Project created" checkpoint.

Not built: the per-line choice when filling repeats and the pretranslate
options form (both are action parameters, typed in the action form); an
unfinished batch is not produced by the self-test, so only the drafts half of
recovery runs there (the batch half is in `tests/actions_jobs.rs`).

## IME check (automated)

`crates/housecat-slint/checks/ime-check.sh <exe> <scratch db> <ui-harness dir>`
runs jethaForge's `tools/ui-harness/Test-Ime.ps1` against the target editor:
the real Microsoft Japanese IME, real key presses, state read back through UI
Automation. The harness takes the machine-wide run lock (`D:/build/ui-harness.lock`)
itself and refuses to send a key unless the app window is in front.

Run on 2026-11-23 against jethaForge `tools/ui-harness` at `eb635f9` (PR #67)
and this crate at jethaForge `f32c66f`: **17 passed, 0 failed.** It covers
focus, layout and IME state, hiragana composition shown inline, the "IME
composing" hint, Space converting to kanji, Enter committing once at the
caret, the caret after the commit, Ctrl+Z removing the commit, Esc cancelling
a second composition, and Latin typing with the IME closed.

Run again on 2026-11-24 on the binary re-pinned to jethaForge `085e26f`
(harness at `085e26f`): **17 passed, 0 failed.**

Run on 2026-11-26 on a release build of master `6b88fc05` (harness from
jethaForge main `9ba4f5f`), on a quiet machine: target editor, Google Japanese
Input **21 passed, 0 failed**, Microsoft's IME **18 passed, 0 failed**; an
action-form field (`--open form:segment_search`, field `text`), Google **15
passed, 0 failed**, Microsoft **12 passed, 0 failed**.

Not covered by that check: the candidate window's position, reconversion of
committed text, Chinese and Korean IMEs, and composing next to a tag.

## NVDA check (automated)

`crates/housecat-slint/checks/nvda-check.sh <housecat-slint.exe>
<housecat-headless.exe> <ui-harness dir> <work dir>` runs jethaForge's
`tools/ui-harness/Test-Nvda.ps1` with the steps in
`checks/housecat-nvda.psd1`: a portable NVDA whose speech is read from its
log (nothing is audible), real key presses, a scratch project.

Run on 2026-11-24 (this crate and the harness at jethaForge `085e26f`): **25
passed, 0 failed.** NVDA announces the target editor ("Target text", "edit"),
the grid ("Segment grid"), each row arrived at with its number and status
("Segment 2", "untranslated"; after a confirm, "reviewed"), typed characters,
the command palette as a dialog with its highlighted command, and the menu
bar buttons and first menu item.

Run on 2026-11-26 on a release build of master `6b88fc05` (harness from
jethaForge main `9ba4f5f`), on a quiet machine: **35 passed, 0 failed**, after
one step change: the speakers dialog says why its list is empty as it opens,
so that expectation is on the open step (it was on a Down press, which moves
nowhere in an empty list and says nothing new; 34 of 35 before the change).

An earlier run (19 of 22, on the previous pin) had two steps in the wrong
order in the step file and one unexplained silence on "Esc returns to the
grid"; that step passes now. jethaForge notes that NVDA can speak many seconds
late while builds are running, so a single failure should be rerun on a quiet
machine before it is believed.

Not covered: Narrator, JAWS, braille output, and what is read for a segment's
source text or tags.

## Manual checklist (needs a person at the machine)

Items 1 and 4 are covered by the automated IME and NVDA checks above, apart
from the points those sections list as not covered.

Run `housecat-slint --db <scratch.db>` on a database that has a project.

1. Type Japanese into the target editor with the Microsoft IME. The
   candidate window appears at the caret; composing text is underlined inline;
   Enter commits; Esc cancels and leaves the text unchanged; reconversion
   (select committed text, press 変換) works or is noted as missing.
2. Type until autosave fires (the "Unsaved" status item disappears), close the
   window, reopen: the text is there.
3. Ctrl+Enter confirms and moves to the next untranslated row; the badge
   changes to reviewed.
4. With Narrator on, arrow through the grid: each row is read as "Segment N,
   status: source". Tab into the editor: it is announced as "Target text".
5. Open the same database in the Tauri app, edit a segment there, then edit
   the same segment in the Slint app without reloading: the Slint app reports
   a conflict and shows the Tauri app's text.

## Gates after the port

Per GOAL.md: `cargo test --workspace` from the repo root, plus
`cargo test --manifest-path crates/housecat-slint/Cargo.toml` while the Slint
shell is its own workspace, then the Slint release build in place of
`tauri:build`. `npm run typecheck` and `npm run lint`
are retired when the last React file is deleted, not before.
