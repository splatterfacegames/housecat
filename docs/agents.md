# HouseCat for agents

How an agent drives HouseCat, and what it can rely on. The same conventions
are used by Byron's MCP server, so one agent can work across both.

## Starting the server

```bash
cargo build -p housecat-headless
housecat-headless --db <path-to-scratch.db> mcp
```

It speaks MCP (JSON-RPC) on stdio. `HOUSECAT_DB` works instead of `--db`.
**Always pass a database path when experimenting:** without one the binary
opens the database the desktop app uses.

A project must exist before most tools are useful:
`project_create { name, source_lang, target_lang, path }` returns its id.
`project_open { project_id }` makes it the session project, after which
`project_id` may be left out of tools that take one.

Every tool is also a command: `housecat-headless do <action> --flag value`.
`housecat-headless do --help` lists the actions in the registry;
`do <action> --help` shows its flags.

## The action registry

`housecat_core::services::actions` holds one description per action: id,
title, what it does, its parameters and the function that runs it. The MCP
tool, the `do` subcommand and the Slint command-palette entry are generated
from that description; nothing about an action is written again in a front
end.

The engine (argument checking, the schema, the palette, `Failure`) is
`services/actions/mod.rs`. The actions are one module per area beside it
(`kit.rs`, `project.rs`, `file.rs`, `segment.rs`, `batch.rs`, `tm.rs`,
`glossary.rs`, `links.rs`, `qa.rs`, `prompt.rs`, `voice.rs`, `mt.rs`,
`workspace.rs`, `cards.rs`), each exporting an `ACTIONS` list. To add an action, add
an entry and its function to the area's module; a new area is a new module
named in `AREAS` in `mod.rs`.

Actions in the registry follow these rules, and tests hold them to it
(`crates/housecat-core/tests/actions_registry.rs`):

1. **Names are `noun_verb`** in snake_case, named for what the person is
   doing: `kit_import`, `returns_export`. A tool that predates the registry
   keeps the name its callers already use (`segment_edit_v2`, `qa_check`).
2. **A write takes `dry_run`.** With `"dry_run": true` nothing is written, to
   the database or to disk, and the result says what would happen. The same
   refusals apply, so a dry run that succeeds predicts a real run that does.
   A read rejects `dry_run`. Where the service validates and writes in one
   transaction (edits, confirm, links, imports, reimport), the dry run is
   that transaction run for real and rolled back, so it is exact; it does
   not use up an `operation_id`.
3. **A write reports `changed` and is safe to repeat.** The same call made
   twice succeeds the second time with `"changed": false`. An edit that
   carries an `operation_id` (`segment_update`, `segment_edit_v2`,
   `segment_confirm`) instead replays the receipt of the first call.
4. **A failure says what to do next.** The tool result has `isError: true`
   and structured content `{ "error": "...", "next": "..." }`, where `next`
   is an instruction that can be followed as written. A refused edit also
   carries `operation_id` and `outcome` beside them. On the command line
   stdout stays empty, the same object is printed on stderr as JSON, and the
   exit code is 1.
5. **Unknown arguments are refused,** as are missing required ones and values
   of the wrong type, before anything runs. A list may be given as a JSON
   array or as one comma-separated string. On the command line an integer is
   `--limit 5`, a boolean is `--read-only` or `--read-only false`, and a JSON
   object is a quoted string: `--patch '{"target": {"set": "Hello"}}'`.
6. **Paths in results are absolute,** so they can be handed to another server.

### Actions

