# HouseCat competitive assessment

Assessment date: 2026-09-06. Source snapshot: `890bdbee73ef7ddee5060cc2e3d8de1b802e75c5` and the current working tree. Eleven independent agents researched one rival each against official product documentation and inspected HouseCat source. This index synthesizes their findings; individual reports contain capability matrices, primary-source links, source locations, edition distinctions and five proposed acceptance scenarios each.

**HouseCat does not yet have evidence to claim it beats these rivals.** It has substantive local CAT functionality, explicit character/phase-aware reuse, Git history, and a shared-core CLI/MCP. The immediate competitive weaknesses are trustworthy delivery, protection of existing work, complete linguistic-resource exchange, and finishing ordinary translation/review workflows. Feature names and passing unit tests do not establish a usable replacement.

## Product boundary

HouseCat itself must run on-device or on-premises, with no required hosted product backend. Optional cloud translation/LLM providers are allowed. Provider integration is therefore not a defect, and removing it is not an objective of this assessment. Local project storage and the chosen inference destination are separate concerns.

Desktop Trados, memoQ, CafeTran, OmegaT, Wordfast, Transit and Swordfish already compete in local workflows. Self-hosted Weblate competes directly for on-premises software localization. Cloud competitors remain useful workflow benchmarks; matching their productivity does not require adopting their hosting model. A local SQLite path is also not proof of a supported concurrent multiuser server.

## Rival-by-rival findings

These verdicts are assessments from the linked evidence, not hands-on comparative benchmark results.

| Rival and detailed report | Benchmark to meet | Main HouseCat gap or uncertainty |
|---|---|---|
| [memoQ translator pro / TMS](memoq.md) | Professional editor, terminology, game spreadsheets, reviewer and package handoff | Native document/package delivery, terminology QA, review return loop; 101/102 match numbers do not have identical semantics. |
| [Trados Studio](trados.md) | Client-compatible bilingual/package return and final native deliverables | DOCX export, faithful SDLXLIFF metadata/inline codes, SDLPPX/SDLRPX and reviewer exchanges. |
| [CafeTran Espresso](cafetran.md) | Fast translator interaction, fragment suggestions, research and configurable workspace | Shortcut collision, limited fragment retrieval, stored synonyms not used in active matching, package handback. |
| [OmegaT](omegat.md) | Independent offline translation, portable resources and multilingual editing | Complete document/TM/glossary delivery, integrated segmentation, predictable offline spelling and RTL verification. |
| [Wordfast Pro](wordfast.md) | Transcheck, practical editing and review/delivery | Terminology enforcement, native outputs, package exchange and external reviewer workflow. |
| [STAR Transit NXT](transit.md) | Document context/reference reuse and production handoffs | Native document delivery, package exchange and full reference-corpus workflow; edition/older-document caveats apply. |
| [Swordfish](swordfish.md) | XLIFF/XML/TBX/SRX interoperability | Inline XML preservation, version-preserving XLIFF export, TBX writing, generic XML and SRX. |
| [Self-hosted Weblate](weblate.md) | Repository localization, plurals and governed on-premises teamwork | Editable plurals, JSON schema preservation, upstream synchronization, conflict resolution and reviewer authority. |
| [Phrase TMS](phrase.md) | Productive CAT/review workflow and automation | QA/confirmation integration, reliable propagation undo and professional workflow completeness. |
| [Smartcat](smartcat.md) | Integrated translate-confirm-reuse, AI and review workflow | Confirm-to-TM integration and effective QA/review gates; marketplace features are adjacent scope. |
| [Crowdin](crowdin.md) | Developer/game localization context, string lifecycle and collaboration | Destructive reimport, plural/ICU editing, screenshot context, repository automation and review enforcement. |

## Consolidated priorities and acceptance gates

Priority is based on risk to translator work and ability to complete paid delivery, not the number of rivals mentioning a feature. The gates below are proposed work, not claimed passing tests.

