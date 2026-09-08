# Attack execution status

Execution started 2026-09-08. Integration branch: `integration/attack-plan`.
Baseline master: `41e233e`. Latest integrated production slice before this status update: `9b8f668`.
Full objective remains ATTACK_PLAN.md; no full rival match/exceed certification is claimed.

| Lane | Current state | Remaining immediate work |
|---|---|---|
| L00 | Active integration and contract review | Approve dependent implementation packets and integrate accepted changes |
| L01 | Lossless report inventory integrated | Route ownership, expand compound assertions and resolve edition-specific ledger rows |
| L02 | Core batch/undo reviewed and integrated9059adc | L02-03 desktop adapter/store implementation active; restart discovery and reconciliation follow |
| L03 | Narrow Unicode QA preview fix integrated; 11 focused tests passed | Terminology and broader QA delivery |
| L04 | Parser and initial governed TMX service delivery integrated | Concurrent-writer/failure injection, adapter/native and external-consumer gates |
| L05-L10 | Preparation integrated; PO corrections integrated and 14 tests pass; SDL independent review found 3 blockers, correction active | Further document/QA/variant integration and native gates |
| L11 | IME guards integrated; native layout defects reproduced; L11-04 correction active | Compact editor allocation and exact-build native IME/scaling |
| L12 | Six routes compile; 26 focused tests and core ownership test pass; native create/phase/restart observed | Broader voice workflows and layout acceptance |
| L13 | Repository protocol and local Git fixture integrated | Identity/reconciliation/authority contracts |
| L14 | Operations audit returned | Clean consumer validation and supported-platform operational gates |
| L15 | Baseline/core/voice reviews integrated; specialist SDL review rejected 3 data-preservation defects | Editor store review and eventual rival certification |

Recent integration validation: eight TMX service tests passed, including 100,001-unit export/reimport; the SQL rollback regression was strengthened to fail at row 501 and rerun successfully. Fifteen TMX parser tests and eleven QA tests passed. Clean frontend installation and production build passed; Vite reported mixed-import and large-chunk warnings. Full workspace check subsequently passed at 68520f0 after frontend dist was built; two existing headless dead-code warnings remain.

Build lease: root compact native build is terminal; warmed `B:\housecat\target-replay` is released. Any next Cargo owner must explicitly acquire and clean the affected package before changing worktrees. Request and release the lease explicitly. Never overlap npm installations in a worker's node_modules. Runtime fixture databases/profiles remain separate from build outputs and personal data.

Authoritative assignment details live in `packets/`. Preparation reports and expected fixture results do not establish product acceptance. Outstanding native, external-product, concurrency, operational and comparative gates remain visible in the lane delivery reports.

## Integration evidence at 6dfbff4

- `npm test`: exit 0, 52 files / 468 tests passed. Deliberately failing baseline undo acceptance is separate from this default suite; this result does not establish exact undo correctness.
- `npm run test:release`: exit 0, 15 tests passed.
- Variant/review/UI/segmentation/operations fixture validators passed; independent DOCX inspection confirmed nine package members and ten declared text spans. These validate the synthetic oracles, not implemented format delivery.
- L08 variant proposal corrected to separate source epoch, individual target revision and aggregate file snapshot revision; source epoch does not change on a sibling target edit.
- L12 production remains unmerged after independent review. The correction must also enforce default-phase character ownership in the core service, with failure preserving an existing link.
- L01 assigned a separate proposed lane-routing CSV so the accepted lossless source inventory remains intact pending coordinator approval.

## Latest accepted implementation

Core batch/undo b07935c integrated9059adc after independent review, with implementer14 core and5 headless tests passing. Desktop integration is a new L02-03 assignment; existing UI still needs that delivery. Root voice correction85e6db4 passed independent26 tests and both original reviewer reproducers, then integrated4c7b6d9. Six desktop commands registered7993e80; native compile/runtime pending.

