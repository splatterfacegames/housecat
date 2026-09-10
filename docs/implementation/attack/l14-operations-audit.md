# L14-01 operations and shared-consumer audit

**Audited commit:** `e661f82e9ada9f43cbd478e4f362dfc41131b91d`  
**Scope:** source and fixture protocol audit only. This report does not claim an installed desktop, native GUI, clean-machine, rival-product, or signed-installer run.

## Dependency and consumer boundary

Both consumer pins name the same merged shared-stack commit:

| Consumer | Actual pin | Evidence |
| --- | --- | --- |
| npm | `github:splatterfacegames/jethaforge#a1c75dcc2127453443f25007a966428fb526f9d0` | `package.json`, `package-lock.json` root and `node_modules` resolution entry |
| Cargo | `tools-frontend-host-tauri` Git `rev = "a1c75dcc2127453443f25007a966428fb526f9d0"` | `src-tauri/Cargo.toml`; `Cargo.lock` packages at lines 5013 and 5023 |

`docs/implementation/SHARED_SESSION_ADOPTION.md` identifies the merged upstream surface: `createHandoffGuard`, `createPendingWrites`, `createEditAuthority`, `createWindowCommands`, and `createOwnerSession`. The HouseCat call path is concrete:

* `src/main.tsx` imports shared `ui/styles.css`; `src/components/AppStyles.tsx` mounts `ThemeProvider` and `ToastProvider`.
* `src/components/workspace/HousecatWorkspace.tsx` consumes `WorkspaceShell`, shared docking types and `Button`.
* `src/lib/windowHost.ts:createHousecatWindowHost` creates `createHandoffGuard`, wrapping `detachPanel`, `returnToMain`, and `endSession` around HouseCat's project connection and draft flush callbacks. Its failure mode is explicit: a false flush or remaining dirty draft rejects transfer; a stale wrapper rejects with `Window host shell is stale`.
* `src/lib/windowCommands.ts:windowCommands` creates the shared window command catalog. `src/components/workspace/actions.ts:createWorkspaceActions` adds the actions to shared menu/palette presentation and rechecks project availability on invocation.
* `src/lib/windowHost.test.ts` covers rendered readiness, failed flush/transfer retention, stale wrappers, identity mismatch, concurrent readiness, disposal, and pre-ready close. `src/components/workspace/HousecatWorkspace.test.tsx` invokes the shared return-to-main action through the palette.

The actual input/output boundary needs no new L00 contract: `createHousecatWindowHost` accepts `panelIds`, `connectProject(projectId): Promise<void>`, `flushDraft(): Promise<boolean>`, and `isDraftDirty(): boolean`; it returns guarded `WindowHostSession` operations. The application owns project/segment semantics and the shared library owns generic host sequencing. A rejected `flushDraft`/dirty result preserves the current host and has no transfer acknowledgement. This matches the adoption note and does not imply that browser-mode mocks prove desktop behavior.

## Clean install and release evidence

`.github/workflows/ci.yml` and `.github/workflows/release.yml` run `scripts/configure-shared-stack-auth.sh` before `npm ci`. That helper accepts either a read-only deploy key or repository-scoped read token, pins GitHub host verification for the deploy-key route, and scopes the HTTP authorization header to only `splatterfacegames/jethaforge`; no value was inspected or printed here. The workflows use immutable action commits, Node 24.15.0, Rust 1.88.0, locked Cargo checks, and the release workflow produces a draft release with per-platform checksum files.

`npm run test:release` exited **0** at this commit: 15 Node tests passed. It verifies strict tag/manifests, checksum output, scoped credential configuration using fixture values, MSRV workflow alignment, and immutable Actions pins. It is release-script coverage, not a signed installer acceptance.

`npm ci` could not complete in this checkout. Two concurrently left npm processes created an incomplete ignored `node_modules`; a later single retry failed with Windows `ENOTEMPTY` while npm removed a package directory. The environment policy then rejected explicit removal of that install directory. No dependency source, lockfile, credential, or product code was changed. Therefore the palette and handoff test commands below remain **not executed from a clean install**.

Run once the checkout has a clean ignored dependency directory and the preconfigured credential mechanism is available, without echoing environment variables:

```powershell
npm ci
npm test -- src/lib/windowHost.test.ts src/components/workspace/HousecatWorkspace.test.tsx
npm run test:release
```

