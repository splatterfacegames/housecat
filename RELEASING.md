# Releasing HouseCat

The software-side release engineering (CI config, tests, backups, logging,
secret storage, installers) is in place. The remaining activation steps
depend on infrastructure and credentials only the operator holds. This is
the runbook for each.

## Quality gates (all must pass)

```bash
npm run typecheck
npm run lint
cd src-tauri && cargo test     # 146 tests incl. parser round-trips
npm run tauri:build            # produces MSI + NSIS bundles
```

## CI activation

`.gitlab-ci.yml` targets the splatterface buildfarm's Linux docker runner
(`jetha-linux-unity-01`, tag `unity-docker`), per the buildfarm's
explicit-tags policy. The pipeline runs once two things happen:

1. **The Linux runner VM comes online.** Tracked in
   `splatterface/buildfarm` (runner ID 2, currently `never_contacted`);
   provisioning runbook: `docs/RUNNER_BOOTSTRAP.md` there.
2. **The runner is enabled for this project.** Runners 1–2 are enabled on
   splatterface-group projects only. Either transfer `root/housecat` into
   the `splatterface` group (Settings → General → Advanced → Transfer),
   or enable runner 2 for this project from the runner's admin page.
   Note: the repo currently lives under `root` because the dev machine's
   SSH key authenticates as `@root`; transferring it to `splatterface/`
   or `jethac/` also fixes web visibility for the `jethac` account.

If a general-purpose tag (e.g. `docker-linux`) is later added to the
Linux runner, retag the jobs in `.gitlab-ci.yml`.

## Windows code signing

Unsigned installers trigger SmartScreen. The buildfarm already defines
the variable plumbing (`set-gitlab-signing-variables.ps1`, currently in
the "disabled baseline" state) — HouseCat should reuse the same
certificate once acquired.

1. Acquire a code-signing certificate (OV is sufficient; EV removes the
   SmartScreen reputation ramp entirely).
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
