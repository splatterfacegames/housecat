# Implementation Branch Integration Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Combine all reviewed Luna implementation branches into one conflict-resolved integration branch, verify the aggregate application, and obtain a clean whole-branch Sol review.

**Architecture:** Start from `origin/master` at `a6f0c21`, merge reviewed branches in dependency-aware layers, and preserve both sides of overlapping database, API, store, UI, and documentation changes. Resolve conflicts in the dedicated `integration/devin-issues-2026-09-01` worktree, then validate the complete tree rather than relying on branch-local test evidence.

**Tech Stack:** Git worktrees, Rust/Tauri/SQLite, React 19, TypeScript, Zustand, Vitest, ESLint, Vite, GitHub Actions.

**Spec:** User objective in the active thread: create a dedicated integration branch, resolve cross-branch conflicts, run the combined test suite, and complete a final whole-branch review.

## Global Constraints

- Base is the fetched `origin/master` commit `a6f0c21`.
- Integrate every substantive reviewed branch: audit, character, data safety, frontend quality, MT, onboarding, parsers, release, and resilience.
- Preserve user changes in the root checkout and all source worktrees; integration occurs only in `B:/housecat-worktrees/integration-all`.
- Do not push, publish, or merge the integration branch into `master` without a separate explicit user choice.
- Preserve the reviewed backup/restore ownership, migration, character-card migration, parser byte-preservation, MT prompt-safety, and frontend contract invariants when resolving conflicts.
- A branch-local test result does not prove the integrated tree; all completion claims require fresh commands on the integration branch.

---

### Task 1: Merge database and backend foundations

**Files:**
- Modify through merges: `src-tauri/src/db/**`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`
- Preserve fixtures: `src-tauri/tests/fixtures/historical_v1.sql`, `src-tauri/tests/fixtures/historical_v2.sql`

**Interfaces:**
- Consumes: `origin/master`, `agents/luna-data-safety`, `agents/luna-character`, `agents/luna-audit`
- Produces: one compatible database bootstrap/migration lineage and warning-clean backend foundation for later API/UI merges

- [ ] **Step 1: Merge `agents/luna-data-safety` with a merge commit**

Run: `git merge --no-ff agents/luna-data-safety`

- [ ] **Step 2: Merge `agents/luna-character` and resolve database conflicts**

Keep data-safety transactional backup/recovery and full historical fixtures while also retaining character lineage detection, legacy v4/v5 preservation, live project-card relations, and safe shared-card deletion.

- [ ] **Step 3: Merge `agents/luna-audit` and resolve backend cleanup conflicts**

Keep the functional implementations from Tasks 1–2 while retaining audit’s Clippy fixes, crypto removal, parser cleanup, SDLXLIFF alias preservation, and API signature changes.

- [ ] **Step 4: Run focused backend gates**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib db::migrations`

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib db::project_backup`

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib db::project_repo`

- [ ] **Step 5: Commit conflict resolutions**

Commit only resolved integration changes; retain the merge commits and exact source-branch ancestry.

### Task 2: Merge MT, frontend contracts, parsers, onboarding, and resilience

**Files:**
- Modify through merges: `src/lib/api.ts`, `src/lib/errors.ts`, `src/stores/**`, `src/types/**`, `src/components/**`, `src-tauri/src/commands/**`, `src-tauri/src/mt/**`, `src-tauri/src/parser/**`, `src/App.tsx`, `src/main.tsx`

**Interfaces:**
- Consumes: backend foundation from Task 1 and branches `agents/luna-mt`, `agents/luna-frontend-quality`, `agents/luna-parsers`, `agents/luna-onboarding`, `agents/luna-resilience`
- Produces: one type-consistent frontend/backend contract with visible errors, onboarding, safe parsing, and character-aware MT

- [ ] **Step 1: Merge `agents/luna-mt`**

Retain character context flow, provider error propagation, stale-result protection, and prompt-injection boundaries.

- [ ] **Step 2: Merge `agents/luna-frontend-quality`**

