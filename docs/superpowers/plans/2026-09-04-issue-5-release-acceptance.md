# Issue #5 Release Acceptance Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Produce and clean-install HouseCat's Linux release bundles, prove the installed golden path, and prepare the real tagged release gate.

**Architecture:** Treat the existing release workflow as the artifact producer and disposable Ubuntu 24.04 environments as consumers. Store only reproducible commands, hashes, redacted logs, and native acceptance results in the repository; do not commit installers.

**Tech Stack:** GitHub Actions, Tauri 2, Node.js 22, Rust 1.88.0, Ubuntu 24.04, Docker/WSL, Xvfb, xdotool.

**Spec:** `docs/superpowers/specs/2026-09-04-remaining-issues-completion-design.md`

## Global Constraints

- Base commit is `495bbfaf81c15d333cead6c1e86f5ce131bae2a6`.
- Rust MSRV remains 1.88.0.
- Work targets GitHub only; do not use GitLab.
- Do not create a public tag or release without final explicit user approval.
- An automated build does not replace clean-install and native golden-path evidence.

---

### Task 1: Make the release workflow safely dispatchable

**Files:**
- Modify: `.github/workflows/release.yml`
- Modify: `scripts/verify-release-version.mjs`
- Test: `scripts/verify-release-version.test.mjs`
- Create: `docs/acceptance/issue-5-release.md`

**Interfaces:**
- Consumes: package version from `package.json`, Tauri version from `src-tauri/tauri.conf.json`, Cargo version from `src-tauri/Cargo.toml`.
- Produces: a manual workflow dispatch that builds unsigned artifacts without publishing a release, while tag pushes retain publication behavior.

- [ ] **Step 1: Write a failing workflow contract test**

Add a Node test that reads `.github/workflows/release.yml` and asserts it contains `workflow_dispatch`, keeps `push.tags: ['v*']`, and gates the GitHub release-publish step on `startsWith(github.ref, 'refs/tags/v')`.

- [ ] **Step 2: Run the contract test and verify RED**

Run: `node --test scripts/verify-release-version.test.mjs`

Expected: the new workflow-dispatch assertion fails because the manual trigger is absent.

- [ ] **Step 3: Add the manual artifact-build path**

Add `workflow_dispatch` with a string `version` input. Use the input only for validation and artifact naming; keep public release creation tag-only. Preserve checksum creation and Linux/macOS/Windows bundle matrices.

- [ ] **Step 4: Verify GREEN and release metadata**

Run: `npm run test:release`

Expected: all release tests pass and the validator accepts the repository version.

- [ ] **Step 5: Seed the acceptance record**

Create `docs/acceptance/issue-5-release.md` with the exact base/head SHA, workflow run URL field, artifact checksum table, `.deb` and AppImage install/run sections, golden-path assertions, and public-tag approval section. Populate each field as evidence is produced; when an external prerequisite is absent, write `BLOCKED:` followed by the concrete prerequisite and the command that established its absence.

- [ ] **Step 6: Commit**

Run: `git add .github/workflows/release.yml scripts/verify-release-version.mjs scripts/verify-release-version.test.mjs docs/acceptance/issue-5-release.md && git commit -m "ci: add nonpublishing release acceptance dispatch"`

### Task 2: Build and clean-install Linux artifacts

**Files:**
- Modify: `docs/acceptance/issue-5-release.md`

**Interfaces:**
- Consumes: artifacts produced by Task 1's manual workflow run.
- Produces: clean-install launch evidence for `.deb` and AppImage plus hashes tied to the workflow run.

- [ ] **Step 1: Dispatch the manual release build**

Run: `$version = node -p "require('./package.json').version"; gh workflow run release.yml -f "version=$version" --ref agents/luna-remaining-release`

Record the returned run ID in the acceptance document and wait for every matrix job to finish.

- [ ] **Step 2: Download and hash artifacts**

