# Releasing HouseCat

## Tagged release

Push a semantic-version tag (for example `v0.1.1`) after updating the version in
the three release manifests: `package.json`, `src-tauri/Cargo.toml`, and
`src-tauri/tauri.conf.json`:

```sh
git tag v0.1.1
git push origin v0.1.1
```

The `Release installers` workflow accepts strict `vMAJOR.MINOR.PATCH` SemVer tags,
verifies all three manifests match the tag, builds Linux, Windows, and macOS artifacts,
and attaches each platform's SHA-256 checksum file to a draft GitHub Release. Tags
containing `-` are marked as GitHub prereleases. Review and publish the draft
manually.

## Signing and notarization policy

The repository does not contain signing keys. With no repository secrets configured,
the workflow intentionally produces unsigned artifacts:

* Windows may show an “unknown publisher” SmartScreen warning.
* macOS uses an ad-hoc `-` signing identity when no Developer ID identity is
  configured. Gatekeeper may still report that the developer cannot be verified.
* Linux packages are not cryptographically signed by this workflow.

For a production distribution, configure the protected GitHub Actions `release`
environment with the relevant secrets. Tauri updater keys use
`TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. macOS
Developer ID signing and notarization use the `APPLE_*` secrets passed by the
workflow. Keep these secrets in an environment protected by required reviewers;
never commit them or put them in `tauri.conf.json`. Windows Authenticode signing
requires adding the organization’s certificate/thumbprint step and secret to the
workflow. Until those credentials and a reproducible certificate-rotation process
exist, label each release as unsigned.

The macOS job targets `macos-15` (Apple Silicon), producing an Apple-Silicon `.dmg`,
not a universal binary. An Intel/universal release needs an additional reviewed
runner/target and must be called out in its release notes.

## Rust compatibility and validation

The backend declares Rust 1.88.0 as its minimum supported Rust version. The locked
dependency graph includes releases such as `time 0.3.55`, `plist 1.10.0`, and ICU 2.3,
which require Rust 1.88; Rust 1.77 is therefore not a truthful compatibility claim.
The CI `msrv` job runs locked library check and build commands with Rust 1.88.0. The
`platform-compile` matrix also compiles the target-gated backend on Linux and macOS.

## Validation checklist

CI runs `npm run tauri:build` on Ubuntu, verifies the frontend, Rust tests, Clippy checks,
and the locked MSRV/platform compile matrix. Before publishing a release, install each platform artifact on a
clean machine and walk the golden path: create a project, import a file, translate
a segment, create a checkpoint, and export. This repository cannot provide clean
machines or Apple/Windows signing credentials; those checks remain release-owner
steps.
