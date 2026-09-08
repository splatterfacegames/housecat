# Native grid probe: ownership acceptance still open

Diagnostic build from `985e1ed`, containing accepted product correction
`4a8cd5c`. Frontend build and native build process 76275 exited 0. Executable
SHA-256: `F559C804B74D2DFEFD267EA2594613186FC5FECFA64FF13389212349F66A1C96`.
Per-window diagnostic configuration enables CDP port 9445 and accessibility;
this instrumentation is not shipping configuration.

Evidence lives in `B:\housecat\artifacts\attack\native-ownership-4a8cd5c`.
Its database is a SQLite online backup of a prior synthetic fixture, adjusted
before launch to contain two donor groups and two blank recipients. It has a
separate WebView profile. Native startup migrated that explicit database from
schema 8 to 9. No personal database/profile was opened; this is not import
workflow evidence. `prepare_fixture.py` and `fixture-manifest.json` retain setup.

Root used native CDP mouse input on observed button coordinates to open the
project and activate **Propagate all identical segments**. The UI displayed
both correct translations and **Propagated 2 segments**. Read-only SQLite
inspection confirms exactly one `edit_segment_grid_batch` operation,
`2b957c1b-053a-4948-91dc-51bba94ab474`. Both recipients advanced to revision 1;
both donors remained at revision 0. Request/outcome and row evidence are in
`grid-database-evidence.json`; UI evidence is in `after-grid-dom.json`.

The Undo toast expired before the follow-up click. Automation found no matching
button and did not execute undo. Despite its filename, `after-undo-dom.json`
records the failed attempt with propagated rows still present. Source inspection
found only toast callbacks exposing `undoLastPropagation`, in SegmentGrid and
PropagationDialog. A persistent discoverable undo action is required in the
recovery UI slice. No undo success is claimed here.

Native fixture process 17204 was confirmed running from the isolated executable
with HWND 794299548 and responding. Revalidate its process path before further
interaction; a recorded PID is not evidence that it remains live. Ownership
transfer, late-owner rejection, restart recovery UI, native undo, visual layout,
IME and accessibility interaction remain open.

## Ordinary native detach and return

After revalidating process 17204's exact executable path and responsiveness,
root clicked **Move Workspace** and **Move to new window** through CDP mouse
input. A second native WebView target appeared with a distinct host window and
session in its URL. It rendered all four committed segment translations and
the selected donor, with the workspace present in that window. Evidence:
`detached-dom.json`.

Root then clicked the secondary window's **Return to main** control. The main
window rendered the workspace and all four translations again; the secondary
target disappeared from the subsequent target list. Evidence:
`returned-dom.json` and `targets-after-return.json`.

This observes ordinary UI detach/return and state hydration. It does not prove
late-owner mutation rejection, in-flight transfer races, native undo or crash
recovery. Those adversarial cases remain required.

## Native ownership rejection and exact replay

Root subsequently captured the main window's actual binding using the shared
host codec and its idempotent bootstrap response for the existing project,
then detached Workspace again through the visible UI. Diagnostic IPC calls
were made from the two actual WebViews; these are adapter/ownership probes,
not substitute UI workflow observations.

With the exact original grid operation ID and stored request content:

- The old main window using its own binding was rejected with
  `panel is not owned by the host window`.
- The new secondary owner using its own native binding returned the original
  applied receipt. Independent JSON comparison matched its outcome exactly to
  the persisted operation outcome.
- The main window supplying the secondary window's binding was rejected with
  `host binding does not match the live window`.

Read-only database comparison confirmed all four segment snapshots and the
single operation's canonical request/outcome bytes remained unchanged after
the probes. Evidence: `old-owner-replay-corrected.json`,
`new-owner-replay-corrected.json`, `forged-window-replay.json`, and
`lease-probe-database-check.json`. The earlier replay artifacts without the
`corrected` suffix contain DTO rejection from incorrectly including persisted
envelope fields; they do not prove ownership rejection. The corrected probe
explicitly projects the desktop DTO and preserves the stored operation ID.

Root returned the workspace to main through the secondary UI afterward.
This verifies post-transfer ownership rejection and idempotent native replay
for a completed grid operation. In-flight transaction/transfer interleavings,
direct/undo/recovery endpoint native races, crash recovery and persistent Undo
UI remain open.
