# Releasing HouseCat

Release readiness must be demonstrated on the candidate revision. CI
configuration, installer settings and existing unit tests do not by themselves
prove a usable release. Track current evidence and remaining work in
`docs/implementation/MATCH_PROGRESS.md` and `MATCH_PLAN.md`.

## Quality gates (all must pass)

```bash
npm ci
npm run typecheck
npm run lint
npm test -- --run
npm run build
cargo test --workspace --locked
cargo check --workspace --all-targets --locked
npm run tauri:build
```

Run commands from the repository root. The Rust gate includes the core,
desktop and headless crates. Record actual counts/results for the candidate;
historical test counts are not release acceptance. CI retains frontend JUnit
results and the Rust test log even on failure.

Native acceptance additionally requires creating a project, importing a fixture,
editing, restarting and exporting through the installed desktop app using an
isolated database. Browser tests with mocked IPC do not establish this gate.
Launch the desktop with `housecat --db ABSOLUTE_FIXTURE_DATABASE_PATH`; malformed
startup arguments fail before any database is opened. The headless binary also
supports `--db` and `HOUSECAT_DB`. Never test against the user's default corpus.

Installer signing, offline installation, upgrades, recovery and each supported
platform require their own recorded evidence. `npm run tauri:build` produces
platform-specific bundles; it does not prove installation or signature validity.

## CI activation

`.gitlab-ci.yml` targets the splatterface buildfarm's Linux docker runner
(`jetha-linux-unity-01`, tag `unity-docker`), per the buildfarm's
explicit-tags policy. The pipeline runs once two things happen:

1. **Verify the Linux runner is online.** Historical setup tracked this in
   `splatterface/buildfarm` (runner ID 2);
   provisioning runbook: `docs/RUNNER_BOOTSTRAP.md` there.
2. **The runner is enabled for this project.** Runners 1–2 are enabled on
   splatterface-group projects only. Either transfer `root/housecat` into
   the `splatterface` group (Settings → General → Advanced → Transfer),
   or enable runner 2 for this project from the runner's admin page.
   Verify current project/runner ownership before making administrative changes;
   the original setup notes do not establish current external state.

If a general-purpose tag (e.g. `docker-linux`) is later added to the
Linux runner, retag the jobs in `.gitlab-ci.yml`.

## Windows code signing

Unsigned installers trigger SmartScreen. The buildfarm already defines
the variable plumbing (`set-gitlab-signing-variables.ps1`, currently in
the "disabled baseline" state) — HouseCat should reuse the same
certificate once acquired.

1. Provision an appropriate platform code-signing certificate. Signing does not
   guarantee that Windows reputation checks will show no warning; verify the
   actual signed installer on a clean test machine.
2. Install it in the Windows cert store of the build machine and set its
   thumbprint in `src-tauri/tauri.conf.json`:
   ```json
   "windows": { "certificateThumbprint": "<THUMBPRINT>", "digestAlgorithm": "sha256", "timestampUrl": "http://timestamp.digicert.com" }
   ```
3. `npm run tauri:build` then signs the exe, MSI, and NSIS bundles
   automatically.

For LAN-internal distribution before a cert exists, a self-signed cert
installed into the local trust store works but does not help SmartScreen
on other machines.

## Auto-updates

Planned via `tauri-plugin-updater`. Prerequisites that need operator
decisions:

1. Generate the update signing keypair (`npm run tauri signer generate`);
   the private key must live outside the repo (e.g. with the buildfarm's
   local-only `.secrets/` convention).
2. Host the update manifest + bundles somewhere the app can reach
   unauthenticated. Options: a public GitLab project on the TrueNAS
   instance (generic package registry or raw files), or a tiny static
   share. The current project is private, so its raw URLs won't work
   as-is.
3. Add the `updater` plugin with the public key + endpoint in
   `tauri.conf.json`, and an "Check for updates" entry in Settings.

## Version & changelog

- Bump `version` in `package.json` and `src-tauri/tauri.conf.json`
  (keep them identical).
- Update `CHANGELOG.md`.
- Tag `vX.Y.Z` and push; bundles land in
  `src-tauri/target/release/bundle/{msi,nsis}/`.
