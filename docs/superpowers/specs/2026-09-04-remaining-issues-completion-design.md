# Remaining Issues Completion Design

## Goal

Complete GitHub issues #5, #8, #9, #10, #12, #13, and #16 against their literal acceptance criteria, retaining direct evidence for every requirement and closing an issue only when that evidence is complete.

## Baseline

- Base commit: `495bbfaf81c15d333cead6c1e86f5ce131bae2a6` (`origin/master` after PR #18).
- Integration branch: `integration/remaining-issues-2026-09-04`.
- The existing `B:\housecat` checkout remains untouched.
- Rust MSRV remains 1.88.0.
- Work targets GitHub only; no GitLab operations are authorized.

## Operating Model

Work is divided into six independent tracks. Each track gets an isolated branch and worktree, a Luna implementer or acceptance runner, and a Sol reviewer. The integration branch receives only commits that pass the track's literal issue gate. After all available tracks pass, a final Sol review evaluates the combined branch against every still-open issue before PR creation.

This is an umbrella specification. Execution uses one implementation plan per track plus a final integration plan; Track 5 intentionally combines #12 and #16 because both require the same native character-card fixture, state, and verification run.

The controller maintains an acceptance ledger with one row per issue requirement. A row records the command or native interaction, fixture provenance, observed result, artifact path, commit, and reviewer verdict. Automated tests are evidence only for automated requirements; they do not substitute for native, clean-install, tagged-release, or live-provider requirements.

## Track 1: Production Release (#5)

### Deliverables

- Build the Linux `.deb`, AppImage, and RPM through the release workflow or an equivalent reproducible tag simulation.
- Install the `.deb` in a disposable clean Ubuntu environment and launch the installed binary.
- Extract or run the AppImage in a clean Ubuntu environment and launch the packaged binary.
- Exercise the installed golden path: first launch, create project, import a real file, translate a segment, create a checkpoint, and export.
- Confirm icons, unsigned-build messaging, checksums, artifact names, and version consistency.
- Exercise the real tag workflow before closing the issue. Creating the public tag/release is a publish action and requires explicit user approval immediately before it occurs.

### Evidence

- Build and install logs.
- Installer package metadata and checksums.
- Screenshots or native-run log plus database/export assertions for the golden path.
- GitHub Actions run and release URL after publication approval.

## Track 2: Real-World Format Coverage (#8)

### Deliverables

Exercise these formats through the native Tauri application: XLIFF, SDLXLIFF, CSV, HTML, DOCX, JSON i18n, PO, properties, RESX, Android XML, SRT, WebVTT, Markdown, YAML, and TBX.

For every format:

1. Use a real file from a public open-source repository and record its source URL, license, and exact commit or content hash.
2. Import through the native application.
3. Inspect segmentation, IDs, placeholders/tags, comments, and context appropriate to the format.
4. Edit at least two targets and export through the native application.
5. Prove that all untouched content is byte-identical. When a container format cannot be byte-identical because of archive metadata, compare canonical unmodified members byte-for-byte and record the exception explicitly.
6. If the round trip fails, first add a failing regression test, then fix the parser or remove the format from the UI.

### Evidence

- A machine-readable manifest mapping all 15 formats to fixture provenance, hashes, import/export commands, and results.
- Source/export diffs or canonical member comparisons.
- Native-run logs and screenshots for UI claims.
- Regression tests for every discovered defect.

## Track 3: Rust-Owned Frontend Contracts (#9)

### Deliverables

- Audit the frontend/Rust boundary types named by issue #9 and the failures discovered during PR #18.
- Generate the relevant TypeScript contracts from Rust-owned definitions using an MSRV-compatible generator.
- Commit deterministic generated output and a CI verification command that fails when generated bindings drift.
- Migrate the affected frontend API/store types to generated contracts without widening unrelated UI types.
- Retain or strengthen the named store tests for editor, project, character, Git, and segment-status behavior.

### Constraints

- The generator must support Rust 1.88.0.
- Generation must be deterministic on Windows and Linux.
- Secrets, filesystem paths, and runtime-only backend fields must not be emitted into persisted frontend state.

### Evidence

- A red/green drift test.
- Rust 1.88 build, test, check, and strict Clippy.
- Frontend typecheck, tests, lint, and production build.

## Track 4: Live MT Providers (#10)

### Deliverables

- Install or start a local Ollama service and run a real EN-to-JA LocJAM translation.
- Verify character context is absent when disabled and present exactly once when enabled.
- Repeat the live request with OpenAI and DeepL when credentials are present.
- Verify glossary hints and character context do not collide.
- Capture real voice-check replies and add classification regression cases.
- Verify no provider path mutates target text or review state before explicit user acceptance.
- Verify diagnostics and logs do not persist API keys or customer text.

### Credential Handling

- `OPENAI_API_KEY` and `DEEPL_API_KEY` are currently absent.
- Keys must be supplied through environment variables or the application's secret input; they are never pasted into source, logs, reports, prompts, or GitHub.
- Missing credentials block only the corresponding live checks. The ledger records the blocker, and the issue remains open until both checks run.

### Evidence

- Redacted request/response metadata, native screenshots, database before/after assertions, and regression fixtures derived from real replies without customer or secret content.

## Track 5: Native Character Acceptance (#12 and #16)

### Deliverables

- Run every unchecked item in issue #12 against the native application, including flat/V2 JSON import, creation from an unlinked speaker, tag/creator editing, and live MT/voice behavior when Track 4 credentials permit it.
- Re-run every defect scenario in issue #16: queue confirmation, filter removal, snapshot viewing, imported-card history ownership, and actionable voice errors.
- Re-run the safety invariant that card actions do not alter segment target/status data unless the user explicitly accepts a translation.
- Verify restart persistence and project isolation for speaker mappings.

### Evidence

- Checklist with screenshots, database queries/hashes, fixture hashes, and native logs.
- Failing regression test before any product fix and passing evidence afterward.

## Track 6: Character Follow-Ups (#13)

### Deliverables

- Make the segment-editor speaker chip resolve its linked card without requiring a prior visit to the Characters view.
- Make the chip keyboard-accessible and open the correct character card in the current project.
- Verify the lorebook read-only view exposes keys, content, insertion order, and enabled state without mutating unknown fields.
- Verify PNG export behavior with no avatar, PNG avatar, and non-PNG avatar; preserve every non-card PNG chunk.
- Verify translation and proofreading paths apply character context only through explicit opt-in, including DeepL.

### Evidence

- Component/store tests covering cold-load identity, navigation, keyboard behavior, and project isolation.
- Rust parser tests for PNG chunks and unknown fields.
- Native acceptance screenshots and database assertions.

## Integration and Review

1. Freeze each Luna track head after its local acceptance gate.
2. Give each track to a Sol reviewer with the exact issue body, acceptance ledger, test report, and diff.
3. Resolve Critical and Important review findings on the originating track and re-review the bounded fix.
4. Merge approved track heads into the integration branch with explicit merge commits.
5. Run the combined frontend, Rust 1.88, release, and native smoke suites.
6. Dispatch one final Sol whole-branch review against issues #5, #8, #9, #10, #12, #13, and #16.
7. Push and open a PR only after the final review has no unresolved load-bearing findings.
8. Merge only after GitHub CI passes.
9. Close each issue independently when its ledger is complete. Do not use a blanket close list.

## Error and Blocker Policy

- A discovered product defect becomes a failing test before implementation and stays within the track that discovered it.
- A missing tool may be installed inside a disposable environment when installation is reversible and scoped to the task.
- Missing provider credentials are reported immediately and never waived.
- A clean-machine limitation is addressed with disposable Ubuntu environments; if the desktop cannot be launched there, the limitation is recorded and the release issue stays open.
- Public tag/release creation, branch push, PR merge, and issue closure are external side effects. The user has authorized work and issue completion, but the public release tag still receives a final explicit publish confirmation.

## Completion Rule

The work is complete only when each open issue is either:

- closed with direct evidence satisfying every acceptance criterion; or
- still open with a concrete external blocker that was surfaced to the user and cannot be resolved inside the authorized environment.

Green unit tests alone are never sufficient evidence for a requirement that names a native application, real-world file, clean installation, live provider, tag, release, or restart.
