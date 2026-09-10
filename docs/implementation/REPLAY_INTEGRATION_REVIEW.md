# Replay integration review — 2026-09-08

`integration/replay-onto-master` continues Claude's replay at `b2685a3`.
Its base is GitHub master `495bbfa`; that commit is an ancestor of the replay.
The recorded GitLab source is `a482dd4`. The project owner confirmed that
GitLab has no additional commits to collect. No history was reset or force-pushed.

The integration direction is the additive replay described by
`MASTER_INTEGRATION_STRATEGY.md` on the historical `match-plan` branch, rather
than another merge of its older editor implementation over GitHub master.
The old `match-plan` PR targets `shared-ui-foundation`, not master, and is not
the branch to merge for this integration.

## Reconstructed scope

- Extract the existing Rust implementation into `housecat-core`, with the
  desktop adapter and `housecat-headless` CLI/MCP using that implementation.
- Retain master's editing, navigation, search, QA, migration and release checks
  while adding voice context, revision-checked operations, local credential
  storage and the shared workbench/window host.
- Preserve both character-card domains in the database rather than replacing
  master's payload cards with the voice-profile table of the same historical name.
- Keep the application local. Optional translation-provider requests do not
  turn the product or its database into a cloud service.
- The initial replay pinned JavaScript and Rust shared-stack dependencies to `bdade495`.
  Previously filed shared-library work remains outside this reconciliation.

The subsequent extraction is merged upstream as PR #32. HouseCat now consumes
`a1c75dc` in npm and Cargo; see `SHARED_SESSION_ADOPTION.md` for the mapping and
additional regression coverage. This does not merge the separately owned
older upstream PR queue.

## Corrections after the replay

1. A clean editor could not select a file: the intent treated the store's
   “nothing saved” result as a failed save. Clean selection now proceeds, while
   failed saves and newly dirty buffers still prevent replacement.
2. Native edit authority was registered but never consulted by the editor
   store. Direct draft, history, selection, status and lock actions now check
   ownership. The frozen owner can flush an existing draft without accepting
   new keystrokes.
3. Desktop confirmation still used the unchecked legacy status command. It now
   compares the draft's revision, patches only review status and publishes the
   acknowledged revision. A conflict retains the buffer and selection.
4. Queued saves could conflict with their own preceding save. Only successful
   acknowledgements from the same queue advance a queued draft's revision;
   external rows are never silently used to rebase the draft.
5. A clean buffer could be handed to another native window while confirmation
   was still pending. Handoff now waits for accepted writes and refuses a
   failed pending confirmation.
6. CI still selected Node 22, tested only the desktop crate and read moved
   source/lock files from their old paths. It now selects Node 24.15, tests and
   lints the Cargo workspace, and runs the isolated headless workflow. Push CI
   follows the actual `master` branch. Rust cache paths use the workspace root.
7. Installer checksums still searched `src-tauri/target`. They now use the
   workspace target directory, including `CARGO_TARGET_DIR` overrides. Tests
   hash a fixture artifact from both locations.
8. The MSRV audit now tracks the replay's locked `plist` 1.10.1. Its package
   declares Rust 1.88; the locked workspace was checked with Rust 1.88.0.

## Local validation

Run from `B:\housecat\.worktrees\replay`, using
`B:\housecat\target-replay` for Cargo output and isolated temporary databases.

| Check | Result |
| --- | --- |
| TypeScript application and tooling checks | Pass |
| ESLint | No errors; two existing hook-dependency warnings |
| Frontend suite | 51 files, 465 tests pass |
| Final focused editor/native-domain suite | 120 tests pass after the remaining authority guards |
| Release checks | 15 tests pass |
| Production frontend build | Pass; existing bundle-size warning |
| Core and headless Rust tests | 559 tests pass |
| Desktop Rust tests | 26 tests pass |
| Rust 1.88.0 locked workspace check | Pass |
| Current-toolchain desktop check | Pass |
| Workspace Clippy, all targets | Pass with warnings |
| Isolated headless workflow | Create/import/edit/restart/export passes |

The newly added regression tests exercise ownership refusal, frozen-owner
flush, clean file selection, queued acknowledgements, confirmation conflicts,
and successful/failed confirmation during handoff.

## Acceptance boundaries

The inherited native record is
`docs/acceptance/2026-09-07-shared-ui-native.md`. Claude verified edit/restart,
command-driven detach/return and guarded logout on the replay. The contradictory
older claim that these routes were entirely untested has been corrected.

This continuation validates the new store/IPC behavior with regression tests;
it does not claim a new native GUI acceptance run. Native 200% zoom, real IME
composition, and the dock's drag/overflow routes still require acceptance on
the integrated branch. Windows local checks do not substitute for the Linux
and macOS CI jobs. No release has been published by this reconciliation.

## Remote integration gate

PR #20 targets master: https://github.com/splatterfacegames/housecat/pull/20.
The first GitHub Actions run failed before compilation because the private
shared-stack dependency could not be authenticated. HouseCat had no Actions
secrets configured. CI and release workflows now accept the
`HOUSECAT_SHARED_STACK_READ_TOKEN` secret, scoped to Contents: read on
`splatterfacegames/jethaforge`; setup is documented in `docs/releasing.md`.
A fixture test verifies that missing credentials fail clearly and that the
configured header does not apply to another repository. No personal credential
was copied into Actions.

The initial missing-secret blocker was resolved during the shared-library
extraction: a dedicated read-only deploy key was registered on the library and
stored in HouseCat as `HOUSECAT_SHARED_STACK_DEPLOY_KEY`. The runner uses a
pinned GitHub host key and strict verification. No personal token was used.
Remote CI must validate this credential path before merge. The external
Devin Review status also reported failure with only “Completed analysis in 3s”;
it posted no review or inline findings to GitHub. Its linked review page was
not accessible through the available unauthenticated web reader. This record
does not interpret that status as either a code finding or a passed review.

The branch is pushed; the owner has authorized merging the shared extraction,
updating HouseCat to the merged pin, and then merging the replay. The old #19
has been left intact for history.