Expected result: both focused Vitest files pass from the installed Git-pinned package, and the release test exits 0. Confirm the installed package revision from the lockfile rather than outputting authentication configuration. A local tarball or path dependency is development-only evidence and cannot satisfy this gate.

## Backup, restore, offline, and upgrade protocol

The source separates ordinary database snapshots from portable project archives.

* `crates/housecat-core/src/init.rs:initialize_database` calls `backup::backup_on_startup` before opening/migrating the database. `crates/housecat-core/src/db/backup.rs:backup_on_startup` copies an existing database and `*.db-wal`, retains `DEFAULT_KEEP` snapshots, and reports failures to stderr. `backup_live` uses `VACUUM INTO` for an open database.
* `crates/housecat-core/src/db/project_backup.rs:backup_project` writes a bounded archive. `restore_project` delegates to `restore_project_to`; the restore path checks ZIP members/expanded byte budget, manifest, stable UUID, table ownership, asset path safety and destination collision before publication. `recover_pending_restore(s)` records restart recovery behavior.
* `src-tauri/src/main.rs` registers `backup_project`, `restore_project`, and `restore_project_portable`. The app does not have an automatic updater (`README.md`, “Updates and diagnostics”); users obtain a release manually. This is source-derived offline behavior, not a denial-of-network installed-app observation.

Current types and errors are already concrete: `backup_project(&Database, Uuid, &Path) -> ProjectBackupResult<()>`, `restore_project(&Database, &Path) -> ProjectBackupResult<Uuid>`, and `restore_project_to(&Database, &Path, Option<&Path>) -> ProjectBackupResult<Uuid>`. `ProjectBackupError` distinguishes invalid archive/policy input, missing project, database, I/O, JSON, and ZIP failures. No new input/output type is proposed. Backup/restore does not itself create a translation operation receipt; it preserves persisted project identities and revision data. A portable restore must reject a project-ID collision rather than silently rebasing or overwriting it.

The fixture manifest at `tests/acceptance/competitive/operations/operations-fixture-manifest.json` records exact source-derived cases, expected outcomes and independent commands. Validate the fixture syntax and required protocol fields without application dependencies:

```powershell
node tests/acceptance/competitive/operations/verify-operations-fixtures.mjs
```

This command exited **0**, printing `validated 6 operations fixture protocols`.

For an eventual independent installed-product acceptance run, use new empty application-data and project roots per platform. Acquire the installer first; then deny network access. Create/import/translate/checkpoint/export, close/reopen, backup a project, restore it into a new isolated profile, and compare project ID, source/target/state, assets, character cards, and revision rows. Run upgrade over a preexisting profile and repeat the comparison; install/uninstall must preserve user data unless the installer explicitly offers and confirms deletion. Interrupt archive write/restore and fill the destination volume in a disposable test directory; expected result is an explicit error, no false success, no partial publication, and no replacement of a pre-existing destination. Supported Windows/macOS/Linux machines, signed artifacts, signing credentials, and a disk-full harness are external release gates for this slice.

## Shared-library candidate and L11 handoff

No reusable defect is assigned yet. L11-01 itself says that its owner must select one actual native layout defect and route only a generic Button/dock issue to L14. The packet supplies no such defect, and the historical shared-library checkout is on a separately owned `housecat-ui-adoption` branch with an unrelated untracked PR-body file. This audit did not modify, reopen, merge, package, or test that checkout.

Once L11 supplies a reproducible generic defect, the library worktree fixture must be a minimal second application with (1) only public `@splatterfacegames/jethaforge/ui` or `/host` imports, (2) one explicit input state, (3) a DOM/native-independent expected observable, (4) a focused test command, and (5) no HouseCat segment/project concepts. Proposed generic inputs are shared control props (`ButtonProps`) or `DockingRegistration`/`DockPanel` entries; output must be the documented shared DOM/layout or callback result, with invalid layout/host state failing through the existing error callback or disabled action. L14 may then request an upstream PR only after this reproduces the same defect in the second app, and L00 must make the HouseCat adoption plus both npm/Cargo pins and lockfiles in one integration request. Final consumer acceptance must use the merged Git commit.

## Decisions and next slice

L00 needs no API/schema/pin change now. The only high-impact decision is sequencing: wait for L11's concrete defect report before granting an upstream shared-library edit. The next independently executable operation slice is a clean-machine, signed-installer matrix with disposable offline, migration, restore, corruption, disk-full, upgrade, and uninstall fixtures. It remains externally blocked here.
