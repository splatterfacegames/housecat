# L13 repository update contract and local-Git fixture

**Dispatch evidence.** Prepared at
`e661f82e9ada9f43cbd478e4f362dfc41131b91d`; verified packet blob:
`6b62b295e7ad02294abacba3c00842d6135c7a73`. This is protocol preparation,
not an implementation or approval of a server/actor policy.

## Local Git oracle

[`local-git-update-fixture.ps1`](../../../tests/acceptance/competitive/repository/local-git-update-fixture.ps1)
creates a disposable bare origin plus exactly two clones below the system temp
directory. It seeds XLIFF's file-native identities `app.open_file` (A) and
`app.close_file` (B), commits a Japanese target for A locally, then commits an
upstream B source change and C (`app.save_file`) addition. A native local Git
merge retains A's target, contains B's changed source, and contains C. The
fixture then makes distinct B target edits in both clones and asserts an
unmerged `locale/b.xlf` plus native conflict markers before aborting.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tests\acceptance\competitive\repository\local-git-update-fixture.ps1
```

The independent oracle is exit code zero and its JSON output:

```json
{"fixture":"l13-local-git-update","retained_translation":"ファイルを開く","changed_source":"Close the file","new_unit":"app.save_file","simultaneous_target_edits":"native Git conflict asserted and merge aborted"}
```

It validates generated XLIFF with .NET XML parsing, the pulled graph with
`git merge-base --is-ancestor`, and the native conflict index with
`git diff --name-only --diff-filter=U`. It is a synthetic local-Git fixture,
not a HouseCat adapter or competitor/native-product run.

## Current call paths and behavior

| Surface | Actual path | Observed behavior |
| --- | --- | --- |
| Core Git | `crates/housecat-core/src/git/repo.rs` `GitRepo`; `commit.rs::create_checkpoint`; `branch.rs::merge_branch`; `diff.rs::{get_working_diff,get_file_at_head}` | Supports local init, staging/checkpoints, local branch merge, history and diffs. No remote configuration, fetch, pull, push, remote-head, or repository-to-project update service. `merge_branch` has no segment reconciliation. |
| Desktop Git | `src-tauri/src/commands/git.rs` `git_*` | Exposes local init/checkpoint/history/branches/merge/diff/rollback/tracking and translation checkpoint support. No remote update command. |
| Desktop import | `src-tauri/src/commands/file.rs::{import_file,reimport_file}` | Existing-path import deletes its existing segment/file rows. `reimport_file` calls `delete_segments_by_file`, creates new models, then `bulk_insert_segments`; it loses UUIDs, revisions, history, notes, locks, attribution and statuses. |
| CLI | `crates/housecat-headless/src/cli/git.rs::GitArgs`; `cli/file.rs::FileCommand::Import`; `cli/segment.rs::apply_cli_edit` | Git offers checkpoint/history/diff/branches/create/switch/status/untracked/segment-diff only. Import adds a file and bulk-inserts. Segment edit does use `apply_edit`, expected revision and operation UUID, with fixed `cli:local` actor. |
| MCP | `crates/housecat-headless/src/mcp/server.rs::{tools,file_import,segment_update,git_checkpoint_create}` | Only Git tool: `git_checkpoint_create`. File import adds a file and bulk-inserts. `segment_update` requires revision/operation ID and calls `apply_edit`, with fixed `mcp:local` actor. No fetch/pull/push/update/reconciliation tool. |

`crates/housecat-core/src/services/git_diff.rs::file_diff` is only a
HEAD-to-working-tree display comparison. It pairs parsable records by original
ID or index and collapses duplicate keys to the last entry. It must not become
a second source merge/reconciliation algorithm.

The current app cannot satisfy retention: native Git can retain a committed A
target, but HouseCat's reimport destroys the database records containing local
translation work. CLI and MCP import have no existing-file reconciliation path.

The current adapter examples are intentionally limited to their real scope;
there is no current `update-source` equivalent.

```powershell
housecat-headless git checkpoint B:\fixture\translator "translate A locally"
```

```json
{"commit":"<local-commit-oid>"}
```

```json
{"tool":"git_checkpoint_create","arguments":{"path":"B:\\fixture\\translator","message":"translate A locally"}}
```

```json
{"commit":"<local-commit-oid>","path":"B:\\fixture\\translator"}
```

Those are respectively `cli/git.rs::GitArgs::run` and
`mcp/server.rs::git_checkpoint_create` outputs. They stage and commit local
working-tree changes through `GitRepo::create_checkpoint`; they neither fetch
nor import a remote change. Actual CLI/MCP import requests are
`file import <project_id> <file_path>` and `file_import {project_id?,
file_path}`. Both create/bulk-insert instead of reconciling an existing file.

## Required target contract

L13 must fetch and snapshot repository resources only. The sole semantic apply
is L02 source reconciliation over L08's stable resource/file, unit and ordered
variant identities. Raw paths, indices, source text and Git line ranges are
not durable unit identities.

| Unit | Required retained/reviewable result |
| --- | --- |
| A, unchanged source | Retain the segment identity and all target, status, notes, lock, attribution, revision and history data. |
| B, changed source | Retain prior work as recoverable before/after history and a current editable target. Apply the explicit source-changed review state approved by L00/L02/L10. Current `SegmentStatus` has no such state; do not silently treat it as reviewed or approved. |
| C, new identity | Add a new untranslated, unreviewed segment. |
| B, concurrent targets | Return a durable explicit conflict receipt that retains both values/provenance. Do not silently rebase or import Git conflict markers as target text. |

Deletion, split/join, duplicate and ambiguous identities are outside this
fixture. They must use L02's explicit reconciliation policy, preserve
recoverable work, or reject; positional matching is forbidden.

## Proposed L00-reviewed operation boundary

These are proposed types, not existing APIs. L00 owns all shared model/schema
registration and must freeze the L02 reconciliation receipt before L13 writes.

```rust
struct RepositoryUpdateRequest {
    operation_id: OperationId,
    actor_id: ActorId,
    project_id: ProjectId,
    repository_id: RepositoryId,
    expected_local_head: String,
    upstream_ref: String,
    expected_upstream_head: Option<String>,
}

