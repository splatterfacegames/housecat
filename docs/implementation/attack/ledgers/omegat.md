# OmegaT rival ledger proposal

L01-03 authoring from integration base `30bca26`, branch `attack/ledger-omegat`, using the accepted CafeTran v2.1 column schemas and independent acceptance decision. This is a historical-source proposal for independent L00/L15 review. All gates and cases remain `unassessed`, all fixtures `specified-not-materialized`, and dispatch `pending-L00-L15`. There are no product observations or match/exceed claims.

The owned artifacts are in [the OmegaT ledger directory](../../../../tests/acceptance/competitive/rival-ledgers/omegat): `gates.csv`, `cases.csv`, `applicability.csv`, `source-map.csv`, `source-lock.json`, `validate.py`, and reproducible authoring recipe `author.py`. The recipe reads the accepted pilot only for its column order. The validator is standard-library-only and resolves the repository from the deeper rival directory with `HERE.parents[4]`.

## Source reconciliation

Read ATTACK_PLAN, MATCH_PLAN, the complete frozen [OmegaT report](../../../competitive/omegat.md), all matching inventory records including their full parent/context fields, the v2.1 contract, pilot CSVs/validator, and [independent v2.1 acceptance](../../../acceptance/competitive/2026-09-08-cafetran-v21-acceptance.md). No fresh vendor facts, package acquisition, external messages, product edits, Cargo or dependency installation were used.

All **38 original IDs** are retained verbatim: ten capabilities and 28 scenario fragments. `source-map.csv` maps them many-to-many to real jobs. Original inventory text is never repaired in place. In particular, `omegat-scenario-3-1/2/3` split the literal `Dr. Smith arrived. He left.`; the complete scenario is also retained as `omegat-scenario-3-full-context`, and the actual fixture reconstructs that full string. Five complete parent-scenario contextual IDs retain the whole conjunctions. Ten additional baseline-context IDs retain historical inspection evidence, rather than claiming the same code paths work or fail today.

