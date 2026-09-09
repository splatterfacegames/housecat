# Dependency-ordered execution plan

> **For agentic workers:** Use the full lane spec plus a frozen implementation packet. Each unchecked task requires independent review and recorded tests before completion.

**Goal:** Convert all rival requirements into complete, usable native and on-premises jobs without losing work or weakening interoperability.

**Architecture:** Shared Rust domain services enforce revisions, policy and identity; desktop/CLI/MCP adapt versioned requests; the native UI consumes the same authority. Preserved format engines write immutable-source-derived outputs. Complete project and workspace archives retain exact state and owned assets.

**Spec:** [ATTACK_PLAN](../../ATTACK_PLAN.md), [lane plans](README.md), [current state](CURRENT_STATE.md).

## Wave A: recover and close integrity foundations

- [x] **A1 — Recover V1 batch safety.** _(integrated 7053008)_ Finish L02-05C in attack-v1-presence-safety from46d8052. Files: core services/batch_edit.rs and minimal operation_repo helpers/tests. Produce explicit Terminal/Pending/Absent inspection, unstaged V1 present-empty rejection, all-revisions-before-projection conflict handling. Tests must include direct/grid/Undo, exact retry after changed live state, staged V1 versus V2 presence-only revision advance, forged same-revision corruption and late-participant mismatch. No V2 command exposure.
- [x] **A2 — Fix current restore rollback.** _(integrated f5c0f05)_ Files: core db/project_backup.rs and focused rollback tests. Reproduce unchanged parent deletion cascading into externally changed child. Preserve changed/new dependent rows and their owned assets/journal; no partially destructive cleanup. Test paused-after-commit writes and retained recovery state. Coordinate this existing-product fix with the future admission gate without inventing an archive version.
- [x] **A3 — Freeze complete archive contract.** _(integrated bc8028f)_ Read inventory and successor proposals. Resolve exact draft-generation contexts, historical asset ownership, private/shared history policy and registered derived FTS effects. Independent review must accept all examples before L00 allocates storage schema/version or manifest codecs. A proposal's presence in integration is not approval.
- [x] **A4 — Finish DOCX hash contract and engine.** _(integrated bd0fa29; C4/C7 deferred with record)_ Freeze exact ranges/domains, namespace grammar and identity; correct project_docx_target_v1 to receive explicit authoring context. Finish L06-04B with independent transcript and expanded-name/style/relationship oracles. Reject the retained wrong-namespace mutation. Preserve source SDT/property ordering, untouched bytes and canonical graph semantics; do not substitute fixed text replacement.

A1/A2/A3/A4 can proceed in separate worktrees. A1 owns batch services, A2 current backup implementation, A3 docs/storage contracts, A4 parser engine. L00 controls shared schema/API/registration edits.

## Wave B: complete target-state cutover behind one release gate

- [x] **B0 — Converging schema (L00-01).** _(integrated 1adbf50; SCHEMA_SQL is the sole DDL authority, no arm 11)_

- [x] **B1 — V2 single edit service.** _(integrated 4fa3cb9)_ Consume strict accepted EditSegmentRequestV2/TargetState/repository primitives. In services/edit.rs, introduce version-fixed schema2 canonical request and entry point; replay by ID before live-state checks. Set(empty) and Unset are distinct revisioned/journaled changes; exact no-op has a durable receipt. Keep V1 bytes and endpoints unchanged. Require transaction-bound project/file scope before desktop exposure.
- [x] **B2 — V2 batches, recovery and admission together.** _(integrated e134fee)_ Extend direct/grid/Undo codecs, service dispatch, recovery discovery and supported stored (kind,schema) pairs atomically. Grid donor must be present/nonempty; recipients absent; present-empty protected. V2 Undo may lift V1 or reverse V2; V1 Undo of V2 is an unstaged rejection. Unknown future schemas remain unsupported. Test identity tampering, interrupted writes, committed responses lost, acknowledgement failure and restart.
- [~] **B3 — Preserved assets and complete archives.** _(B3a storage 4129d43; B3b format-3 archive 17d57d8; B3c drafts/legacy-lift/workspace snapshot dispatched)_ Implement the frozen catalog, exact codecs, source/target coverage and owner/draft/provenance relations. Project archives include all attributable required rows/assets; ambiguous or disallowed required history fails explicitly. Implement the genuinely lossless workspace fallback and repair, not merely an error suggesting an unavailable feature. Acquire cross-process admission through commit, asset promotion, durability and activation; crash recovery rechecks ownership and full FK/trigger effects.
- [x] **B4 — Versioned adapters and frontend.** _(B4a 066b073, B4b 9cf91d1; residual legacy writers recorded for B6)_ Add version-fixed endpoints without rebinding old commands. Persist uncertain request command/schema/ID/exact bytes. New Segment guard requires strict target_present; all reads/writes, undo and dirty drafts preserve the pair. Desktop native ownership applies to new routes; CLI/MCP enforce the same policies. Exercise restart of old uncertain V1 requests and new V2 requests together.
- [x] **B5 — Parser and export cutover.** _(B5a d7ecece; B5b c9ee174; DOCX import adapters and the text-only present-empty engine defect recorded for B6)_ Connect accepted pure engines to real import/edit/export paths with explicit format dispatch. Preserve legacy plain work, offer verified conversion with unambiguous identity and review on ambiguity. Audit every direct target writer. No format-sniffed graphs, silent lossy fallback, optional presence defaults or hidden plural branches.
- [ ] **B6 — Joint gate.** On one integrated commit, migrate old databases, reopen current ones, round-trip legacy/successor archives, exercise every adapter, import/edit/export to independent consumers, inject failure and retry. Only then permit reachable present-empty producers and release schema10-dependent behavior.