struct RepositoryUpdateSnapshot {
    repository_id: RepositoryId,
    local_head_before: String,
    upstream_head: String,
    resources: Vec<ReconcileSourceFile>, // L02-owned identity/snapshot type
}

enum RepositoryUpdateOutcome {
    Applied { receipt: ReconcileReceipt, local_head_after: String },
    Conflict { receipt: ReconcileConflictReceipt },
    Rejected { code: RepositoryUpdateRejection },
}

enum RepositoryUpdateRejection {
    StaleRepositoryHead, StaleUpstreamHead, UnknownRepository,
    ActorNotAuthorized, UnsupportedResourceFormat, IdentityAmbiguous, FetchFailed,
}
```

The outer job must persist the canonical request fingerprint and outcome once.
Retrying the same operation ID with exactly the same canonical request replays
the durable outcome; changing payload or actor rejects. Expected local and
upstream heads prevent silent remote races. Fetch does not mutate project
segments. L02 executes the single all-or-nothing reconcile transaction; failed
or conflicting reconciliation cannot partially import a resource.

Commit/push is a separate explicit idempotent operation after reconciliation.
It records the commit and expected remote ref, and converts non-fast-forward
or remote rejection into a conflict receipt. A database update alone never
claims upstream delivery.

## Adapter examples

The examples follow actual conventions (CLI JSON stdout and MCP structured
JSON), but the command/tool names are proposed and absent today.

```powershell
housecat-headless --db B:\fixture\housecat.db git update-source `
  --project-id 8a48ca51-1b42-4ee7-a7fb-4b09d2c81901 `
  --repository-id a0ebd2b7-7852-45ff-81e1-0f06c3163b30 `
  --expected-local-head 1111111111111111111111111111111111111111 `
  --upstream-ref refs/heads/main `
  --expected-upstream-head 2222222222222222222222222222222222222222 `
  --operation-id 61cc11d8-e8e5-4bcf-bd5e-8a4f9f10d792
```

```json
{"operation_id":"61cc11d8-e8e5-4bcf-bd5e-8a4f9f10d792","outcome":{"applied":{"value":{"repository_id":"a0ebd2b7-7852-45ff-81e1-0f06c3163b30","upstream_head":"2222222222222222222222222222222222222222","receipt":{"retained":["app.open_file"],"review_required":["app.close_file"],"added":["app.save_file"]}}}}}
```

```json
{"tool":"repository_update_source","arguments":{"project_id":"8a48ca51-1b42-4ee7-a7fb-4b09d2c81901","repository_id":"a0ebd2b7-7852-45ff-81e1-0f06c3163b30","expected_local_head":"1111111111111111111111111111111111111111","upstream_ref":"refs/heads/main","expected_upstream_head":"2222222222222222222222222222222222222222","operation_id":"61cc11d8-e8e5-4bcf-bd5e-8a4f9f10d792"}}
```

For a simultaneous target edit, follow current `segment_update`'s structured
error convention:

```json
{"operation_id":"61cc11d8-e8e5-4bcf-bd5e-8a4f9f10d792","outcome":{"conflict":{"code":"repository_update_conflict","entity_ids":["app.close_file"],"message":"Upstream and local translation changes require review; no source update was applied."}}}
```

The illustrative retained/review-required arrays must be replaced by L02's
approved immutable reconciliation receipt; they are not an alternate merge API.

## Missing capability and authority gates

| Capability | CLI | MCP | Desktop | Core |
| --- | --- | --- | --- | --- |
| Configure/list remote and protected resource paths | missing | missing | missing | missing |
| Fetch pinned remote refs | missing | missing | missing | missing |
| Preview resources in L08 identities/L02 categories | missing | missing | missing | missing |
| Apply durable idempotent source update | missing | missing | missing | missing |
| List/resolve update conflict without loss | missing | missing | missing | missing |
| Commit/push with expected ref | missing | missing | missing | missing |
| Server actor/scope authorization | missing | missing | missing | missing |

Current CLI/MCP local actors (`cli:local`, `mcp:local`) and path-taking Tauri
commands do not provide server-authenticated repository/project scope. Writable
team capability therefore waits for the L00-approved authority contract. This
slice added no credentials, external remote, network write, product code,
schema, command, or adapter registration.

## Staged implementation after approval

1. L00 freezes repository descriptor/ownership, actor/scope authority, L08
   identity, L02 request/receipt and the changed-source review-state mapping
   with L02/L10.
2. L13 adds a local/on-premises snapshot service that fetches a configured
   remote and emits only L02 inputs, with expected heads and durable receipts.
3. L13 exposes the unchanged L02 applied/conflict/rejected result through
   desktop, CLI and MCP and tests isolated database profiles against this
   fixture.
4. L13 adds explicit commit/push/conflict-resolution operations with expected
   ref checks and replay tests.

Unresolved decisions: durable `RepositoryId` ownership; changed-source review
state; whether an unresolved native Git merge is rejected pre-reconcile or
recorded as a repository conflict; L08's exact variant key; server actor/scope
and credential boundary. No dependent implementation should proceed before
those are accepted.
