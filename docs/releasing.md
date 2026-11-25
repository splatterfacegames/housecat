# Releasing HouseCat

> **2026-11-25:** the React + Tauri app is gone. A tagged release now builds
> `housecat-slint` (the desktop app) and `housecat-headless` (the CLI and MCP
> server) on Linux, Windows and macOS and attaches them, as archives with
> SHA-256 checksums, to a draft release (`.github/workflows/release.yml`).
> There are no installers yet: the sections below about Tauri bundles,
> updater signing and macOS notarization describe the old workflow and apply
> again only once installers are built for the Slint app. The deploy-key and
> token sections still apply.

## Tagged release

CI and installer builds fetch the private `splatterfacegames/jethaforge`
repository. HouseCat uses the `HOUSECAT_SHARED_STACK_DEPLOY_KEY` Actions secret,
whose public key is registered as a read-only deploy key on that repository.
The helper writes it to the runner's temporary directory, pins GitHub's
published Ed25519 host key and uses strict host verification. Cargo's HTTPS
URL is rewritten to SSH for this repository. Rotate the deploy key and the
Actions secret together.

Alternatively, configure the `HOUSECAT_SHARED_STACK_READ_TOKEN` Actions secret
with a fine-grained token restricted to that repository and `Contents: read`.
The ordinary repository `GITHUB_TOKEN` cannot read this other private repository.
The authentication helper scopes its HTTP header to the shared-stack repository;
Cargo uses Git CLI fetching and npm's SSH URL is rewritten to HTTPS.

To store the credential, use GitHub's Actions secrets settings or
`gh secret set HOUSECAT_SHARED_STACK_READ_TOKEN --repo splatterfacegames/housecat` and
enter it at the prompt. Do not put the token in a commit or command argument.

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

### Runner topology

The Linux leg runs on the organization's self-hosted runner. Windows and macOS
installers can only be produced on matching hosted runners (`windows-latest`,
`macos-15`); when hosted quota is exhausted those legs queue until capacity frees.
They never fall back to the Linux runner — an installer labeled `Windows` or
`macOS` that was actually built on Linux would be wrong, so queuing is
intentional. Linux bundles (`.deb`, `.rpm`, `.AppImage`) are built by Tauri's
bundler alone; no `rpmbuild` or other host packaging tools are required.

### Verifying a download

Each platform uploads a `checksums-<platform>.txt` covering that platform's
artifacts. Verify before installing:

```sh
sha256sum -c checksums-Linux.txt
```

## Installing unsigned builds

With no signing secrets configured every artifact is unsigned, which produces
platform-specific friction users should be warned about in the release notes:

* **Windows**: SmartScreen shows "Windows protected your PC" → "Unrecognized
  app". Users must click **More info → Run anyway**. This applies to both the
  NSIS `.exe` and the `.msi`.
* **macOS**: Gatekeeper reports the app "cannot be opened because the developer
  cannot be verified" for the ad-hoc-signed `.dmg` contents. Users open it via
  **right-click → Open** (or `xattr -d com.apple.quarantine HouseCat.app` after
  copying to Applications).
* **Linux**: `.deb` and `.rpm` packages are not cryptographically signed;
  `dpkg -i`/`rpm -i` install them without signature warnings because package
  signing is a repository-level concern. The `.AppImage` needs FUSE
  (`sudo apt install libfuse2` on Ubuntu/Debian) or `--appimage-extract-and-run`
  on systems where only FUSE 3 is present.

## Signing and notarization policy

The repository does not contain signing keys. With no signing secrets configured,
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

Verified on Ubuntu (2026-09-20, `npm run tauri:build` on this repo's toolchain):
the `.AppImage` launches with a fresh database and runs the golden path end to
end, the `.deb` installs via `sudo dpkg -i` and the installed binary launches
and opens existing projects, and the `.rpm` is produced and checksum-covered
(contents not install-tested — no RPM host was available). Windows and macOS
artifacts have never been produced or installed; they remain unverified until a
release run reaches the hosted runners.
