# Issues #12 and #16 Native Character Acceptance Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Execute the remaining native character-card checklist and reverify every issue #16 defect and safety invariant.

**Architecture:** Drive one isolated native LocJAM project through import, editing, revision, rework, mapping, restart, and MT flows while hashing durable segment state around safety-sensitive actions. Product fixes use red-green tests before code changes.

**Tech Stack:** Tauri 2, WSL Ubuntu, Xvfb/VNC, xdotool, SQLite, Vitest, Rust 1.88.0.

**Spec:** `docs/superpowers/specs/2026-09-04-remaining-issues-completion-design.md`

## Global Constraints

- Use the real LocJAM EN-to-JA project and record fixture hashes.
- Saving, declining, queueing, assignment, history viewing, and voice checks must not mutate segment target/status data.
- Every native assertion has screenshot, log, or database evidence.
- Live MT/voice depends on Track 4; missing credentials remain explicit blockers.

---

### Task 1: Complete the remaining issue #12 creation/editing checklist

**Files:**
- Create: `docs/acceptance/issues-12-16-native-character.md`
- Test as failures require: `src/components/characters/CharacterCardEditor.test.tsx`
- Test as failures require: `src-tauri/src/parser/sillytavern.rs`

- [ ] **Step 1: Create a clean native project**

Launch with a fresh data directory, create a LocJAM project, import `text_english.lua`, and record the 637-segment `(id,target,status)` hash.

- [ ] **Step 2: Exercise flat and V2 JSON imports**

Import a flat card and a V2-envelope card containing synthetic name, description, personality, tags, creator, extension field, and alternate greeting. Verify every field in UI and SQLite.

- [ ] **Step 3: Create from an unlinked speaker**

Discover LocJAM speakers, create a card from an unlinked speaker, verify the mapping, restart, and prove the mapping remains scoped to the current project.

- [ ] **Step 4: Edit tags and creator fields**

Edit, save, restart, export JSON and PNG, re-import, and prove tags, creator, extension fields, and avatar semantics round-trip.

- [ ] **Step 5: Repair failures with TDD**

Add the smallest failing component/store/parser test before each product fix, verify RED, implement the correction, verify GREEN, and repeat the native step.

- [ ] **Step 6: Commit**

Run: `git add docs/acceptance/issues-12-16-native-character.md src/components/characters src-tauri/src/parser/sillytavern.rs && git commit -m "test: complete native character creation coverage"`

### Task 2: Reverify issue #16 UI defects

**Files:**
- Modify: `docs/acceptance/issues-12-16-native-character.md`
- Test as failures require: `src/components/characters/StaleLinesPrompt.test.tsx`
- Test as failures require: `src/components/characters/ReworkQueuePanel.test.tsx`
- Test as failures require: `src/components/views/CharactersView.test.tsx`
- Test as failures require: `src/stores/characterStore.test.ts`

- [ ] **Step 1: Verify queue confirmation**

Queue a selected subset of stale lines and prove the native UI shows `Queued N lines for rework` while target/status hashes remain unchanged.

- [ ] **Step 2: Verify live filter reconciliation**

Change a Pending request to In progress and prove it disappears immediately from Pending, appears in In progress, and survives restart.

- [ ] **Step 3: Verify snapshot content**

Create three revisions, open each History row, and prove the displayed JSON snapshot matches the corresponding SQLite revision data.

- [ ] **Step 4: Verify imported-card ownership**

Select a three-revision card, import a one-revision card, and prove footer/history show only the imported card without requiring reselection.

- [ ] **Step 5: Verify actionable voice errors**

Point Ollama to an unreachable loopback port and prove the UI surfaces the connection cause rather than only `Voice check failed`.

- [ ] **Step 6: Repair failures with TDD and commit**

For each failure, verify a focused regression test fails before the fix and passes afterward. Run: `git add docs/acceptance/issues-12-16-native-character.md src/components/characters src/components/views/CharactersView.test.tsx src/stores/characterStore.test.ts && git commit -m "test: reverify native character UI defects"`.

### Task 3: Complete safety and MT acceptance

**Files:**
- Modify: `docs/acceptance/issues-12-16-native-character.md`

- [ ] **Step 1: Run safety-sensitive actions**

Save a card, decline stale lines, queue a subset, change assignment/status, map/unmap a speaker, view history, and run a voice check. Record the segment hash before and after every action.

- [ ] **Step 2: Run live context checks**

Using providers cleared by Track 4, prove the checkbox is absent for unmapped/empty cards, present and off by default for substantive cards, and is the only action adding character context.

- [ ] **Step 3: Run the complete character gate**

Run: `npm test -- --run src/components/characters src/components/views/CharactersView.test.tsx src/stores/characterStore.test.ts`, `cargo +1.88.0 test --locked --lib character`, and `git diff --check`.

- [ ] **Step 4: Commit**

Run: `git add docs/acceptance/issues-12-16-native-character.md && git commit -m "test: complete native character safety acceptance"`
