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

## Stage 1 was attempted and is blocked on a data-model decision

The merge was started on a branch off `shared-ui-foundation` and produced the
expected 87 conflicts: 62 both-modified, 10 both-added, 6 added-by-master,
5 deleted-by-us, 4 deleted-by-master. Git's rename detection matched most of
the restructure's moves. Five files it could not match were merged by hand with
`git merge-file`, and every one of them came back as a single whole-file
conflict, because both lines rewrote them independently:

| File | base | origin/master | foundation |
| --- | --- | --- | --- |
| `db/migrations.rs` | 128 | 3650 | 586 |
| `db/schema.rs` | 314 | 396 | 556 |
| `core/tm_engine.rs` | 357 | 349 | 716 |
| `parser/mod.rs` | 33 | 42 | 158 |
| `db/mod.rs` | 24 | 32 | 106 |

That prompted a check of the database schema, which is where the merge stops
being mechanical.

### The two lines are not database-compatible

`SCHEMA_VERSION` is **6** on the foundation line and **3** on `origin/master`.
Both lines advanced the same integer through different DDL, so the version
number does not identify a shape. Neither table set is a subset of the other:

- Foundation only: `characters`, `character_phases`, `character_aliases`,
  `character_phase_boundaries`, `project_characters`, `character_card_groups`,
  `segment_revisions`, `translation_prompts`.
- `origin/master` only: `speaker_card_links`, `character_card_revisions`,
  `rework_requests`, `restore_journal`.

These are competing designs for the same domain. The foundation carries the
Voice model that `CLAUDE.md` documents as authoritative — ordered phases,
`VoiceScope::compare` as the single in-voice decision, boundaries never
inferred — plus `segment_revisions`, which backs the revision-checked editing
this migration hardened. `origin/master` carries a different speaker/character
card design plus its restore-journal and rework-request hardening.

The breakage is concrete, not theoretical. Foundation migration arm 4 runs
`ALTER TABLE translation_prompts ADD COLUMN is_deleted`, and
`translation_prompts` is a table `origin/master` never creates. A database
written by the master line reports version 3, so merged code targeting 6 would
skip arm 3 — which is what creates those tables — and then run arm 4 against
tables that do not exist. Master-line databases cannot be opened by the
foundation line, and the reverse fails for the same reason in mirror image.

### What has to be decided before Stage 1 can finish

1. **Which character/speaker model survives**, or how the two are unified. This
   is a product decision with data consequences, not a conflict resolution.
2. **How schema versions are renumbered** so that an existing database from
   either line is recognised and migrated into the unified shape, rather than
   being fed migrations written for a different lineage.
3. Only then the code merge, validated against the union of both test suites.

Resolving the 87 conflicts before those answers exist would produce a tree that
compiles and whose tests may well pass, while silently failing to open real
users' databases. The merge was therefore aborted and the branch deleted; no
half-resolved state was left behind. Everything above is reproducible from the
two refs.