| Action | Journey | Writes | Arguments | Returns |
|---|---|---|---|---|
| `kit_import` | H-35 | yes | `project_id`, `path` (the kit folder) | `kit_id`, `path`, `segments`, `files`, `glossary_entries`, ...; an already imported kit returns its `kit_id` with `changed: false` |
| `kit_list` | H-35 | no | `project_id` | `count`, `kits` |
| `kit_diff` | H-36 | no | `kit_id`, `new` (the newer kit folder) | the segments the author's changes affect, each with its Byron chunk id |
| `kit_note_add` | H-37 | yes | `kit_id`, `text`, and exactly one of `fact`, `chunk`, `segment_id` | `note` (with its stable `id`); the same text on the same target returns the existing note |
| `kit_note_list` | H-37 | no | `project_id` | `count`, `notes` |
| `kit_note_delete` | H-37 | yes | `note_id` | `deleted`; a note that is not there gives `changed: false` |
| `returns_export` | H-37 | yes | `kit_id`, `out` (a file outside any `.byron` folder) | `path`, `notes`, `fact_notes`, `chunk_notes` |
| `kit_segment_list` | H-37 | no | `kit_id` | `count`, `segments`, each with its `segment_id`, `chunk_id`, `scene_id`, `position`, `status` and `source` |
| `kit_record_list` | H-37 | no | `kit_id` | `count`, `records`, each with its `kind` (`entity`, `alias`, `fact`), Byron `id` and `row` |
| `tm_create` | H-12 | yes | `name`, `source_lang`, `target_lang`, `tm_type` (`project` by default, `master`, or `client`: quarantined, never confirmed into, merged or exported with the master; its matches carry `tm_source: client`) | `id`, `tm`; the same name, languages and type again returns the existing one |
| `glossary_create` | H-15 | yes | `name`, `source_lang`, `target_lang` | `id`, `glossary`; the same name and languages again returns the existing one |
| `file_export` | H-04 | yes | `file_id`, `output_path`, `format` (optional) | `path`, `format`, `segment_count`; the same bytes again gives `changed: false` |
| `file_set_aside` | H-05 | no | `file_id` | the worked segments reimports removed from the file |
| `file_restore_removed` | H-05 | yes | `file_id`, `segment_ids` (optional) | `restored`, `already_present`, `would_restore` |