Reconcile `api.ts`, segment/note contracts, and store types without weakening required nullable fields or cross-language fixtures.

- [ ] **Step 3: Merge `agents/luna-parsers`**

Retain structural Lua rejection, CRLF/quote/backslash preservation, filename-bearing Tauri errors, and the integrated project-store contract.

- [ ] **Step 4: Merge `agents/luna-onboarding`**

Retain first-run import continuation, Master TM selection, shortcuts/help flow, and lifecycle tests.

- [ ] **Step 5: Merge `agents/luna-resilience`**

Unify error helpers and API wrappers so backend failures produce structured logs and visible toasts without duplicating notifications.

- [ ] **Step 6: Run focused frontend and MT/parser gates**

Run: `npx vitest run`

Run: `npm run typecheck`

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib mt::`

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib parser::`

- [ ] **Step 7: Commit conflict resolutions**

Commit the integrated API/store/UI resolution after the focused gates pass.

### Task 3: Merge release and documentation changes

**Files:**
- Modify through merge: `.github/workflows/**`, `.gitignore`, `README.md`, `docs/releasing.md`, `scripts/**`, `src-tauri/icons/**`

**Interfaces:**
- Consumes: integrated product behavior and `agents/luna-release`
- Produces: release automation and documentation consistent with the combined application

- [ ] **Step 1: Merge `agents/luna-release`**

Resolve README overlap by preserving onboarding, resilience/logging, and release instructions. Retain supported `macos-15`, version validation, checksums, and generated icon assets.

- [ ] **Step 2: Validate workflow and release scripts**

Run: `node scripts/verify-release-version.mjs v0.1.0`

Run a repository-available YAML parser against `.github/workflows/ci.yml` and `.github/workflows/release.yml`.

- [ ] **Step 3: Commit conflict resolutions**

Commit release/documentation integration.

### Task 4: Run the complete integrated verification matrix

**Files:**
- Verify only; modify production/test files only to fix failures attributable to integration

**Interfaces:**
- Consumes: fully merged integration tree
- Produces: fresh evidence for the exact final commit reviewed by Sol

- [ ] **Step 1: Verify repository cleanliness and conflict absence**

Run: `git status --short`

Run: `git diff --check origin/master...HEAD`

Run: `git ls-files -u`

- [ ] **Step 2: Run frontend tests and static checks**

Run: `npx vitest run`

Run: `npm run typecheck`

Run: `npm run lint`

Run: `npm run build`

- [ ] **Step 3: Run Rust tests and lint**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --lib`

Run: `cargo test --manifest-path src-tauri/Cargo.toml --tests`

Run: `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`

- [ ] **Step 4: Run release validation**

Run: `node scripts/verify-release-version.mjs v0.1.0`

- [ ] **Step 5: Commit any integration-only fixes and rerun every affected gate**

The final review SHA must include all fixes and have no uncommitted owned changes.

### Task 5: Whole-branch review and final handoff

**Files:**
- Review range: `origin/master...integration/devin-issues-2026-09-01`

**Interfaces:**
- Consumes: the complete verified integration branch and this plan
- Produces: Sol merge-readiness verdict plus documented external-only constraints

- [ ] **Step 1: Generate a review package covering the full branch**

Include commit list, diff stat, complete diff, test commands/results, source branches, conflict rulings, and known external validation limits.

- [ ] **Step 2: Dispatch a fresh high-reasoning Sol reviewer**

Require spec compliance and code-quality verdicts, with Critical/Important findings tied to files and concrete failure modes.

- [ ] **Step 3: Address any Critical or Important findings in one fix wave**

Rerun affected tests and send only the fix range through scoped Sol re-review.

- [ ] **Step 4: Rerun the completion audit**

Prove every source branch is an ancestor of `HEAD`, the working tree is clean, the full verification matrix applies to the reviewed SHA, and no Critical/Important review findings remain.

- [ ] **Step 5: Present the integration branch using the finishing-development-branch choices**

Do not push or merge to `master` until the user chooses the corresponding option.
