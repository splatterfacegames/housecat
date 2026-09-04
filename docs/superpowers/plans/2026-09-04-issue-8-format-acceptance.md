# Issue #8 Real-World Format Acceptance Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Drive all 15 claimed formats through the native Tauri application using provenance-pinned real-world files and prove safe round trips.

**Architecture:** A fixture manifest owns provenance and hashes; a native-run evidence document owns UI observations and round-trip comparisons. Parser fixes follow red-green TDD and remain scoped to the format that failed.

**Tech Stack:** Tauri 2, Rust 1.88.0, Vitest, WSL Ubuntu, Xvfb/VNC, xdotool, Git, public open-source fixtures.

**Spec:** `docs/superpowers/specs/2026-09-04-remaining-issues-completion-design.md`

## Global Constraints

- Test XLIFF, SDLXLIFF, CSV, HTML, DOCX, JSON i18n, PO, properties, RESX, Android XML, SRT, WebVTT, Markdown, YAML, and TBX.
- Every fixture records public repository URL, license, immutable commit, path, and SHA-256.
- Imports and exports must use the native Tauri application, not browser mocks or direct parser calls.
- Untouched content is byte-identical; ZIP containers compare canonical unchanged members byte-for-byte.
- Every discovered defect gets a failing automated regression before product code changes.

---

### Task 1: Build the provenance manifest and comparison harness

**Files:**
- Create: `docs/acceptance/issue-8-formats.json`
- Create: `docs/acceptance/issue-8-formats.md`
- Create: `scripts/verify-format-acceptance.mjs`
- Create: `scripts/verify-format-acceptance.test.mjs`
- Modify: `package.json`

**Interfaces:**
- Produces: `npm run verify:format-acceptance`, which validates exactly 15 unique format records and their required evidence fields.

- [ ] **Step 1: Write the failing manifest verifier test**

Test that the verifier rejects a missing format, mutable branch URL, absent license, absent SHA-256, missing native import/export result, or missing untouched-content comparison.

- [ ] **Step 2: Verify RED**

Run: `node --test scripts/verify-format-acceptance.test.mjs`

Expected: failure because the verifier and manifest do not exist.

- [ ] **Step 3: Implement the verifier and schema**

Require these keys for each record: `format`, `repository`, `commit`, `path`, `license`, `source_sha256`, `native_import`, `native_export`, `edited_segment_ids`, `untouched_comparison`, `evidence`.

- [ ] **Step 4: Select and pin fixtures**

Find one production translation asset per format in public open-source repositories. Clone at the recorded commit, copy only the selected file into ignored acceptance scratch space, calculate SHA-256, and populate provenance fields. Reject generated test fixtures and tutorial snippets.

- [ ] **Step 5: Verify GREEN**

Run: `npm run verify:format-acceptance`

Expected: the structural/provenance portion passes; native-result fields explicitly contain `PENDING_NATIVE_RUN` until Tasks 2-4 replace them.

- [ ] **Step 6: Commit**

Run: `git add docs/acceptance/issue-8-formats.json docs/acceptance/issue-8-formats.md scripts/verify-format-acceptance.mjs scripts/verify-format-acceptance.test.mjs package.json && git commit -m "test: define real-world format acceptance manifest"`

### Task 2: Exercise XML-family and subtitle formats natively

**Files:**
- Modify: `docs/acceptance/issue-8-formats.json`
- Modify: `docs/acceptance/issue-8-formats.md`
- Test as failures require: `src-tauri/src/parser/xliff.rs`, `sdlxliff.rs`, `resx.rs`, `android_xml.rs`, `srt.rs`, `vtt.rs`, `tbx.rs`

- [ ] **Step 1: Run native imports**

Import XLIFF, SDLXLIFF, RESX, Android XML, SRT, WebVTT, and TBX through the Tauri UI. Record segment counts, IDs, tags/placeholders, comments/context, and visible errors.

- [ ] **Step 2: Edit and export**

Edit two targets per file through the UI and export each file through the native save dialog.

- [ ] **Step 3: Compare untouched content**

Run a format-aware comparison that masks only the two edited target nodes/cues and compares all remaining bytes. Record command, exit code, and diff artifact.

- [ ] **Step 4: Repair failures with TDD**

For each failed assertion, add the smallest parser test reproducing the real file fragment, run it to confirm failure, implement the minimal fix, rerun the focused test, then repeat the native import/export.

- [ ] **Step 5: Commit**

Run: `git add docs/acceptance/issue-8-formats.json docs/acceptance/issue-8-formats.md src-tauri/src/parser && git commit -m "test: validate XML and subtitle formats natively"`

### Task 3: Exercise text and structured-text formats natively

**Files:**
- Modify: `docs/acceptance/issue-8-formats.json`
- Modify: `docs/acceptance/issue-8-formats.md`
- Test as failures require: `src-tauri/src/parser/csv.rs`, `html.rs`, `json_i18n.rs`, `po.rs`, `properties.rs`, `markdown.rs`, `yaml.rs`

- [ ] **Step 1: Run native import/edit/export cycles**

Exercise CSV, HTML, JSON i18n, PO, properties, Markdown, and YAML exactly as in Task 2, editing two targets per file.

- [ ] **Step 2: Compare untouched bytes**

Mask only translated target spans and compare every other byte, including BOM, newline convention, quoting, comments, ordering, and trailing content.

- [ ] **Step 3: Repair failures with TDD**

Create failing regression tests from minimal non-copyrightable structural fragments, implement the smallest safe fix, and rerun both focused tests and the native cycle.

- [ ] **Step 4: Commit**

Run: `git add docs/acceptance/issue-8-formats.json docs/acceptance/issue-8-formats.md src-tauri/src/parser && git commit -m "test: validate text formats natively"`

### Task 4: Exercise DOCX and close the manifest

**Files:**
- Modify: `docs/acceptance/issue-8-formats.json`
- Modify: `docs/acceptance/issue-8-formats.md`
- Test as failures require: `src-tauri/src/parser/docx.rs`

- [ ] **Step 1: Run the native DOCX cycle**

Import the pinned real-world DOCX, inspect paragraphs/runs/placeholders, edit two targets, and export through the native app.

- [ ] **Step 2: Compare canonical members**

Unzip source and export. Compare every unchanged ZIP member byte-for-byte; for `word/document.xml`, mask only the edited text nodes and compare the remaining bytes. Record archive-member hashes and any ZIP metadata exception.

- [ ] **Step 3: Repair failures with TDD**

Add a focused DOCX regression test, verify RED, implement the minimal correction, verify GREEN, and repeat the native cycle.

- [ ] **Step 4: Run the complete format gate**

Run: `npm run verify:format-acceptance`, `cargo +1.88.0 test --locked --lib parser`, and `git diff --check`.

Expected: all 15 manifest records contain successful native import, native export, and untouched-content evidence with no `PENDING_NATIVE_RUN` value.

- [ ] **Step 5: Commit**

Run: `git add docs/acceptance/issue-8-formats.json docs/acceptance/issue-8-formats.md src-tauri/src/parser && git commit -m "test: complete native format acceptance"`
