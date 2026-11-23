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

Actions in the registry follow these rules, and tests hold them to it
(`crates/housecat-core/tests/actions_registry.rs`):

1. **Names are `noun_verb`** in snake_case, named for what the person is
   doing: `kit_import`, `returns_export`.
2. **A write takes `dry_run`.** With `"dry_run": true` nothing is written, to
   the database or to disk, and the result says what would happen. The same
   refusals apply, so a dry run that succeeds predicts a real run that does.
   A read rejects `dry_run`.
3. **A write reports `changed` and is safe to repeat.** The same call made
   twice succeeds the second time with `"changed": false`.
4. **A failure says what to do next.** The tool result has `isError: true`
   and structured content `{ "error": "...", "next": "..." }`, where `next`
   is an instruction that can be followed as written. On the command line
   stdout stays empty, the same object is printed on stderr as JSON, and the
   exit code is 1.
5. **Unknown arguments are refused,** as are missing required ones and values
   of the wrong type, before anything runs.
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
`project_files`, `tm_list`, `tm_find_matches`, `glossary_list`) is text only,
because MCP allows only an object as structured content.

## Tools that are not in the registry yet

The other 64 tools (`project_*`, `segment_*`, `file_import`, `tm_*`,
`glossary_*`, `voice_*`, `mt_translate`, ...) predate the registry. They are
hand-written in `crates/housecat-headless/src/mcp/server.rs`, most have no
`dry_run`, and they report a failure as an MCP error with a message rather
than `{ error, next }`. They move into the registry one journey at a time; the
catalogue test in that file names every tool, so a move is visible.
