# Releasing HouseCat

## Tagged release

Push a semantic-version tag (for example `v0.1.1`) after updating the version in
`package.json` and `src-tauri/tauri.conf.json`:

```sh
git tag v0.1.1
git push origin v0.1.1
```

The `Release installers` workflow builds Linux (`.deb`, `.AppImage`, and `.rpm`),
Windows (`.msi` and `.exe`), and macOS (`.dmg`) artifacts in parallel and attaches
them to a draft GitHub Release. Review the draft and publish it manually. A draft
prevents a broken or incomplete matrix run from becoming a public release.

## Signing and notarization policy

The repository does not contain signing keys. With no repository secrets configured,
the workflow intentionally produces unsigned artifacts:

* Windows may show an “unknown publisher” SmartScreen warning.
* macOS Gatekeeper may report that the developer cannot be verified; users can
  remove the quarantine attribute only when they trust the downloaded artifact.
* Linux packages are not cryptographically signed by this workflow.

For a production distribution, configure the release environment with the relevant
GitHub Actions secrets before publishing. Tauri updater keys use
`TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. macOS
Developer ID signing and notarization use the `APPLE_*` secrets passed by the
workflow. Keep these secrets in an environment protected by required reviewers;
never commit them or put them in `tauri.conf.json`. Windows Authenticode signing
requires adding the organization’s certificate/thumbprint step and secret to the
workflow. Until those credentials and a reproducible certificate-rotation process
exist, label each release as unsigned.

## Validation checklist

CI runs `npm run tauri:build` on Ubuntu and verifies the frontend, Rust tests, and
Clippy checks. Before publishing a release, install each platform artifact on a
clean machine and walk the golden path: create a project, import a file, translate
a segment, create a checkpoint, and export. This repository cannot provide clean
machines or Apple/Windows signing credentials; those checks remain release-owner
steps.