| `project_list` | H-40 | no | none | a JSON array of projects |
| `project_get` | H-40 | no | `id` (or `project_id`) | the project, with statistics counted now |
| `project_create` | H-40 | yes | `name`, `source_lang`, `target_lang`, `path` | the project with its `id`; the same folder, name and languages again returns the existing one |
| `project_stats` | H-40 | no | `project_id` | `total_segments`, `translated`, `draft`, `reviewed`, `approved`, `locked`, word counts, `segment_progress` |
| `project_files` | H-40 | no | `project_id` | a JSON array of files |
| `file_import` | H-40 | yes | `project_id`, `file_path` | `file_id`, `filename`, `segment_count`, `source_lang`; a path the project already holds is reconciled (`reconciled`) and an unchanged file gives `changed: false` |
| `file_reimport` | H-05 | yes | `file_id` | the reconciliation receipt; an unchanged file gives `changed: false` |
| `segment_list` | H-40 | no | `project_id`, `status`, `limit` | `total`, `count`, `segments` |
| `segment_get` | H-40 | no | `id` | `previous`, `current`, `next` |
| `segment_update` | H-40 | yes | `id`, `target`, `status`, `expected_revision`, `operation_id` | `operation_id`, `outcome` |
| `segment_edit_v2` | H-40 | yes | `segment_id`, `expected_revision`, `operation_id`, `patch`, `draft_key` | `operation_id`, `outcome` |
| `segment_confirm` | H-40 | yes | `segment_id`, `expected_revision`, `operation_id`, `tm_id` | the receipt: `revision`, `status`, `status_changed`, `tm`, `learned`, `not_learned` |
| `segment_find` | H-40 | yes | `project_id`, `find`, `replace`, `regex`, `case_sensitive` | `total_matches`, `matches`, `replaced`, `replacements`, `skipped`; writes only with `replace` |
| `tm_list` | H-12 | no | none | a JSON array of memories |
| `tm_import_tmx` | H-12 | yes | `tm_id`, `file_path` | `tm_id`, `imported`, `skipped`, `read`; units the memory already holds are skipped |
| `tm_find_matches` | H-40 | no | `text`, `source_lang`, `target_lang`, `tm_ids`, `project_id`, `preceding`, `following`, `threshold`, `segment_id` | a JSON array of matches |
| `tm_concordance` | H-12 | no | `query`, `source_lang`, `target_lang`, `tm_ids`, `limit` | a JSON array of units |
| `glossary_list` | H-15 | no | none | a JSON array of glossaries |
| `glossary_entries` | H-15 | no | `glossary_id` | a JSON array of entries |
| `glossary_match` | H-40 | no | `text`, `target`, `project_id` | the project's terms recognised in the text, with spans |
| `glossary_import_tbx` | H-15 | yes | `glossary_id`, `file_path` | `glossary_id`, `imported`, `skipped`, `read`; entries the glossary already holds are skipped |
| `project_tm_links` | H-12 | no | `project_id` | `links` |
| `project_tm_link` | H-12 | yes | `project_id`, `tm_id`, `priority`, `read_only` | `links`; already linked the same way gives `changed: false` |
| `project_tm_unlink` | H-12 | yes | `project_id`, `tm_id` | `links`; not linked gives `changed: false` |
| `project_tm_relink` | H-12 | yes | `project_id`, `tm_id`, `priority`, `read_only` | `links` |
| `project_glossary_links` | H-15 | no | `project_id` | `links` |
| `project_glossary_link` | H-15 | yes | `project_id`, `glossary_id`, `priority` | `links`; already linked gives `changed: false` |
| `project_glossary_unlink` | H-15 | yes | `project_id`, `glossary_id` | `links`; not linked gives `changed: false` |
| `project_glossary_reprioritise` | H-15 | yes | `project_id`, `glossary_id`, `priority` | `links` |
| `qa_check` | H-40 | no | `segment_id` or `project_id` | the issues found |
| `qa_findings` | H-16 | no | `segment_id` (with an optional `target` to check instead of the stored one) or `file_id` | `count`, `blocking`, `findings`, each with its `key`, rule, severity, message, spans, `blocking` and `ignored` (reason, actor, time, or null) |
| `qa_finding_ignore` | H-16 | yes | `segment_id`, `finding_key`, `reason` | `ignored`; the same finding and reason again gives `changed: false`; a key that is not a current finding of the segment is refused |
| `qa_finding_restore` | H-16 | yes | `segment_id`, `finding_key` | `restored`; a finding that was not ignored gives `changed: false` |
| `segment_batch_v2` | H-40 | yes | `operation_id`, `project_id`, `intent`, `changes` | `operation_id`, `outcome` |
| `segment_grid_v2` | H-40 | yes | `operation_id`, `project_id`, `scope_file_id`, `groups` | `operation_id`, `outcome` |
| `segment_undo_v2` | H-40 | yes | `operation_id`, `project_id`, `original_operation_id` | `operation_id`, `outcome` |
| `segment_resume_v2` | H-40 | yes | `operation_id`, `project_id` | `operation_id`, `outcome` tagged with its `schema`; a dry run for a schema-2 dispatch only |
| `segment_variants` | H-40 | no | `unit_id` | `unit`, `file_snapshot_revision`, `variants` |
| `segment_variant_edit` | H-40 | yes | `unit_id`, `variant_id`, `text`, `expected_variant_revision`, `expected_source_epoch`, `operation_id` | `operation_id`, `outcome` |
| `tm_import_bilingual` | H-12 | yes | `tm_id`, `file_path` | `tm_id`, `imported`, `skipped`, `read` |
| `tm_export_tmx` | H-12 | yes | `tm_id`, `output_path` | `tm_id`, `exported`, `units`; the same bytes again gives `changed: false` |
| `glossary_export_tbx` | H-15 | yes | `glossary_id`, `output_path` | `glossary_id`, `exported`, `entries`; the same bytes again gives `changed: false` |
| `segmentation_preview` | H-40 | no | `project_id`, `text` | the segments the project's rules would make |
| `pretranslate` | H-40 | yes | `project_id`, `tm_ids`, `threshold`, `only_untranslated`, `apply_exact_matches`, `apply_fuzzy_matches`, `lock`, `status` | `total_segments`, `processed_segments`, `exact_matches`, `fuzzy_matches`, `skipped_segments`, `errors` |
| `prompt_list` | H-40 | no | none | a JSON array of prompts, latest version of each |
| `prompt_render` | H-40 | no | `id`, `source`, `target`, `character`, `context_before`, `context_after` | `system_prompt`, `rendered_prompt` |
| `character_list` | H-19 | no | `project_id` or `project_path` (or `path`) | the older name for `card_list`: `count`, `cards` |
| `character_get` | H-19 | no | `id` (UUID, old short id, or first eight characters of the UUID), and `project_id` or `project_path` | the older name for `card_get` |
| `card_migrate_files` | H-19 | yes | `project_id` | `folder`, `found`, `imported`, `already_present`, `unreadable` |
| `voice_list_characters` | H-22 | no | `project_id`, `all` | a JSON array of narrative characters |
| `voice_create_character` | H-22 | yes | `key`, `name`, `series`, `description`, `notes`, `is_placeholder`, `project_id`, `link_project` | `character`, `linked_to_project`; the same key and name again returns the existing one |
| `voice_list_phases` | H-22 | no | `character_id` | a JSON array of phases |
| `voice_import_card` | H-22 | yes | `path` or `json`, `character_id`, `character_key`, `character_name`, `phase_key`, `phase_name`, `phase_index`, `project_id`, `set_as_default_phase` | `character`, `phase`, `created_character`; the same card text for the same character again returns the phase it made |
| `voice_mark_phase_boundary` | H-22 | yes | `project_id`, `character_id`, `phase_id`, `file_id`, `from_segment_id`, `note` | the range restamped, `decided_by`, `reverse_with` |
| `voice_list_boundaries` | H-22 | no | `file_id` or `project_id` | a JSON array of boundaries |
| `voice_clear_phase_boundary` | H-22 | yes | `boundary_id` | `boundary_id`, `existed`, `segments_restamped` |
| `voice_unattributed_speakers` | H-22 | no | `file_id` or `project_id` | `total_tags`, `total_segments`, `tags` |
| `voice_set_speaker` | H-22 | yes | `segment_id`, `character_id` | `speaker_id`, `cleared`, `phases_restamped`, `boundaries_needing_reanchor` |
| `voice_add_alias` | H-22 | yes | `character_id`, `alias`, `project_id`, `global`, `resolve` | `alias`, `scope`, `resolved` |
| `voice_few_shot` | H-22 | no | `project_id`, and `segment_id` or `character_key` with `text`; `phase_key`, `n` | `scope`, `count`, `examples` |
| `mt_translate` | H-10 | yes (it sends text out; it changes nothing here) | `provider`, `text`, `source_lang`, `target_lang`, `api_key`, `model`, `endpoint`, `formality`, `project_id`, `glossary` | the provider's reply: `translation`, `flags`, ...; `changed` is always false |
| `workspace_snapshot` | H-29 | yes | `destination` | `destination`; an existing destination is refused |
| `workspace_restore` | H-29 | yes | `archive`, `workspace_dir` | `archive`, `workspace_dir`, `activated: false`; an existing directory is refused |
| `git_checkpoint_create` | H-40 | yes | `message`, and `path` (or `project_path`) or `project_id` | `commit`, `path`; nothing to commit gives `changed: false` |
| `card_list` | H-19 | no | `project_id` | `count`, `cards`, each with its `id`, `name`, `revision`, `origin` (`json`, `png`, `created`) and `kept` |
| `card_get` | H-19 | no | `card_id` | the card with `fields` (every field HouseCat edits, by its SillyTavern name) |
| `card_create` | H-19 | yes | `project_id`, `name` | the card with its `id`; the same name again returns the existing one |
| `card_import` | H-19 | yes | `project_id`, `path` (a `.json` or card `.png`) | the card with its `id`; a file with the same bytes as one already imported returns that card with `changed: false` |
| `card_save` | H-19 | yes | `card_id`, any of `name`, `description`, `personality`, `scenario`, `first_mes`, `mes_example`, `creator_notes`, `system_prompt`, `post_history_instructions`, `creator`, `character_version`, `tags`; `note`; `project_id` (optional) | `revision`, `changed_fields`, `stale_segment_count`; nothing changed makes no revision and gives `changed: false` |
| `card_revision_list` | H-19 | no | `card_id` | `count`, `revisions` (newest first), each with `revision`, `note`, `created_at` |
| `card_revision_compare` | H-19 | no | `card_id`, `from`, `to` | `count`, `differences`, each with `field`, `before`, `after` |
| `card_export` | H-19 | yes | `card_id`, `output_path`, `format` (`json` or `png`; by default from the path) | `path`, `bytes`, `kept`, `fidelity`; the same bytes again gives `changed: false` |
| `speaker_list` | H-20 | no | `project_id` | `count`, `speakers`, each with `speaker`, `segment_count`, `character_id` and `card_id` (what the tag resolves to) |
| `speaker_map` | H-20 | yes | `project_id`, `speaker`, `card_id` | `character_id`, `resolved_card_id`; the tag becomes a project alias of the card's character; already mapped gives `changed: false` |
| `speaker_unmap` | H-20 | yes | `project_id`, `speaker` | `still_resolves_to_character_id` (a global alias is not removed); no project mapping gives `changed: false` |
| `schema_report` | H-29 | no | none | what the one-way upgrade to schema 11 did: `from_version`, `report` (sheets, aliases, skipped links with `conflict`s), `text`, `report_file`, `pre_v11_backup` |

