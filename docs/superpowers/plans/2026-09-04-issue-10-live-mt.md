# Issue #10 Live MT Acceptance Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prove HouseCat's Ollama, OpenAI, DeepL, and voice-consistency paths against live providers without leaking secrets or mutating translations before acceptance.

**Architecture:** Use an isolated LocJAM project and database snapshot hashes around every live request. Store only redacted metadata and sanitized provider replies; credentials stay in environment variables or native secret fields.

**Tech Stack:** Tauri 2, Ollama with `qwen2.5:1.5b`, OpenAI API, DeepL API, SQLite, Rust 1.88.0, Vitest.

**Spec:** `docs/superpowers/specs/2026-09-04-remaining-issues-completion-design.md`

## Global Constraints

- Never print or persist provider keys.
- Never commit raw customer text or live credentials.
- Live requests use a public LocJAM segment and synthetic character/glossary sentinels.
- Target and review-state hashes must remain unchanged until explicit acceptance.
- Missing OpenAI/DeepL keys leave #10 open and are recorded as blockers.

---

### Task 1: Prove live Ollama translation and opt-in context

**Files:**
- Create: `docs/acceptance/issue-10-live-mt.md`
- Test as failures require: `src/components/mt/MTPanel.test.tsx`
- Test as failures require: `src-tauri/src/mt/ollama.rs`

- [ ] **Step 1: Start a local provider**

Inside Ubuntu WSL, install Ollama from its official installer, start `ollama serve` bound to loopback, run `ollama pull qwen2.5:1.5b`, and record version/model digest.

- [ ] **Step 2: Create isolated native state**

Launch HouseCat with a fresh `XDG_DATA_HOME`, import the public LocJAM English file, add a synthetic glossary entry and character card, link the segment speaker, and record `(id,target,status)` hashes.

- [ ] **Step 3: Run context-off and context-on requests**

Send one live request with character context disabled and one with it enabled. Capture redacted diagnostic metadata proving the synthetic character sentinel is absent in the first prompt and present once in the second.

- [ ] **Step 4: Verify no implicit mutation**

Before accepting either suggestion, query SQLite and verify target/status hashes are unchanged. Accept one suggestion explicitly and verify only its segment changes.

- [ ] **Step 5: Repair failures with TDD**

For any failed behavior, add a focused frontend or Rust test reproducing the failure, run it to verify RED, implement the minimal fix, verify GREEN, then repeat the live request.

- [ ] **Step 6: Commit evidence and fixes**

Run: `git add docs/acceptance/issue-10-live-mt.md src/components/mt/MTPanel.test.tsx src-tauri/src/mt/ollama.rs && git commit -m "test: prove live Ollama character context"`

### Task 2: Prove live OpenAI and DeepL paths

**Files:**
- Modify: `docs/acceptance/issue-10-live-mt.md`
- Test as failures require: `src-tauri/src/mt/openai.rs`
- Test as failures require: `src-tauri/src/mt/deepl.rs`
- Test as failures require: `src/components/mt/MTPanel.test.tsx`

- [ ] **Step 1: Probe credentials without printing them**

Record only booleans for `OPENAI_API_KEY` and `DEEPL_API_KEY`. If either is absent, record `BLOCKED: credential not configured`, skip only that provider, and do not mark #10 complete.

- [ ] **Step 2: Run OpenAI live acceptance**

With `OPENAI_API_KEY` present, repeat the Ollama context-off/on and before/after database assertions. Use synthetic glossary and character sentinels and retain only redacted prompt-membership evidence.

- [ ] **Step 3: Run DeepL live acceptance**

With `DEEPL_API_KEY` present, repeat the same assertions and prove DeepL's `context` field receives opted-in character context while the translatable `text` field contains only the source segment.

- [ ] **Step 4: Repair failures with TDD**

Add failing provider-specific regression tests before product changes, implement the minimal fix, and rerun the live provider request.

- [ ] **Step 5: Commit evidence and fixes**

Run: `git add docs/acceptance/issue-10-live-mt.md src-tauri/src/mt src/components/mt/MTPanel.test.tsx && git commit -m "test: validate live hosted MT providers"`

### Task 3: Classify real voice replies and complete the safety gate

**Files:**
- Modify: `docs/acceptance/issue-10-live-mt.md`
- Modify: `src-tauri/src/models/character_card.rs`

- [ ] **Step 1: Run live voice checks**

Send at least five synthetic source/target/card combinations to an available live model, covering consistent, inconsistent, ambiguous, formatting-heavy, and refusal-like replies.

- [ ] **Step 2: Sanitize and add regression cases**

Remove provider IDs and timestamps, retain only minimal reply shapes, add them to `VoiceVerdict::from_reply` tests, and verify each expected classification.

- [ ] **Step 3: Verify advisory-only behavior**

Hash target/review state before and after all voice checks and prove no row changes. Inspect persisted logs and diagnostic state for absence of source, target, glossary notes, character text, and keys.

- [ ] **Step 4: Run the complete gate**

Run: `npm test -- --run src/components/mt`, `cargo +1.88.0 test --locked --lib mt`, `cargo +1.88.0 test --locked --lib voice`, and `git diff --check`.

- [ ] **Step 5: Commit**

Run: `git add docs/acceptance/issue-10-live-mt.md src-tauri/src/models/character_card.rs && git commit -m "test: classify live voice consistency replies"`