L00 freezes separate B1–B5 packets with exact files/signatures before dispatch. The descriptions above establish required semantics and order; they do not authorize workers to improvise public DTOs or migration numbers.

## Wave C: complete translator production jobs

Run independent lanes after their required Wave-B contracts exist:

- [ ] **C1 — Resources:** L04 transactional confirm-to-TM/retrieval/context, L05 full TBX/concept lifecycle and recognition, L03 shared QA and offline language checks. Verify policy through desktop/CLI/MCP and measure false positives as well as recall.
- [ ] **C2 — Delivery:** L06 XLIFF/SDLXLIFF and real client return packages; L07 DOCX/XLSX/OpenDocument/HTML/XML/publishing/PDF user jobs; L08 JSON/YAML/PO/ICU/plurals/game/subtitle targets. Every source ledger format remains separately accountable; generic XLIFF is not native package acceptance.
- [ ] **C3 — Source lifecycle:** L02 stable-ID reconcile with deleted-work retention; L09 SRX, split/join/resegmentation, alignment and reference reuse. Reorder/change/add/remove fixtures must preserve targets, notes, locks, speaker/phase, code identities and review history.
- [ ] **C4 — Review:** L10 assignments, external bilingual review return, LQA scoring/adjudication and production/accounting exports. Concurrent local edits must conflict explicitly. All policy gates apply through automation, not only UI.
- [ ] **C5 — Context/AI:** L12 native character/phase workflows, visual anchors and versioned controlled AI. Preserve human edits across late responses, resource boundaries and local asset ownership; test offline/cancellation/provider failures.
- [ ] **C6 — Native usability:** L11 integrate every lane's usable UI and run adversarial density, long labels, theme, 100/150/200% scaling, screen reader, actual Japanese IME, RTL and detached-window tests. Retain command palette, keyboard activation and exact Undo. Reproduce and repair defects instead of treating existing tests as proof of adequate UX.

For every delivery task, acceptance is the full sequence: create → import → translate → confirm/reuse → QA → review → native/package export → original application reopen. Backend-only completion is insufficient.

## Wave D: teams, automation, scale and operations

- [ ] **D1 — Repository lifecycle:** L13 local bare-origin pull/update/reconcile/edit/commit/push with concurrent upstream changes and retry. Retain every editable plural and resource identity.
- [ ] **D2 — On-premises team service:** authentication, server-side resource/assignment/review authority, concurrent edits and reconnect. A shared SQLite file is not the server. Solo desktop remains independent of service/network availability.
- [ ] **D3 — Scale:** benchmark1k/100k/1m TM units and registered segment workloads; tune latency/memory/indexing/cancellation while retaining correctness and resource policy. Measure cold/warm and distribution tails.
- [ ] **D4 — Install/upgrade/recovery:** L14 supported OS packaging/signing, clean-machine install, migrations, disk-full/corruption, backup restore, user-data-preserving uninstall and offline onboarding. Validate native plugin permissions and resource provisioning.
- [ ] **D5 — Shared library:** extract only cross-app primitives, file reviewed PRs, merge upstream, update npm/Cargo pins and lockfiles, then test HouseCat and an independent consumer. Existing externally owned PR merges remain with their assigned agent.

## Wave E: rival match and measurable superiority

- [ ] Complete every rival Markdown checklist against its exact source requirements and expanded registered subcases.
- [ ] Run the registered comparative protocols with lawful rival access, named editions and equal preparation. Freeze thresholds before seeing outcomes.
- [ ] Repair failed user jobs; optimize only after integrity and fidelity guardrails pass.
- [ ] Repeat independent acceptance on the final integrated release commit; attach observed data, statistical analysis and limitations per metric/rival.
- [ ] Audit all424 source records,55 scenarios, expanded gates, unresolved records and relevant metric families. Any missing/weak evidence means incomplete; do not substitute feature counts or narrative wins.

## Per-task handoff contract

Every worker receives: pinned baseline/worktree; exact requirement IDs and source clauses; allowed/forbidden files; frozen request/response/storage contract; runnable fixtures and expected negative results; exact focused commands; merge dependencies; semantic-commit expectations. Return actual terminal exit codes, source hash and independent review. Plan amendments preserve the complete source denominator.

Root verification uses PowerShell native paths. Cargo lease environment: `CARGO_TARGET_DIR=B:\housecat\target-replay`, `LINDERA_BUILD_DICTIONARY_CACHE_DIR=B:\housecat\artifacts\attack\l14-terminology\dictionary-cache`; use `--locked --offline`. No shared-target cleans. Frontend checks use the pinned dependency tree and explicit ownership; no concurrent writers to caches/output. Observe live handles to terminal before restarting.
