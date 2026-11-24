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
(`kit.rs`, `project.rs`, `file.rs`, `segment.rs`, `tm.rs`, `glossary.rs`,
`links.rs`, `qa.rs`, `cards.rs`), each exporting an `ACTIONS` list. To add an action, add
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
| `kit_segment_list` | H-37 | no | `kit_id` | `count`, `segments`, each with its `segment_id`, `chunk_id`, `scene_id`, `position` and `status` |
| `kit_record_list` | H-37 | no | `kit_id` | `count`, `records`, each with its `kind` (`entity`, `alias`, `fact`), Byron `id` and `row` |
| `tm_create` | H-12 | yes | `name`, `source_lang`, `target_lang`, `tm_type` (`project` by default, or `master`) | `id`, `tm`; the same name, languages and type again returns the existing one |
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
| `card_list` | H-19 | no | `project_id` | `count`, `cards`, each with its `id`, `name`, `revision`, `origin` (`json`, `png`, `created`) and `kept` |
| `card_get` | H-19 | no | `card_id` | the card with `fields` (every field HouseCat edits, by its SillyTavern name) |
| `card_create` | H-19 | yes | `project_id`, `name` | the card with its `id`; the same name again returns the existing one |
| `card_import` | H-19 | yes | `project_id`, `path` (a `.json` or card `.png`) | the card with its `id`; a file with the same bytes as one already imported returns that card with `changed: false` |
| `card_save` | H-19 | yes | `card_id`, any of `name`, `description`, `personality`, `scenario`, `first_mes`, `mes_example`, `creator_notes`, `system_prompt`, `post_history_instructions`, `creator`, `character_version`, `tags`; `note`; `project_id` (optional) | `revision`, `changed_fields`, `stale_segment_count`; nothing changed makes no revision and gives `changed: false` |
| `card_revision_list` | H-19 | no | `card_id` | `count`, `revisions` (newest first), each with `revision`, `note`, `created_at` |
| `card_revision_compare` | H-19 | no | `card_id`, `from`, `to` | `count`, `differences`, each with `field`, `before`, `after` |
| `card_export` | H-19 | yes | `card_id`, `output_path`, `format` (`json` or `png`; by default from the path) | `path`, `bytes`, `kept`, `fidelity`; the same bytes again gives `changed: false` |

Over MCP, `project_id` (and `project_get`'s `id`) may be left out once
`project_open` has set a session project.

Three things about these that are not the general rule:

- `file_import` of a Word document has no dry run (the original is stored in
  the asset store, which a transaction cannot roll back) and says so; a
  second import of the same document is refused with its `file_id`.
- A dry run of `file_import` for a file the project does not hold yet reads,
  parses and segments the file and gives every refusal the import would,
  then stops before storing anything; its `file_id` is null.
- `file_reimport` and a repeated `file_import` record one ledger operation
  each time they run, even when the file has not changed and `changed` is
  `false`.

About the card actions:

- They are the SillyTavern card model (a card, a revision per save). The
  `character_*` tools are a different model (narrative characters with voice
  phases). The two are not merged; a card is not a character.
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

## Tools that are not in the registry yet

34 tools predate the registry: `project_open` (which stays hand-written: it
is the MCP session's state, not an action), the rest of `segment_*`
(`segment_batch_v2`, `segment_grid_v2`, `segment_undo_v2`,
`segment_resume_v2`, `segment_variants`, `segment_variant_edit`),
`tm_import_bilingual`, `tm_export_tmx`, `glossary_export_tbx`,
`segmentation_preview`, `pretranslate`, `prompt_*`, `character_*`,
`file_export_preserved`, `project_backup`, `project_restore`,
`workspace_snapshot`, `workspace_restore`, `git_checkpoint_create`, `voice_*`
and `mt_translate`. They are hand-written in
`crates/housecat-headless/src/mcp/server.rs`, most have no `dry_run`, and they
report a failure as an MCP error with a message rather than
`{ error, next }`. They move into the registry one journey at a time; the
catalogue test in that file names every tool, so a move is visible.