Run: `$runId = gh run list --workflow release.yml --branch agents/luna-remaining-release --event workflow_dispatch --limit 1 --json databaseId --jq '.[0].databaseId'; $artifactDir = "B:\housecat-artifacts\issue-5-$runId"; gh run watch $runId --exit-status; gh run download $runId --dir $artifactDir; Get-ChildItem -LiteralPath $artifactDir -File -Recurse | Get-FileHash -Algorithm SHA256`.

Record names, sizes, and SHA-256 values. Do not add the artifact directory to Git.

- [ ] **Step 3: Install the Debian package in disposable Ubuntu**

Resolve exactly one Debian artifact with `$deb = Get-ChildItem -LiteralPath $artifactDir -Recurse -File -Filter '*.deb'; if ($deb.Count -ne 1) { throw "Expected exactly one Debian artifact" }`. Mount `$deb.DirectoryName` read-only into a fresh `ubuntu:24.04` container, install WebKit/GTK runtime packages plus Xvfb, install `/artifacts/$($deb.Name)` with `apt-get install -y`, run the installed `housecat` binary under `xvfb-run`, and assert a HouseCat data directory and startup log are created under a new temporary `XDG_DATA_HOME`.

- [ ] **Step 4: Run the AppImage in disposable Ubuntu**

Resolve exactly one AppImage with `$appImage = Get-ChildItem -LiteralPath $artifactDir -Recurse -File -Filter '*.AppImage'; if ($appImage.Count -ne 1) { throw "Expected exactly one AppImage artifact" }`. In a second fresh `ubuntu:24.04` container, install AppImage runtime dependencies, execute `/artifacts/$($appImage.Name) --appimage-extract`, launch `squashfs-root/AppRun` under `xvfb-run`, and assert the startup log contains database initialization without a panic.

- [ ] **Step 5: Commit evidence**

Run: `git add docs/acceptance/issue-5-release.md && git commit -m "test: record clean Linux bundle installation"`

### Task 3: Exercise the installed golden path

**Files:**
- Modify: `docs/acceptance/issue-5-release.md`

**Interfaces:**
- Consumes: clean installed `.deb` application and a public real-world translation fixture.
- Produces: native first-launch through export evidence.

- [ ] **Step 1: Start with a clean profile**

Launch the installed application under a new `XDG_DATA_HOME` and isolated project directory. Capture the startup log and confirm the first-run screen appears.

- [ ] **Step 2: Drive the golden path**

Using xdotool against the native Tauri window, create a project, import the fixture, edit one target, confirm it, create a Git checkpoint, export the file, and close/reopen the app.

- [ ] **Step 3: Assert durable results**

Query the isolated SQLite database for one project, one imported file, a nonempty edited target, and the checkpoint metadata. Compare the exported target with the edit and verify untouched source content is preserved.

- [ ] **Step 4: Record screenshots and hashes**

Store small screenshots under `docs/acceptance/evidence/issue-5/` and record their SHA-256 hashes, database assertions, export hash, and commands in the acceptance document.

- [ ] **Step 5: Commit evidence**

Run: `git add docs/acceptance/issue-5-release.md docs/acceptance/evidence/issue-5 && git commit -m "test: prove installed release golden path"`

### Task 4: Prepare the tag publication gate

**Files:**
- Modify: `docs/acceptance/issue-5-release.md`

- [ ] **Step 1: Run the complete pre-tag gate**

Run: `npm test -- --run`, `npm run typecheck`, `npm run lint`, `npm run build`, `npm run test:release`, `cargo +1.88.0 test --locked --lib`, `cargo +1.88.0 check --locked --all-targets`, and `cargo +1.88.0 clippy --locked --all-targets -- -D warnings`.

- [ ] **Step 2: Stop for publication approval**

Run `$tag = "v$(node -p \"require('./package.json').version\")"` and report that exact value, the artifact matrix, clean-install evidence, and release notes. Do not create the tag until the user explicitly approves that publish action.
