# HouseCat shared UI stack migration

The user authorizes a full stack change to `jethac/tools-frontend-stack`.
This replaces the previous MATCH_PLAN execution as the active objective;
the competitive plan and existing integrity work remain preserved.

## Architecture

Consume the shared library as an immutable Git dependency, initially
`d4262e42eb4f54998a9f7d7b3294f09fa23640e8`, verified against GitHub main.
Use React 19 and Tauri 2. HouseCat remains a local desktop application.
Optional remote translation providers remain domain integrations.

The shared library owns the workspace shell, palette, menus, docking,
layout preferences, common settings presentation, theme tokens, and native
panel-window lifecycle. HouseCat supplies stable panel registrations,
translation vocabulary, domain actions, setting definitions, and service
adapters. Do not copy the library implementation into this application.
Retain Rust translation services, SQLite records, file formats, CLI/MCP,
and the existing operation work. Adopt shared binary contracts for the native
window host; translation protocol replacement is not a prerequisite for
UI adoption, as the library's adoption guide allows app-specific commands.

## Migration choice

A shell-only wrapper would leave two competing UI infrastructures. A complete
domain/backend rewrite would add unrelated data migration risk. Adopt the
shared UI progressively, remove superseded UI infrastructure, and retain
HouseCat's domain authority. Intermediate commits may mix old controls with
the new shell; final acceptance cannot.

## Panels and actions

Begin with stable project-navigation and active-workspace panel IDs, preserving
the current single-editor state while the shell changes. Then register editor
tools and domain workspaces with explicit mounting and ownership rules.
Do not mount multiple editors against the singleton editor store or duplicate
save timers. Navigation must retain failed drafts and await pending saves.

Menus and palette use one HouseCat action catalog. Actions retain project/file
availability explanations. Global shortcuts must not mutate behind dialogs
or consume CJK composition. Translation text entry must retain ordinary Space.
Account, help, creation, import, export and settings remain reachable.

## Appearance and controls

Shared semantic tokens become the visual source of truth. Existing `--hc-*`
names may temporarily alias them during migration. Replace MUI/Emotion and
Heroicons infrastructure with shared controls and the stack's icon system;
retain domain-specific editor rendering. Reusable missing controls belong in
the shared library, with consumer pins updated only to published immutable
commits. Never relax desktop CSP to permit arbitrary inline styles. Verify
shared token injection against the native nonce policy.

## Host and persistence

Use app/project-namespaced shared preferences for layouts. Corrupt or unavailable
storage must surface a recoverable error. Native windows use the shared Tauri
plugin and acknowledged ownership; secondary readiness requires connecting
to the same HouseCat project. Synchronize committed edits through the authority,
not copied document state. Project switching must respect the host's current
single-session constraint. Native Open/Save paths use Windows backslashes.

## Acceptance

Install the pinned dependency from a clean consumer checkout; commit lockfiles.
Pass typecheck, lint, behavior tests and production/native builds. Exercise real
project creation/import/edit/save/restart/export, translation tools, settings,
palette, menus, layout persistence, docking and native detach/return. Check
light/dark themes, 1024x768 and wide layouts, 200% zoom, keyboard/focus/IME,
icon bounds and absence of horizontal clipping. Inspect native CSP logs and
rendered screenshots. Preserve all earlier save failure/retry regressions.
No completion claim based solely on installing the package or shell tests.
