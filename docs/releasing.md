# Releasing HouseCat

A tagged release builds `housecat-slint` (the desktop app) and
`housecat-headless` (the CLI and MCP server) on Linux, Windows and macOS. It
attaches them as archives with SHA-256 checksums to a draft release
(`.github/workflows/release.yml`). The Windows leg also attaches a per-user
installer, `housecat-<tag>-Windows-x64.msi`, for stable tags (Windows Installer versions are numbers only, so a prerelease and its release would share one). The React + Tauri app and its
bundler were removed on 2026-11-25.

## Tagged release

CI and release builds fetch the private `splatterfacegames/jethaforge`
repository, which the Slint shell comes from. HouseCat uses the
`HOUSECAT_SHARED_STACK_DEPLOY_KEY` Actions secret, whose public key is
registered as a read-only deploy key on that repository. The helper writes it
to the runner's temporary directory, pins GitHub's published Ed25519 host key
and uses strict host verification. Cargo's HTTPS URL is rewritten to SSH for
this repository. Rotate the deploy key and the Actions secret together.

Alternatively, configure the `HOUSECAT_SHARED_STACK_READ_TOKEN` Actions secret
with a fine-grained token restricted to that repository and `Contents: read`.
The ordinary repository `GITHUB_TOKEN` cannot read another private
repository. To store either credential, use GitHub's Actions secrets settings
or `gh secret set <name> --repo splatterfacegames/housecat` and enter it at
the prompt. Never put it in a commit or a command argument.

Set the version in `crates/housecat-slint/Cargo.toml` and
`crates/housecat-headless/Cargo.toml`, then push a semantic-version tag:

```sh
git tag v0.1.1
git push origin v0.1.1
```

The workflow checks that both manifests match the tag, builds every platform,
and attaches each platform's files and its `checksums-<platform>.txt` to a
draft GitHub Release. Tags containing `-` are marked as prereleases. Review the
draft and publish it by hand.

The Linux leg runs on the organization's self-hosted runner. Windows and macOS
need hosted runners (`windows-latest`, `macos-15`); when hosted quota is
exhausted those legs queue, and they never fall back to Linux.

## The Windows installer

`installer/housecat.wxs` is built with WiX v5 (`dotnet tool install --global
wix --version 5.0.2`) by `scripts/build-msi.sh <slint exe> <headless exe>
<out.msi>`. The MSI's version is the Cargo version without any pre-release
suffix, because Windows Installer versions are numbers only.

- It installs per user, with no administrator rights, into
  `%LOCALAPPDATA%\Programs\HouseCat`. Pass `INSTALLFOLDER=<folder>` to
  `msiexec /i` to install elsewhere. It adds a Start menu shortcut and an
  Apps & features entry, and a newer MSI replaces an older one.
- It never touches the user's data. The database, its backups and the logs
  are in `%APPDATA%\housecat\HouseCat\data`, the folder the Tauri app used,
  so an existing install's data is found. Uninstalling leaves the data in
  place.
- API keys stay in Windows Credential Manager under the service
  `com.housecat.app`, as `deepl_api_key.com.housecat.app`,
  `openai_api_key.com.housecat.app` and
  `openai_compatible_api_key.com.housecat.app`, the names the Tauri app used.

`checks/install-check.sh <msi> <work dir>` installs the MSI into a scratch
folder, checks it and uninstalls it. It starts the installed app only on
scratch data and a test credential service (`HOUSECAT_SELFTEST=1` makes the
app refuse anything else), and it refuses to run if the scratch folder is
inside the real data.

## Installing unsigned builds

Nothing is signed: the repository holds no signing keys. Say so in the
release notes.

- **Windows**: SmartScreen shows "Windows protected your PC". Users choose
  **More info → Run anyway**, for the `.msi` and for the `.exe` in the zip.
- **macOS**: Gatekeeper reports that the developer cannot be verified. Users
  run `xattr -d com.apple.quarantine housecat-slint` after unpacking.
- **Linux**: the archive is not signed. Verify the checksum.

Verify a download before installing:

```sh
sha256sum -c checksums-Windows.txt
```

Authenticode signing for Windows needs the organization's certificate, a
signing step in the workflow and a protected `release` environment secret.
Until a certificate and a rotation process exist, label each release as
unsigned. The macOS job targets `macos-15` (Apple Silicon); there is no macOS
installer, because HouseCat ships for Windows.

## Rust compatibility

The core and the command line declare Rust 1.88.0 as their minimum; the CI
`msrv` job checks that. The desktop app needs Rust 1.95 or newer.
