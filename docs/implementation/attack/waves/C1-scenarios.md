# Wave C1 acceptance scenarios

The 33 parent scenarios whose clauses route to L03, L04 or L05, quoted
in full from the requirements ledger. A C1 slice is finished when its
scenario runs end to end, not when its unit tests pass. Every clause of a
parent scenario stays in the denominator even when only some clauses route
here — the supporting lanes owe the rest.

## cafetran-scenario-2 (cafetran) — lanes L04

Clauses routed to C1: cafetran-scenario-2-1, cafetran-scenario-2-2, cafetran-scenario-2-3, cafetran-scenario-2-5

**Retrieve useful TM fragments independently of whole-segment score.** Load a TM containing “pressure relief valve” → “圧力逃し弁” and unrelated complete sentences. Translate “Before servicing the pump, inspect the pressure relief valve for corrosion.” at the normal fuzzy threshold. The phrase must appear without lowering that threshold, carry TM provenance, and insert at the caret without replacing unrelated target text. Repeat with overlapping phrases, conflicting translations and tags. Add a 150,000-TU corpus with the relevant unit beyond the currently scanned portion; require retrieval and complete TMX export. Measure warm/cold latency and recall instead of claiming parity from algorithm presence.

## cafetran-scenario-4 (cafetran) — lanes L05

Clauses routed to C1: cafetran-scenario-4-1, cafetran-scenario-4-2, cafetran-scenario-4-3, cafetran-scenario-4-5

**Make stored terminology govern recognition.** Add “border” with source synonym “boundary”, a preferred target and a forbidden variant. Both source forms must trigger the same term suggestion, and QA must recognize the forbidden target. Import a glossary with three languages and alternatives, select a language pair, then export without losing the third language. Add explicitly configured word-part/regex matching with understandable previews and malformed-pattern errors. Current synonym persistence must not be mistaken for synonym matching.

## cafetran-scenario-5 (cafetran) — lanes L04, L05

Clauses routed to C1: cafetran-scenario-5-2, cafetran-scenario-5-3

**Make the translator's workspace and research tools reusable.** Save a layout for a small screen and another for two monitors; restart and restore panel placement, widths, fonts and key mappings. Configure two research resources and query a selected term with one action. Offer an explicit external-editor/clipboard session: accept a copied translation, retain tags, update TM and advance once; disabling the session stops automation. Keep this integration opt-in and preserve a fully offline workflow with local references. These are proposed acceptance criteria; current runtime absence is not established for every subfeature.

## crowdin-scenario-2 (crowdin) — lanes L03

Clauses routed to C1: crowdin-scenario-2-1, crowdin-scenario-2-3, crowdin-scenario-2-4

**P0: Full plural/ICU round trip.** Import an English-to-Arabic PO fixture with six `msgstr[N]` forms and an ICU fixture containing nested `select`/`plural`. Edit every form through the UI, save, reopen and export. All edited forms must appear in the deliverable; target-locale completeness and ICU structure must be validated. Omit `other`, break a brace and change a placeholder: errors must identify the affected branch. This specifically catches stale PO properties overriding the edited target.

## crowdin-scenario-5 (crowdin) — lanes L03, L04, L05

Clauses routed to C1: crowdin-scenario-5-1, crowdin-scenario-5-4, crowdin-scenario-5-8, crowdin-scenario-5-9

