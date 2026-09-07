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

`origin/master` and `gitlab/master` are not related by fast-forward in either
direction: 259 versus 26 commits from the same April base, with entirely
different content (GitHub carries the Devin/Luna issue integrations; GitLab
carries a release runbook, parser round-trip tests and file logging).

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

**Stage 0 — decide the canonical master.** Blocking. `origin/master` and
`gitlab/master` have to be reconciled, or one declared authoritative, before
any integration branch is worth building. Integrating against the wrong one
wastes the whole effort.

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

## What this handoff did not do

Stage 1 was not executed. It is a large, separate piece of work whose target
depends on the unanswered Stage 0 question, and resolving 87 conflicts across
the Rust core and the frontend against 259 commits of feature work is not
something to start on an assumed integration target. The measurements above
are intended to make that decision cheap for whoever takes it.