| Priority | Finding and inspected evidence | Required acceptance evidence |
|---|---|---|
| P0: preserve translations on source updates | Single reimport deletes existing segments after parsing; batch reimport deletes segments/file entries before checking that input exists or parses (`src-tauri/src/commands/file.rs:242`, `:358`). | Translate and annotate A/B without exporting; reorder source, change B and add C. Single and batch reimport retain A's translation, identity, state and notes; B retains prior work for review. Missing/malformed input leaves the entire existing project intact. Test transactional rollback on write failure. |
| P0: protect existing work | Propagation undo clears targets/statuses instead of restoring their prior values (`src/stores/editorStore.ts:736`). Partial operation failure also needs scrutiny. | Propagate over distinct nonempty drafts with overwrite enabled, undo, restart: restore each original text and state exactly. Inject one failed write and verify UI/database agreement and safe retry. |
| P0: reliable multilingual QA | Missing/forbidden terminology dispatch returns `None` (`crates/housecat-core/src/core/qa_engine.rs:188`); inconsistency preview slices at byte 30 (`:124`), predicting a UTF-8 panic for certain targets. | Run glossary-aware segment/batch QA through desktop and headless paths with expected true/false positives. Use `a` plus twenty `あ` characters in one inconsistent target; no panic. Respect configured rules and intentional voice variation. |
| P0: complete and governed TM export | Export requests at most 100,000 units, writes empty properties, and has no export-policy check in the shared function (`crates/housecat-core/src/services/tmx_io.rs:164`). | Round-trip 100,001 unique units with supported context/voice metadata; exact counts and matching behavior survive. A non-exportable TM must be rejected before writing an artifact through every entry point. |
| P0: preserve format semantics | XLIFF/SDLXLIFF serialize inline strings as text; projection drops state/notes/languages. PO plural targets and JSON schema preservation have source-derived risks. See Trados, Swordfish and Weblate reports. | No-op and one-target-edit fixtures retain real inline elements, IDs, skeletons, version, supported metadata, plural forms and non-string values. Validate externally, not only by reparsing with HouseCat's own parser. |
| P0: restore verification baseline | `npm run typecheck` currently fails on checked-in tests referencing missing dependencies/modules and an absent store operation. | A reproducible clean install, typecheck, build and relevant test commands pass without excluding broken tests to create an artificial green result. |
| P1: finish native and client delivery | DOCX import is registered, but canonical writing rejects DOCX/XLSX (`crates/housecat-core/src/parser/mod.rs:88`). Package handling is absent from inspected surfaces. | Translate rich DOCX and game XLSX fixtures; native applications open results without repair and retain unrelated content. Return real client-generated packages to their originating CAT tool successfully. |
| P1: connect the translation lifecycle | Confirm updates status without automatic TM storage; the limitation is explicit in `crates/housecat-core/src/services/tm_write.rs:3`. Internal history is not a reviewer accept/reject workflow. | With the project write-TM policy enabled, confirm, revisit/reopen and retrieve the correct context/voice-scoped unit without duplicates. Complete an attributed review-return cycle with conflicts and QA policy enforced. |
| P1: predictable editor ergonomics | Ctrl/Cmd+Shift+P is bound to both propagation and history-back; the first handler returns before the second (`src/hooks/useKeyboardShortcuts.ts:283`, `:377`). | Independent reachable actions, consistent help, keyboard-only completion, Japanese IME composition, RTL caret behavior and screen-reader interaction tested in the native app. |
| P2: deeper professional resources | Segmentation integration/SRX, fragment retrieval, synonym recognition and complete TBX interchange lag the documented benchmarks. | Shared fixture corpus proves expected boundaries, subsegment recall, terminology recognition and resource roundtrip; measure latency at career-TM scale. |
| P2: optional on-premises team layer | Local Git/history does not supply authenticated assignments, upstream synchronization, reviewer permissions or conflict-safe simultaneous edits. | Exercise a local bare Git origin and, where claimed, on-premises service with two users: no lost updates, explicit conflicts, correct permissions, restorable backups. No cloud product dependency. |

P0 does not imply every predicted bug was reproduced: the evidence column distinguishes source findings from runtime results. Fixing these items would improve HouseCat substantially but would not, by itself, prove overall superiority.

## Verification performed by the coordinating agent

- `cargo test -p housecat-core --lib`: **passed, 330 tests, 0 failures**, on 2026-09-06. Compiler reported nine warnings. This covers core library unit tests only, not the full workspace, desktop behavior or cross-tool deliverables.
- `npm run typecheck`: **failed, exit 1**. Diagnostics identify missing `vitest`, missing `@testing-library/react`, unresolved `./segmentStatus` and `./gitStore`, and absent `ProjectState.refreshStats`. These checked-in test references need reconciliation with dependencies and implementation. No production code was changed during this comparison.
- Independently inspected the canonical writer, single/batch reimport, QA dispatch and UTF-8 slice, TMX export, confirm handler, explicit TM-write limitation, propagation undo and duplicate shortcut handlers. These inspections corroborate high-priority agent findings but are not full runtime reproductions.

Individual reports say they did not run tests because the specialist agents did not; the baseline above was run centrally. There were no licensed rival application trials, native-app interaction tests, egress captures, cross-platform installer trials, comparative timing measurements, or linguist quality studies in this assessment.

## What would justify a competitive win

Use identical representative jobs on HouseCat and the relevant rival edition: rich client documents, game dialogue with character phases, software resources with plurals/ICU, a large multilingual TM, and a translator-to-reviewer return. Record final-file correctness, unrecovered work loss, critical QA misses/false positives, completion time, keystrokes, lookup latency, peak memory and recovery after restart/crash. Keep data, languages and operator preparation comparable.

HouseCat's voice-aware reuse, explicit narrative boundaries and local CLI/MCP are credible differentiators to test. They are not established as unique across every rival or as producing higher linguistic quality. Run blinded linguist review of wrong-voice reuse as well as ordinary accuracy. Preserve local operation throughout, with optional MT destinations declared consistently for both products. A defensible claim requires scoped results against named editions and fixtures rather than one global score inferred from feature lists.