**P1: Review and QA gates shared by all write paths.** Configure missing placeholders and malformed ICU as errors; assign separate translator/reviewer identities through the intended local/on-prem collaboration mechanism. Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired. The translator must not self-approve when separation is configured. Add a forbidden glossary term and verify that the terminology rule actually runs, with logged reviewer overrides for warnings. For a solo workflow, the same quality gate should work without requiring a server. Potential advantages are conditional. Local SQLite, backups, headless operation and local MT providers fit confidential game scripts and disconnected work better than the online workflow documented above. Explicit character and phase scopes could reduce accidental cross-character reuse, but no translation-quality benchmark supports a superiority claim. TM ownership/protection language in `CLAUDE.md` is product intent; this review does not certify every export/access path as enforcing that intent. Deployment differences should not distort prioritization. Crowdin's online coordination, API integration and Enterprise workflow controls explain its team-oriented strengths. Its offline file exchange does not demonstrate self-hosting. The pages inspected do not establish an on-prem Crowdin offering; no categorical claim about all commercial arrangements is made. HouseCat should reproduce the relevant outcomes with local services, project artifacts and on-prem repository automation. SSO, vendor marketplaces, hosted infrastructure and CDN delivery are not required parity for the stated product. Evidence limits: Crowdin claims come from the linked official documentation accessed on the assessment date; plan availability, custom services and Enterprise-only workflow details must be checked for a specific purchase. Public docs are not hands-on confirmation. HouseCat test source was inspected, including escaped-text round trips and VTT voice attribution; these tests were not run and do not demonstrate complete plural editing, reimport preservation, screenshot workflows, or release readiness. Negative findings are bounded by the inspected source paths and searches, not a proof that no external integration could supply a workaround.

## memoq-scenario-2 (memoq) — lanes L05

Clauses routed to C1: memoq-scenario-2-1, memoq-scenario-2-3, memoq-scenario-2-5

**Connect terminology to a dependable QA delivery gate.** Fixture: glossary `server → サーバー`, forbidden `サーバ`, plus a source synonym and an inflected term. Define boundary/variant behavior so the allowed word is not rejected merely because it contains the forbidden substring. Trigger missing terminology, a missing placeholder and a length violation; batch QA must show the correct issues, persist reviewed exceptions and produce an exportable report. A configured error gate must block delivery until issues are fixed or explicitly resolved. Currently the QA engine receives segments/profile, not glossary entries; standalone model methods are not end-to-end terminology QA.

## memoq-scenario-3 (memoq) — lanes L03

Clauses routed to C1: memoq-scenario-3-1

**Make QA safe for multilingual narrative data.** The inconsistency checker groups solely by normalized source (`qa_engine.rs:87`), potentially flagging intentional character/phase differences. Its preview uses `&t[..30]` (`:124`), which can panic inside a UTF-8 character. Reproducer to add: two same-source segments with different targets, one target `a` followed by twenty `あ` characters; run batch consistency with its rule enabled. It must return safely. Repeat across two character phases: intentional variants should be distinguishable or suppressible, while conflicting translations within one scope still flag. This is a source-derived failure prediction, not a reproduced test result.

## memoq-scenario-5 (memoq) — lanes L04

Clauses routed to C1: memoq-scenario-5-1, memoq-scenario-5-4

**Protect and completely round-trip TM assets.** Create 100,001 units, including metadata-bearing voice/context entries, in an exportable TM; export/import and assert exact count and supported metadata equivalence. Then request export of a non-exportable master through every desktop/headless route: reject before file creation. Confirm imported metadata still produces the intended match ordering. The shared export's 100,000 cap and empty properties are concrete repair targets; enforce policy in the shared service rather than only UI controls (`services/tmx_io.rs:164`).

## omegat-scenario-2 (omegat) — lanes L04, L05

Clauses routed to C1: omegat-scenario-2-1, omegat-scenario-2-2, omegat-scenario-2-4, omegat-scenario-2-5, omegat-scenario-2-7

**P0 — Make reuse and exit complete.** Seed 100,005 uniquely identifiable TUs, including supplementary Unicode, inline tags, dates and a small voice-scoped subset. Export through each supported user-facing TMX route; parse independently; require all 100,005 unique source/target pairs and documented metadata preservation or explicit warnings. Reimport into a clean HouseCat database and an OmegaT project. Separately import a three-column OmegaT TSV glossary and TBX 2 fixture, look up a term, edit it, export and reopen in OmegaT without losing comments or language assignments. Add a language-specific inflection fixture such as a singular glossary entry encountered in plural text; document supported behavior. Owner backup and client delivery policies must be separately specified. Current fixed export limit and empty properties require direct investigation; glossary CRUD alone does not satisfy migration.

