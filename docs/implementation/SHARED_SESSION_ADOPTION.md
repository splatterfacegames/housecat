# Shared session adoption — 2026-09-08

Shared-library PR #32 is merged:
https://github.com/splatterfacegames/jethaforge/pull/32.
Both npm and Cargo use its merge commit
`a1c75dcc2127453443f25007a966428fb526f9d0`.

| HouseCat responsibility | Shared implementation now used |
| --- | --- |
| Freeze, flush, identity/readiness recheck before native transfer | `createHandoffGuard` |
| Wait for accepted saves and clean-buffer confirmations | `createPendingWrites` |
| Register separate edit/save authority with safe stale cleanup | `createEditAuthority` |
| Detach and return commands for menus and Cmd+K | `createWindowCommands` |
| Owner generations, request routing, duplicate suppression, cancellation and timeouts | `createOwnerSession` |

HouseCat keeps segment/intent validation, Tauri event delivery, project hydration,
revision checks and conflict resolution. Selection messages still contain only
file and segment identifiers. The generic routing implementation lives in the
library, with a separate drawing-app fixture demonstrating another domain.

Native editing now fails closed before registration and after owner disposal;
standalone browser editing remains available. The window command catalog reads
live host state, and HouseCat rebuilds presentation when workspace state changes.
Return to main is available through both the Window menu and Cmd+K. A component
test invokes the real shared command through the palette.

Upstream review found and corrected readiness loss during flush and cleanup
callbacks replacing committed transfer outcomes. The merged library passed all
GitHub Actions jobs and Devin review. Its local suite passed 319 tests with one
existing skip; the final focused suite passed 28 tests, including the three
additional review regression cases.

The packed-artifact HouseCat suite passed 468 tests, including native-authority
and palette coverage. Final dependency validation uses the merged Git pin, not
a local path or tarball dependency. The existing native GUI acceptance record
remains in `docs/acceptance/2026-09-07-shared-ui-native.md`; these extraction tests
do not claim a new native zoom/IME/drag acceptance run.

HouseCat's CI dependency access is configured with a dedicated read-only deploy
key on the private library repository. Clean CI also exposed missing direct
ESLint configuration imports; `@eslint/js` and `globals` are now explicit
development dependencies. No personal token is stored in the workflow.
