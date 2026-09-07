# Integrating the shared-UI migration with master

Written 2026-09-07 from measurements taken in a throwaway worktree detached at
`origin/master`. Every conflict count below came from a real `git merge
--no-commit`, then `git merge --abort`; no branch was modified.

## The repository has four unreconciled lines, not two

All four diverge from the same commit, `21c014f` (2026-04-16, "feat(sidebar):
file selection filters editor to show only that file's TUs").

| Line | Head | Commits since base | Has `crates/` |
| --- | --- | --- | --- |
| `origin/master` (GitHub) | `495bbfa` | 259 | no |
| `gitlab/master` (self-hosted) | `a482dd4` | 26 | no |
| `shared-ui-foundation` (restructure) | `9b47da4` | 51 | yes |
| `match-plan` (this migration) | `656cb4d` | 51 + 77 | yes |

`milestone-a-headless-core` (`79481d0`) is the same restructure line as the
foundation — they share a 2026-09-01 merge base and sit 6 and 1 commits from
it.

### Correction: gitlab/master is not a peer master

A first reading of the counts suggested two rival masters. It is not that.
`gitlab/master` is a strict **ancestor** of `shared-ui-foundation`, and so of
`match-plan`. The migration lineage already contains all 26 of its commits:

```
21c014f (2026-04-16)
├── gitlab/master a482dd4  (26)  product features
│   └── shared-ui-foundation 9b47da4  (+25)  crates/ restructure, headless
│       └── match-plan 656cb4d  (+77)  shared-UI migration
└── origin/master 495bbfa  (259)  a separate line
```

`origin/master` does **not** contain `gitlab/master`, and it never received
that line's features: searching its `src-tauri/src` finds zero hits for the LM
Studio / OpenAI-compatible MT provider and zero for the OS credential store,
and it has no `db/backup.rs`, `commands/secrets.rs`, `CHANGELOG.md` or
`RELEASING.md`. Its 259 commits are agent-driven hardening of the April code:
parser round-trip fixes, restore recovery, character rework, ownership
hardening, Rust 1.88 clippy.

So both sides hold real work, but they are not symmetric. The product — the
features, the crate restructure and the UI migration — lives on the gitlab →
foundation → match-plan line. What `origin/master` uniquely holds is 259
commits of hardening against a layout that line has since restructured.

The integration direction follows from that: bring `origin/master`'s hardening
**into** the foundation line, not the reverse. Conflict counts are symmetric,
but the direction decides what the resulting tree is, and the desired tree has
crates/, the features, the UI migration and the hardening fixes.

## The migration is not the main obstacle

Merging `match-plan` into `origin/master` produces **105 conflicting files**.
Merging only `shared-ui-foundation` — the workspace restructure, without any
UI migration — produces **87**. The shared-UI migration this handoff covers
adds roughly 18 conflicting files on top of a restructure integration that was
never done.

Conflicts for the full merge, by area:

| Area | Files |
| --- | --- |
| `src/components` | 37 |
| `crates/housecat-core` | 23 |
| `src-tauri/src` | 16 |
| `src/stores` | 10 |
| `src/lib`, `src/hooks`, `src/types` | 8 |
| build/config/docs | 11 |

The `crates/housecat-core` conflicts are the restructure colliding with
master's feature work: master still keeps all logic under `src-tauri/src`, so
every file the restructure moved into `crates/housecat-core` is a move-versus-
edit against 259 commits of changes to the original path.

The frontend overlap is genuine two-way rewriting rather than a clean layering.
Insertions/deletions since the April base on the hottest shared files:

| File | master | match-plan |
| --- | --- | --- |
| `src/stores/editorStore.ts` | +1487 −309 | +488 −205 |
| `src/lib/api.ts` | +890 −132 | +391 −5 |
| `src/components/mt/MTPanel.tsx` | +1142 −71 | +224 −178 |
| `src/components/views/GlossaryView.tsx` | +253 −31 | +489 −95 |
| `src/stores/projectStore.ts` | +401 −55 | +201 −37 |

Master's side is largely additive feature work and brings test suites the
migration branch has never seen (`editorStore.test.ts` +1535, `MTPanel.test.tsx`
+982, `projectStore.test.ts` +530, `tmStore.test.ts` +425). Those tests are the
safety net for preserving master's behavior through an integration, and the
migration's own 364 tests are the safety net for the ownership, revision and
draft invariants. A good integration ends with the union of both suites green;
neither suite alone is sufficient evidence.

## Recommended strategy: stage the integration

Do not retarget PR19 at master. It currently isolates the UI migration against
the foundation, which is what makes it reviewable; pointing it at master would
mix 259 commits of unrelated history and the entire restructure into one
diff.

**Stage 0 — resolved.** There is no canonical-master question to settle:
`gitlab/master` is already inside the foundation line. The only outside line is
`origin/master`, and its work is wanted, so it merges inward.

**Stage 1 — land the workspace restructure.** Integrate `shared-ui-foundation`
into the canonical master on its own branch and PR. This is the 87-conflict
piece and it is almost entirely "master edited the old path, the restructure
moved the file". It is reviewable on its own terms: the crate split, the
headless CLI/MCP, and carrying master's Rust changes into `crates/housecat-core`.
It predates the shared-UI work and should not be reviewed alongside it.

**Stage 2 — land the shared-UI migration.** With `crates/` present on master,
merging `match-plan` collapses to the genuine frontend overlap — roughly the
37 `src/components`, 10 `src/stores` and 8 `src/lib`/`hooks`/`types` files —
and the review is about presentation versus logic rather than directory moves.

**Stage 3 — revalidate.** Union of both test suites, then repeat the native
acceptance items the acceptance record lists as outstanding, against the
integrated tree rather than against `match-plan`.

## Corrected conclusion: replay onto master, do not merge into the foundation

An earlier revision of this document concluded that Stage 1 was blocked on
choosing between the two lines' character models and renumbering schema
versions. That conclusion came from merging in the wrong direction, and it is
withdrawn. The measurements that produced it still stand; the interpretation
does not.

### What the merge attempt actually showed

Merging `origin/master` into the foundation produced the expected 87 conflicts.
Git's rename detection matched most of the restructure's moves; the five it
could not were merged by hand with `git merge-file`, and every one came back as
a single whole-file conflict, because both lines had rewritten them:

| File | base | origin/master | foundation |
| --- | --- | --- | --- |
| `db/migrations.rs` | 128 | 3650 | 586 |
| `db/schema.rs` | 314 | 396 | 556 |
| `core/tm_engine.rs` | 357 | 349 | 716 |
| `parser/mod.rs` | 33 | 42 | 158 |
| `db/mod.rs` | 24 | 32 | 106 |

That is the real objection to merging, and it is not about effort. When a whole
file conflicts, resolving it means picking a side, so git reports the tree as
merged while every fix living in the discarded side is silently gone. The merge
gives its strongest false confidence exactly where the risk is highest.

### Why porting master's fixes into the foundation is also wrong

The obvious alternative — keep the foundation as trunk and port master's fixes
across — was tested with a first-pass classifier over all 227 non-merge commits,
checking whether each commit's added lines appear anywhere in `match-plan`. It
reported 202 absent, which looks like a catastrophic gap.

It is not. Spot-checking dissolved it. `aa391b81`, "Stop stats refresh from
resetting the editor selection", changes two `useEffect` dependency arrays from
whole objects to ids so a stats refresh cannot reload segments mid-edit. The
migration line already depends on `[currentFileId, currentProjectId,
hasSegments]` — it never had that bug, having solved the same class of problem
independently. The classifier flagged it absent because the text differs, not
because the fix is missing.

So the two lines are not a trunk and a stale branch. They are siblings that
independently fixed overlapping problems, and in places the migration line's
answer is the better one: its editor ownership handles multi-window native
transfer, which master's single-window ownership never had to. Any port-based
plan needs a semantic judgement per commit, across 147 candidates, with silent
loss as the failure mode. That is the merge's failure, paid for more slowly.

### The replay direction removes the failure mode

Branch from `origin/master` and replay the migration line onto it instead.
Master's 259 commits are then the base rather than an input, so no fix of theirs
can be dropped by construction, and no per-commit triage is needed at all.

This is tractable because the restructure is mechanical. Rename detection
between the base and the foundation finds 50 moved files, 16 of them byte
identical and most at 90% similarity or better, so applying the crate split to
master's tree moves *master's* versions of those files and carries all 259
commits' content with them.

It also dissolves the schema problem rather than deciding it. Comparing the two
schemas table by table, 17 tables are shared and only four differ:

| Table | Difference | Under replay |
| --- | --- | --- |
| `segments` | foundation adds `speaker_id`, `phase_id`, `speaker_raw`, `speaker_source`, `phase_source` | additive, becomes a new arm above master's v3 |
| `translation_units` | foundation adds `voice_character_key`, `voice_phase_key` | additive, same |
| `project_files` | master adds `metadata` | already in the base, kept for free |
| `character_cards` | genuinely different | the one decision, below |

Every foundation-only table — `characters`, `character_phases`,
`character_aliases`, `character_phase_boundaries`, `project_characters`,
`character_card_groups`, `segment_revisions`, `translation_prompts` — is by
definition new to master and collides with nothing. Master keeps versions 1-3
and the Voice model arrives as arms 4 and up, so a master database migrates
forward through them normally. There is no renumbering and no lineage to detect.

`character_cards` is the single genuine collision, and it is a name clash
between two unrelated features rather than two designs for one:

- master: `project_id`, `data` (a SillyTavern card payload), `avatar_path`,
  `revision` — importing and storing character cards.
- foundation: `group_id`, `voice_profile`, `vocabulary_notes`,
  `example_segment_ids` — voice profiles feeding the match hierarchy.

Both can exist. One of them needs a different name, and the foundation's is the
better candidate to rename, since it belongs with `characters` and
`character_phases`. That is a rename plus its call sites, not an architectural
choice about which character model survives.

## Sequence

1. Branch from `origin/master`. Apply the crate split to its tree, moving
   master's files into `crates/housecat-core` and wiring the modules. Mechanical,
   and it preserves all 259 commits by moving their content.
2. Replay the foundation's additive work: the headless CLI and MCP server, the
   Voice model, LM Studio and OpenAI-compatible MT, the credential store,
   backups, `translation_prompts`, `segment_revisions` — with their schema
   changes as arms above master's v3, and the `character_cards` rename resolved.
3. Replay the shared UI migration, this handoff's 77 commits. This is the real
   conflict surface, roughly the 37 `src/components`, 10 `src/stores` and 8
   `src/lib`/`hooks`/`types` files, and it is the part this handoff understands
   best.
4. Validate against the union of both test suites — master brings
   `editorStore.test.ts` +1535, `MTPanel.test.tsx` +982, `projectStore.test.ts`
   +530 and `tmStore.test.ts` +425, which the migration line has never run — then
   repeat the native acceptance items against the integrated tree.

Each step is independently verifiable, and none of them can silently discard a
fix from either side.