## omegat-scenario-3 (omegat) — lanes L03

Clauses routed to C1: omegat-scenario-3-6

**P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr. Smith arrived. He left.`, decimals, initials, a quoted sentence, and Japanese `一文です。次です。`. Record default segment boundaries. Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project. Toggle paragraph mode and check stable reconstruction on export. Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows. Retain current English/CJK unit fixtures but add an end-to-end path that proves the production importer calls the configured engine.

## omegat-scenario-4 (omegat) — lanes L03

Clauses routed to C1: omegat-scenario-4-1, omegat-scenario-4-2

**P1 — Guarantee offline language-specific spelling.** On each supported OS, provision English and French dictionaries, disconnect networking, and open projects with corresponding target locales. Enter known misspellings and a client-specific proper noun; require correct language selection, visible flags, correction suggestions, ignore and learned-word persistence after restart, plus portable project dictionaries. Repeat in a clean user profile to rule out accidental dependence on a preconfigured system browser. Pass requires a documented dictionary source and no network requirement after provisioning; the HTML attribute is only the starting point.

## phrase-scenario-1 (phrase) — lanes L03, L05

Clauses routed to C1: phrase-scenario-1-1, phrase-scenario-1-2, phrase-scenario-1-5, phrase-scenario-1-6

**Make QA a real confirmation boundary, including terminology and custom checks.** Create an EN→JA glossary requiring a specific target term. Add a segment with source `Pay 12 {name}`, a target containing `13` and omitting `{name}`, then enable required-term and custom identifier checks with `block_on_error=true`. Confirm through both desktop and headless entry points. Acceptance: neither path marks Reviewed or promotes bad content to TM; each issue identifies its rule; correction enables confirmation; an explicit permitted ignore records its reason. The direct status write and no-op terminology dispatch above make this a demonstrated implementation gap, not merely a missing checkbox. Phrase provides the benchmark through its [QA behavior](https://support.phrase.com/hc/en-us/articles/5709703799324-Quality-Assurance-QA-TMS).

## phrase-scenario-3 (phrase) — lanes L04

Clauses routed to C1: phrase-scenario-3-1, phrase-scenario-3-7

**Use the same contextual TM selection in batch work as in interactive lookup.** Seed two TUs with identical source and different target/context neighbors. Import a three-segment file whose middle segment matches one TU's neighbors. Compare interactive lookup to TM-only pretranslation, reversing TU insertion order as a second fixture. Acceptance: both paths select the same contextually correct target and report the correct HouseCat context tier; result is independent of insertion order. Include first/last-segment boundaries. Batch service currently supplies no neighbors despite core support. Phrase documents contextual reuse, but the key requirement here is HouseCat's own cross-entry-point consistency. [Context semantics](https://support.phrase.com/hc/en-us/articles/9386879839900-Translation-Memory-Match-Context-TMS)

## phrase-scenario-5 (phrase) — lanes L03, L04, L05

Clauses routed to C1: phrase-scenario-5-1, phrase-scenario-5-5, phrase-scenario-5-6

**Support review handoff with revision accountability and optional local LQA.** Translator completes a ten-segment file; a second reviewer changes two segments and annotates one major terminology error. Translator subsequently changes a previously reviewed segment. Acceptance: separate translation/review snapshots, visible differences with author/time, an explicit stale-review conflict, and exportable review report; if LQA is enabled, the configured category/severity weights produce an auditable score. This can be a sequential local project/package workflow with no hosted accounts. Existing statuses and history should be reused, but cannot by themselves preserve stage ownership. Enterprise assignment/notification systems can remain outside scope. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS)

## smartcat-scenario-1 (smartcat) — lanes L04

Clauses routed to C1: smartcat-scenario-1-1, smartcat-scenario-1-3, smartcat-scenario-1-6

**Close the confirmed-work-to-TM loop.** Create an English–French project with a read-only reference TM and a writable project TM. Translate and confirm “Open the door.”, then open a second file containing that source. It must offer the saved translation without explicit TM insertion or TMX export/import. Correct and reconfirm it; verify the defined replacement/version policy, no writes to the reference TM, retained voice/context provenance, and no duplicate insertion after retry. Current failure mechanism is the status-only confirmation command. Smartcat's writable-TM workflow sets the comparator, including its limitation of one writable TM per language pair. [Writable TM](https://help.smartcat.com/setting-a-writable-tm-in-smartcat/).

## smartcat-scenario-2 (smartcat) — lanes L05

Clauses routed to C1: smartcat-scenario-2-1, smartcat-scenario-2-2, smartcat-scenario-2-6

**Implement glossary QA and enforce configured correction policy.** Attach a glossary requiring “account” → “compte”, translate it as “profil”, and remove `{name}` from another target. Configure terminology/tag errors as blocking. Both interactive confirmation and bulk confirmation must reject the affected segments with actionable issues; correcting them must permit confirmation. Add a warning-only rule to prove severity is respected. Repeat via any exposed headless confirmation route so the gate cannot be bypassed through another front end. Existing placeholder tests at `crates/housecat-core/src/core/qa_engine.rs:1135` are useful building blocks; terminology currently returns no issue.

## smartcat-scenario-4 (smartcat) — lanes L05

Clauses routed to C1: smartcat-scenario-4-1, smartcat-scenario-4-2

**Provide an inspectable AI translation/review loop.** Save a client profile with selected glossary/TM, style instruction and user-selected local endpoint. Translate three segments, including one deliberately wrong term and one ambiguous sentence. Run an explicit review action that records suggested edits separately, identifies model/prompt provenance, and lets the human accept or reject each change before final approval. Repeat with an unavailable endpoint: the configured fallback or failure must be visible, with no undisclosed cloud switch. Persist the profile and decisions across restarts. Smartcat documents configurable engine routing and assigned AI review, but its quality and efficiency claims remain unevaluated. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/), [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/).

## smartcat-scenario-5 (smartcat) — lanes L03

Clauses routed to C1: smartcat-scenario-5-5

**Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences. Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable. Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects. Add XLSX/PPTX only after the first promised format completes this loop. Also reopen a supported XLIFF deliverable to check inline tags and states. Smartcat documents Office support with caveats; HouseCat should make similarly bounded format promises. [Formats](https://help.smartcat.com/supported-file-formats/).

## swordfish-scenario-3 (swordfish) — lanes L04

Clauses routed to C1: swordfish-scenario-3-3

**Portable SRX rules.** Use an SRX fixture specifying no break after `Dr.` and a custom identifier prefix, but a break after sentence punctuation; add Japanese punctuation and paragraph cases. Apply it to an agreed UTF-8 fixture in HouseCat and Swordfish using the same SRX rules. Acceptance: expected segment boundaries and offsets agree, rules can be exported/reused with the project, and invalid SRX yields an actionable error. Current segmentation evidence: `crates/housecat-core/src/core/segmentation.rs:8`.

## swordfish-scenario-4 (swordfish) — lanes L05

Clauses routed to C1: swordfish-scenario-4-1, swordfish-scenario-4-3, swordfish-scenario-4-4

**Terminology exchange that respects concepts and language selection.** Prepare TBX v2 and v3 equivalents with English synonyms, Japanese and French terms, concept IDs, definitions and usage/POS metadata. Select en→ja, import, inspect terms, export and re-import. Acceptance: no en→en pseudo-pairs, no unintended language substitution, every supported synonym survives, unsupported metadata is explicitly reported, and the chosen TBX export dialect validates. `crates/housecat-core/src/parser/tbx.rs:86` and `:138` are the immediate blockers. Swordfish's documented recognized-term TBX export is narrower than a promise of complete concept preservation.

## swordfish-scenario-5 (swordfish) — lanes L04

Clauses routed to C1: swordfish-scenario-5-1, swordfish-scenario-5-3

**Complete, auditable TM portability.** Seed an exportable working TM with 100,001 distinguishable units, plus a TMX fixture containing three language variants, inline codes and custom properties. Export, independently count `<tu>` elements, import into a clean database with an explicit language pair, and compare source/target/property values. Acceptance: every eligible unit exports or an explicit policy/size error occurs; language selection is deterministic and user-controlled; supported inline structure and metadata survive. `crates/housecat-core/src/services/tmx_io.rs:168` currently has a fixed retrieval limit and `:188` empties properties. Apply any intended master/client export policy at every interface; this review does not establish comprehensive enforcement.

## trados-scenario-1 (trados) — lanes L03

Clauses routed to C1: trados-scenario-1-2

**Reliable original-format delivery.** Prepare a DOCX with headers, footnotes, tables, hyperlinks, bold/italic spans and embedded non-translatable objects. Import, translate and export DOCX; open it in Word, compare each translatable string and structural object to an approved expected document, and require no repair prompt. Repeat with each format advertised for both import and export. Currently DOCX export is explicitly unsupported.

## trados-scenario-3 (trados) — lanes L05

Clauses routed to C1: trados-scenario-3-1, trados-scenario-3-3, trados-scenario-3-5

**Terminology QA that actually runs.** Attach a glossary with preferred Japanese form, forbidden variant, synonym and case-sensitive English abbreviation. Seed missing, forbidden, valid and irrelevant-source examples. Run both segment and batch QA from the UI and headless interface; require identical expected issues and clickable segment navigation, without false positives on valid synonyms. Verify disabling a rule disables its findings. The current ordinary engine dispatch returns no terminology findings.

## trados-scenario-5 (trados) — lanes L04

Clauses routed to C1: trados-scenario-5-1, trados-scenario-5-3, trados-scenario-5-4

**Complete and governed TM exchange.** Seed 100,001 uniquely identifiable units including context and voice-scoped duplicates. Export/import and assert exact unit counts and declared metadata fidelity. Separately attempt export of a TM whose policy forbids export from desktop, CLI and MCP; require consistent rejection and no artifact written. Current TMX export requests 100,000 units and emits empty properties, and its own service does not enforce a Master-TM restriction.

## transit-scenario-2 (transit) — lanes L04

Clauses routed to C1: transit-scenario-2-1, transit-scenario-2-3

**Context-preserving corpus reuse and export.** Prepare two bilingual manuals with identical short sentences but different surrounding paragraphs; align them, attach as reference, retrieve the correct occurrence and navigate its full source/target paragraph. Export/reimport 100,001 distinct TUs carrying context, origin and voice metadata; require full count and metadata equality. The inspected TMX export both caps retrieval and writes empty properties (`crates/housecat-core/src/services/tmx_io.rs:169`, `:188`), so full preservation is not established.

## transit-scenario-3 (transit) — lanes L05

Clauses routed to C1: transit-scenario-3-1

**Client package handoff and review return.** Receive a licensed, representative PPF and SDLPPX with two files, locked segments, notes and supplied terminology; translate a subset; create the expected return package; reopen it in the originating tool and verify IDs, statuses, notes, locks and resource isolation. Separately prove HouseCat-created assignment/handback with a conflicting reviewer edit. Passing raw SDLXLIFF parsing is insufficient.

## transit-scenario-4 (transit) — lanes L05

Clauses routed to C1: transit-scenario-4-1, transit-scenario-4-2

**Terminology and review completion.** Load a concept with three languages, synonyms, forbidden forms, definition, image and approval owner. Translate a source with an inflected term; run project QA and confirm the intended term rule fires. Have a reviewer edit, annotate, approve and return it; require attributed history and explicit acceptance state. Existing term-pair fields and revision commands cover only part of this scenario.

## transit-scenario-5 (transit) — lanes L03, L04

Clauses routed to C1: transit-scenario-5-1, transit-scenario-5-3

**Large multilingual project evidence.** Use a recorded workstation configuration with 100 files, 100,000 segments, three target languages and a million-unit reference corpus. Record import time, peak memory, p95 lookup/filter/edit latency, restart recovery and output counts. Require responsive cancellation, zero missing output units and consistent cross-file status/QA totals; publish chosen latency thresholds before running. Add two local-network users only once a supported concurrency architecture exists. Virtual scrolling alone cannot satisfy this test.

## weblate-scenario-2 (weblate) — lanes L03

Clauses routed to C1: weblate-scenario-2-1

**Schema-preserving software round trips (desktop core).** Import a Chrome messages JSON containing `message`, `description`, and placeholder metadata, plus a separate nested resource with a literal dotted key, number, boolean, and array. Change exactly one translatable string; export. Pass if the application schema and untouched values/types remain intact and the diff contains only the intended translation. Then add explicit fixtures for any advertised i18next/ARB/Format.JS variants. Current flatten/rebuild code predicts failures; parser enum names cannot substitute for these fixtures.

## weblate-scenario-5 (weblate) — lanes L03

Clauses routed to C1: weblate-scenario-5-6

**Enforced review on an optional on-premise team service.** Create translator, Japanese reviewer, and administrator identities. Translator proposes a change; attempts direct approval through both UI and API; reviewer approves. Pass if unauthorized approval is rejected, approved-string edits follow an explicit review policy, attribution is recorded, and stale simultaneous updates are rejected or reconciled. Keep independent local projects usable without this service. Personal reviewed/approved labels can remain valid desktop behavior without claiming this stronger gate. ICU syntax validation is the next core correctness gate: use nested plural/select messages, deliberately remove `other`, change an argument type, and unbalance braces; require actionable diagnostics while accepting valid target-language selector differences. It should accompany any advertised ARB/Format.JS support.

## wordfast-scenario-1 (wordfast) — lanes L03, L05

Clauses routed to C1: wordfast-scenario-1-1, wordfast-scenario-1-2, wordfast-scenario-1-3, wordfast-scenario-1-4

**Make terminology QA real.** Attach an English-to-Japanese glossary containing `cat → 猫`, mark `キャット` forbidden, and create three segments: `cat / 犬`, `cat / キャット`, and `cat / 猫`. Run both segment and project QA. Require missing-term warnings for the first two, a forbidden-term warning for the second, and no terminology warning for the third. Detach the glossary and require those glossary-specific warnings to disappear. Include case-sensitive and whole-word fixtures so `cat` does not spuriously match `concatenate`. Both UI and headless calls must agree.

## wordfast-scenario-3 (wordfast) — lanes L05

Clauses routed to C1: wordfast-scenario-3-1

**Add interoperable packages.** Have a real Wordfast Pro installation create a two-file package with a TM and glossary. Import in HouseCat, translate, export a return package, and reopen in Pro. Require file identities, tags, languages, target text and required resources to survive. Repeat with an SDLPPX fixture and the documented return workflow. Verify that unrelated local TMs are excluded. Merely opening extracted XLIFF is a failing result for this gate.

## wordfast-scenario-5 (wordfast) — lanes L03

Clauses routed to C1: wordfast-scenario-5-2, wordfast-scenario-5-4

**Make QA reliable for final delivery.** With a local spelling dictionary selected, type a known misspelling and a missing numeric placeable without leaving the segment; require findings to reflect the latest draft within the specified UI debounce. Save and run project QA; require the same findings. Export a report with file, segment ID, rule, severity and source/target text, reopen it offline, fix the errors and rerun to verify they clear. Include duplicate-source Japanese targets longer than 30 UTF-8 bytes: `qa_engine.rs:124` slices a string at byte 30 when formatting variants, so require no panic when byte 30 falls within a multibyte character. This last risk is inferred from code, not a reproduced failure.
