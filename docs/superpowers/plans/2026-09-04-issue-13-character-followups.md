# Issue #13 Character Follow-Ups Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Finish reliable in-editor character identity/navigation and prove lorebook, avatar, PNG, and context semantics.

**Architecture:** Resolve the current segment's linked card through a project-scoped store load, then route an accessible speaker chip through existing UI navigation with explicit project/card identity. Keep lorebook display read-only and preserve unknown card/PNG data.

**Tech Stack:** React, Zustand, TypeScript, Tauri 2, Rust 1.88.0, Vitest, SillyTavern PNG parser.

**Spec:** `docs/superpowers/specs/2026-09-04-remaining-issues-completion-design.md`

## Global Constraints

- The chip works on a cold editor load without visiting Characters first.
- Navigation is scoped to the current project and exact linked card.
- The chip is keyboard-accessible.
- Unknown character-card fields and non-card PNG chunks remain unchanged.
- Character context is opt-in for translation and proofreading on every provider.

---

### Task 1: Make the speaker chip authoritative and navigable

**Files:**
- Modify: `src/components/editor/SegmentRow.tsx`
- Modify: `src/stores/characterStore.ts`
- Modify: `src/stores/uiStore.ts`
- Modify: `src/App.tsx`
- Test: `src/components/editor/SegmentRow.test.tsx`
- Test: `src/stores/characterStore.test.ts`

**Interfaces:**
- Produces: `openCharacterCard(projectId: string, cardId: string): Promise<void>` that loads project-scoped card state, selects the card, and opens the Characters card view.

- [ ] **Step 1: Write failing cold-load/navigation tests**

Render a segment with a mapped speaker while `characterStore.cards` is empty. Assert the chip resolves the mapping/card, exposes a button role and accessible name, and Enter/click calls `openCharacterCard` with the active project and linked card. Add an A-to-B project switch case that rejects a late A result.

- [ ] **Step 2: Verify RED**

Run: `npm test -- --run src/components/editor/SegmentRow.test.tsx src/stores/characterStore.test.ts`.

Expected: the chip is a noninteractive div and cannot resolve a cold-load card.

- [ ] **Step 3: Implement the project-scoped navigation action**

Load the segment character card through the existing backend command, validate current project/segment ownership after the await, populate only the required card identity, select it, set the Characters tab to Card, and navigate the main view.

- [ ] **Step 4: Implement the accessible chip**

Render a semantic button, preserve the current visual treatment, show resolved card name/avatar state, and disable navigation only when no mapping exists.

- [ ] **Step 5: Verify GREEN**

Run the focused tests, `npm run typecheck`, and `npm run lint`.

- [ ] **Step 6: Commit**

Run: `git add src/components/editor/SegmentRow.tsx src/components/editor/SegmentRow.test.tsx src/stores/characterStore.ts src/stores/characterStore.test.ts src/stores/uiStore.ts src/App.tsx && git commit -m "feat: open linked character cards from the editor"`

### Task 2: Prove lorebook and avatar/PNG semantics

**Files:**
- Modify: `src/components/characters/CharacterCardPreview.test.tsx`
- Modify: `src/components/characters/CharacterCardEditor.test.tsx`
- Modify: `src-tauri/src/parser/sillytavern.rs`
- Create: `docs/acceptance/issue-13-character-followups.md`

- [ ] **Step 1: Write failing semantics tests**

Assert lorebook preview renders keys, content, insertion order, and disabled state; JSON export preserves unknown fields; PNG export is disabled without a PNG avatar and for JPEG; and PNG embedding preserves ancillary non-card chunks byte-for-byte while replacing both `chara` and `ccv3`.

- [ ] **Step 2: Verify RED**

Run the focused frontend tests and `cargo +1.88.0 test --locked --lib sillytavern`.

Expected: at least the insertion-order display assertion fails before the minimal UI change.

- [ ] **Step 3: Implement the minimal semantic gap**

Display insertion order alongside each lorebook entry without enabling mutation. Preserve existing explicit PNG-only export behavior and parser chunk-copy logic; change parser code only if the real test demonstrates loss.

- [ ] **Step 4: Verify GREEN and native behavior**

Run the focused tests, export/import native JSON and PNG samples, and record hashes and screenshots in the acceptance document.

- [ ] **Step 5: Commit**

Run: `git add src/components/characters src-tauri/src/parser/sillytavern.rs docs/acceptance/issue-13-character-followups.md && git commit -m "test: pin character lorebook and avatar semantics"`

### Task 3: Verify opt-in context across translation and proofreading

**Files:**
- Modify: `src/components/mt/MTPanel.test.tsx`
- Modify: `src-tauri/src/commands/mt.rs`
- Modify: `docs/acceptance/issue-13-character-followups.md`

- [ ] **Step 1: Write failing provider matrix tests**

For OpenAI, Ollama, and DeepL, assert translation and voice/proofreading calls receive no character context by default and receive the selected card brief exactly once after opt-in.

- [ ] **Step 2: Verify RED**

Run: `npm test -- --run src/components/mt/MTPanel.test.tsx` and the focused Rust MT command tests.

- [ ] **Step 3: Implement only demonstrated gaps**

Route the existing opt-in context through any missing proofreading/provider command parameter while preserving request ownership and advisory-only behavior.

- [ ] **Step 4: Verify GREEN**

Run focused tests, `npm run typecheck`, `cargo +1.88.0 test --locked --lib mt`, and `git diff --check`.

- [ ] **Step 5: Commit**

Run: `git add src/components/mt/MTPanel.test.tsx src-tauri/src/commands/mt.rs docs/acceptance/issue-13-character-followups.md && git commit -m "test: verify opt-in character context matrix"`
