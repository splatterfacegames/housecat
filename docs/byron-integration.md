# Byron integration

HouseCat opens a Byron *kit* (the `.byron` folder Byron exports for a
translator), builds its own glossary, voice phases and segments from it, and
sends the translator's notes back as a *translator-returns* file. All of it is
in `housecat_core::services::byron_kit`; the CLI is `housecat-headless byron`.

## Rules

1. **Byron is the only writer of `.byron` data.** HouseCat never opens a file
   under a kit for writing. `import_kit` and `diff_kit` hash the kit folder
   before and after and fail if it changed. Every output path is checked by
   `refuse_byron_destination`, which refuses a folder named `*.byron`, any
   folder with a `byron.json` manifest above the destination, and the root of
   any imported kit.
2. **No scope logic and no notebook code path.** What a kit may contain was
   decided in Byron at export. HouseCat stores the kit's export bound for
   display and does nothing else with it. A folder with Byron's private lanes,
   or without `kit.json`, is refused by `byron_formats::kit::read_kit`, and
   HouseCat passes Byron's error text through unchanged. A test in
   `byron_kit.rs` reads the module's own source and fails if scope or private
   lane names appear in it.
3. **Chunk ids come from Byron.** They are copied from `read_kit` and stored
   in `byron_segment_chunks`. Nothing in HouseCat computes one.
4. **Phase boundaries stay human-decided.** A kit phase has a story position
   the author set. HouseCat anchors it at the first segment whose position is
   at or after `from` and before `until` (`[from, until)`), through
   `services::voice::mark_phase_boundary` with `decided_by = human`. Positions
   are compared with `byron_core::Position`; segment text is never read.

## The dependency

```toml
byron-formats = { git = "https://github.com/jethac/byron", rev = "<pinned>" }
byron-core    = { git = "https://github.com/jethac/byron", rev = "<pinned>" }
```

The pinned rev is in `crates/housecat-core/Cargo.toml`. `byron-core` is named
in production code only for `Position`. The Byron repo is private, so a build
needs read access to it. Locally that is your own git credentials (set
`CARGO_NET_GIT_FETCH_WITH_CLI=true` if cargo's built-in git cannot
authenticate). In CI, `scripts/configure-byron-auth.sh` installs the
read-only deploy key from the `HOUSECAT_BYRON_DEPLOY_KEY` secret and rewrites
`https://github.com/jethac/byron`, and only that URL, to an ssh host alias
that uses it. The rewrite lives in the job's environment, not in the runner's
global git config.

Both repos use rusqlite 0.32 (libsqlite3-sys 0.30.1). If either moves, cargo
will report a `links = "sqlite3"` conflict; fix it by aligning versions, not
by patching.

## What import does

`housecat-headless byron import-kit <project-id> <kit-folder>`

| Kit content | Becomes in HouseCat |
|---|---|
| `glossary.tbx` | a glossary named `Byron kit: <folder>`, imported by the existing TBX importer and linked to the project |
| `style/voice/<entity>/<phase>.json` (SillyTavern V2 card) | a character keyed by the Byron entity id, one phase per card keyed by the Byron phase id, the card text stored byte for byte |
| `style/voice/<entity>/phases.yaml` (`from`, `until`) | phase boundaries, one per scene file the phase covers |
| `prose/**/scene-*.md` | one project file per scene (a copy under `<project>/byron-kits/<folder without .byron>/`), one segment per Byron chunk, in order |
| chunk ids | `byron_segment_chunks(segment_id, chunk_id, position, scene_id)` |
| `entities.jsonl`, `aliases.jsonl`, `facts.jsonl` | `byron_kit_records`, for a reference panel; each fact with the fingerprint of the row as delivered |

Importing the same kit twice into one project is refused. Importing a newer
kit over an older one (carrying translations across) is not implemented; use
`diff` to see what changed.

The new tables are `CREATE TABLE IF NOT EXISTS` in `SCHEMA_SQL` only. Opening
an existing database creates them; there is no schema version bump.

