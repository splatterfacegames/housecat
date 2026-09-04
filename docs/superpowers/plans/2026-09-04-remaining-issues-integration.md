# Remaining Issues Integration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Integrate the six reviewed completion tracks, run the combined acceptance gate, publish one PR, and close only issues with complete evidence.

**Architecture:** Freeze each approved track head, merge it explicitly into `integration/remaining-issues-2026-09-04`, resolve only cross-track conflicts, and bind every closure decision to acceptance-ledger evidence plus final Sol review.

**Tech Stack:** Git, GitHub CLI, Node.js, Rust 1.88.0, Tauri 2, Luna implementation agents, Sol review agents.

**Spec:** `docs/superpowers/specs/2026-09-04-remaining-issues-completion-design.md`

## Global Constraints

- Integration base is `495bbfaf81c15d333cead6c1e86f5ce131bae2a6`.
- Preserve every approved track commit and acceptance artifact.
- Never use GitLab.
- Never close an issue whose literal acceptance ledger is incomplete.
- Public tag/release creation requires explicit user approval.

---

### Task 1: Freeze and merge approved track heads

**Files:**
- Modify through merges: integration branch history
- Create: `docs/acceptance/remaining-issues-summary.md`

- [ ] **Step 1: Record frozen heads**

Write each track branch, exact commit SHA, issue numbers, Sol verdict, and acceptance-document path into the summary.

- [ ] **Step 2: Verify ancestry and cleanliness**

Set `$base = '495bbfaf81c15d333cead6c1e86f5ce131bae2a6'` and `$tracks = @('agents/luna-remaining-release','agents/luna-remaining-formats','agents/luna-remaining-contracts','agents/luna-remaining-mt','agents/luna-remaining-character','agents/luna-remaining-native-character')`. For each branch in `$tracks`, resolve its exact SHA with `git rev-parse`, run `git merge-base --is-ancestor $base $branch`, run `git diff --check "$base..$branch"`, and confirm the corresponding worktree has no tracked/index changes.

- [ ] **Step 3: Merge in dependency order**

Merge `agents/luna-remaining-release`, `agents/luna-remaining-formats`, `agents/luna-remaining-contracts`, `agents/luna-remaining-mt`, `agents/luna-remaining-character`, and `agents/luna-remaining-native-character` in that order with `git merge --no-ff`. Preserve generated contracts when resolving frontend overlaps and preserve real-file regression tests when resolving parser overlaps.

- [ ] **Step 4: Commit conflict resolutions**

Run focused tests for every conflicted file before committing the resolution.

### Task 2: Run the combined automated and native gates

**Files:**
- Modify: `docs/acceptance/remaining-issues-summary.md`

- [ ] **Step 1: Run frontend gates**

Run: `npm test -- --run`, `npm run verify:generated-types`, `npm run verify:format-acceptance`, `npm run typecheck`, `npm run lint`, `npm run build`, and `npm run test:release`.

- [ ] **Step 2: Run Rust gates**

Run: `cargo +1.88.0 test --locked --lib`, `cargo +1.88.0 check --locked --all-targets`, and `cargo +1.88.0 clippy --locked --all-targets -- -D warnings`.

- [ ] **Step 3: Re-run one installed golden path**

Launch the frozen Linux bundle with a fresh data directory, import one pinned fixture, edit, checkpoint, export, and verify durable state and untouched bytes.

- [ ] **Step 4: Record exact results**

Add command, exit code, test count, artifact hash, native evidence link, and exact integration HEAD to the summary.

- [ ] **Step 5: Commit**

Run: `git add docs/acceptance/remaining-issues-summary.md && git commit -m "test: record combined remaining-issue acceptance"`

### Task 3: Final Sol review and bounded correction

**Files:**
- Modify as review requires: only files directly tied to Critical/Important findings
- Modify: `docs/acceptance/remaining-issues-summary.md`

- [ ] **Step 1: Generate the whole-branch review package**

Include base/head commits, full diff, every issue body, each track report, acceptance ledgers, combined test output, and deferred blockers.

- [ ] **Step 2: Dispatch one Sol whole-branch reviewer**

Require separate spec-compliance and code-quality verdicts, exact requirement-to-evidence mapping, and Critical/Important/Minor classification.

- [ ] **Step 3: Apply one bounded fix wave**

If the review has Critical or Important findings, send the complete list to one Luna fixer, require focused red-green evidence, then send only that fix diff to one Sol re-reviewer.

- [ ] **Step 4: Record the final verdict**

Add the review commit, verdict, fixed findings, and any external blockers to the summary. Do not waive missing keys, native evidence, or clean-install evidence.

### Task 4: Push, merge, publish, and close precisely

**Files:**
- No repository files unless CI exposes a regression requiring a reviewed fix.

- [ ] **Step 1: Push and open the PR**

Push `integration/remaining-issues-2026-09-04`, open a PR to `master`, and use `Addresses` for every issue until its acceptance ledger is final.

- [ ] **Step 2: Require GitHub CI success**

Watch every required check to completion. Fix failures only through a committed bounded correction and rerun the affected local gate.

- [ ] **Step 3: Merge the PR**

Merge with a merge commit and verify the reviewed head is an ancestor of fetched `origin/master`.

- [ ] **Step 4: Request release publication approval**

Present the exact version tag, release notes, artifact hashes, clean-install results, and workflow commit. Create the public tag only after explicit approval, then verify the release workflow and downloads.

- [ ] **Step 5: Close completed issues independently**

For each of #5, #8, #9, #10, #12, #13, and #16, compare every issue requirement with its ledger. Close only issues with complete evidence and comment with the PR, release, tests, and acceptance links. Leave credential-blocked issues open with a concise blocker comment.