Projection8d5bbd5 passed two core regressions, one headless projection regression and full workspace check. The first core-filter run selected zero and was rejected; cleaning only housecat-core build artifacts then rerunning selected the actual two tests. Shared Cargo targets can reuse a previous worktree's test artifact even under a serialized lease. Until isolated targets are provisioned, clean the affected package when changing worktrees and verify expected named regressions, never just exit code.

PO1b4f4e0 is not integrated: independent review demonstrated whitespace-boundary retargeting, leading-newline loss, continuation duplication and no-op/header preservation gaps. Corrections remain with L08; no passing fixture count waives these cases. All scoped SDL and PO work still requires product writer output and independent XML/PO oracles.

## Integrated validation at62f7428

Root reran the integrated frontend:57 files /516 tests passed, production build passed with existing mixed-import/large-chunk warnings. Cleaned the affected core package artifact before validating this worktree:14 batch/undo tests and1 project-link phase ownership regression passed with named tests observed. `cargo check --locked --workspace` passed including the six registered desktop commands; two pre-existing headless dead-code warnings remain. Native custom-protocol build started against this code for isolated desktop acceptance; runtime acceptance not yet claimed.

## Native and adapter progress through 9b8f668

The earlier PO/native pending paragraphs above are historical. PO correction series through cfb2381 is integrated; root observed all 14 named parser tests passing, including independent materialized-file oracles. Desktop batch adapter4fa4611 and registrationsfd96909 passed three Rust tests (wire shape, spoofed actor rejection, trusted attribution/replay) and three frontend wrapper tests; typecheck passed. L02 store integration remains active, so UI batch delivery is not yet claimed.

Native diagnostic binary built from cfb2381 (SHA256 A66F4A8A391A407D63FB522DD0A7D5AF9B8A5813835174DE65B937D823DE3FD1) opened the isolated fixture through actual Tauri commands. Root created and linked a narrative character, created its phase, observed SQLite rows read-only, closed/restarted, and reselected the persisted character/phase. Ctrl+K -> type glossary -> ArrowDown -> Enter activated Terminology. These are instrumented native observations, not Windows IME or installer acceptance.

Native styling was broken: shared theme style had no authorized nonce and no CSSStyleSheet; computed shared tokens were empty. index.html lacked the ID used by the existing nonce lookup. a48a763 restores it. 9b8f668 mounts the existing root ThemeProvider (retaining HouseCat toast ownership) and configures the installed Tailwind4 pipeline correctly; the rebuilt CSS now includes basis-40/basis-44 and spacing tokens. Exact updated native observation is pending the themed rebuild. L11-04 separately addresses editor height/density; no full UI approval.

SDL ab2df77 remains unintegrated: independently observed 18 tests and file oracles passed, but adversarial review proved mutable native-code text, malformed XML publication, and silently ignored unsupported metadata. L06 owns corrections. This is a verified rejection, not a global blocker.

## Current review and native correction state

Root theme and Tailwind fixes are verified in the native diagnostic app in Light and Dark, including authorized style sheets and computed tokens. Initial compact editor9dd3e83 and Sidebar7ad3d36 pass native1400x900 and1280x800 footer/fixture-row checks;1024x720 still needs toolbar correction. L11 is active on that acceptance failure. Full default frontend suite and production/native builds passed at7ad3d36; no Sidebar-specific test exists (attempted filter selected zero and was not counted; typecheck passed). See native-progress for executable hashes, screenshots and exact scope.

Store8904871 remains unmerged: L15 independently observed111 existing tests pass but5 adversarial tests fail (native authority bypass, queued undo after detach, uncertain handoff, duplicate queued retry session bypass, stale error publication). Evidence/reproducers70797fd integratedf4fd442; L02 correcting. Adapter/API and central registrations remain integrated and validated independently.

SDL correctionc319737 fixes original blockers, but independent review still rejects malformed XML and a synthetic root-wrapper collision. L06 now evaluating a maintained strict XML parser before dependency approval rather than extending ad-hoc quick-xml lexical checks. No SDL production merged. L05 ICU decision record integrated9c74c65; on-device morphological tokenizer evaluation active. Full competitive objective remains open.
