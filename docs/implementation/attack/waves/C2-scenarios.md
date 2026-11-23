# Wave C2 acceptance scenarios

The 20 parent scenarios whose clauses route to L06, L07 or L08.
A delivery slice is finished when the client's own application reopens the
artifact, not when the writer emits well-formed XML.

## cafetran-scenario-3 (cafetran) — lanes L06, L07

Clauses: cafetran-scenario-3-1, cafetran-scenario-3-2, cafetran-scenario-3-3, cafetran-scenario-3-4

**Make handback a first-class, validated workflow.** Use a client-created segmented SDLPPX with two SDLXLIFF files, locked segments, comments, inline tags and a reference TM. Import, translate permitted segments, export SDLRPX, and have the originating tool accept it without repair or loss of unrelated metadata. Separately import a DOCX with styled runs, a table, header/footer and hyperlink, then export an editable translated DOCX preserving layout structure. The current DOCX writer must be completed; bilingual/package support needs explicit versioned fixtures. Passing a generic XLIFF unit test is insufficient.

## crowdin-scenario-2 (crowdin) — lanes L08

Clauses: crowdin-scenario-2-5

**P0: Full plural/ICU round trip.** Import an English-to-Arabic PO fixture with six `msgstr[N]` forms and an ICU fixture containing nested `select`/`plural`. Edit every form through the UI, save, reopen and export. All edited forms must appear in the deliverable; target-locale completeness and ICU structure must be validated. Omit `other`, break a brace and change a placeholder: errors must identify the affected branch. This specifically catches stale PO properties overriding the edited target.

## crowdin-scenario-3 (crowdin) — lanes L06

Clauses: crowdin-scenario-3-2

**P1: Local screenshot context.** Import two identical “Open” strings with different keys and attach a local UI screenshot with distinct rectangles. Selecting either segment must highlight only its region; package/reopen the project offline and retain the association. Replace the image and reorder source keys: links must remain stable or be explicitly marked for repair. Add per-string length/context metadata so a translator can distinguish a menu command from an adjective without external file browsing.

## memoq-scenario-1 (memoq) — lanes L06, L07

Clauses: memoq-scenario-1-1, memoq-scenario-1-2

**Make delivered files survive the complete workflow.** Add reliable XLSX/DOCX write-back and a declared, tested memoQ exchange contract. Fixture: an XLSX game sheet with ID, speaker, JP, EN, comments, formulas and an untouched language; a DOCX with inline formatting; a memoQ-produced bilingual document with locks/status/comments. Import, translate two rows, export, reopen in the originating application and verify only intended targets change and supported metadata survives. Unsupported metadata must produce a specific preflight result. Run the scenario through desktop export and project save: the current desktop export dispatch does not even include CSV while the canonical writer does (`commands/file.rs:492`, `parser/mod.rs:99`).

## omegat-scenario-1 (omegat) — lanes L07

Clauses: omegat-scenario-1-1

**P0 — Produce usable documents, not just extracted text.** Create a DOCX containing styled paragraphs, a table, hyperlink, image, header/footer and footnote; an XLSX containing text, formulas and multiple sheets; a PPTX containing notes and master text; an ODT and HTML file containing inline markup. Import, translate every exposed unit, export, and open each in its native application. Pass only if files open without repair, translations occupy the intended places, formulas/assets/relationships survive, untranslated content follows a documented policy, and structure changes are explainable. Run the same fixture set in OmegaT with explicitly selected filter options. Initial HouseCat blocker is the canonical dispatch's absent writers, not a benchmark score.

## omegat-scenario-3 (omegat) — lanes L07

Clauses: omegat-scenario-3-1

