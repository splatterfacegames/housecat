# Issue #9 Generated Contracts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make Rust the source of truth for frontend command-boundary contracts and fail CI when generated TypeScript drifts.

**Architecture:** Derive `ts_rs::TS` on serialized boundary models, export deterministic bindings through a dedicated Rust generator binary, and re-export them from `src/types/generated/index.ts`. Keep view-only TypeScript types handwritten.

**Tech Stack:** Rust 1.88.0, `ts-rs` 12.0.1, serde, TypeScript, Node.js, Vitest.

**Spec:** `docs/superpowers/specs/2026-09-04-remaining-issues-completion-design.md`

## Global Constraints

- Use `ts-rs = 12.0.1`; its declared Rust floor is 1.78.0.
- Generated output is deterministic on Windows and Linux.
- Generate only command-boundary data; do not expose secrets or runtime-only fields.
- Preserve existing JSON field names and serde aliases.
- Rust 1.88 strict Clippy and frontend typecheck remain green.

---

### Task 1: Establish a deterministic generator and drift gate

**Files:**
- Modify: `src-tauri/Cargo.toml`
- Create: `src-tauri/src/bin/generate_types.rs`
- Create: `src/types/generated/index.ts`
- Create: `scripts/verify-generated-types.mjs`
- Create: `scripts/verify-generated-types.test.mjs`
- Modify: `package.json`

**Interfaces:**
- Produces: `npm run generate:types` and `npm run verify:generated-types`.

- [ ] **Step 1: Write the failing drift test**

Create a Node test that copies a generated file to a temporary directory, changes one field, invokes the verifier against that directory, and expects a nonzero result naming the changed file.

- [ ] **Step 2: Verify RED**

Run: `node --test scripts/verify-generated-types.test.mjs`

Expected: failure because the verifier command is absent.

- [ ] **Step 3: Add `ts-rs` and the generator binary**

Add `ts-rs = { version = "12.0.1", features = ["chrono-impl", "serde-json-impl", "uuid-impl"] }`. The generator writes all bindings into a temporary directory, sorts declarations by exported TypeScript name, formats LF newlines, then atomically replaces `src/types/generated/index.ts`.

- [ ] **Step 4: Implement the drift verifier**

Generate into a temporary directory and byte-compare it with the committed output. Print added, removed, and changed generated paths and exit nonzero on drift.

- [ ] **Step 5: Verify GREEN**

Run: `npm run generate:types`, `npm run verify:generated-types`, and `node --test scripts/verify-generated-types.test.mjs`.

- [ ] **Step 6: Commit**

Run: `git add src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/src/bin/generate_types.rs src/types/generated scripts/verify-generated-types.mjs scripts/verify-generated-types.test.mjs package.json && git commit -m "build: add deterministic Rust TypeScript generator"`

### Task 2: Generate and adopt the issue #9 boundary models

**Files:**
- Modify: `src-tauri/src/models/segment.rs`
- Modify: `src-tauri/src/models/project.rs`
- Modify: `src-tauri/src/models/character_card.rs`
- Modify: `src-tauri/src/models/settings.rs`
- Modify: `src/types/segment.ts`
- Modify: `src/types/project.ts`
- Modify: `src/types/character.ts`
- Modify: `src/types/settings.ts`
- Modify: `src/lib/api.ts`
- Test: `src/lib/generated-contracts.test.ts`

**Interfaces:**
- Produces generated types for segment/status/context, project/settings, character-card/rework, and app-settings command payloads.

- [ ] **Step 1: Write a failing generated-contract adoption test**

Add a TypeScript compile-time test importing the generated boundary names and assigning representative API payloads. Import the same names through the public `src/types` barrels and assert the handwritten duplicate declarations are absent by source scan.

- [ ] **Step 2: Verify RED**

Run: `npm run typecheck` and `npm test -- --run src/lib/generated-contracts.test.ts`.

Expected: failure because the generated exports are not yet wired into the public type surface.

- [ ] **Step 3: Add Rust derives and explicit field annotations**

Derive `TS` on boundary models. Use `#[ts(type = "string")]` for UUID/time values serialized as strings and explicit optional/null annotations matching serde output. Exclude credential-bearing fields from generation unless the frontend already consumes them directly.

- [ ] **Step 4: Replace handwritten duplicates**

Re-export generated names from existing type modules and retain only frontend-only view/computed types by hand. Update `src/lib/api.ts` and stores to consume the generated boundary types.

- [ ] **Step 5: Verify GREEN**

Run: `npm run generate:types`, `npm run verify:generated-types`, `npm run typecheck`, and `npm test -- --run src/lib/generated-contracts.test.ts src/stores/editorStore.test.ts src/stores/projectStore.test.ts src/stores/characterStore.test.ts src/stores/gitStore.test.ts src/lib/segmentStatus.test.ts`.

- [ ] **Step 6: Commit**

Run: `git add src-tauri/src/models src/types src/lib/api.ts src/lib/generated-contracts.test.ts && git commit -m "refactor: generate frontend contracts from Rust"`

### Task 3: Enforce drift in CI and run the full gate

**Files:**
- Modify: `.github/workflows/ci.yml`
- Create: `docs/acceptance/issue-9-generated-contracts.md`

- [ ] **Step 1: Write the failing CI source assertion**

Extend `scripts/verify-generated-types.test.mjs` to assert `.github/workflows/ci.yml` invokes `npm run verify:generated-types` before frontend typecheck/build.

- [ ] **Step 2: Verify RED**

Run: `node --test scripts/verify-generated-types.test.mjs`.

- [ ] **Step 3: Add the CI step and acceptance record**

Insert the drift command after dependency installation. Record generated model names, intentionally handwritten types, and verification outputs in `docs/acceptance/issue-9-generated-contracts.md`.

- [ ] **Step 4: Run the full gate**

Run: `npm test -- --run`, `npm run verify:generated-types`, `npm run typecheck`, `npm run lint`, `npm run build`, `cargo +1.88.0 test --locked --lib`, `cargo +1.88.0 check --locked --all-targets`, and `cargo +1.88.0 clippy --locked --all-targets -- -D warnings`.

- [ ] **Step 5: Commit**

Run: `git add .github/workflows/ci.yml docs/acceptance/issue-9-generated-contracts.md scripts/verify-generated-types.test.mjs && git commit -m "ci: reject generated contract drift"`