Over MCP, `project_id` (and `project_get`'s `id`) may be left out once
`project_open` has set a session project.

### Where an action bends a rule

Rule 2 (a dry run that succeeds predicts a real run that does). These dry
runs run every check but not every later step, so a failure in a later step
is not predicted:

- `file_import` of a file the project does not hold yet reads, parses and
  segments the file and gives every refusal the import would, then stops
  before storing anything (storing is several writes on several connections,
  not one transaction that could be rolled back). A database failure while
  storing is not predicted. Its `file_id` is null.
- `file_import` of a Word document has no dry run at all (the original is
  stored in the asset store, which a transaction cannot roll back) and says
  so; call it without `dry_run`.
- `project_create` checks the name, the languages, whether the folder already
  belongs to a project, and that the path (or the nearest thing above it that
  exists) is a folder. It does not create the folder or initialise git, so a
  folder that cannot be written to is not predicted.
- `file_export` checks that the file exists and that the format is one
  HouseCat writes. Whether this file can be written in that format, and
  whether the destination can be written to, is found by the real run.
- `returns_export`, `tm_export_tmx` and `glossary_export_tbx` do everything
  except write the file, so a destination that cannot be written to is not
  predicted.
- `pretranslate` looks up and classifies every segment and writes nothing. A
  real run records each unit's use as it goes, and use breaks ties between
  equal matches, so where one unit wins repeatedly a later tie can fall
  differently. The counts do not change.
- `workspace_snapshot` and `workspace_restore` have no cheap preview: a dry
  run does the whole thing into the system's temporary folder and deletes it.
  It is exact about everything but the real destination's own disk.

- `mt_translate` sends nothing in a dry run, so what only the provider can
  refuse (a wrong key, an unknown model, a language pair it does not have, a
  rate limit) is not predicted. Everything HouseCat itself refuses is.
- The `voice_*` writes run on a rollback view of the database: the real code
  with nothing kept, so their dry runs are exact.

Rule 3 (safe to repeat):

- `file_import` of a Word document a second time is refused with its
  `file_id` rather than reported unchanged: the service does not compare the
  document's bytes, so it cannot say the two are the same.
- `file_reimport`, and `file_import` of a path the project already holds,
  record one ledger operation each time they run, even when nothing changed
  and `changed` is `false`. `changed` is true when any segment row was
  written (`rows_changed`): a unit added, removed, re-sourced, moved, or
  given new metadata.
- `segment_find` with a replacement that contains the search text finds it
  again on a repeat.
- `workspace_snapshot` and `workspace_restore` never replace what is at the
  destination, so a repeat to the same path is refused; use a new path.
- `pretranslate` with `only_untranslated: false` applies its matches again.
- `git_checkpoint_create` makes no commit when nothing changed and returns
  the existing one.

### What "already holds" means for an import

`tm_import_tmx`, `tm_import_bilingual` and `glossary_import_tbx` (and the
desktop and command-line importers, which are the same service) skip what
the target already holds.

- A translation unit is already held when the memory has one with the same
  source language, target language, source text, target text, both context
  neighbours and both voice keys. Dates, author, origin, quality, usage count
  and TMX properties are not compared: a unit that differs from a stored one
  only in those is skipped, and the stored unit keeps its own. The same
  source with a different target is a different unit and is added.
- A glossary entry is already held when the glossary has one with the same
  source term, target term, part of speech, both definitions, subject, notes
  and the three lists (source synonyms, target synonyms, forbidden terms; an
  empty list and a missing one are the same). Status, examples, the
  case-sensitive and exact-match flags and dates are not compared.

### Characters: two stores, and one that is gone

HouseCat has two things called a character, and an agent has to know which
it is talking about:

| Store | What it is | Tools |
|---|---|---|
| **Character cards** (database: `character_cards`) | A SillyTavern card per character, with a revision per save. What the app's Characters view shows and what a translator edits. | `card_*`, and the older names `character_list` and `character_get` |
| **Narrative characters** (database: `characters`, `character_phases`, `character_aliases`, `character_phase_boundaries`) | Who speaks each line and which phase of that character is speaking; what translation-memory matching in voice goes by. | `voice_*` |

Since schema 11 they are joined: **a card is the editable sheet of a
narrative character's phase.** Every card carries `character_id` and
`phase_id`; a new card (and, at the upgrade, every card that had none) gets
a character and phase of its own, keyed from the card's id and never matched
to another character by name. A speaker tag reaches a card only through the
voice model: tag -> alias -> character -> phase -> that phase's card
(`speaker_map` writes the alias). The old speaker-to-card link table is
gone; the upgrade turned each link into a project alias, kept any alias that
already resolved the tag to another character, and recorded that as a
conflict (`schema_report`). `voice_import_card` still turns a card *file*
into a phase; `card_import` adds a card (with its own sheet character) to the
Characters view.

There used to be a third: card files in the project folder
(`.housecat/characters/**/*.json`), which only the headless `character`
subcommands and `character_list` / `character_get` read, so an agent and the
translator saw different characters. That store is gone as a store. The first
time a project's cards are read (by any tool, the command line or the app),
the files in its folder are brought into the database cards;
`card_migrate_files` does the same on request and has a dry run.

- **The files are never changed or deleted.**
- **No duplicates.** A file is skipped when a card of the project already
  records that file's short id (it was migrated before), or, failing that,
  when a card of the project has the same name, compared without case or
  surrounding space. So it can be run any number of times.
- **What it did is recorded** with the project (`app_settings`,
  `card_file_migration:<project id>`): each file and the card it became or
  matched.
- A file card's voice profile becomes text in the card's `personality`
  (formality, speech patterns, pronouns, sentence endings) and
  `creator_notes` (notes, vocabulary notes); its group becomes the card's
  first tag. Every original value is also kept on the card, where no export
  writes it.
- A project with no card files in its folder is not touched: reading its
  cards writes nothing.

About the card actions:

- They are the SillyTavern card model in the database (a card, a revision
  per save): the cards of the app's Characters view.
- `card_export` says how the bytes relate to what was imported, in
  `fidelity`: `as_imported` (the imported file byte for byte: the card has
  not been edited since), `edited_in_place` (the imported JSON with only the
  edited values replaced), `image_kept` (a PNG whose card chunks were
  rewritten and every other chunk copied through) or `housecat_layout`
  (HouseCat's own V2 JSON, every value kept: a card made here or imported
  from a PNG). A PNG export needs a card imported from a card PNG whose file
  is still in place.
- `card_import` recognises a repeat by the file's bytes, not its path, and
  only among cards the project owns. It returns the existing card even if
  that card has been edited since (`revision` says so); it does not put the
  imported text back.
- `card_create` treats a name the project already has as the same card, so
  two cards with one name cannot be made through it.
- `card_save` cannot change `alternate_greetings` (a list given as one
  string is split on commas, which a greeting contains) or the character
  book. `tags: []` clears the tags.
- A dry run of `card_export` reads the card and, for a PNG, the avatar file,
  gives every refusal the export would, and writes nothing.

`kit_diff` takes the id of the kit already imported and the path of the newer
kit, not two paths: the database is what maps Byron chunks to delivered
segments.

### The Byron round trip

```text
Byron     kit_export { ... }                -> { path }
HouseCat  kit_import { project_id, path }   -> { kit_id }
          (translate; kit_note_add for questions to the author)
HouseCat  returns_export { kit_id, out }    -> { path, notes }
Byron     returns_import { path }, returns_list, returns_decide
Byron     kit_export (revised)              -> { path }
HouseCat  kit_diff { kit_id, new: path }    -> affected delivered segments
```

HouseCat only reads a kit folder and refuses to write anything inside a
`.byron` folder.

### Translating a file (journey H-40)

```text
project_create { name, source_lang, target_lang, path }   -> { id }
project_open { project_id }
tm_create { name, source_lang, target_lang }               -> { id }
project_tm_link { tm_id }
glossary_create { ... }, glossary_import_tbx { glossary_id, file_path }, project_glossary_link { glossary_id }
file_import { file_path }                                  -> { file_id, segment_count }
segment_list { }                                           -> segments, each with `id` and `revision`
  tm_find_matches { text, source_lang, target_lang, tm_ids }
  glossary_match { text }
  segment_edit_v2 { segment_id, operation_id, expected_revision, patch: { target: { set } } }
  qa_check { segment_id }
  segment_confirm { segment_id, operation_id, expected_revision }   (files the line in the project memory)
project_stats { }
file_export { file_id, output_path }                       -> { path }
```

`crates/housecat-headless/tests/mcp_stdio.rs`
(`h_40_an_agent_translates_a_file_through_mcp`) runs exactly this against the
built binary and then checks the database and the exported bytes.

A result that is a JSON object is returned as structured content and as the
same JSON in a text block. A result that is a bare array (`project_list`,
`project_files`, `tm_list`, `tm_find_matches`, `tm_concordance`,
`glossary_list`, `glossary_entries`) is text only, because MCP allows only an
object as structured content.

## Changes for clients

What a caller of the MCP tools would notice, by the pull request that changed
it.

### Moved onto the registry in #53, with the review fixes that followed

All 30 moved tools:

- An argument the tool does not have is refused (it used to be ignored).
- Every failure is a tool result with `isError` and `{ error, next }`, not a
  protocol error.
- Writes accept `dry_run` and add `changed` and `dry_run` to their result.
- A relative path is resolved against the server's working directory, and
  paths in results are absolute.
- For an optional argument, `null` means left out. An empty string means left
  out on a read and is refused on a write.
- A whole number must fit a signed 64-bit integer; a larger one is refused.

Per tool:

| Tool | What changed |
|---|---|
| `project_get` | an unknown id is a refusal (was `null`) |
| `project_create` | the same folder, name and languages returns the existing project with `changed: false`; the same folder with another name or pair is refused with `project_id`; `path` is stored absolute |
| `project_stats`, `project_files`, `glossary_entries` | an unknown id is a refusal (the last two returned `[]`) |
| `segment_list` | `status` accepts `rejected`; a negative `limit` is refused; an unknown project is a refusal (was an empty list) |
| `segment_get` | not found is `{ error, next }` (was a text error) |
| `segment_update`, `segment_edit_v2` | a conflict or rejection carries `error` and `next` beside `operation_id` and `outcome`; `actor_id` is refused (it was ignored on `segment_update`); a negative `expected_revision` is refused |
| `segment_update` | `status: null` is refused, as before |
| `segment_confirm` | refusals are tool results; a negative `expected_revision` is refused |
| `segment_find` | gains `changed`; with `replace` and `dry_run` it lists the replacements it would make |
| `tm_import_tmx`, `glossary_import_tbx` | a unit or entry the target already holds is skipped (see above); `imported` counts what was added; new `skipped` and `read` |
| `tm_find_matches` | `tm_ids` may be left out (the project's linked memories are searched); `tm_ids` and `segment_id` must be UUIDs; a `threshold` outside 0 to 100 and an unknown project are refused |
| `tm_concordance` | leaving out `tm_ids` is refused; `limit` must be 1 to 10000 |
| `project_tm_link`, `project_glossary_link` | linking again the same way gives `changed: false`; linking again with another priority or read-only flag is still refused |
| `project_tm_unlink`, `project_glossary_unlink` | unlinking what is not linked gives `changed: false` (was an error) |
| `qa_check` | with neither `segment_id` nor a project it is a refusal |
| `file_import` | a dry run of a new file returns `file_id: null` and `would_import`; a `.docx` has no dry run; a path already held reports `changed` from what the reconciliation wrote |
| `file_reimport` | new `rows_changed`; `changed` is true when any segment row was written, a reorder included; a dry run adds `would_change` |
| `kit_note_delete` | a dry run of a note that does not exist returns `would_delete: null` |

The same importer change reaches the desktop app and the command line:
`import_tmx` and the glossary import return the number of units or entries
added, `file import-tmx` prints `imported`, `skipped` and `total`, and
`glossary import` prints `imported`, `skipped` and `total`.

### Moved onto the registry in the second move

The 18 tools: `segment_batch_v2`, `segment_grid_v2`, `segment_undo_v2`,
`segment_resume_v2`, `segment_variants`, `segment_variant_edit`,
`tm_import_bilingual`, `tm_export_tmx`, `glossary_export_tbx`,
`segmentation_preview`, `pretranslate`, `prompt_list`, `prompt_render`,
`character_list`, `character_get`, `workspace_snapshot`, `workspace_restore`,
`git_checkpoint_create`. The changes listed above for all moved tools apply to
these too. Per tool:

| Tool | What changed |
|---|---|
| `segment_batch_v2`, `segment_grid_v2`, `segment_undo_v2`, `segment_resume_v2` | a conflict or rejection carries `error` and `next` beside `operation_id` and `outcome`; `actor_id` and other unknown arguments are a refusal, not a protocol error; a dispatch that cannot be resumed is `{ error, next }` |
| `segment_variants` | a segment with no variants, or no such segment, is a refusal (was `null`) |
| `segment_variant_edit` | a rejection (`stale_variant_revision`, `unknown_variant`, ...) carries `error` and `next` beside the outcome |
| `tm_import_bilingual` | units the memory already holds are skipped; `imported` counts what was added; new `skipped` and `read`. The desktop and command-line bilingual import do the same |
| `tm_export_tmx`, `glossary_export_tbx` | `exported` is an absolute path; new `units` / `entries`; `changed` compares the bytes written |
| `pretranslate` | `tm_ids` may be left out (the project's linked memories are used, as the service always allowed) and must be UUIDs; a `status` other than draft, translated or reviewed is refused (it was read as draft); `threshold` outside 0 to 100 is refused |
| `prompt_render` | an unknown prompt is `{ error, next }` |
| `character_get` | an unknown card is a refusal (was `null`) |
| `character_list`, `character_get` | with neither a folder nor a project they are a refusal |
| `workspace_snapshot`, `workspace_restore` | paths in the result are absolute |
| `git_checkpoint_create` | when nothing changed no commit is made (it used to make an empty one): `commit` is the existing one and `changed` is false; `path` in the result is absolute |

### Moved onto the registry in the third move, and the card files

The 12 tools: the eleven `voice_*` tools and `mt_translate`. The changes
listed above for all moved tools apply to these too (unknown arguments
refused, `{ error, next }` tool results, `dry_run` and `changed` on writes).
Per tool:

| Tool | What changed |
|---|---|
| `voice_create_character` | the same `key` and `name` again returns the existing character with `changed: false` (it was a database error); a `key` that belongs to a character with another name is refused with its `character_id`; a field that is not given is no longer cleared on an existing character |
| `voice_import_card` | the same card text for the same character again returns the phase it already made, with `changed: false` (it used to add a second phase each time); `json` may be a string or the object itself, as before; a negative `phase_index` is refused |
| `voice_mark_phase_boundary` | `decided_by` in the result is `agent` over MCP and from the command line, as before; passing `decided_by` is refused (it was ignored) |
| `voice_clear_phase_boundary` | gains `changed` (`existed`) |
| `voice_set_speaker` | an unknown `character_id` is refused before anything is written (it failed in the database) |
| `voice_add_alias` | a tag already mapped to the same character in the same scope is returned with `changed: false` (it was a database error); a tag mapped to another character is refused with that `character_id` |
| `voice_list_phases`, `voice_list_boundaries`, `voice_unattributed_speakers`, `voice_list_characters` | an unknown character, file or project is a refusal (they returned an empty list); with neither `file_id` nor a project the two that take either are a refusal |
| `voice_few_shot` | `n` must be 0 to 1000 |
| `mt_translate` | gains `dry_run`, which calls no provider and returns `would_call`, `provider`, `model`, `endpoint`, `characters`, `bytes`, `glossary_hints`, `glossary_hints_from` and `api_key` (`argument`, `stored` or `none`; never the key); a real reply gains `changed: false` and `dry_run: false`; a `formality` other than formal, informal or default is refused (it was read as default); a provider error is `{ error, next }`; an unknown `project_id` is a refusal |
| `character_list` | reads the database cards, not the card files in the project folder. Returns `{ count, cards }` as `card_list` does (it returned a bare array of file cards with `id`, `name`, `group`, `voiceProfile`, `vocabularyNotes`); a `project_path` must be the folder of a project |
| `character_get` | reads the database cards. Returns what `card_get` returns (`id`, `revision`, `origin`, `kept`, `avatar_path`, `fields`), not the file card; `id` may be the card's UUID, the old short id, or the first eight characters of the UUID |

New: `card_migrate_files`.

The command line: `housecat-headless character ...` works on the database
cards too. `list-cards` and `get` print `id`, `short_id`, `name`, `group`,
`revision`, `modified_at` and `fields`; `create-card`'s voice flags become
text in `personality` and `creator_notes`; `list-groups` lists the first tags
in use; `create-group` is refused (a group is a card's first tag);
`export-card` prints the card's SillyTavern JSON; `migrate-files` is new.
`<project_path>` must be the folder of a project in the database.

## Tools that are not in the registry yet

4 tools are still written by hand in
`crates/housecat-headless/src/mcp/server.rs`:

- `project_open`, which stays: it is the MCP session's state, not an action.
- `file_export_preserved`, which stays and is exempt from the registry's
  rules. Its receipt has a field of its own named `changed` that means "the
  exported document differs from the original", which is not what the
  registry's `changed` means ("this call changed something"); the receipt is
  not renamed, so the tool is not moved.
- `project_backup` and `project_restore`, whose internals are being changed
  on another branch; they move once that has landed.

They have no `dry_run`, and they report a failure as an MCP error with a
message rather than `{ error, next }`. The catalogue test in that file names
every tool, so a move is visible.
