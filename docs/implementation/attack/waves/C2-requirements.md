# Wave C2 requirement digest

The source requirements routed to L06, L07 and L08, quoted from the
requirements ledger. Companion to the C1 digests. The CSV remains the
authority and a routing proposal is not coordinator acceptance.

## L06 — Bilingual formats and real client-package handback (16 requirements)

### cafetran-cap-6 — cafetran
- **User job:** Client bilingual files and packages
- **Source wording:** Client bilingual files and packages | Supports SDLXLIFF, SDLPPX, TTX, MQXLIFF, TXML and XLIFF; SDLPPX can be returned as SDLRPX. Files must be segmented; the originating client tool produces the final native document. [External projects](https://cafetran.freshdesk.com/support/solutions/articles/6000166523-project-file-formats-created-in-other-tools). | **Partial.** XLIFF/SDLXLIFF dispatch exists (`crates/housecat-core/src/parser/mod.rs:54`, `:88`). Package import/return is **missing in inspected format model and dispatch** (`crates/housecat-core/src/models/project.rs:266`, `parser/mod.rs:79`). A Git text-extension classification for MQXLIFF is not a parser. Existing XLIFF round-trip test at `parser/roundtrip_tests.rs:285` does not prove rival metadata/package fidelity.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### cafetran-scenario-3-1 — cafetran
- **User job:** Acceptance scenario 3
- **Source wording:** **Make handback a first-class, validated workflow.** Use a client-created segmented SDLPPX with two SDLXLIFF files, locked segments, comments, inline tags and a reference TM.
- **Match criterion:** **Make handback a first-class, validated workflow.** Use a client-created segmented SDLPPX with two SDLXLIFF files, locked segments, comments, inline tags and a reference TM.
- **Recorded result:** unassessed

### cafetran-scenario-3-2 — cafetran
- **User job:** Acceptance scenario 3
- **Source wording:** Import, translate permitted segments, export SDLRPX, and have the originating tool accept it without repair or loss of unrelated metadata.
- **Match criterion:** Import, translate permitted segments, export SDLRPX, and have the originating tool accept it without repair or loss of unrelated metadata.
- **Recorded result:** unassessed

### cafetran-scenario-3-4 — cafetran
- **User job:** Acceptance scenario 3
- **Source wording:** The current DOCX writer must be completed; bilingual/package support needs explicit versioned fixtures.
- **Match criterion:** The current DOCX writer must be completed; bilingual/package support needs explicit versioned fixtures.
- **Recorded result:** unassessed

### crowdin-scenario-3-2 — crowdin
- **User job:** Acceptance scenario 3
- **Source wording:** Selecting either segment must highlight only its region; package/reopen the project offline and retain the association.
- **Match criterion:** Selecting either segment must highlight only its region; package/reopen the project offline and retain the association.
- **Recorded result:** unassessed

### memoq-cap-8 — memoq
- **User job:** Bilingual and package handoff
- **Source wording:** Bilingual and package handoff | Translator pro supports bilingual RTF/Word/XLIFF, memoQ XLIFF exchange, and package/server task context. [Projects and export](https://docs.memoq.com/current/en/Workspace/project-home-translations-tpro.html) | `src-tauri/src/commands/file.rs:493` writes XLIFF/SDLXLIFF. `crates/housecat-core/src/parser/mod.rs:157` projects segments with `state: None`, empty notes and no languages. No memoQ package importer/returner found; an `mqxliff` Git extension entry is not format support. | **Partial**: generic bilingual output; native memoQ handoff **missing/unverified**, with metadata loss visible in the projection.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### memoq-scenario-1-2 — memoq
- **User job:** Acceptance scenario 1
- **Source wording:** Fixture: an XLSX game sheet with ID, speaker, JP, EN, comments, formulas and an untouched language; a DOCX with inline formatting; a memoQ-produced bilingual document with locks/status/comments.
- **Match criterion:** Fixture: an XLSX game sheet with ID, speaker, JP, EN, comments, formulas and an untouched language; a DOCX with inline formatting; a memoQ-produced bilingual document with locks/status/comments.
- **Recorded result:** unassessed

### phrase-scenario-5-4 — phrase
- **User job:** Acceptance scenario 5
- **Source wording:** This can be a sequential local project/package workflow with no hosted accounts.
- **Match criterion:** This can be a sequential local project/package workflow with no hosted accounts.
- **Recorded result:** unassessed

### smartcat-cap-1 — smartcat
- **User job:** Bilingual CAT editing
- **Source wording:** Bilingual CAT editing | Editor combines source/target segments, resource matches, confirmation, QA, comments and revision tabs. [Editor guide](https://help.smartcat.com/editor-functionalities-overview/) | **Implemented, runtime unverified:** editor view and confirmation store paths at `src/components/views/EditorView.tsx:190` and `src/stores/editorStore.ts:429`. Existing `src/stores/editorStore.test.ts:15` mocks confirmation and tests navigation; it does not establish a complete backend workflow.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### trados-cap-3 — trados
- **User job:** SDLPPX/SDLRPX packages
- **Source wording:** SDLPPX/SDLRPX packages | Studio opens project packages and creates/opens return packages; packaging is an established handoff workflow. [Official walkthrough](https://www.trados.com/jp/blog/using-project-return-packages/). | `crates/housecat-core/src/parser/mod.rs:54` and `src-tauri/src/commands/file.rs:492` enumerate file handling. Searches for `sdlppx`, `sdlrpx`, `sdltm` in `crates` and `src` found no handlers. | **Missing in inspected source.** Package contents, identity and return reconciliation need explicit implementation. Native SDLTM ingestion is also absent; TMX exchange is a separate route.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### trados-scenario-2-1 — trados
- **User job:** Acceptance scenario 2
- **Source wording:** **Lossless SDLXLIFF and package workflow.** In an actual supported Studio release, create a package containing a multi-file job, a multi-segment trans-unit, inline tags, locked segments, approved/rejected states, comments and project resources.
- **Match criterion:** **Lossless SDLXLIFF and package workflow.** In an actual supported Studio release, create a package containing a multi-file job, a multi-segment trans-unit, inline tags, locked segments, approved/rejected states, comments and project resources.
- **Recorded result:** unassessed

### trados-scenario-2-2 — trados
- **User job:** Acceptance scenario 2
- **Source wording:** Open in HouseCat, modify one unlocked target, return SDLXLIFF/SDLRPX, and reopen in Studio.
- **Match criterion:** Open in HouseCat, modify one unlocked target, return SDLXLIFF/SDLRPX, and reopen in Studio.
- **Recorded result:** unassessed

### transit-cap-9 — transit
- **User job:** Project packages
- **Source wording:** Project packages | Professional creates/distributes projects; Freelance Pro and Professional process PPF, memoQ, SDLPPX and XLIFF according to STAR America. SP18 additionally documents Phrase MXLIFF. [Professional](https://www.transitnxt.net/product/transit-nxt-professional/), [Freelance Pro](https://www.transitnxt.net/product/transit-nxt-freelance-pro/), [SP18](https://www.star-deutschland.net/transit-nxt-service-pack-18-smarte-funktionen-fuer-uebersetzungsworkflows-jetzt-verfuegbar/) | **Missing in inspected dispatch**: no PPF/TPF/SDLPPX container handling (`crates/housecat-core/src/parser/mod.rs:55`, `:87`). SDLXLIFF support is present but is not SDLPPX/SDLRPX package interoperability. Project CRUD/pretranslation commands do not establish packing, recipient assignment or handback merging (`src-tauri/src/commands/project.rs:17`).
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### wordfast-cap-10 — wordfast
- **User job:** Package exchange
- **Source wording:** Package exchange | Pro documents package import/export and SDL packages; multilingual packages are advertised. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm), [Product](https://www.wordfast.com/products/wordfast_pro) | **Missing.** Inspection of `src-tauri/src/commands/file.rs:45` and `crates/housecat-core/src/parser/mod.rs:54` shows ordinary file parsing, not GLP or SDLPPX handling. Searches found no package import/export service. SDLXLIFF support must not be represented as SDL package support.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### wordfast-scenario-3-2 — wordfast
- **User job:** Acceptance scenario 3
- **Source wording:** Import in HouseCat, translate, export a return package, and reopen in Pro.
- **Match criterion:** Import in HouseCat, translate, export a return package, and reopen in Pro.
- **Recorded result:** unassessed

### wordfast-scenario-3-4 — wordfast
- **User job:** Acceptance scenario 3
- **Source wording:** Repeat with an SDLPPX fixture and the documented return workflow.
- **Match criterion:** Repeat with an SDLPPX fixture and the documented return workflow.
- **Recorded result:** unassessed

## L07 — Office, publishing and general document target delivery (27 requirements)

### cafetran-cap-7 — cafetran
- **User job:** Native documents and external editing
- **Source wording:** Native documents and external editing | Advertises Office and other document formats; external-editor binding synchronizes the translation and can accept/advance on save. [Formats](https://www.cafetran.com/), [external editors](https://cafetran.freshdesk.com/support/solutions/articles/6000162841-target-segment-editors). | **Partial for documents; external-editor parity unverified.** HouseCat parses DOCX (`parser/mod.rs:58`), but its writer explicitly errors and suggests XLIFF (`crates/housecat-core/src/parser/docx.rs:177`). The canonical writer does not support DOCX/XLSX (`parser/mod.rs:88`). Reviewed `TargetEditor.tsx` uses an in-app textarea; external-editor binding was not established.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### cafetran-scenario-3-3 — cafetran
- **User job:** Acceptance scenario 3
- **Source wording:** Separately import a DOCX with styled runs, a table, header/footer and hyperlink, then export an editable translated DOCX preserving layout structure.
- **Match criterion:** Separately import a DOCX with styled runs, a table, header/footer and hyperlink, then export an editable translated DOCX preserving layout structure.
- **Recorded result:** unassessed

### memoq-cap-7 — memoq
- **User job:** Office and game spreadsheets
- **Source wording:** Office and game spreadsheets | Desktop imports configurable bilingual Excel/CSV with comments and context IDs. Multi-target combined export requires project-manager licensing. [Spreadsheet filter](https://docs.memoq.com/current/en/Workspace/multilingual-excel-and-delimit.html) | `crates/housecat-core/src/parser/mod.rs:61` dispatches DOCX import but no XLSX import; `:99` has no DOCX/XLSX writer. `parser/csv.rs:54` provides source/target/ID/speaker/context/length columns. `models/project.rs:22` has one target language. | **Partial**: CSV foundation; XLSX and DOCX delivery **missing** in canonical dispatch. Do not attribute multi-target PM features to standalone translator pro.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### memoq-scenario-1-1 — memoq
- **User job:** Acceptance scenario 1
- **Source wording:** **Make delivered files survive the complete workflow.** Add reliable XLSX/DOCX write-back and a declared, tested memoQ exchange contract.
- **Match criterion:** **Make delivered files survive the complete workflow.** Add reliable XLSX/DOCX write-back and a declared, tested memoQ exchange contract.
- **Recorded result:** unassessed

### omegat-scenario-1-1 — omegat
- **User job:** Acceptance scenario 1
- **Source wording:** **P0 — Produce usable documents, not just extracted text.** Create a DOCX containing styled paragraphs, a table, hyperlink, image, header/footer and footnote; an XLSX containing text, formulas and multiple sheets; a PPTX containing notes and master text; an ODT and HTML file containing inline markup.
- **Match criterion:** **P0 — Produce usable documents, not just extracted text.** Create a DOCX containing styled paragraphs, a table, hyperlink, image, header/footer and footnote; an XLSX containing text, formulas and multiple sheets; a PPTX containing notes and master text; an ODT and HTML file containing inline markup.
- **Recorded result:** unassessed

### omegat-scenario-3-1 — omegat
- **User job:** Acceptance scenario 3
- **Source wording:** **P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr.
- **Match criterion:** **P1 — Wire deterministic project segmentation into import.** Import plain text and DOCX with `Dr.
- **Recorded result:** unassessed

### omegat-scenario-4-4 — omegat
- **User job:** Acceptance scenario 4
- **Source wording:** Pass requires a documented dictionary source and no network requirement after provisioning; the HTML attribute is only the starting point.
- **Match criterion:** Pass requires a documented dictionary source and no network requirement after provisioning; the HTML attribute is only the starting point.
- **Recorded result:** unassessed

### phrase-scenario-4-1 — phrase
- **User job:** Acceptance scenario 4
- **Source wording:** **Provide a local, mapped document preview for the supported formats that matter most.** Import HTML with a table, emphasis and two identical labels in distinct positions.
- **Match criterion:** **Provide a local, mapped document preview for the supported formats that matter most.** Import HTML with a table, emphasis and two identical labels in distinct positions.
- **Recorded result:** unassessed

### phrase-scenario-4-4 — phrase
- **User job:** Acceptance scenario 4
- **Source wording:** Start with HTML/Markdown; add DOCX only with explicit fidelity limits.
- **Match criterion:** Start with HTML/Markdown; add DOCX only with explicit fidelity limits.
- **Recorded result:** unassessed

### phrase-scenario-4-6 — phrase
- **User job:** Acceptance scenario 4
- **Source wording:** Phrase's preview is also approximate, so pixel-perfect Office emulation is not the acceptance threshold. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS)
- **Match criterion:** Phrase's preview is also approximate, so pixel-perfect Office emulation is not the acceptance threshold. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS)
- **Recorded result:** unassessed

### smartcat-scenario-5-1 — smartcat
- **User job:** Acceptance scenario 5
- **Source wording:** **Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences.
- **Match criterion:** **Finish the ordinary document delivery path.** Start with a DOCX containing styled text, a hyperlink, table, and repeated sentences.
- **Recorded result:** unassessed

### smartcat-scenario-5-2 — smartcat
- **User job:** Acceptance scenario 5
- **Source wording:** Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable.
- **Match criterion:** Import, translate, confirm, export back to DOCX, reopen it, and verify source content has been replaced while structure and formatting remain usable.
- **Recorded result:** unassessed

### smartcat-scenario-5-4 — smartcat
- **User job:** Acceptance scenario 5
- **Source wording:** Add XLSX/PPTX only after the first promised format completes this loop.
- **Match criterion:** Add XLSX/PPTX only after the first promised format completes this loop.
- **Recorded result:** unassessed

### smartcat-scenario-5-6 — smartcat
- **User job:** Acceptance scenario 5
- **Source wording:** Smartcat documents Office support with caveats
- **Match criterion:** Smartcat documents Office support with caveats
- **Recorded result:** unassessed

### swordfish-cap-6 — swordfish
- **User job:** Generic XML, DITA and catalogs
- **Source wording:** Generic XML, DITA and catalogs | Supports generic XML, DITA and DocBook; configurable translatable elements/attributes and OASIS catalog resolution. [Formats](https://maxprograms.com/manuals/swordfish/en/file_formats.html), [XML settings](https://maxprograms.com/manuals/swordfish/en/xmlFilterSettings.html) | **Missing generic XML:** `crates/housecat-core/src/parser/mod.rs:70` rejects generic XML except recognized Android strings files. No generic XML/DITA filter is registered in `:3`. | HouseCat cannot presently replace Swordfish for custom XML vocabulary workflows. Android/ResX support is a narrower capability.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### swordfish-scenario-1-3 — swordfish
- **User job:** Acceptance scenario 1
- **Source wording:** Acceptance: same XLIFF version, languages, file/unit identity, unedited content and metadata; inline codes remain XML elements with preserved references, and the originating tool can generate the translated original.
- **Match criterion:** Acceptance: same XLIFF version, languages, file/unit identity, unedited content and metadata; inline codes remain XML elements with preserved references, and the originating tool can generate the translated original.
- **Recorded result:** unassessed

### swordfish-scenario-2-1 — swordfish
- **User job:** Acceptance scenario 2
- **Source wording:** **Configurable XML plus usable document filters.** Prepare a small DITA map with two topics and a custom XML document using a local DTD/catalog, a translatable attribute, inline emphasis and a protected code element; also use a DOCX with a table, hyperlink and bold run.
- **Match criterion:** **Configurable XML plus usable document filters.** Prepare a small DITA map with two topics and a custom XML document using a local DTD/catalog, a translatable attribute, inline emphasis and a protected code element; also use a DOCX with a table, hyperlink and bold run.
- **Recorded result:** unassessed

### swordfish-scenario-2-3 — swordfish
- **User job:** Acceptance scenario 2
- **Source wording:** Acceptance: only configured text changes, all resources resolve offline, XML remains valid, and DOCX opens with the original structure and formatting.
- **Match criterion:** Acceptance: only configured text changes, all resources resolve offline, XML remains valid, and DOCX opens with the original structure and formatting.
- **Recorded result:** unassessed

### trados-scenario-1-1 — trados
- **User job:** Acceptance scenario 1
- **Source wording:** **Reliable original-format delivery.** Prepare a DOCX with headers, footnotes, tables, hyperlinks, bold/italic spans and embedded non-translatable objects.
- **Match criterion:** **Reliable original-format delivery.** Prepare a DOCX with headers, footnotes, tables, hyperlinks, bold/italic spans and embedded non-translatable objects.
- **Recorded result:** unassessed

### trados-scenario-1-4 — trados
- **User job:** Acceptance scenario 1
- **Source wording:** Currently DOCX export is explicitly unsupported.
- **Match criterion:** Currently DOCX export is explicitly unsupported.
- **Recorded result:** unassessed

### transit-scenario-1-1 — transit
- **User job:** Acceptance scenario 1
- **Source wording:** **Native document round trip.** Import a DOCX containing styled runs, a table, header/footer, hyperlink, footnote and image; translate every exposed segment; export DOCX; reopen in Word and compare structure/layout to the original.
- **Match criterion:** **Native document round trip.** Import a DOCX containing styled runs, a table, header/footer, hyperlink, footnote and image; translate every exposed segment; export DOCX; reopen in Word and compare structure/layout to the original.
- **Recorded result:** unassessed

### transit-scenario-1-3 — transit
- **User job:** Acceptance scenario 1
- **Source wording:** Repeat for XLSX, PPTX and the specific DTP/XML formats required by target buyers.
- **Match criterion:** Repeat for XLSX, PPTX and the specific DTP/XML formats required by target buyers.
- **Recorded result:** unassessed

### transit-scenario-1-4 — transit
- **User job:** Acceptance scenario 1
- **Source wording:** Current DOCX writer fails before that comparison can happen.
- **Match criterion:** Current DOCX writer fails before that comparison can happen.
- **Recorded result:** unassessed

### wordfast-cap-9 — wordfast
- **User job:** Native file filters and delivery
- **Source wording:** Native file filters and delivery | Pro lists Office, InDesign, FrameMaker, HTML/XML and Windows PDF support. [Product](https://www.wordfast.com/products/wordfast_pro) | **Partial; major delivery gap.** `crates/housecat-core/src/parser/mod.rs:54` dispatches DOCX import and multiple localization/subtitle parsers, but `:88` has no DOCX writer, and `parser/docx.rs:177` explicitly rejects writing. XLSX/PPTX/IDML/PDF lack dispatch; generic XML explicitly fails at `parser/mod.rs:74`. `src-tauri/src/commands/file.rs:492` offers selected translated formats, not native DOCX output.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### wordfast-scenario-2-1 — wordfast
- **User job:** Acceptance scenario 2
- **Source wording:** **Complete native document delivery before broad filter claims.** Import a DOCX fixture containing a heading, styled runs, hyperlink, table, image, header/footer and non-ASCII text; translate every extracted segment and export DOCX.
- **Match criterion:** **Complete native document delivery before broad filter claims.** Import a DOCX fixture containing a heading, styled runs, hyperlink, table, image, header/footer and non-ASCII text; translate every extracted segment and export DOCX.
- **Recorded result:** unassessed

### wordfast-scenario-2-2 — wordfast
- **User job:** Acceptance scenario 2
- **Source wording:** Reopen in Word or LibreOffice and require readable translated content, preserved nontranslated relationships/media, and no missing elements or corruption.
- **Match criterion:** Reopen in Word or LibreOffice and require readable translated content, preserved nontranslated relationships/media, and no missing elements or corruption.
- **Recorded result:** unassessed

### wordfast-scenario-2-3 — wordfast
- **User job:** Acceptance scenario 2
- **Source wording:** Extend the same contract to XLSX sheets/formulas and PPTX slides/notes before advertising those formats.
- **Match criterion:** Extend the same contract to XLSX sheets/formulas and PPTX slides/notes before advertising those formats.
- **Recorded result:** unassessed

## L08 — Software/game formats, editable plurals and ICU (8 requirements)

### crowdin-scenario-2-5 — crowdin
- **User job:** Acceptance scenario 2
- **Source wording:** This specifically catches stale PO properties overriding the edited target.
- **Match criterion:** This specifically catches stale PO properties overriding the edited target.
- **Recorded result:** unassessed

### swordfish-scenario-1-2 — swordfish
- **User job:** Acceptance scenario 1
- **Source wording:** Import, edit one target, export, validate with the appropriate XLIFF schema and re-open in the originating CAT tool.
- **Match criterion:** Import, edit one target, export, validate with the appropriate XLIFF schema and re-open in the originating CAT tool.
- **Recorded result:** unassessed

### weblate-cap-4 — weblate
- **User job:** GNU gettext plural editing
- **Source wording:** GNU gettext plural editing | Separate target-language plural fields are shown according to the configured plural formula. [Translator guide](https://docs.weblate.org/en/latest/user/translating.html#plurals) | **Partial, serious correctness risk.** `crates/housecat-core/src/parser/po.rs:187` preserves `msgid_plural`; `:191` stores each `msgstr_N` as a property, while `:217` sets the sole target from singular `msgstr`. `:463` exports stored plural properties ahead of the scalar target. `crates/housecat-core/src/models/segment.rs:24` offers one target string. `po.rs:555` tests singular/context parsing but does not establish editable plural round trips. A normal target edit can leave preserved plural translations unchanged on export; runtime reproduction remains unverified.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### weblate-cap-5 — weblate
- **User job:** Format breadth and developer schemas
- **Source wording:** Format breadth and developer schemas | Dedicated formats include PO, Android, RESX, i18next variants, ARB, Format.JS, and others; plural support and metadata preservation depend on the particular format. [Format documentation](https://docs.weblate.org/en/latest/formats.html) | **Partial.** `crates/housecat-core/src/parser/mod.rs:54` dispatches PO, JSON, YAML, Android XML, RESX, Properties, XLIFF, and other formats. This is substantial breadth. However, `crates/housecat-core/src/parser/json_i18n.rs:43` flattens JSON, `:61` extracts Chrome `message` values, and `:127` rebuilds a generic nested object. The writer does not restore the Chrome wrapper; `:75` turns non-string values into strings. The enum at `:20` is not evidence of complete i18next semantics. No dedicated ARB/Format.JS/Fluent dispatch was found.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
- **Recorded result:** unassessed

### weblate-scenario-1-1 — weblate
- **User job:** Acceptance scenario 1
- **Source wording:** **Editable, durable plurals (desktop core).** Import a PO with English singular/plural sources and an Arabic `Plural-Forms` header plus six distinct `msgstr[N]` values.
- **Match criterion:** **Editable, durable plurals (desktop core).** Import a PO with English singular/plural sources and an Arabic `Plural-Forms` header plus six distinct `msgstr[N]` values.
- **Recorded result:** unassessed

### weblate-scenario-1-2 — weblate
- **User job:** Acceptance scenario 1
- **Source wording:** Edit all six forms through the product, close and reopen the project, export, and parse with GNU gettext tooling.
- **Match criterion:** Edit all six forms through the product, close and reopen the project, export, and parse with GNU gettext tooling.
- **Recorded result:** unassessed

### weblate-scenario-2-3 — weblate
- **User job:** Acceptance scenario 2
- **Source wording:** Pass if the application schema and untouched values/types remain intact and the diff contains only the intended translation.
- **Match criterion:** Pass if the application schema and untouched values/types remain intact and the diff contains only the intended translation.
- **Recorded result:** unassessed

### weblate-scenario-3-2 — weblate
- **User job:** Acceptance scenario 3
- **Source wording:** Import baseline `en.json`/`ja.json`; upstream adds one key, edits one source, and removes one key while HouseCat has one pending target edit.
- **Match criterion:** Import baseline `en.json`/`ja.json`; upstream adds one key, edits one source, and removes one key while HouseCat has one pending target edit.
- **Recorded result:** unassessed
