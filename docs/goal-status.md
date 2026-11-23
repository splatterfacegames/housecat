# GOAL status: Housecat lane

Plan: `B:\docs\notes\GOAL.md` (2026-11-23). This file records what the
Housecat lane did, with the commands and their results. A line says "pass"
only if the command was run in this session and its output read.

Environment: Windows 11, rustc 1.98.1, cargo 1.98.1, node v24.15.0. Cargo
output went to `D:\build\housecat\target*` because `B:` had 21 GB free. Logs
are in `D:\build\housecat\logs\` (local, not committed).

Last updated: 2026-11-23.

## Summary

| GOAL step | State |
|---|---|
| 0. Fetch and update `master` | Done. Already at `origin/master` `5158c36`. The GitLab remote timed out and was not fetched. |
| 0. Gates on `master` | All four pass. |
| 0. Review `attack/l08-04-editable-variants` | Reviewed, one test fixed, gates pass. PR #35 against `integration/attack-plan`. Not merged. |
| 0. Review `attack/l09-02-segmentation-wiring` | Reviewed, one test fixed, gates pass. PR #36 against `integration/attack-plan`. Not merged. |
| 0. Issues #8, #10, #12 | Progress made without keys; a manual checklist covers the rest. None closed. |
| 4. Byron integration | Interface agreed with the Byron lane. Kit import, kit diff and translator-returns export implemented in `housecat_core::services::byron_kit` with CLI coverage. Housecat's half of the round trip passes. PR open. Not merged. |
| 3. Port to the Slint shell | Not started. No `SPIKE-VERDICT` had arrived from the jethaForge lane when this was written. |

## Step 0: gates on `master` (`5158c36`)

| Gate | Command | Result |
|---|---|---|
| typecheck | `npm run typecheck` | pass, exit 0 |
| lint | `npm run lint` | pass, exit 0: 0 errors, 1 warning (`CheckpointDialog.tsx:114` `react-hooks/exhaustive-deps`) |
| Rust tests | `cargo test --workspace` | pass, exit 0: 923 passed, 0 failed, 0 ignored |
| bundle | `npm run tauri:build` | pass, exit 0: `HouseCat_0.1.0_x64_en-US.msi` (52.9 MB) and `HouseCat_0.1.0_x64-setup.exe` (33.6 MB) |

The bundle was built, not installed or launched. GOAL "done" item 3 (a release
build that was actually launched and used) is not met by this.

`cargo test` and `tauri build` rewrite `src/types/generated/*.ts`,
`src-tauri/gen/schemas/*.json` and `src-tauri/Cargo.toml` with different line
endings on Windows. `git diff --ignore-cr-at-eol` was empty, so they were
restored.

## Step 0: the two attack branches

Both branches sit on `integration/attack-plan`, not on `master`.
`integration/attack-plan` is 186 commits ahead of `master` and 38 behind, 95
files under `src/` differ, and it pins an older frontend stack
(`jethac/tools-frontend-stack#9b0014c`). A PR against `master` would carry
all of that, so both PRs target `integration/attack-plan`.

**Open decision, not this lane's to make:** whether `integration/attack-plan`
lands on `master`. Recommendation: merge #35 and #36 into
`integration/attack-plan` (they are green there), and treat
integration-to-master as its own task, after the Slint port has removed the
React files that make up most of the conflict.

### `attack/l08-04-editable-variants`: PR #35

https://github.com/splatterfacegames/housecat/pull/35

- As handed over (`f95d105`), `cargo test --workspace` **failed**:
  `stdio_handshake_lists_tools_and_honors_the_session_project`, "unexpected
  tool count ... left: 62 right: 60". The branch adds two MCP tools and
  `crates/housecat-headless/tests/mcp_stdio.rs` still listed 60.
- Fixed in `289bf63` (adds `segment_variants` and `segment_variant_edit` to
  the expected list).
- After the fix: `cargo test --workspace --no-fail-fast` 1354 passed, 0
  failed. `npm run typecheck` pass. `npm run lint` pass (same one warning).
  `tauri:build` not run on this branch.
- It needed `npm ci` and `npm run build` in the worktree first: the Tauri
  crate does not compile without `dist/`.
- Review against `packets/L08-04.md`: all seven deliverables are present and
  each packet invariant has a test. Gaps for a reviewer: the "three adapters
  produce identical rows" invariant is a source-text check, not a behavioural
  test; there is no end-to-end backup, restore, export test for an edited
  plural; one rejection code (`revision_overflow`) is outside the contract's
  list. Editing through the UI is not claimed and no control exists.

### `attack/l09-02-segmentation-wiring`: PR #36

https://github.com/splatterfacegames/housecat/pull/36

- The same stale list would have failed here (the branch adds
  `segmentation_preview`, 60 to 61). Fixed in `b25d581` before the first run,
  so the failure was not observed on this branch.
- `cargo test --workspace --no-fail-fast`: 1353 passed, 0 failed. `typecheck`
  and `lint` were not rerun here: `src/` and `package.json` are identical to
  #35's tree.
- Review against `packets/L09-02.md`: settings in `ProjectSettings` with no
  DDL; an exhaustive per-format policy where only `Txt` is segmented; a
  preview service on all three adapters; SRX refused, with the three
  constructs the engine cannot express named and pinned by a test. Still
  open, as the worker reported: `services::reconcile` re-parses through the
  unsegmented path, which is why the setting is off by default.

## Step 0: issues #8, #10, #12

There is no DeepL or OpenAI key on this machine (`cmdkey /list`, `bws`), and
no local Ollama or LM Studio. A live run was made later the same day through
OpenRouter with the OpenAI-compatible provider (`tests/mt_live.rs`). The first
run found that `google/gemini-2.5-flash-lite` obeyed an instruction planted in
the source text. That is fixed in two layers (JSON-structured request, checked
reply with flags). Final runs: 5 passed twice each on
`anthropic/claude-haiku-5.5`, `google/gemini-2.5-flash-lite` and
`openai/gpt-4o-mini`. Details, cost, limits and what is still open (DeepL, the
desktop panel) are in `docs/acceptance/manual-checklists-8-10-12.md`.

Branch `goal/step0-housekeeping`:

- `crates/housecat-core/tests/mt_wire.rs`: six tests that run the DeepL and
  OpenAI providers against a local TCP listener and assert the request path,
  auth header and body (including the character-context field) and the
  mapping of 401, 403 and 429. `cargo test -p housecat-core --test mt_wire`:
  6 passed. This pins the request side of #10 only.
- `DeepLProvider::with_base_url`, so the provider can be pointed at a proxy
  or a test listener.
- `housecat-headless mt --context <text>`: the CLI built every request with
  `context: None`, so it could not send character context to any provider.
- `docs/acceptance/manual-checklists-8-10-12.md`: exact steps, with pass and
  fail conditions, for the DeepL and OpenAI legs of #10, the one remaining
  item of #12 (a real request with the card brief, and a real voice verdict),
  and the seven-format desktop spot check that #8 still wants.

`cargo test --workspace --no-fail-fast` on the branch: 929 passed, 0 failed
(master 923 plus the six wire tests). `typecheck` and `lint` not rerun: no
file under `src/` changed.

No issue was closed or relabelled.

## Step 4: Byron integration

Branch `byron/kit-integration`. Design and rules: `docs/byron-integration.md`
on that branch.

Interface agreed with the Byron lane before coding:

- Dependency: `byron-formats` and `byron-core` from
  `https://github.com/jethac/byron`, rev
  `2c078d2367ee96dc2e1cb6ea5d999baa24def611` (Byron PR #103, branch
  `integration/kit-reader`, not yet on Byron `main`).
- Kit layout as Byron's exporter writes it (`glossary.tbx`, `register.yaml`
  and `lorebook.json` at the kit root).
- Housecat reads a kit only through `byron_formats::kit::read_kit`, which the
  Byron lane added for this. Chunk ids come from it and are never recomputed.
- Phases are `[from, until)`, compared with `byron_core::Position`.
- Kit diff uses Byron's `diff_kits` and `affected_chunks`.
- Translator returns v1 are written by Byron's `write_translator_notes`.

What was built:

- `services::byron_kit`: `import_kit`, `list_kits`, `kit_snapshot`,
  `list_kit_segments`, `list_kit_records`, `diff_kit`, `add_note`,
  `list_notes`, `delete_note`, `export_translator_returns`, plus the guards
  `tree_sha256` and `refuse_byron_destination`.
- Four tables, added to `SCHEMA_SQL` only (`CREATE TABLE IF NOT EXISTS`, no
  version bump): `byron_kits`, `byron_segment_chunks`, `byron_kit_records`,
  `byron_notes`.
- `housecat-headless byron`: `import-kit`, `kits`, `snapshot`, `segments`,
  `records`, `diff`, `note-add`, `notes`, `note-delete`, `export-returns`.
- A parser fix found by the round trip: the TBX parser dropped every
  `termEntry` with a single `langSet`, so Byron's source-only glossary
  imported as zero entries. A monolingual entry is now kept as untranslated.

PR: https://github.com/splatterfacegames/housecat/pull/37 (commit `a4b6316`,
against `master`, not merged).

Evidence:

- `cargo test --workspace --no-fail-fast` on the branch: 940 passed, 0
  failed, 0 ignored (master is 923). `typecheck` and `lint` were not rerun:
  no file under `src/` changed. `tauri:build` was not run on the branch.

- `cargo test -p housecat-core --test byron_round_trip`: 9 passed. Covers
  steps 2 to 6 of the plan in Byron `TDD.md` section 9.1 against a kit built
  by Byron's own fixture exporter: segments and chunk ids equal `read_kit`;
  glossary source forms equal the kit's surface forms; cards stored byte for
  byte; boundaries at `1.1.1.1` and `1.2.1.1`, human-decided; the kit
  folder's hash unchanged after a whole session; an Author archive and a
  folder with a private lane refused with Byron's text; kit diff naming the
  delivered segment; returns accepted by Byron's parser with matching
  fingerprints; returns refused inside any Byron folder.
- `cargo test -p housecat-core --lib -- tbx glossary byron_kit`: 26 passed.

The other half of the round trip, **as reported by the Byron lane and not
run from this lane**: a returns file produced by Housecat from the fixture
kit is committed at
`crates/housecat-core/tests/fixtures/byron/housecat-returns-v1.jsonl`. Byron
copied it byte for byte into `crates/byron-studio/tests/housecat_returns.rs`
(Byron `integration/kit-reader` at `3d6375e`) and reports: 3 notes imported,
all `verified`; replay imports 0 with 3 duplicates; after the fixture
revision `fact_rank` is `edited`, `fact_serves_on` stays `verified`, and the
chunk note is `missing`. Housecat's own test checks that the committed file
still parses with the pinned Byron parser and that its fingerprints match
the fixture kit.

The cross-repo test does not run in CI in either repo yet (see the CI
credential below), so GOAL step 4's "pass across both repos in CI" is not
met.

Not built:

- Importing a newer kit over an older one and carrying translations across by
  chunk id. Only the diff report exists.
- Any desktop UI (Tauri command or Slint panel) for kits, kit records or
  notes, and no MCP tools. CLI only.
- Exporting the translated prose back out as a deliverable in a Byron-shaped
  layout. Scene files are imported as Markdown project files.

Needs a human or the coordinator:

- **CI credential.** `jethac/byron` is private. Housecat CI will fail to
  fetch the dependency until a read credential for it is configured (the
  existing `scripts/configure-shared-stack-auth.sh` pattern). That is a
  repository settings change.
- **Re-pin** once Byron PR #103 is on Byron `main`.

## Step 3: Slint port

Not started. It is gated on the jethaForge lane's `SPIKE-VERDICT`, which had
not arrived. Nothing in the React tree was touched.
