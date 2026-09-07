# HouseCat Shared UI Stack Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Retarget HouseCat's UI infrastructure to the shared tools frontend stack.

**Architecture:** Shared React workbench components and native host own generic
interaction; HouseCat retains translation panels and local Rust authority.

**Tech Stack:** React 19, TypeScript, Vite, Tauri 2, tools-frontend-stack pinned
to `d4262e42eb4f54998a9f7d7b3294f09fa23640e8` initially.

**Spec:** `docs/superpowers/specs/2026-09-06-shared-ui-stack-design.md`

## Global constraints

- Local desktop product; cloud translation providers are optional.
- Preserve uncommitted B1 work in this worktree.
- Windows filesystem paths use backslashes.
- Reusable infrastructure is consumed from the library, never copied.
- Preserve editor failure/retry/navigation behavior and native CSP.
- Node >=24.15.0; immutable dependency pins and consumer lockfiles.

## 1. Installed dependency and application shell

- [x] Pin the shared npm dependency in `package.json`, reconcile React peers,
  and install into this consumer. Verify package exports resolve from node_modules.
- [x] Add `src/components/workspace/HousecatWorkspace.tsx` consuming
  `WorkspaceShell`, with stable panel registrations, shared preference adapter,
  a common action catalog, theme, project title, and status.
- [x] Add `src/components/workspace/actions.ts` exporting application actions
  and menu definitions; callbacks call existing stores with context guards.
- [x] Replace App's Header/Sidebar framing with the shared shell. Keep modals
  and existing domain panels reachable; remove the duplicate palette listener.
- [x] Test rendered shared menus/palette, unavailable import/export, settings
  action and project welcome after setup. Run focused tests and typecheck.

## 2. Common controls, theme and settings

- [x] Inventory imports of MUI, Emotion, Heroicons and local generic wrappers.
  Migrate each control consumer; extend the upstream library for reusable gaps.
- [x] Replace the theme table with shared token consumption and transitional
  aliases. Ensure portals and pre-auth/setup surfaces receive the same theme.
- [x] Register settings categories/fields with shared SettingsScreen and existing
  persistence callbacks, preserving provider and credential domain editors.
- [x] Remove obsolete Header, palette, runtime Emotion provider and dependencies
  after their final consumers migrate. Adapt behavioral tests to shared UI.
- [x] Verify production assets and native token styles under unchanged CSP;
  resolve library nonce support upstream if required.

## 3. Domain workspaces and docking

- [x] Split editor tool panels from fixed wrappers into shared DockPanel
  registrations. Preserve one editor/save authority and draft-safe navigation.
- [x] Migrate project, context, TM, glossary, voice, prompts, Git and QA
  presentation to shared controls; preserve all domain actions and error states.
- [ ] Verify compact layout, persistence/reload, resizing, floating, keyboard
  panel movement, modal focus, IME and Space text entry.

## 4. Shared native host

- [x] Pin tools-frontend-host-tauri to the same published revision as npm in
  `src-tauri/Cargo.toml`; register plugin and scoped main/host-* capability.
- [x] Create app-specific host adapter: connect to bootstrap project, register
  all panels, acknowledge only after ready, synchronize committed domain state,
  dispose polling on teardown, and report transfer/project-switch failures.
- [x] Exercise native secondary creation, same-project edit visibility, source
  reload, ownership isolation, and OS close/return without losing drafts.

## 5. Final audit

- [ ] Run full frontend behavior suite, typecheck, lint, production build,
  relevant Rust tests and native build. Verify fresh install outside library.
- [ ] Capture actual native light/dark, compact/wide and zoomed UI, palette,
  settings, menus, dock layouts and failed-save navigation. Inspect CSP errors.
- [ ] Run create/import/edit/save/restart/export against a private fixture using
  native Windows picker paths. Recheck provider, TM, glossary and voice flows.
- [ ] Record evidence and remaining limitations; audit every spec requirement.
  Commit reviewed migration changes without unrelated worktree files.

## Status at pin bdade495

The consumer now pins shared JavaScript and Rust to `bdade495f02b27203bf3b9b80396a93f10e63c14`.
Green at that pin: typecheck, lint, 364 frontend tests in 59 files, production
bundle, `cargo check --locked`, the locked custom-protocol native build, and 15
desktop crate tests including the edit contract.

The open boxes above stay open deliberately. `docs/acceptance/2026-09-07-shared-ui-native.md`
is the authoritative record of what each native run actually covered and at
which commit; read it rather than inferring coverage from this checklist.

Box 2.5 is now closed: the desktop CSP is unchanged, the shared package injects
no <style> elements, and two app-owned runtime keyframe injections that the
nonce policy silently blocked were moved into the bundled stylesheet. Startup,
project open and the chat panel report no violations. Box 5.2 remains open for
the screens that run did not walk.
Box 3.3: Space text entry, compact and wide layouts, modal focus and settings
persistence are verified natively. 200% zoom is now verifiable at all — the app
had no zoom, so zoomHotkeysEnabled was turned on — and at that scale the shared
shell hides the menu bar with no replacement, leaving the palette as the only
route. Real IME composition is unverified for a measured reason - the fixture's UI-thread
input language cannot be switched from outside, so no composition starts; the
guards are unit-tested instead. Floating panels, keyboard panel movement and
failed-save navigation were not exercised natively and rely on test coverage.
Window resizing exposed a shared-library dock sizing defect, reported as
tools-frontend-stack #25 rather than patched here.
Box 4.3 is now closed at the new pin: detach to a native window, hydration of
committed rows, single editor authority, refused logout with a live child,
return, and logout after return were all re-run against bdade495. Light theme selection, its persistence across restart, and the compact and wide
layouts are now also evidenced at the new pin.
