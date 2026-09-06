# Shared UI migration progress

Active objective: retarget HouseCat to `jethac/tools-frontend-stack` with full
stack changes authorized. Earlier MATCH_PLAN/B1 work remains preserved.

Worktree: `B:\housecat\.worktrees\match-plan`, branch `match-plan`.

## Published reusable work

[Shared library PR #1](https://github.com/jethac/tools-frontend-stack/pull/1)
is open and was mergeable when checked. Commit
`45514a7b6c42a24f0ff59439c91c47bc7afb05be` on `housecat-ui-adoption` adds shared
controls, dialogs, notifications, root theme/CSP nonce support, settings
extension sections and guarded/focused-shell launcher behavior. Independent
review fixes are included. Library UI suite passed 101 tests; subsequent toast
corrections passed all 12 toast tests (five new cases), plus typecheck and build.
Library worktree: `B:\housecat\.worktrees\shared-ui-library`.

## Consumer state

HouseCat installs that immutable PR commit with React/DOM 19.2.8 and Lucide1.41.0.
App renders shared WorkspaceShell and one shared action catalog for menus/palette.
Stable navigation/workspace panels preserve a single editor host. Welcome has
no empty navigation dock. Layout preferences are project-scoped. Navigation
actions await save and retain failed drafts. Old Header/palette implementation
and tests were removed after equivalent shared integration coverage.

Fifty component icon migrations replace MUI/Heroicons; explicit size, style,
non-shrinking bounds and filled bookmark/star states were retained. MUI/Emotion/
Heroicons dependencies are removed. Local generic UI import paths now re-export
the shared implementations. AppStyles consumes shared ThemeProvider and
ToastProvider; shell/provider receive the native bootstrap nonce. Shared theme
tokens replace the old neutral/semantic palette through HouseCat aliases.

Pinned consumer checks passed typecheck and 17 focused tests: first-run setup,
shared actions/palette/layout errors, existing modal focus regressions, and
nonce-bearing theme styles. Logs: `artifacts\shared-ui-consumer-typecheck.log`
and `artifacts\shared-ui-consumer-tests.log`. Full frontend tests and lint are
running; final build/native rendering have not yet been checked. Settings
migration is active with shared_settings_extension; its work is not yet verified.

## Remaining required work

- Finish ordinary/shared settings registration while preserving language,
  backup and provider/credential domain editors.
- Migrate editor tools to actual dock panel registrations; preserve one writable
  editor, pending saves and normal Space/IME behavior.
- Add upstream main-session release API: current host cannot switch projects
  after bootstrap because dispose only stops polling. Refuse release with
  secondary windows/pending transfers, preserve recovery and invalidate identity.
- Guard project transitions and native transfers with draft flushing; mount
  editor only under current host ownership. Shared DockWorkspace currently
  retains hidden source content after ownership loss, leaving save timers alive.
- Add host plugin, capabilities, frontend adapter and committed-state refresh
  that never resets dirty text via loadSegments. Keep one writable editor owner.
- Clean install, full checks, actual native CSP/light-dark/compact/zoom/layout/
  menu/palette/settings verification and create/import/edit/restart/export.

## Latest verification and follow-up PR

Final consumer checks pass: 76 tests across 20 files, expanded typecheck, lint,
and production build. The drawer test now checks shared placement rather than
the removed inline-style implementation. Theme-preview regressions reproduce
both system-theme direction changes and pass with explicit preview state.
Provider credentials use independent timers/serial writes, retain drafts across
settings sections, flush on exit, and block closure with visible retry on failure.

Browser inspection used an agent-created local demo tab: shared shell and menu,
palette-to-Settings, dark preview and Cancel restoration were exercised. At
1024x768 the editor had no document horizontal overflow and maximum visible SVG
width was 22px. Responsive tool dock became a compact rail; target text area
measured about 694x138px. These are browser DOM/screenshots, not native acceptance.
Temporary browser viewport override was reset. Vite dev server session99831
serves 127.0.0.1:1420; retain/recheck its handle before reuse.

[Shared library PR #2](https://github.com/jethac/tools-frontend-stack/pull/2)
adds authenticated main-session release, stacked on PR1. Commit
`b1e66791acf3a33dd64a2e7b1e11badd9760ff79`, worktree
`B:\housecat\.worktrees\shared-ui-host`, branch `housecat-session-release`.
Rust13 and host19 tests passed, final browser/session18 passed, with real recovery
write failure/retry and independent review. Cargo is free. HouseCat remains
pinned to PR1 until the native host integration consumes PR2.

No migration completion claim. Reusable changes must be filed as shared-library
PRs per the user's explicit instruction; HouseCat domain behavior stays here.
