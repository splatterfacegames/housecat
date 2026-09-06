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

- [ ] Pin the shared npm dependency in `package.json`, reconcile React peers,
  and install into this consumer. Verify package exports resolve from node_modules.
- [ ] Add `src/components/workspace/HousecatWorkspace.tsx` consuming
  `WorkspaceShell`, with stable panel registrations, shared preference adapter,
  a common action catalog, theme, project title, and status.
- [ ] Add `src/components/workspace/actions.ts` exporting application actions
  and menu definitions; callbacks call existing stores with context guards.
- [ ] Replace App's Header/Sidebar framing with the shared shell. Keep modals
  and existing domain panels reachable; remove the duplicate palette listener.
- [ ] Test rendered shared menus/palette, unavailable import/export, settings
  action and project welcome after setup. Run focused tests and typecheck.

## 2. Common controls, theme and settings

- [ ] Inventory imports of MUI, Emotion, Heroicons and local generic wrappers.
  Migrate each control consumer; extend the upstream library for reusable gaps.
- [ ] Replace the theme table with shared token consumption and transitional
  aliases. Ensure portals and pre-auth/setup surfaces receive the same theme.
- [ ] Register settings categories/fields with shared SettingsScreen and existing
  persistence callbacks, preserving provider and credential domain editors.
- [ ] Remove obsolete Header, palette, runtime Emotion provider and dependencies
  after their final consumers migrate. Adapt behavioral tests to shared UI.
- [ ] Verify production assets and native token styles under unchanged CSP;
  resolve library nonce support upstream if required.

## 3. Domain workspaces and docking

- [ ] Split editor tool panels from fixed wrappers into shared DockPanel
  registrations. Preserve one editor/save authority and draft-safe navigation.
- [ ] Migrate project, context, TM, glossary, voice, prompts, Git and QA
  presentation to shared controls; preserve all domain actions and error states.
- [ ] Verify compact layout, persistence/reload, resizing, floating, keyboard
  panel movement, modal focus, IME and Space text entry.

## 4. Shared native host

- [ ] Pin tools-frontend-host-tauri to the same published revision as npm in
  `src-tauri/Cargo.toml`; register plugin and scoped main/host-* capability.
- [ ] Create app-specific host adapter: connect to bootstrap project, register
  all panels, acknowledge only after ready, synchronize committed domain state,
  dispose polling on teardown, and report transfer/project-switch failures.
- [ ] Exercise native secondary creation, same-project edit visibility, source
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
