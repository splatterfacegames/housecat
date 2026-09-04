# Issue #5 — Release acceptance record

This ledger records reproducible release evidence for the HouseCat production
bundle. Installers are intentionally kept outside Git; only checksums, redacted
logs, commands, and small evidence images belong here.

## Scope and immutable references

| Field | Value |
| --- | --- |
| Base SHA | `495bbfaf81c15d333cead6c1e86f5ce131bae2a6` |
| Acceptance branch | `agents/luna-remaining-release` |
| Acceptance head SHA | `PENDING: populate after the final evidence commit` |
| Declared version | `0.1.0` (`package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`) |
| Rust MSRV | `1.88.0` |
| GitHub Actions workflow | `.github/workflows/release.yml` |
| Manual workflow run URL | `PENDING: dispatch the nonpublishing workflow` |

## Workflow contract (Task 1)

Command: `npm run test:release`

Result: `15/15` release tests pass, including manual `workflow_dispatch`, the
`push.tags: v*` selector, tag-only `startsWith(github.ref, 'refs/tags/v')`
publication gates, version consistency, immutable action pins, and MSRV checks.

The manual dispatch validates the supplied `version`, builds with
`npm run tauri:build`, generates checksums, and uploads Actions artifacts. The
Tauri release action and `gh release upload` run only for a `refs/tags/v*` ref.

## Artifact matrix and checksums

| Platform/job | Artifact name | File | Size | SHA-256 |
| --- | --- | --- | ---: | --- |
| Linux | `PENDING: workflow run` | `.deb` | — | — |
| Linux | `PENDING: workflow run` | `.AppImage` | — | — |
| Linux | `PENDING: workflow run` | `.rpm` | — | — |
| Windows | `PENDING: workflow run` | `.msi`/`.exe` | — | — |
| macOS | `PENDING: workflow run` | `.dmg` | — | — |

Command template:

```powershell
$runId = gh run list --workflow release.yml --branch agents/luna-remaining-release --event workflow_dispatch --limit 1 --json databaseId --jq '.[0].databaseId'
$artifactDir = "B:\housecat-artifacts\issue-5-$runId"
gh run watch $runId --exit-status
gh run download $runId --dir $artifactDir
Get-ChildItem -LiteralPath $artifactDir -File -Recurse | Get-FileHash -Algorithm SHA256
```

## Clean Ubuntu `.deb` install and launch

Artifact resolution must return exactly one `.deb`:

```powershell
$deb = Get-ChildItem -LiteralPath $artifactDir -Recurse -File -Filter '*.deb'
if ($deb.Count -ne 1) { throw "Expected exactly one Debian artifact" }
```

Disposable-container command/result: `PENDING: run with Ubuntu 24.04 and
record the redacted log path, installed version, XDG_DATA_HOME, HouseCat data
directory, and startup log.`

Required assertions:

- [ ] WebKit/GTK runtime packages and Xvfb installed in fresh `ubuntu:24.04`.
- [ ] `/artifacts/<package>.deb` installed with `apt-get install -y`.
- [ ] Installed `housecat` launched under `xvfb-run`.
- [ ] New `XDG_DATA_HOME` contains HouseCat data and a startup log.
- [ ] No panic or secret/customer text appears in the recorded log.

Status: `PENDING: clean-install evidence`.

## Clean Ubuntu AppImage install and launch

Artifact resolution must return exactly one AppImage:

```powershell
$appImage = Get-ChildItem -LiteralPath $artifactDir -Recurse -File -Filter '*.AppImage'
if ($appImage.Count -ne 1) { throw "Expected exactly one AppImage artifact" }
```

Disposable-container command/result: `PENDING: run with Ubuntu 24.04, extract
with --appimage-extract, launch squashfs-root/AppRun under xvfb-run, and record
the redacted startup log.`

Required assertions:

- [ ] AppImage runtime dependencies installed in a second fresh container.
- [ ] `squashfs-root/AppRun` launches under Xvfb.
- [ ] Startup log contains database initialization.
- [ ] Startup log contains no panic.

Status: `PENDING: clean-install evidence`.

## Installed native golden path

Fixture provenance: `PENDING: public real-world translation fixture URL,
license, exact commit/content hash`.

Commands and evidence are recorded with the native run. Secrets and customer
text must be redacted before committing logs.

- [ ] New `XDG_DATA_HOME` and isolated project directory created.
- [ ] First-run screen appears on the installed `.deb` binary.
- [ ] Native Tauri path: create project → import fixture → edit one target →
  confirm → create Git checkpoint → export → close/reopen.
- [ ] Isolated SQLite query proves one project, one imported file, nonempty
  edited target, and checkpoint metadata.
- [ ] Exported target matches the edit and untouched source content is
  preserved.
- [ ] Screenshots are stored under `docs/acceptance/evidence/issue-5/` with
  SHA-256 hashes.

Status: `PENDING: native golden-path evidence`.

## Pre-tag gate and publication approval

Required pre-tag commands:

```text
npm test -- --run
npm run typecheck
npm run lint
npm run build
npm run test:release
cargo +1.88.0 test --locked --lib
cargo +1.88.0 check --locked --all-targets
cargo +1.88.0 clippy --locked --all-targets -- -D warnings
```

Results: `PENDING: run complete pre-tag gate and record each exit code.`

Exact proposed tag: `v0.1.0`.

Public tag/release creation is deliberately unapproved in this task. No tag,
GitHub Release, merge, PR, or issue closure is performed here. Final approval
must be explicit immediately before creating `v0.1.0`.

Status: `BLOCKED: explicit user approval for public tag/release is absent;
the prerequisite is established by the plan constraint and no git tag or
release command has been run.`

## Acceptance status

Issue #5 is not yet fully closable. Automated workflow-contract evidence is
complete; clean-install, native golden-path, complete pre-tag, and the real
tag workflow remain to be recorded. The public tag is intentionally withheld
pending explicit approval.