**P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr. Smith arrived. He left.`, decimals, initials, a quoted sentence, and Japanese `一文です。次です。`. Record default segment boundaries. Add a project-specific abbreviation exception, reopen/reimport and verify it affects only that project. Toggle paragraph mode and check stable reconstruction on export. Pass only when rules, boundaries and translated-unit reconciliation are deterministic through desktop and headless workflows. Retain current English/CJK unit fixtures but add an end-to-end path that proves the production importer calls the configured engine.

## omegat-scenario-4 (omegat) — lanes L07

Clauses: omegat-scenario-4-4

**P1 — Guarantee offline language-specific spelling.** On each supported OS, provision English and French dictionaries, disconnect networking, and open projects with corresponding target locales. Enter known misspellings and a client-specific proper noun; require correct language selection, visible flags, correction suggestions, ignore and learned-word persistence after restart, plus portable project dictionaries. Repeat in a clean user profile to rule out accidental dependence on a preconfigured system browser. Pass requires a documented dictionary source and no network requirement after provisioning; the HTML attribute is only the starting point.

## phrase-scenario-4 (phrase) — lanes L07

Clauses: phrase-scenario-4-1, phrase-scenario-4-4, phrase-scenario-4-6

**Provide a local, mapped document preview for the supported formats that matter most.** Import HTML with a table, emphasis and two identical labels in distinct positions. Edit one label, select each grid segment, and click each rendered label. Acceptance: target preview updates, mappings distinguish the duplicate labels, source/target views work, and the preview works disconnected with local assets. Start with HTML/Markdown; add DOCX only with explicit fidelity limits. The existing preview settings and neighbor text do not meet this scenario. Phrase's preview is also approximate, so pixel-perfect Office emulation is not the acceptance threshold. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS)

## phrase-scenario-5 (phrase) — lanes L06

Clauses: phrase-scenario-5-4

**Support review handoff with revision accountability and optional local LQA.** Translator completes a ten-segment file; a second reviewer changes two segments and annotates one major terminology error. Translator subsequently changes a previously reviewed segment. Acceptance: separate translation/review snapshots, visible differences with author/time, an explicit stale-review conflict, and exportable review report; if LQA is enabled, the configured category/severity weights produce an auditable score. This can be a sequential local project/package workflow with no hosted accounts. Existing statuses and history should be reused, but cannot by themselves preserve stage ownership. Enterprise assignment/notification systems can remain outside scope. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [LQA](https://support.phrase.com/hc/en-us/articles/5709599557020-Language-Quality-Assessment-TMS)

## smartcat-scenario-5 (smartcat) — lanes L07

Clauses: smartcat-scenario-5-1, smartcat-scenario-5-2, smartcat-scenario-5-4, smartcat-scenario-5-6

**Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences. Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable. Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects. Add XLSX/PPTX only after the first promised format completes this loop. Also reopen a supported XLIFF deliverable to check inline tags and states. Smartcat documents Office support with caveats; HouseCat should make similarly bounded format promises. [Formats](https://help.smartcat.com/supported-file-formats/).

## swordfish-scenario-1 (swordfish) — lanes L07, L08

Clauses: swordfish-scenario-1-2, swordfish-scenario-1-3

**Faithful XLIFF return delivery.** Create separate 1.2 and 2.1 fixtures with nested inline codes, IDs, language attributes, notes, untranslated/translated states, two file sections and a skeleton reference. Import, edit one target, export, validate with the appropriate XLIFF schema and re-open in the originating CAT tool. Acceptance: same XLIFF version, languages, file/unit identity, unedited content and metadata; inline codes remain XML elements with preserved references, and the originating tool can generate the translated original. Existing `crates/housecat-core/src/parser/roundtrip_tests.rs:285` checks string/id equality after writing and reparsing synthetic segments; it does not establish this contract.

## swordfish-scenario-2 (swordfish) — lanes L07

Clauses: swordfish-scenario-2-1, swordfish-scenario-2-3

**Configurable XML plus usable document filters.** Prepare a small DITA map with two topics and a custom XML document using a local DTD/catalog, a translatable attribute, inline emphasis and a protected code element; also use a DOCX with a table, hyperlink and bold run. Translate selected text and export native files. Acceptance: only configured text changes, all resources resolve offline, XML remains valid, and DOCX opens with the original structure and formatting. Either implement supported delivery paths or clearly reject unsupported formats before a translator commits work. Dispatch evidence is `crates/housecat-core/src/parser/mod.rs:55` and `:88`.

## trados-scenario-1 (trados) — lanes L07

Clauses: trados-scenario-1-1, trados-scenario-1-4

**Reliable original-format delivery.** Prepare a DOCX with headers, footnotes, tables, hyperlinks, bold/italic spans and embedded non-translatable objects. Import, translate and export DOCX; open it in Word, compare each translatable string and structural object to an approved expected document, and require no repair prompt. Repeat with each format advertised for both import and export. Currently DOCX export is explicitly unsupported.

## trados-scenario-2 (trados) — lanes L06

Clauses: trados-scenario-2-1, trados-scenario-2-2

**Lossless SDLXLIFF and package workflow.** In an actual supported Studio release, create a package containing a multi-file job, a multi-segment trans-unit, inline tags, locked segments, approved/rejected states, comments and project resources. Open in HouseCat, modify one unlocked target, return SDLXLIFF/SDLRPX, and reopen in Studio. Require identical untouched segments and metadata, retained file/package identities, correct tags, successful package reconciliation and successful native target generation. Include no-op import/export as a separate invariant. This is prospective acceptance, not a test performed here.

## transit-scenario-1 (transit) — lanes L07

Clauses: transit-scenario-1-1, transit-scenario-1-3, transit-scenario-1-4

**Native document round trip.** Import a DOCX containing styled runs, a table, header/footer, hyperlink, footnote and image; translate every exposed segment; export DOCX; reopen in Word and compare structure/layout to the original. Pass only if all intended text is translated, nontext parts remain valid and there is no unexplained formatting loss. Repeat for XLSX, PPTX and the specific DTP/XML formats required by target buyers. Current DOCX writer fails before that comparison can happen.

## weblate-scenario-1 (weblate) — lanes L08

Clauses: weblate-scenario-1-1, weblate-scenario-1-2

**Editable, durable plurals (desktop core).** Import a PO with English singular/plural sources and an Arabic `Plural-Forms` header plus six distinct `msgstr[N]` values. Edit all six forms through the product, close and reopen the project, export, and parse with GNU gettext tooling. Pass only if every edited form survives, the formula/header remains valid, progress counts the translated unit correctly, and no form falls back silently to a scalar target. Repeat with initially empty forms. This directly probes `po.rs:191`, `:217`, and `:463`.

## weblate-scenario-2 (weblate) — lanes L08

Clauses: weblate-scenario-2-3

**Schema-preserving software round trips (desktop core).** Import a Chrome messages JSON containing `message`, `description`, and placeholder metadata, plus a separate nested resource with a literal dotted key, number, boolean, and array. Change exactly one translatable string; export. Pass if the application schema and untouched values/types remain intact and the diff contains only the intended translation. Then add explicit fixtures for any advertised i18next/ARB/Format.JS variants. Current flatten/rebuild code predicts failures; parser enum names cannot substitute for these fixtures.

## weblate-scenario-3 (weblate) — lanes L08

Clauses: weblate-scenario-3-2

**Reliable upstream localization loop (local Git integration; optional on-premise automation).** Use a local bare repository as origin and two clones. Import baseline `en.json`/`ja.json`; upstream adds one key, edits one source, and removes one key while HouseCat has one pending target edit. Refresh through the product. Pass if keys reconcile, changed sources receive review treatment, obsolete handling is explicit, and the pending edit survives. Publish to a translation branch; validate its diff. A separately configured on-premise GitLab instance should receive a merge request if that integration is claimed. No public cloud is necessary.

## wordfast-scenario-2 (wordfast) — lanes L07

Clauses: wordfast-scenario-2-1, wordfast-scenario-2-2, wordfast-scenario-2-3

**Complete native document delivery before broad filter claims.** Import a DOCX fixture containing a heading, styled runs, hyperlink, table, image, header/footer and non-ASCII text; translate every extracted segment and export DOCX. Reopen in Word or LibreOffice and require readable translated content, preserved nontranslated relationships/media, and no missing elements or corruption. Extend the same contract to XLSX sheets/formulas and PPTX slides/notes before advertising those formats. Preserve unsupported content or explicitly reject the input before translation begins.

## wordfast-scenario-3 (wordfast) — lanes L06

Clauses: wordfast-scenario-3-2, wordfast-scenario-3-4

**Add interoperable packages.** Have a real Wordfast Pro installation create a two-file package with a TM and glossary. Import in HouseCat, translate, export a return package, and reopen in Pro. Require file identities, tags, languages, target text and required resources to survive. Repeat with an SDLPPX fixture and the documented return workflow. Verify that unrelated local TMs are excluded. Merely opening extracted XLIFF is a failing result for this gate.