## Kit diff

`housecat-headless byron diff <kit-id> <newer-kit-folder>`

Calls Byron's `diff_kits` and `affected_chunks`, then looks each affected
chunk id up in `byron_segment_chunks`. A segment counts as *delivered* when
its status is translated, reviewed or approved. The report lists every
affected segment with Byron's reasons, the delivered subset, and new chunks
that have no segment yet.

How Byron decides a chunk is affected by a changed fact is a surface-form
match (the entity's alias names found in the chunk text). It can miss a
pronoun and it can hit a namesake. The report says so in its `matching`
field. The old kit must still be where it was imported from and unchanged.

## Translator returns

```
housecat-headless byron note-add <kit-id> --fact <fact-id> --text "..."
housecat-headless byron note-add <kit-id> --segment <segment-id> --text "..."
housecat-headless byron export-returns <kit-id> <file.jsonl>
```

The file is Byron's translator-returns v1 (see Byron
`docs/translator-returns.md`), written by Byron's own
`write_translator_notes`. Note ids are `hc-<uuid>` and never change, so
exporting twice and importing twice is a no-op on the Byron side. Notes are
immutable in HouseCat: to change one, delete it and add another. A note on a
fact carries the fingerprint of the fact as the kit delivered it, so Byron can
tell whether the author has edited the fact since.

## Backup and restore

A project archive (`housecat-headless project backup`) carries a project's
kits: the rows of `byron_kits`, `byron_segment_chunks`, `byron_kit_records`
and `byron_notes`, with the segments, glossary, characters and phase
boundaries the import made. Restored into another database, `byron kits`,
`segments`, `records`, `notes`, `snapshot`, `note-add` and `export-returns`
give what they gave before the backup; a returns file exported after the
restore is byte for byte the one exported before it.

The archive is format 3 with four more table members (39 instead of 35). A
project with no kit rows is written with the 35 tables it always had, so a
build from before this change still restores it. The same build refuses an
archive that carries kits with "manifest lists 39 tables, the codec has 35"
and restores nothing.

The kit folder is not in the archive. Byron is its only writer and it is not
HouseCat's to copy around. `byron_kits.kit_path` is restored as it was: the
place the kit was read from, on the machine that imported it. So after a
restore on another machine:

- Everything above works from the database alone.
- `byron diff` has to read the kit as it was imported. With no folder at
  `kit_path` it fails with "the kit folder ... is not on this machine" and
  names the fix. It does not report a changed kit.
- `housecat-headless byron relocate-kit <kit-id> <folder>` points the kit at
  a copy of the folder. The copy must hash to the `tree_sha256` stored at
  import, or it is refused and nothing changes. The folder is only read.
- Importing the same kit folder into the restored project is refused as
  already imported, as it would have been before the backup.

Two columns are references without a foreign key: `byron_kits.glossary_id`
and `byron_notes.segment_id`. If the glossary was deleted, or the segment a
note was written on is gone, the id names nothing and the row is archived as
it stands. A restore is refused as a collision when the destination database
holds a glossary or segment with that id which the archive does not carry,
because the kit or note would then point at another project's data. A kit
glossary that still exists travels with the kit even if the project has
unlinked it. (A deleted glossary that the project's settings still name
stops the backup with `archive_dependency_unavailable`, as it did before
kits were carried.)

A project is archived only when each of its files has an adopted source
generation, kit scenes included. `import-kit` does not adopt them, and no
importer in the product does yet; until one does, the backup of a project
with files stops with `asset_snapshot_unavailable`.

## Windows line endings

Chunk ids depend on prose bytes. Do not keep a kit under a git checkout with
`core.autocrlf=true`; read it from where Byron exported it.

## Tests

`crates/housecat-core/tests/byron_round_trip.rs` builds a real kit with
Byron's fixture exporter and covers steps 2 to 6 of the round-trip plan in
Byron `TDD.md` section 9.1. Byron's side (importing the returns file into the
review queue) is tested in Byron.