| Frozen source | Required jobs and ownership |
| --- | --- |
| cap-1, cap-10 | O03 release source/license/reproducible-build evidence; O04 offline solo use; O01 actual Windows/macOS/Linux installation paths and O02 portable restore. L14 owns operations. OmegaT's Java distribution is retained as distribution context, without requiring HouseCat to use Java. |
| cap-2 | T01 reference TMX and writable `project_save.tmx`; T02 supported bilingual reference reuse; T03 source/target concordance; T05 complete export and T06 clean consumer reimport. T09 retains the unknown supported bilingual dialect/filter inventory. L04 owns TM operations; L09 owns reference ingestion, with L06 support for dialects. |
| cap-3 and qualified paragraph 1 | T04 separately exercises neighbor-based and identifier-based alternate translations plus fuzzy queries; T08 tests explicit speaker/phase selection and false exclusions. L04/L12 own the respective jobs. M-retrieval and M-linguistic measure outcomes; incompatible 101/102 scores prove no superiority. |
| cap-4 | G01/G02/G03 are distinct TSV, CSV and TBX 2 migration jobs, each with lookup, edit, export and OmegaT reopen. G04 is writable project glossary maintenance; G05 is English/French inflection with literal and negative controls. L05 owns these. |
| cap-5 | S01 production importer boundary selection; S02 global/project rules and malformed-rule rejection; S03 paragraph reconstruction; S04 durable translation reconciliation; S05 SRX exchange under explicit plan authority. L09 owns segmentation, L02 owns reconciliation. The report does **not** establish OmegaT SRX interchange. |
| cap-6 | Q01 dictionary provisioning/custom location and target locale; Q02 correction; Q03 explicit project ignore; Q04 durable learn/remove; Q05 portable project dictionary. L03 owns language behavior, L14 provisioning/restore and L11 native UI. |
| cap-7 | R01 independent source/target direction; R02 navigation, selection/replacement, delete/undo, tags, clipboard and export/reimport; R03 bidi insertion/visualization. L11 owns native editing, with L02/L06 support. |
| cap-8 | D01 DOCX, D02 XLSX, D03 PPTX, D04 ODT and D05 HTML each require native target delivery with preserved structure and explicit extraction policy. L07 owns writers, L06 preservation support. D06 retains unnamed formats, the full ODF family, filter controls and any plugin provenance as open scope. |
| cap-9 | H01 synchronizes project TM; H02 synchronizes writable glossary; H03 preserves and resolves competing edits; H04 inspects/restores local history; H05 enforces actual project/resource authority. Each has Git and SVN strata. L13 owns synchronization and service authority, with L02/L04/L05 support. |
| scenario 1, all five fragments | D01–D05 retain styled paragraphs, table, hyperlink, image, header/footer/footnote, spreadsheet formula/multiple sheets, slide notes/master text, and ODT/HTML inline markup. No-op, one edit, and **every exposed unit translated** are separate cases. Default and include-optional filters must be bound to actual settings before observation. Native open without repair, placement, formulas/assets/relationships, untranslated policy and explained structure differences are mandatory. The historical absent-writer comment remains evidence context. |
| scenario 2, all seven fragments | T05/T06 preserve the original **100,005** uniquely identifiable TU workload, supplementary Unicode, inline tags, dates and voice subset, each user route and both clean consumers. G01/G03 preserve the exact TSV/TBX 2 migration job including comments/languages; G05 adds plural recognition; T07 and O02 separate client delivery from complete owner backup. The historical fixed cap/empty properties are not current runtime proof. |
| scenario 3, all eight fragments | S01 uses full English/decimal/initial/quoted/Japanese strings in text and DOCX. Every common-rule boundary is explicit, including P2 quotation handling and retained separator whitespace. S02 changes only P for `Dr.` and both P/Q for a global initials rule. S03 reconstructs paragraphs. S04 preserves unchanged target IDs/locks and recoverable split history through reimport/undo. Each runs desktop/CLI/MCP; engine unit fixtures remain supplemental to real import. |
| scenario 4, all four fragments | Q01–Q05 each retain Windows/macOS/Linux × English/French × clean/existing-profile observations. The fixture specifies `teh→the`, `bonjor→bonjour`, and client word `AcmeRotor`; actual dictionary source/license/version and ignore semantics stay visible. No browser spelling attribute or preconfigured profile counts as native offline proof. |
| scenario 5, all four fragments | R01–R03 retain Arabic and Hebrew on each OS. R02 has a separate row for every operation and logical/tag comparisons, with actual U+200F. R03 separately inserts/undoes U+200E and toggles markers without text mutation. A qualified native reader must assess visual caret/selection; detection tests cannot substitute. |
| qualified paragraphs 2–3 | A01 retains documented OmegaT command-line user jobs. A02/A03 retain HouseCat's reported local/optional cloud provider choice as concrete destination, cancellation, stale-result and recovery jobs, while OmegaT provider/plugin support stays unknown. O01/O02/O04 and H01–H03 retain complete project-folder/database resource migration, runtime/dictionary packaging, offline restore and defined synchronization. No live SQLite sharing or binary database merge is accepted. |
| Evidence limits and introduction | Exact `omegat-report-evidence-limits` and `omegat-report-version-scope` edges attach to all affected gates. The 6.1.1 download/6.1.0 manual mismatch, unexecuted tests/network traces, bounded search absence, uninspected extensions and unsupported blanket claims remain explicit. |
| Superseding plan extensions | R04 adds native Japanese IME/popup cases; S05 preserves required SRX work without inventing a rival fact. Eighteen metric gates preserve measurement obligations; plan-sourced labels distinguish these from historical capability claims. |

Additional report paragraphs have stable contextual IDs `omegat-report-qualified-1/2/3`. There is no footer or deployment clause hidden in a context-only row that removes its implementation job. The unenumerated format and reference sets remain required scope-resolution gates; successful known formats cannot close them.

## Fixtures, cases and unresolved applicability

The current diagnostic totals are 64 gates: **44 implementation**, **18 metric**, and **2 scope-resolution**; 1,415 declared observation cohorts, 18 applicability profiles and 348 source-map edges. A cohort can contain the explicitly specified repeated trials and conjunctive predicates. These numbers count a proposal, not tests run or complete edition coverage.

The five career sizes are 1,000, 100,000, **100,005**, 1,000,000 and 10,000,000 TUs. The first two satisfy smaller plan workloads; 100,005 preserves the original OmegaT scenario; the larger sets preserve programme scalability targets. T03/T05/T06 each enumerate size × desktop/CLI/MCP. `late_id`, `last_id` and cardinality bind to N; only N greater than 100,000 proves retrieval beyond that position. Metrics preserve those dimensions through exact source-case links and separate cold/warm/query-family and visible-segment matrices. A large run cannot substitute for the original smaller case.

The document fixtures specify actual text and expected translations, package members, formula `B1*2`, expected value 84, notes/master text, markup, assets, and relationships. Every format has 2 filter settings × 3 edit states × 3 adapters. “Include optional” is a specified extraction policy, **not a claimed OmegaT option name**; actual option names/values and supported fields must be frozen before the test. ODT is the named source scenario; D06 separately prevents it from erasing the broader ODF/other-format claim. An OmegaT-supported bilingual reference has concrete A/B data but an unknown dialect; T09 cannot close until the native fixture and whole supported-dialect set are identified.

