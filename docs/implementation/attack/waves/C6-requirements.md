# Wave C6 requirement digest — Native usability

Quoted from the requirements ledger. The CSV remains the authority and a
routing proposal is not coordinator acceptance.

## L11 — Adversarial native UI, accessibility and productivity (70 requirements)

### cafetran-cap-1 — cafetran
- **User job:** Keyboard translation loop
- **Source wording:** Keyboard translation loop | Keyboard access to concordance and numbered tag insertion; tags can be inserted using F3 or number then Esc. [Concordance](https://cafetran.freshdesk.com/support/solutions/articles/6000112368-concordance-search), [tags](https://cafetran.freshdesk.com/support/solutions/articles/6000108435-transfer-formatting-tags). | **Partial.** Confirm/navigation/TM insertion/tag shortcuts exist in `src/hooks/useKeyboardShortcuts.ts:89`, `:149`, `:199` and `src/components/editor/TargetEditor.tsx:167`. A concrete collision: Ctrl/Cmd+Shift+P opens propagation and returns at `useKeyboardShortcuts.ts:283`, making the later same-key history-back branch at `:377` unreachable in that path. Existing confirmation behavior test: `src/stores/editorStore.test.ts:15`; not run.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### cafetran-cap-10 — cafetran
- **User job:** MT and AI assistance
- **Source wording:** MT and AI assistance | Current CT Linguist documents six API providers, configurable prompts, glossary/context input, review/rephrase and 12.5 Autopilot. [AI services](https://cafetran.freshdesk.com/support/solutions/articles/6000266264-connection-to-ai-services). | **Implemented foundation; full workflow parity unverified.** Desktop commands dispatch DeepL/OpenAI/Ollama/OpenAI-compatible requests (`src-tauri/src/commands/mt.rs:14`, `:42`, `:65`, `:138`); LM Studio defaults to localhost (`crates/housecat-core/src/mt/openai_compat.rs:14`). Chat quick actions include analysis and explanation (`LLMChatPanel.tsx:156`). Local endpoints and optional cloud providers fit the requirement. Provider count alone does not establish better translation quality or equivalent supervised automation.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### cafetran-cap-2 — cafetran
- **User job:** Autocomplete
- **Source wording:** Autocomplete | Smart autocomplete is advertised; exact TM fragments are offered while typing and through F2 assembly. [Features](https://www.cafetran.com/), [exact fragments](https://cafetran.freshdesk.com/support/solutions/articles/6000088095-exact-fragments). | **Implemented, narrower candidate scope.** `src/components/editor/AutoComplete.tsx:150` loads matching glossary entries, `:177` builds suggestions from glossary and current whole-TM targets, `:227` handles arrows/Enter/Tab/Esc; integration is in `TargetEditor.tsx:255` and `:465`. The “history” source at `AutoComplete.tsx:166` is derived from current matches, not independent historical phrase recall. Popup/global key arbitration and IME behavior remain unverified.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### cafetran-cap-8 — cafetran
- **User job:** Workspace customization
- **Source wording:** Workspace customization | Predefined reversible layouts and external-editor arrangements are documented; newer browser workflow describes a half-screen layout. [Layouts](https://cafetran.freshdesk.com/support/solutions/articles/6000115372-changing-window-layout), [browser workflow](https://cafetran.freshdesk.com/support/solutions/articles/6000262761-internet-resources-in-system-web-browser). | **Partial.** Persisted panel sizing/collapse operations exist (`src/stores/uiStore.ts:227`), and settings expose theme, fonts, whitespace and editor behavior (`src/types/settings.ts:3`). No configurable keymap appears in the inspected settings model/modal; shortcut handlers use literal combinations. Named workspace presets/detached-pane parity remains unverified.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### cafetran-cap-9 — cafetran
- **User job:** Research and clipboard workflow
- **Source wording:** Research and clipboard workflow | Multiple selected web resources can be queried together; the system-browser clipboard workflow can import a copied translation, store it in TM and advance. [Research](https://cafetran.freshdesk.com/support/solutions/articles/6000110245-searching-internet-resources), [clipboard/browser](https://cafetran.freshdesk.com/support/solutions/articles/6000262761-internet-resources-in-system-web-browser). | **Unverified parity.** HouseCat has source and TM insertion at cursor (`TargetEditor.tsx:124`, `:146`) and a chat assistant (`src/components/chat/LLMChatPanel.tsx:125`). These are useful adjacent workflows, but do not establish a configurable multi-resource search or external clipboard accept/advance loop. Inspecting editor, shortcut and settings surfaces did not establish that integration.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### cafetran-scenario-1-3 — cafetran
- **User job:** Acceptance scenario 1
- **Source wording:** Repeat with target focus and autocomplete open: arrows navigate suggestions
- **Match criterion:** Repeat with target focus and autocomplete open: arrows navigate suggestions

### cafetran-scenario-1-6 — cafetran
- **User job:** Acceptance scenario 1
- **Source wording:** Add a remapping UI that rejects collisions, persists a mapping after restart, and keeps the help sheet consistent.
- **Match criterion:** Add a remapping UI that rejects collisions, persists a mapping after restart, and keeps the help sheet consistent.

### cafetran-scenario-1-7 — cafetran
- **User job:** Acceptance scenario 1
- **Source wording:** Repeat with Japanese IME composition so Enter commits composition without confirming translation.
- **Match criterion:** Repeat with Japanese IME composition so Enter commits composition without confirming translation.

### cafetran-scenario-5-1 — cafetran
- **User job:** Acceptance scenario 5
- **Source wording:** **Make the translator's workspace and research tools reusable.** Save a layout for a small screen and another for two monitors; restart and restore panel placement, widths, fonts and key mappings.
- **Match criterion:** **Make the translator's workspace and research tools reusable.** Save a layout for a small screen and another for two monitors; restart and restore panel placement, widths, fonts and key mappings.

### cafetran-scenario-5-5 — cafetran
- **User job:** Acceptance scenario 5
- **Source wording:** These are proposed acceptance criteria; current runtime absence is not established for every subfeature.
- **Match criterion:** These are proposed acceptance criteria; current runtime absence is not established for every subfeature.

### crowdin-cap-1 — crowdin
- **User job:** Software/game file exchange
- **Source wording:** Software/game file exchange | Supports mobile, software and subtitle formats; normally exports the source format. Custom parsers can be supplied through apps or a separately scoped service. [Supported formats](https://support.crowdin.com/supported-formats/) | **Partial.** The actual dispatch supports JSON, YAML, Android XML, PO, RESX, properties, CSV, generic scripts, subtitles and XLIFF: `crates/housecat-core/src/parser/mod.rs:55`; write dispatch starts at `:88`. Generic XML is rejected except Android; a file-format enum or an import dialog is not proof of support. Escaping round-trip fixtures exist at `crates/housecat-core/src/parser/roundtrip_tests.rs:47`. Native game-engine-specific pipelines remain unverified.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### crowdin-cap-10 — crowdin
- **User job:** Per-string UI length constraints
- **Source wording:** Per-string UI length constraints | Crowdin exposes a maximum length on each string and surfaces length failures through QA. [QA settings](https://support.crowdin.com/project-settings/qa-checks/) | **Partial.** `SegmentMetadata` carries `max_length` and `size_unit` (`crates/housecat-core/src/models/segment.rs:319`), and `check_max_length` exists (`core/qa_engine.rs:661`). End-to-end authoring/import preservation of these limits across all software formats and actual pixel-layout fitting remain **unverified**. The shown check counts Unicode scalar values and does not consult `size_unit`; font-aware pixel validation is missing from that path.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### crowdin-cap-11 — crowdin
- **User job:** Local operation and optional MT
- **Source wording:** Local operation and optional MT | Crowdin's documented editor is online; offline translation downloads files for use on a translator's machine. These are distinct from operating the full management platform locally. [Introduction](https://support.crowdin.com/introduction/) | **Implemented** local database foundation: `crates/housecat-core/src/init.rs:34` resolves a local SQLite path and startup backups. Local Ollama defaults to localhost (`mt/ollama.rs:20`); OpenAI-compatible servers support local deployments (`mt/openai_compat.rs:14`). **Unverified:** a supported multiuser on-prem server deployment, installer administration, and a complete no-egress runtime audit. Optional cloud MT does not imply permission to move project/TM storage to a hosted service.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### crowdin-cap-3 — crowdin
- **User job:** Screenshots and visual context
- **Source wording:** Screenshots and visual context | Screenshots are tagged to strings and shown in editor context. Tagging can be manual or automatic; screenshot replacement can preserve relevant tags. [Screenshots](https://support.crowdin.com/screenshots/) | **Missing** for screenshot attachment/tagging/preview. The model has text notes and general metadata (`crates/housecat-core/src/models/segment.rs:35`, `:311`), but no identified screenshot entity, image-region association, or editor surface. Generic properties are storage potential, not an implemented visual-context workflow.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### crowdin-cap-5 — crowdin
- **User job:** Repository automation and branches
- **Source wording:** Repository automation and branches | GitHub integration synchronizes sources/translations, creates service branches and translation PRs, and offers configurable synchronization. The official GitHub Action is an alternative integration route. [GitHub integration](https://support.crowdin.com/github-integration/) | **Partial.** Local checkpoints, history, branches and segment diffs are exposed in `crates/housecat-headless/src/cli/git.rs:14`. File import/export is scriptable (`crates/housecat-headless/src/cli/file.rs:124`). No end-to-end remote sync, target path mapping, PR delivery, retry or continuous-localization orchestrator was found in the inspected Git implementation. Local Git capability is not repository automation parity.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### crowdin-cap-7 — crowdin
- **User job:** Game narrative and speaker context
- **Source wording:** Game narrative and speaker context | Crowdin provides string context, screenshots and terminology resources. These documents do not establish a built-in equivalent to HouseCat's explicit ordered character phases. [Editor](https://support.crowdin.com/online-editor/), [Screenshots](https://support.crowdin.com/screenshots/) | **Implemented** for explicit speaker/phase scope and scoped examples: `crates/housecat-core/src/services/voice.rs:475`, `:938`, `:980`; the no-heuristic-phase test begins at `:1296`. A VTT speaker-import integration test is at `crates/housecat-headless/src/cli/file.rs:416`. This is a potentially valuable game workflow specialization; comparative translation quality is **unverified**, and Crowdin apps/custom context may cover some needs.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### crowdin-scenario-1-7 — crowdin
- **User job:** Acceptance scenario 1
- **Source wording:** Acceptance also requires explicit deletion/rename handling and recovery, with no dependency on a cloud service.
- **Match criterion:** Acceptance also requires explicit deletion/rename handling and recovery, with no dependency on a cloud service.

### crowdin-scenario-2-2 — crowdin
- **User job:** Acceptance scenario 2
- **Source wording:** Edit every form through the UI, save, reopen and export.
- **Match criterion:** Edit every form through the UI, save, reopen and export.

### crowdin-scenario-3-1 — crowdin
- **User job:** Acceptance scenario 3
- **Source wording:** **P1: Local screenshot context.** Import two identical “Open” strings with different keys and attach a local UI screenshot with distinct rectangles.
- **Match criterion:** **P1: Local screenshot context.** Import two identical “Open” strings with different keys and attach a local UI screenshot with distinct rectangles.

### crowdin-scenario-3-4 — crowdin
- **User job:** Acceptance scenario 3
- **Source wording:** Add per-string length/context metadata so a translator can distinguish a menu command from an adjective without external file browsing.
- **Match criterion:** Add per-string length/context metadata so a translator can distinguish a menu command from an adjective without external file browsing.

### crowdin-scenario-4-5 — crowdin
- **User job:** Acceptance scenario 4
- **Source wording:** Existing CLI commands are useful building blocks; a hosted connector is optional.
- **Match criterion:** Existing CLI commands are useful building blocks; a hosted connector is optional.

### crowdin-scenario-5-15 — crowdin
- **User job:** Acceptance scenario 5
- **Source wording:** SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product.
- **Match criterion:** SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product.

### crowdin-scenario-5-5 — crowdin
- **User job:** Acceptance scenario 5
- **Source wording:** For a solo workflow, the same quality gate should work without requiring a server.
- **Match criterion:** For a solo workflow, the same quality gate should work without requiring a server.

### memoq-cap-1 — memoq
- **User job:** Professional editing
- **Source wording:** Professional editing | Desktop editor offers automatic saving, locking, insertion shortcuts and tracked revisions. [Grid](https://docs.memoq.com/current/en/Workspace/the-grid.html) | `src/components/editor/TargetEditor.tsx:84` inserts missing tags; `:172` confirms; `:232` toggles locks; `:430` uses a textarea with browser spellcheck. No interaction, IME, accessibility or recovery trial performed. | **Partial**: concrete editing tools; professional ergonomics and durability unverified.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### memoq-cap-10 — memoq
- **User job:** Continuous updates and teams
- **Source wording:** Continuous updates and teams | TMS Content Connector automates watch-folder import/export and changed strings; it is a server module, not a standalone translator pro entitlement. [Game localization](https://www.memoq.com/solutions/game-localization/) | `crates/housecat-core/src/watcher/mod.rs:49` watches project files; `git/repo.rs:408` stages changes; `src-tauri/src/commands/file.rs:200` reimports. No equivalent assignment/permission/conflict workflow was established. | **Partial** for local updates; TMS team parity **unverified**. Git operations alone do not prove multiuser CAT coordination.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### memoq-cap-9 — memoq
- **User job:** Narrative/game context
- **Source wording:** Narrative/game context | memoQ documents game workflows, content updates and MT integrations, but inspected sources do not establish a native character-phase model. [Game localization](https://www.memoq.com/solutions/game-localization/) | `crates/housecat-core/src/services/voice.rs:475` creates explicit phase boundaries; `:980` retrieves scoped examples; `core/tm_engine.rs:177` demotes out-of-scope exact matches. Tests at `:633` and `:679` exercise disabling voice and leaving context matches untouched. | **Proven implementation** for inspected scope rules; relative translation quality is **unverified**. Context matches intentionally bypass voice checks.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### memoq-scenario-4-5 — memoq
- **User job:** Acceptance scenario 4
- **Source wording:** Team coordination can be on-premises or file-based; a hosted service is not required.
- **Match criterion:** Team coordination can be on-premises or file-based; a hosted service is not required.

### omegat-cap-1 — omegat
- **User job:** Local independence and source availability
- **Source wording:** Local independence and source availability | Free open-source desktop CAT; published source downloads. [Overview](https://omegat.org/), [downloads](https://omegat.org/download) | **Implemented architecture; offline behavior unverified.** `crates/housecat-core/src/init.rs:37` initializes a local DB, defaulting to `housecat.db` at line 51; `crates/housecat-core/Cargo.toml:6` declares AGPL-3.0-or-later. | Local-first alone is parity territory. A manifest license declaration is not an audit of release licensing or reproducible builds.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### omegat-cap-10 — omegat
- **User job:** Desktop portability
- **Source wording:** Desktop portability | Published Windows, macOS and Linux packages, plus cross-platform Java package. [Downloads](https://omegat.org/download) | **Unverified release parity.** `src-tauri/tauri.conf.json:32` enables bundles for all targets; platform sections begin at lines 45, 50 and 57. | Configuration intent does not prove installable, signed, offline-capable packages or consistent editor behavior on three operating systems.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### omegat-cap-8 — omegat
- **User job:** Deliverable formats
- **Source wording:** Deliverable formats | Advertises Office Word/Excel/PowerPoint, ODF, HTML and other formats; manual describes format-specific extraction controls. [Overview](https://omegat.org/), [filters](https://omegat.sourceforge.io/manual-standard/en/chapter.appendices.html) | **Partial; major writers missing.** `crates/housecat-core/src/parser/mod.rs:54` dispatches imports, including DOCX; line 88 dispatches writes but lacks DOCX/XLSX/PPTX/ODF/HTML cases. Unsupported formats return errors. `parser/roundtrip_tests.rs:47` onward supplies tests for several localization formats. | The ability to import DOCX is insufficient to accept a Word delivery job. Do not infer usable formats from filenames, enums, Git LFS patterns or dormant parser files.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### omegat-cap-9 — omegat
- **User job:** Team work and local history
- **Source wording:** Team work and local history | Git/SVN team projects synchronize project TM and writable glossary and handle conflicts. [Team workflow](https://omegat.sourceforge.io/manual-standard/en/chapter.how.to.html) | **Partial.** `crates/housecat-core/src/git/branch.rs:62` merges local branches; `git/commit.rs:126` supports rollback. No equivalent remote TM/glossary synchronization protocol was established in the inspected Git API. | Local Git history is useful but is not proof of safe multi-translator collaboration. An on-premises Git server remains compatible with the product scope.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### omegat-scenario-5-3 — omegat
- **User job:** Acceptance scenario 5
- **Source wording:** Pass requires correct logical text preservation, usable visual caret/selection behavior, visible control-character mode and no accidental changes to tag order.
- **Match criterion:** Pass requires correct logical text preservation, usable visual caret/selection behavior, visible control-character mode and no accidental changes to tag order.

### omegat-scenario-5-4 — omegat
- **User job:** Acceptance scenario 5
- **Source wording:** Repeat on Windows, macOS and Linux; detection unit tests cannot substitute for this UI exercise.
- **Match criterion:** Repeat on Windows, macOS and Linux; detection unit tests cannot substitute for this UI exercise.

### phrase-cap-1 — phrase
- **User job:** Desktop and disconnected operation
- **Source wording:** Desktop and disconnected operation | Desktop editor can work offline, but TM, TB, MT and QA access is limited; preview requires connectivity. Desktop entered maintenance in October 2025, with critical/security fixes only. [Desktop](https://support.phrase.com/hc/en-us/articles/5709683873052-CAT-Desktop-Editor-TMS), [editor lifecycle](https://support.phrase.com/hc/en-us/articles/5709683847964-CAT-Editor-TMS) | **Implemented architecture; runtime offline acceptance unverified.** Local database initialization at `crates/housecat-core/src/init.rs:37`; local QA engine at `crates/housecat-core/src/core/qa_engine.rs:21`; local TM engine at `crates/housecat-core/src/core/tm_engine.rs:99`; Ollama defaults to localhost at `crates/housecat-core/src/mt/ollama.rs:20`. HouseCat does not need a hosted TMS architecture to close the gaps below.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### phrase-cap-10 — phrase
- **User job:** Linguistic quality assessment
- **Source wording:** Linguistic quality assessment | Human assessment profiles use MQM-based categories, weights, severity penalties and a pass/fail threshold; availability depends on plan. [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS) | **Missing structured LQA in inspected implementation.** Segment notes exist at `crates/housecat-core/src/models/segment.rs:273`, and QA severities at `crates/housecat-core/src/models/qa.rs:101`; neither supplies weighted human error annotations, review disputes or an LQA score/report.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### phrase-cap-11 — phrase
- **User job:** Automation and continuous content
- **Source wording:** Automation and continuous content | Templates, services and due-date schemes automate project creation; GitHub connector supports monitored content, with a separately documented beta connector. [Automation](https://support.phrase.com/hc/en-us/articles/5709631713820-Automation-TMS), [GitHub](https://support.phrase.com/hc/en-us/articles/5709656771356-GitHub-TMS) | **Partial; enterprise breadth is separate scope.** `crates/housecat-core/src/watcher/mod.rs:49` watches local project directories; MCP has project creation at `crates/housecat-headless/src/mcp/server.rs:843`, segment update at `:966`, and QA at `:1123`. This is genuine local automation capability, not proof of unattended end-to-end import/review/export orchestration, resumable jobs, or enterprise connector parity.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### phrase-cap-12 — phrase
- **User job:** Narrative context
- **Source wording:** Narrative context | Phrase documents surrounding-text and key-based TM context; this does not establish an explicit character/phase voice model. [TM context](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS) | **Implemented specialized capability; competitive uniqueness unverified.** Explicit boundaries at `crates/housecat-core/src/services/voice.rs:475`, segment scope at `:938`, and scoped few-shot examples at `:980` support narrative translation. This is potentially differentiated, but repetition operations do not show the same scope protection. No claim that Phrase cannot approximate this through configuration is justified.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### phrase-cap-2 — phrase
- **User job:** Editor productivity
- **Source wording:** Editor productivity | Filtering, find/replace, supported-language spellchecking, autocomplete, keyboard insertion of suggestions. [Editor](https://support.phrase.com/hc/en-us/articles/5709683847964-CAT-Editor-TMS), [CAT pane](https://support.phrase.com/hc/en-us/articles/5709683926812-CAT-Pane-TMS) | **Partial.** Regex search/replace with preview exists at `src/components/editor/FindReplaceDialog.tsx:35`; shortcuts at `src/hooks/useKeyboardShortcuts.ts:629`; target editor enables browser/webview spellcheck at `src/components/editor/TargetEditor.tsx:454`. That flag does not establish managed dictionaries, supported languages, or Phrase-equivalent autocomplete. Store tests cover match insertion and confirm/navigation at `src/stores/editorStore.test.ts:9` and `:15`, not the whole professional editing experience.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### phrase-cap-5 — phrase
- **User job:** Repetition handling
- **Source wording:** Repetition handling | Explicit repetition identity, automatic propagation, optional confirmation/locking, and per-instance exceptions; plural forms are excluded. [Repetitions](https://support.phrase.com/hc/en-us/articles/5709708706460-Repetitions-TMS) | **Partial, with concrete integrity risks.** `src/stores/editorStore.ts:664` identifies repeats by lowercasing and trimming source, without voice scope. Manual propagation at `:680` starts drafts; batch propagation at `:777` exists. Undo at `:735` clears targets instead of restoring previous targets/statuses. No equivalent persistent repetition exception is established.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### phrase-scenario-2-4 — phrase
- **User job:** Acceptance scenario 2
- **Source wording:** Inject a failed destination write: only successful writes may appear applied in UI.
- **Match criterion:** Inject a failed destination write: only successful writes may appear applied in UI.

### smartcat-cap-10 — smartcat
- **User job:** Working across documents
- **Source wording:** Working across documents | Multi-document mode provides combined views and cross-document filters, search and replace. [Multi-document mode](https://help.smartcat.com/multi-documents-work-mode-in-editor/) | **Partial:** project search/replace exists (`src-tauri/src/commands/segment.rs:193`, `:275`), while the editor loads one file's segments (`src/stores/editorStore.ts:168`). No unified multi-file editor was established. A project-wide search endpoint is not the same interaction.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### smartcat-cap-11 — smartcat
- **User job:** Import, translation and deliverable
- **Source wording:** Import, translation and deliverable | DOCX/XLSX/PPTX, XLIFF, subtitle and other format workflows are documented; Smartcat explicitly cautions that complex Office documents may need post-processing. [Formats](https://help.smartcat.com/supported-file-formats/) | **Partial:** actual dispatch, not format enums, controls support (`crates/housecat-core/src/parser/mod.rs:54`, `:88`). DOCX can be read but has no shared write arm; XLSX/PPTX lack parse arms and reach Unsupported. Existing PO/XLIFF/subtitle roundtrip tests (`parser/roundtrip_tests.rs:48`, `:137`, `:285`) establish intended coverage, not executed success or Office parity.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### smartcat-cap-12 — smartcat
- **User job:** Local operation and control of assets
- **Source wording:** Local operation and control of assets | Reviewed documentation describes a hosted workspace and uploaded documents; no on-premise distribution was verified. [File workflow](https://help.smartcat.com/how-to-translate-a-file/) | **Implemented local foundation; protection claims limited:** local SQLite initialization at `crates/housecat-core/src/init.rs:37` and optional providers in `mt/mod.rs:3`. However, `services/tmx_io.rs:164` exports a TM without a visible Master/allow-export check and caps selection at 100,000 units. Local storage must not be presented as proof of enforced export protection or complete backup portability.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### smartcat-cap-3 — smartcat
- **User job:** Learning from confirmed work
- **Source wording:** Learning from confirmed work | Confirmation writes to the selected writable TM; one writable TM is allowed per language pair, and changing it affects subsequent confirmations. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/) | **Missing automatic path:** `src-tauri/src/commands/segment.rs:66` updates Reviewed status only. `crates/housecat-core/src/services/tm_write.rs:3` explicitly records the absence of automatic confirm-to-TM; `:106` provides explicit segment-to-TM insertion. A capable lookup engine cannot compensate for a memory that does not automatically learn approved work.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### smartcat-cap-6 — smartcat
- **User job:** MT/AI configuration
- **Source wording:** MT/AI configuration | Profiles select TMs, glossaries, and prioritized engines by language pair; fallback is configurable. Style instructions live in LLM presets. Profiles currently cannot be combined with a project template at creation. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/) | **Partial:** DeepL, OpenAI, Ollama, and compatible endpoints have concrete commands (`src-tauri/src/commands/mt.rs:14`, `:42`, `:65`, `:138`). Custom batch prompts and project/character context exist in `src/lib/batchTranslationApi.ts:274` and `:409`. This does not establish a reusable, language-pair-specific asset/engine/fallback profile. Basic DeepL/Ollama requests have empty glossary hints (`commands/mt.rs:35`, `:80`).
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### swordfish-cap-1 — swordfish
- **User job:** XLIFF version interchange
- **Source wording:** XLIFF version interchange | Advertises direct acceptance of XLIFF 1.0–2.2 and exchange with other CAT tools. [Product](https://maxprograms.com/products/swordfish.html) | **Partial:** `crates/housecat-core/src/parser/xliff.rs:350` detects the 2.x namespace; `:370` always writes version 1.2. `crates/housecat-core/src/parser/mod.rs:143` projects database segments with empty state/notes and `:150` omits language fields. | Reading 2.x text does not establish faithful 2.x return delivery. Preserve document identity, metadata and version before claiming parity.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### swordfish-cap-10 — swordfish
- **User job:** Cross-platform autonomy
- **Source wording:** Cross-platform autonomy | Windows, Intel/Apple Silicon macOS and Linux installers; Linux tested on Ubuntu 24.04 LTS. Subscription keys keep packaged software usable after trial. Source published under EPL 1.0. [Downloads](https://www.maxprograms.com/products/swfishdownload.html), [Licenses](https://maxprograms.com/manuals/swordfish/en/credits.html) | **Implemented local storage / unverified platform readiness:** `crates/housecat-core/src/init.rs:51` stores `housecat.db` locally with startup backups at `:64`; `src-tauri/tauri.conf.json:34` requests all bundle targets. No install/upgrade tests performed on any OS. | Both have autonomy-oriented characteristics. A Tauri target setting is not evidence of signed, supported installers or reliable upgrades across platforms.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### swordfish-cap-11 — swordfish
- **User job:** Local AI and automation
- **Source wording:** Local AI and automation | Supports Ollama in a local network as well as external MT/AI providers. [Product](https://maxprograms.com/products/swordfish.html) | **Implemented foundations:** `crates/housecat-core/src/mt/mod.rs:3` registers DeepL, OpenAI, OpenAI-compatible and Ollama modules; `crates/housecat-headless/src/main.rs:41` exposes MCP alongside CLI commands. | Local AI is not a unique win. A shared-core CLI/MCP can be a useful HouseCat advantage for automating local workflows; no equivalent Swordfish interface was established by this review.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### swordfish-cap-7 — swordfish
- **User job:** Document-filter delivery breadth
- **Source wording:** Document-filter delivery breadth | Lists Office, HTML, InDesign, MIF, subtitles and localization formats. [Formats](https://maxprograms.com/manuals/swordfish/en/file_formats.html) | **Partial:** `crates/housecat-core/src/parser/mod.rs:55` dispatches DOCX reading alongside JSON, PO, subtitles and others; `:88` has no DOCX writer and returns unsupported for unmatched formats. HTML source exists but is not registered here. | File-format names or parser files alone overstate delivery coverage; DOCX import does not produce a translated DOCX. Fidelity must be established format by format.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### swordfish-cap-9 — swordfish
- **User job:** On-premises shared memory
- **Source wording:** On-premises shared memory | Swordfish can connect to RemoteTM using server URL and credentials; RemoteTM is a separate server component. [Remote connection](https://maxprograms.com/manuals/swordfish/en/addRemoteMemory.html) | **Unverified equivalent:** `crates/housecat-core/src/init.rs:38` resolves a local database and `:71` opens it. Inspected match services use that database; no equivalent shared-memory server demonstrated. | HouseCat's local/on-premises deployment should not imply concurrent multi-user TM server functionality. Nor should Swordfish's optional server be mistaken for mandatory cloud use.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### trados-cap-1 — trados
- **User job:** Original-format deliverables
- **Source wording:** Original-format deliverables | Desktop supports more than 50 file types; its documented workflow generates a final translated document with Save Target As. [Formats](https://www.trados.com/ecosystem/languages-and-file-types/), [workflow](https://www.trados.com/media/de/images/translate-file-in-10-easy-steps-2022-rws-en-1_tcm235-213936.pdf). | `crates/housecat-core/src/parser/docx.rs:177` explicitly returns Unsupported for DOCX writing; `parser/mod.rs:88` dispatches supported writers and rejects others. | **Partial.** DOCX text extraction is not DOCX translation delivery. Office/DTP parity cannot be claimed.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### trados-cap-11 — trados
- **User job:** On-premises collaboration
- **Source wording:** On-premises collaboration | GroupShare adds centralized assets, permissions and project visibility; these belong to the server product. [GroupShare](https://www.trados.com/product/groupshare). | `crates/housecat-core/src/init.rs:71` opens the local database; desktop/core separation and local persistence do not establish role-based shared-server workflows. | **Unverified/missing server workflow.** Relevant only if HouseCat targets on-premises teams. Standalone local operation is not an advantage over Studio by itself.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### trados-cap-2 — trados
- **User job:** SDLXLIFF integrity
- **Source wording:** SDLXLIFF integrity | Studio's project/return-package workflow exchanges its bilingual translation work and resources. [Official package walkthrough](https://www.trados.com/jp/blog/using-project-return-packages/). | `crates/housecat-core/src/parser/sdlxliff.rs:524` creates a new XML document; `:595` onward writes source/target through `BytesText`, so markup stored in segment strings becomes escaped text. `parser/mod.rs:57` selects `new()`, not a preserving original-file workflow. | **Partial.** Import/export exists, but preservation of skeletons, inline XML, SDL extensions and Studio reopenability is not demonstrated. A `.sdlxliff` extension alone is not interoperability.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### transit-cap-1 — transit
- **User job:** Local deployment
- **Source wording:** Local deployment | Standalone, LAN shared-resource, host/client, and Terminal Server installation patterns are documented; server licensing applies to relevant network configurations. Historical architecture, not a present OS compatibility guarantee. [SP9 Product Guide, pp. 11–15](https://www.stargroupamerica.net/wp-content/uploads/2016/10/TransitNXT_ProductGuide_ENG.pdf) | **Implemented, local desktop storage.** SQLite file database, WAL, connection pool: `crates/housecat-core/src/db/connection.rs:37`. **Unverified** as a concurrent multiuser on-prem server; sharing a SQLite file is not equivalent to a supported server product.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### transit-cap-10 — transit
- **User job:** Multilingual and large projects
- **Source wording:** Multilingual and large projects | Professional is positioned for multilingual project creation/distribution. Historical guide limits target-language creation differently by edition and offers server TM containers. Neither is a throughput benchmark. [Professional product](https://www.transitnxt.net/product/transit-nxt-professional/), [SP9 guide, pp. 7, 10](https://www.stargroupamerica.net/wp-content/uploads/2016/10/TransitNXT_ProductGuide_ENG.pdf) | **Partial; scale unverified.** Project has one `target_lang` (`crates/housecat-core/src/models/project.rs:22`); grid virtualizes rows (`src/components/editor/SegmentGrid.tsx:632`) but store loads all segments (`src/stores/editorStore.ts:168`). TMX export requests at most 100,000 TUs once (`crates/housecat-core/src/services/tmx_io.rs:169`), a concrete corpus-export limitation.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### transit-cap-11 — transit
- **User job:** Optional MT
- **Source wording:** Optional MT | Transit editor MT can be enabled/disabled with data-send confirmation options; newer SP18 documentation adds glossary/terminology controls. MT is not required for local CAT use. [STAR MT instructions, 2018-era](https://www.star-ts.com/transit/using-machine-translation-with-star-transit/), [SP18](https://www.star-deutschland.net/transit-nxt-service-pack-18-smarte-funktionen-fuer-uebersetzungsworkflows-jetzt-verfuegbar/) | **Implemented local-provider foundations.** Ollama defaults to localhost (`crates/housecat-core/src/mt/ollama.rs:20`); LM Studio endpoint exists (`crates/housecat-core/src/mt/openai_compat.rs:14`). Cloud providers also exist. Actual endpoint configuration determines data egress; this review does not certify air-gapped operation.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### transit-cap-4 — transit
- **User job:** Reference preparation and selective distribution
- **Source wording:** Reference preparation and selective distribution | Alignment projects and Professional reference/translation extracts are documented; context-based pretranslation is marked CLM-dependent in the historical matrix. [SP9 Product Guide, pp. 7–8](https://www.stargroupamerica.net/wp-content/uploads/2016/10/TransitNXT_ProductGuide_ENG.pdf) | **Partial.** TMX import exists (`crates/housecat-core/src/services/tmx_io.rs:64`), but project commands expose creation/statistics/pretranslation, not an alignment or reference-extract workflow (`src-tauri/src/commands/project.rs:17`, `:259`). Alignment/extract support is **unverified** beyond that inspected surface.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### transit-cap-5 — transit
- **User job:** Document filters and delivery
- **Source wording:** Document filters and delivery | Current STAR documents DITA, XML, FrameMaker, InDesign and XLIFF; actual filter licenses and format versions require confirmation. [STAR Deutschland, July 2025](https://www.star-deutschland.net/transit-nxt-das-unterschaetzte-cat-tool-das-profis-ueberzeugt/) | **Missing** native DOCX output: `crates/housecat-core/src/parser/docx.rs:177` returns Unsupported; canonical writer also omits DOCX (`crates/housecat-core/src/parser/mod.rs:87`). Import extracts paragraph text (`docx.rs:35`). XLSX/PPTX/DTP are not supported by the inspected canonical parser dispatch (`parser/mod.rs:55`). **Implemented** selected localization/subtitle writers; tests cover PO/JSON/properties/SRT/VTT (`parser/roundtrip_tests.rs:48`, `:72`, `:95`, `:137`, `:166`), not office-layout fidelity.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### transit-scenario-5-2 — transit
- **User job:** Acceptance scenario 5
- **Source wording:** Record import time, peak memory, p95 lookup/filter/edit latency, restart recovery and output counts.
- **Match criterion:** Record import time, peak memory, p95 lookup/filter/edit latency, restart recovery and output counts.

### weblate-cap-1 — weblate
- **User job:** Local version history and branching
- **Source wording:** Local version history and branching | Git is a supported translation-storage backend, with additional code-host review backends. [VCS integration](https://docs.weblate.org/en/latest/vcs.html) | **Implemented, local scope.** `crates/housecat-core/src/git/commit.rs:24` creates checkpoints; `:47` commits selected files; `:126` rolls back; `crates/housecat-core/src/git/branch.rs:10` creates branches and `:23` switches them. `crates/housecat-headless/src/cli/git.rs:15` exposes local history, branch, checkpoint, and diff commands. These are real capabilities, but do not establish continuous localization.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### weblate-cap-10 — weblate
- **User job:** Translation history and discussion
- **Source wording:** Translation history and discussion | The translation UI provides history, suggestions, and comments to coordinate translators. [Translator guide](https://docs.weblate.org/en/latest/user/translating.html) | **Partial.** `crates/housecat-core/src/db/segment_repo.rs:154` records target revisions and `:193` creates a revision on changed nonempty targets; `crates/housecat-core/src/models/segment.rs:275` models notes with optional authors. `src/components/editor/SegmentHistoryPanel.tsx:155` displays revision text. This supports local inspection, but does not establish authenticated team attribution, notifications, or review discussion.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### weblate-cap-11 — weblate
- **User job:** Developer automation
- **Source wording:** Developer automation | Weblate exposes a REST API in addition to VCS integration. [REST API](https://docs.weblate.org/en/latest/api.html) | **Implemented local automation; remote parity missing.** `crates/housecat-headless/src/main.rs:25` exposes project/file/segment/TM/glossary/QA/Git commands and MCP. `:17` allows an explicit database path. This is useful for local and on-premise jobs; it is not a multiuser REST endpoint or a turnkey repository webhook service.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### weblate-cap-12 — weblate
- **User job:** Deployment independence
- **Source wording:** Deployment independence | Weblate can be self-hosted with Docker; its documentation includes PostgreSQL configuration, upgrades, and backup procedures. [Docker installation](https://docs.weblate.org/en/latest/admin/install/docker.html) | **Implemented desktop architecture; operational claims unverified.** `crates/housecat-core/src/init.rs:37` initializes a local database; `crates/housecat-headless/src/main.rs:17` supports local database selection. HouseCat avoids requiring a shared Weblate server for one translator. Neither zero-network operation for every feature nor installer reliability/performance was tested here.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### weblate-cap-2 — weblate
- **User job:** Upstream synchronization and PR/MR delivery
- **Source wording:** Upstream synchronization and PR/MR delivery | Pull upstream changes through repository maintenance or the client; repository webhooks automate refresh. GitHub/GitLab and other backends can submit review requests. [Developer integration](https://docs.weblate.org/en/latest/devel/integration.html), [VCS integration](https://docs.weblate.org/en/latest/vcs.html) | **Missing in inspected product surface.** `crates/housecat-headless/src/cli/git.rs:15` has no clone/fetch/push/remote/PR commands. `crates/housecat-core/src/git/repo.rs:86` initializes repositories and `:389` opens them; the inspected Git module provides local operations, without remote authentication or synchronization orchestration. External Git can compensate manually, but is not integrated parity.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### weblate-cap-9 — weblate
- **User job:** On-premise team access and concurrent editing
- **Source wording:** On-premise team access and concurrent editing | Self-hosted Weblate provides teams, roles, and scoped access control. This is a shared-server capability. [Access control](https://docs.weblate.org/en/latest/admin/access.html) | **Missing as a team service.** `crates/housecat-headless/src/main.rs:17` opens a local SQLite database and `:25` defines CLI/MCP operations, not an authenticated team API. `crates/housecat-core/src/db/segment_repo.rs:159` updates by ID without an expected revision predicate at `:188`. Local revision history is not proof of safe concurrent multiuser writes. Do not advertise a shared SQLite file as a collaboration server.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### weblate-scenario-2-5 — weblate
- **User job:** Acceptance scenario 2
- **Source wording:** Current flatten/rebuild code predicts failures; parser enum names cannot substitute for these fixtures.
- **Match criterion:** Current flatten/rebuild code predicts failures; parser enum names cannot substitute for these fixtures.

### weblate-scenario-3-6 — weblate
- **User job:** Acceptance scenario 3
- **Source wording:** A separately configured on-premise GitLab instance should receive a merge request if that integration is claimed.
- **Match criterion:** A separately configured on-premise GitLab instance should receive a merge request if that integration is claimed.

### wordfast-cap-1 — wordfast
- **User job:** Local/on-prem operation
- **Source wording:** Local/on-prem operation | Pro is standalone; local TMs are documented. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Implemented locally; on-prem shared service unverified.** `crates/housecat-core/src/init.rs:37` opens a local SQLite database and supports an explicit database path. This does not establish safe multiuser database sharing or administrative deployment.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### wordfast-cap-12 — wordfast
- **User job:** Optional MT
- **Source wording:** Optional MT | Pro integrates multiple MT engines. [Product](https://www.wordfast.com/products/wordfast_pro) | **Implemented provider paths; comparative quality unverified.** `crates/housecat-core/src/mt/ollama.rs:20` defaults to a local endpoint and `:61` implements translation; `mt/openai_compat.rs:14` supplies an LM Studio endpoint. `mt/openai.rs:33` supports an alternate compatible server. These fit optional local or cloud MT without changing the local CAT storage requirement.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### wordfast-scenario-1-6 — wordfast
- **User job:** Acceptance scenario 1
- **Source wording:** Both UI and headless calls must agree.
- **Match criterion:** Both UI and headless calls must agree.