No plugin or native package support is invented. The report's warning about uninspected extensions is preserved. D06/T09 and per-format/resource/provider profiles require built-in/filter/plugin provenance, versions and licenses when a selected workflow needs them. A generic XLIFF success cannot stand in for an unknown native package or bilingual reference dialect.

Explicit unresolved facts are:

- Actual OmegaT runtime build and interpretation of the historical download/manual mismatch; precise OS/architecture/runtime and release/source manifests.
- Native Word, Excel, PowerPoint, LibreOffice and browser producer/consumer builds, format dialects, actual extraction options, hashes and redistribution rights.
- Full unnamed document/ODF inventory and supported bilingual-reference dialects; filter/plugin provenance, versions, dependencies and entitlement where applicable.
- TMX extension mappings and unsupported voice/context/provenance conversions. A warning is visible evidence but cannot pass declared preservation while an expected field remains unresolved.
- TSV/CSV encodings/quoting and TBX 2 dialect mappings, language/comment retention in actual OmegaT reopens, and inflection dictionary/model support.
- Actual vendor segmentation defaults and regex behavior, project/global precedence, and the explicitly unestablished OmegaT SRX exchange route. Common-rule expected boundaries are already concrete; unknown defaults are recorded separately.
- English/French offline dictionary sources, versions/licenses, custom paths and actual OmegaT ignore/learn scope. The HouseCat project-ignore fixture declares its intended scope instead of silently accepting an observed different behavior.
- Native RTL caret/selection and control display, Japanese IME, keyboard layout and assistive technology builds on the three OSes.
- Git/SVN client/server versions, actual OmegaT conflict/auth/permission behavior and resource synchronization protocol; on-prem infrastructure and 2/5/25-client access.
- OmegaT equivalent local/cloud provider/plugin identities, entitlement/model/destination comparability and actual egress. HouseCat's reported DeepL/OpenAI/Ollama modules alone supply no comparative quality proof.
- Clean platform images, signing/release artifacts, native producers, held-out licensed data, qualified operators/raters, pre-outcome power analysis, hardware/settings and prices. All implementation contract versions remain to be bound.

## Metric registration and typed state graph

The eighteen distinct families are task time, retrieval, latency, file correctness, resource fidelity, terminology, QA, linguistic/voice/MT quality, recovery, team operations, privacy, installation, resource use, accessibility, interoperability, automation, onboarding and complete cost. Their numerical thresholds are proposed engineering acceptance targets under ATTACK_PLAN/MATCH_PLAN, not historical OmegaT measurements. They require L00/L15 protocol review and a frozen dataset before comparative outcomes are collected. Threshold changes require a new preregistration and independent dataset, never retrospective relaxation.

Machine pairs use the same physical reference hardware, release builds and configuration. Windows/Linux target 8 logical cores, 16 GiB and NVMe; macOS targets Apple Silicon/16 GiB; team service targets 8 cores/32 GiB on controlled LAN. Exact hardware, firmware, OS, dictionaries/rules, corpus/gold hashes, filters, cache reset and model/provider versions remain manifest prerequisites. Report model memory/time separately and as total workflow cost. No timings are pooled across platforms, languages, producer/filter/format, resource size, adapter, cache, provider or deployment.

Human tasks use at least 12 qualified operators per applicable language, equal 30-minute training, counterbalanced product order and three reset repetitions. Each operator supplies a median of three per-product times; paired operator ratios are aggregated across operators. Bootstrap uses 10,000 paired resamples, seed 20260908 and 95% percentile intervals. The initial pilot determines any larger sample required for 80% power at alpha 0.05 with multiplicity correction before comparative outcomes. Repeated sentences and clicks do not become extra independent operators. Failed/incomplete jobs and repair time remain in the data. Zero or unresolved rival timing denominators block comparison.

Retrieval uses a frozen 100-query pack, separately adjudicated by two translators: 40 exact/context, 30 fuzzy and 30 concordance queries including planted late/last entries. It reports every size/cache/query-family stratum and keeps empty-gold denominators blocked. Latency uses 30 paired 100-query blocks with nearest-rank quantiles; cold restarts per query and warm priming are explicit. Resource use records 30 paired starts for every N × 1k/10k/100k visible-segment tuple, complete CAT memory/disk and 10 MB import.

Terminology retains 100 positive/negative sentences with morphology, literal/case boundaries and three-language controls, plus two-linguist pre-outcome adjudication. QA retains 200 balanced defect/clean units with tag, spelling, terminology, Japanese, RTL and combining-character controls, versioned rules/dictionaries and independent disagreement resolution. These broadened measurement corpora are programme obligations, not claims that the OmegaT report established each check. The correction-time protocol times the same full gold corpus, including clean negatives, with residual/introduced-error recording and paired operator aggregation. Missing actual rival checks remain visible.

Linguistic evaluation uses 120 held-out lines per pair, balanced technical and formal/casual dialogue, three blinded qualified raters and anchored adequacy/fluency/voice judgments. MT comparisons use the same available model/provider, input, prompt, terminology/context and budget; unavailable equivalent local support remains unassessed. No LLM-only quality oracle is used. Recovery retains 1,000 forced interruption cycles per OS plus repeated source-workflow faults; release acceptance retains 100-hour native soaks. These are protocols, not tests executed here.

Cost preserves the original reference controls: 100,000 source words/month, ten projects, two users; separate desktop-only, LAN-team, local-MT and consented-cloud-MT strata; license/date, API tokens including zero, measured energy, backup storage and administration at a preregistered hourly rate; 36-month hardware amortization; prices and quantities frozen before runs. The OmegaT target is the plan's 25% three-year complete-cost reduction, with energy/labor ±20% sensitivity and repeated workload uncertainty. A free desktop license does not imply zero workflow cost.

Every prerequisite edge uses `for_state`, `branch`, `gate_id`, `required_state` and exact nonempty `case_ids`. A gate must independently reach the stated state and the selected case subset must substantiate that threshold; an unrelated passing case cannot substitute. These edges govern acceptance, not permission to acquire fixtures or implement independent jobs.

| Consumer transition | Evidence required |
| --- | --- |
| Every metric exceeded | Its own matched state, all exact evidence cases. |
| Interoperability matched | File-correctness **matched**. No timing gain is part of this match predicate. |
| File-correctness exceeded | Interoperability **exceeded**, its separately observed 20% safe-handoff improvement and confidence rule; fidelity stays perfect. |
| Resource-fidelity exceeded | Task-time **exceeded** on exactly the T05/T06/G01/G02/G03/G04 export/reimport/maintenance cohorts. |
| Retrieval exceeded, ceiling branch | Both products at zero incorrect suggestions and full recall, plus task-time **exceeded** on exact T03/T08 reuse cohorts. |
| Resource use matched | Retrieval and latency **matched**, so memory reduction cannot hide recall or interaction-budget loss. |
| Privacy exceeded | Installation **matched**, plus privacy's own measured setup/migration improvement; zero unintended egress remains mandatory. |

Binary zero-loss/fidelity/egress and other ceiling predicates remain parity. A separate measured advantage and its typed prerequisites are required for superiority. The state graph is acyclic even though file/handoff gate names alone appear mutually dependent.

## Verification and handoff

Commands from the assigned worktree:

```powershell
python tests/acceptance/competitive/rival-ledgers/omegat/author.py
python tests/acceptance/competitive/rival-ledgers/omegat/validate.py --self-test
git diff --check
```

The validator checks the exact accepted column schemas, pinned source hashes, all 38 original IDs/full scenario context, source text/hash/substrings, job ownership, absent success claims, explicit scope obligations, original 100,005 cardinality, native format/filter/edit routes, language/OS/profile and RTL/IME matrices, permission tuple products, Git/SVN and cross-platform restores, cost strata, inherited metric observations, gold/workload text, typed prerequisites and real state cycles. Rejection tests remove each high-risk original matrix cell and alter permission tuples; they do not borrow CafeTran IDs or counts.

An initial self-test identified a no-change permission mutation in the validator test itself. The mutation now always replaces a tuple with a different tuple. No product behavior was involved. Final command output and semantic commit are returned to L00 for independent review. A passing validator proves these structural checks only; it cannot establish complete semantic coverage, actual fixture availability, runtime equivalence, producer acceptance or a competitive win.

Author validation: `validate.py --self-test` exited 0 with 64 gates, 1,415 cohorts, 18 profiles, 348 source-map edges, **139 typed prerequisite edges**, all 38 original IDs and **345 rejected mutations**. Successful product observations: **0**. `git diff --check` passed; source hashes retain the pinned report and complete 424-row inventory. No native/rival runtime or comparative measurement was run.

No original report/inventory, pilot, product, common validator, other rival or global aggregation was modified. L00/L15 must independently reconcile this ledger before dispatch; L00 alone integrates and publishes the global denominator.
