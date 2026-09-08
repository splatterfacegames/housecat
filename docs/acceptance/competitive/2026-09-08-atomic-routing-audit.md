# Independent audit of the atomic routing proposal

Reviewed proposal: `402e01aba7c8f564ffbd88cc220d0ab970334b42`, in `attack-l01`.

**Decision: reject as an atomic acceptance ledger or dispatch authority.** The proposal is a lossless annotation of the existing fragment inventory, with useful parent context, but the new labels do not establish atomic acceptance units. Several executable requirements are classified as evidence-only, accountable owners are wrong, and edition applicability is not normalized. This is a bounded source/CSV audit; it changes no acceptance flags, original inventory, reports or production code. No Cargo, native runtime, rival runtime or new external verification was performed.

## Authority and independent checks

Read the eleven frozen rival reports, the competitive assessment and the current integration `ATTACK_PLAN.md`. The plan retains all capability scope and all 55 scenarios, supersedes historical execution/lane assignments (line 12), requires rows by capability/edition/deployment/subcase (26), keeps pending material exclusions in the denominator (35), requires one accountable owner (72), and requires every multipart clause to be verified (267). The lossless import packet at line 451 is an input stage, not the final semantic ledger gate.

Reproduce the structural checks from this evidence checkout:

```powershell
python tests/acceptance/competitive/audit_atomic_proposal.py B:\housecat\.worktrees\attack-l01 402e01aba7c8f564ffbd88cc220d0ab970334b42
```

Independent result, exit 0:

| Observation | Result |
| --- | --- |
| Original/proposed rows and matching ID sets | 424 / 424; equal |
| Classifications | 123 capability, 270 acceptance-unit, 31 evidence-only |
| Child focus exactly equals the old source wording | All 424 |
| Scenario atomic unit equals the old complete parent wording | All 301 scenario rows |
| Distinct scenario atomic-unit strings | 55 |
| Distinct atomic-unit strings across the proposal | 178 |
| Normalized edition facts per rival | One, repeated for all its rows, for every rival |
| Those edition strings found in the corresponding frozen source | All; this does not establish per-capability applicability |
| Primary-lane differences from requirements-routing-proposal.csv | 248 rows; this is a row comparison, not a count of design decisions |
| requirements.csv modified by the reviewed commit | No |

The supplied validator checks fixed counts/IDs, enums and nonempty/short strings. It does not test semantic atomicity, source meaning, actual edition applicability or suitable accountable ownership. Its exact-424 requirement is suitable for a source annotation overlay; it would prohibit the splitting/grouping/edition expansion needed by a separate normalized acceptance table.

## 1. Parent repetition has not repaired fragment boundaries

Every scenario row repeats a complete parent in `atomic unit` and retains the old fragment in `child focus`. Taking the former as the unit duplicates whole workflows; taking the latter as the unit retains broken literals and compound outcomes. Parent preservation is valuable, but it needs a separate field from the actionable gate.

Examples requiring explicit correction:

| IDs | Finding and correction |
| --- | --- |
| `omegat-scenario-3-1`, `-3-2`, `-3-3` | The abbreviation fixture was cut inside its inline example: `Dr.`, `Smith arrived.`, `He left...`. Reconstruct the complete input fixture. Derive named segmentation/abbreviation/project-isolation/export/headless/reconciliation cases with their own setup, action and oracle; do not dispatch prose fragments as requirements. |
| `crowdin-scenario-1-5` | “C must be new.” is a real outcome when attached to the A/B/C source-refresh fixture. Preserve it and make the new identity/target-state expectation and relevant single/batch routes explicit. It must neither be discarded as short prose nor presented without its setup. |
| `cafetran-scenario-1-6` | Collision rejection, persistence after restart and help consistency are independently observable shortcut-remapping outcomes. Track each oracle, whether as separate rows or explicitly enumerated subcases. |
| `cafetran-scenario-2-3` | Threshold-independent fragment retrieval, TM provenance and caret insertion without overwriting unrelated text remain bundled. Preserve and assign each outcome across L04/L11. |
| `weblate-scenario-5-3` | Permissions, approved-edit policy, attribution and stale updates remain compound. Give each a measurable outcome and responsible implementation dependency. |

The 123 capability-table rows also remain raw table entries, some compound; no edition/deployment expansion occurred. Retaining these as immutable source records is appropriate. Calling them final acceptance units is not.

## 2. Evidence-only currently removes implementation ownership from real requirements

At least 17 of the 31 evidence-only rows contain a required behavior, measurement or fixture. All 31 currently have L15 as primary owner. L15 can review evidence; it cannot replace product ownership. Evidence provenance and requirement kind must be separate axes.

| ID | Requirement incorrectly relegated to evidence-only | Proposed accountable route |
| --- | --- | --- |
| `cafetran-scenario-1-3` | Arrow navigation in autocomplete while target focus remains correct | L11 |
| `cafetran-scenario-1-7` | Japanese IME Enter completes composition rather than confirming the segment | L11 |
| `cafetran-scenario-2-4` | Overlapping phrases, conflicting translations and tag fixtures | Attach to L04 retrieval / L11 insertion cases |
| `cafetran-scenario-2-6` | Warm/cold latency and recall measurements | L01 benchmark owner, L04 implementation, L15 review |
| `crowdin-scenario-1-6` | Malformed or missing source input preserves the whole project | L02 |
| `omegat-scenario-1-3` | Output opens without repair and preserves translations, formulas/assets/relationships and untranslated policy | L07; L06 support for applicable bilingual formats |
| `omegat-scenario-2-2` | Every exposed TMX route handles 100,005 distinct entries, complete pairs and metadata or explicit warnings | L04, L13 adapter support |
| `omegat-scenario-4-4` | Dictionary provenance and no network dependency after provisioning | L09, L14 support |
| `phrase-scenario-2-1` | Repetition fixture includes exact/case variants, voice phases, locked and reviewed segments | Attach to L02 outcomes, L12 scope support |
| `smartcat-scenario-4-4` | Unavailable AI endpoint gives visible failure/fallback without an undisclosed cloud switch | L12 |
| `swordfish-scenario-5-4` | Master/client export policy applies through every interface | L04, L13 support; split the separate evidence caveat |
| `trados-scenario-1-3` | Repeat the test for every format advertised as import/export capable | L07/L06 by format |
| `transit-scenario-5-2` | Import time, peak memory, p95 operations, restart and output counts | L01 metrics with the tested product owners |
| `transit-scenario-5-3` | Responsive cancellation, complete output and consistent cross-file status/QA totals, plus declared latency | Split behavior owners from L01 measurement |
| `weblate-scenario-1-4` | Initially empty plural forms remain represented | L08 |
| `wordfast-scenario-3-4` | SDLPPX follows the documented return workflow | L06 |
| `wordfast-scenario-4-4` | Concurrent translator edits cause a review conflict | L10, L02 support |

The remaining evidence-only rows include legitimate source limitations and hypotheses. That classification still does not authorize excluding a capability, fixture variation or measurement. No acceptance denominator should be reduced by subtracting 31.

## 3. Accountable routing needs a capability review

Representative wrong primary routes below are sufficient to block dispatch. They are not an exhaustive replacement routing map. Supporting lanes must reflect actual dependencies; the repeated generic support list often omits the appropriate product owner.

| IDs/workflow | Proposed primary | Correction |
| --- | --- | --- |
| CafeTran scenario 1, keyboard behavior | L02 | L11; L02 supports mutation integration |
| CafeTran scenario 2, TM/fragment retrieval | L02 | L04; L11 insertion, L01 measurement |
| `cafetran-scenario-3-3`, DOCX fidelity | L06 | L07 native Office owner |
| CafeTran scenario 5, workspace/research/clipboard | L05 | L11, with resource/native dependencies as applicable |
| OmegaT scenario 3, segmentation | L02 | L09, with L02 reconciliation, L07 DOCX and L13 headless support |
| `phrase-cap-8`, document preview | L10 | L12 mapped visual context, L07/L11 support |
| `phrase-cap-10`, LQA | L11 | L10 |
| `trados-cap-11`, GroupShare team controls | L14 | L13, L10 review support |
| `transit-cap-5`, Office/DTP filters | L09 | L07 |
| `transit-scenario-5-4`, two LAN users | L03 | L13 |
| Weblate scenario 5 identity/review clauses 1–5 | L03 | Split L13 identity/team and L10 review; retain L03 gate dependency |
| Crowdin scenario 5 review/permissions clauses 1–5 | L02 | Split L10/L13/L03 outcomes, with L05 terminology and L08 ICU dependencies |
| Phrase scenario 5 review/LQA | L02 | L10, appropriate team/mutation support |

The repeated rationale that a clause follows its complete parent workflow does not resolve these mismatches. A single broad dependency enum also cannot substitute for the actual contracts needed by a compound unit.

## 4. Edition excerpts are source-supported but are not normalized facts

The copied excerpts are present in the frozen reports; this audit finds no invented quotation in that field. However, a report introduction repeated across all rows does not identify the edition, version, license or deployment that supports each capability. Some introductions contain no edition fact at all.

| Rival | Source distinctions the normalized layer must preserve |
| --- | --- |
| CafeTran | 12.5 baseline; AI documentation date and older-help caveats are distinct from entitlement/applicability. |
| OmegaT | Download 6.1.1 versus manual 6.1.0 is a real version mismatch, not a single asserted version. |
| Weblate | Dated 2026.9.1 documentation versus moving latest documentation; distinguish hosted and self-hosted claims. |
| memoQ | Translator Pro versus TMS; mixed 12.4/12.5 documents. `memoq-cap-7` combined multilingual export requires the PM license, and `memoq-cap-10` Content Connector is a TMS/server module. |
| Transit | Freelance, Freelance Pro, Professional, Professional+/server and regional Workstation distinctions; separate TermStar/server products. Preserve historical SP9 and the dated SP18 announcement without calling either latest. The unretrieved older Feature Guide is a source limitation. |
| Trados | Studio, separate on-prem GroupShare (`trados-cap-11`) and hosted cloud services; offline activation/deployment claims need their own applicable source. |
| Crowdin | Standard approvals versus Enterprise configurable workflows (`crowdin-cap-8`); offline file exchange is not evidence of a self-hosted platform. |
| Phrase | TMS versus Strings; Figma requires Strings plus Job Sync. Desktop maintenance status and offline TM/TB/MT/QA/preview limitations must not inherit web capabilities. |
| Wordfast | Pro, Word-based Classic, hosted Anywhere and LAN Server are different products. Preserve the 8.10 help / 8.7 summary / unfetched 9.6 version-evidence caveats. |
| Smartcat | Hosted service, offline limitations and plan-dependent functions require applicable evidence; the introductory verdict does not supply it. |
| Swordfish | Local platform/license and server/resource distinctions must be attached to relevant capabilities; the introductory assessment date is not an edition. |

These are historical source-audit findings, not fresh statements of current vendor availability. L01's required official-source refresh remains outstanding. Store verbatim excerpts as provenance; normalize supported edition/version/deployment separately, with unknowns explicit.

## 5. Correct inherited source boundaries and preserve scope decisions

The Crowdin numbered scenario 5 ends with the solo workflow working without a server. Because later paragraphs have no new heading, the original extraction consumed “Potential advantages,” “Deployment differences” and evidence-limit prose as scenario children. `crowdin-scenario-5-6` through `-5-19` are this surrounding commentary, not additional steps of the numbered review scenario. For example, `-5-6` is “Potential advantages are conditional,” and `-5-17` says public docs are not hands-on confirmation; both are currently acceptance-units assigned to L02.

**Correction to the earlier independent import audit:** its text-boundary oracle also consumed this Crowdin footer. The earlier 55-parent/301-fragment count supports retention of extracted text, not correct semantic parent boundaries. Preserve the immutable IDs as provenance and map the surrounding prose to source context or explicit scope decisions; do not silently delete it.

Weblate's unnumbered ICU correctness paragraph after scenario 5 also needs a separate semantic parent. `weblate-scenario-5-6` and `-5-7` contain real nested select/plural validation and ARB/FormatJS requirements. Route them to the ICU capability (L08/L03), rather than discarding them as footer commentary or treating them only as team review.

`crowdin-scenario-5-15` says SSO/vendor marketplaces/hosted infrastructure/CDN are not required parity, and `phrase-scenario-5-6` says enterprise assignment/notification systems may remain outside scope. Those historical assertions cannot override the superseding plan's team scope and user decision rule for material reductions. Smartcat's marketplace/payment/outsourcing discussion similarly needs explicit local-job and scope-decision records even where it is not a table row. Useful local assignment, handoff and accounting/export outcomes must be considered. Pending exclusions remain counted until decided; historical non-goals are neither completed acceptance criteria nor approved exclusions.

## Required correction before dispatch

1. Keep `requirements.csv` and all dated reports unchanged as the provenance inventory. Explicitly identify the proposed CSV as an overlay if it remains one; it omits required standalone ledger fields such as relevance, criterion, current evidence and exceed metric.
2. Create a separate normalized acceptance table and a many-to-many source-fragment map. Each gate needs stable identity, complete fixture context, action, observable oracle, required variations, one accountable product/benchmark owner and applicable contracts. Parent text remains a separate preserved field. Compound requirements may use named individually tracked subcases; a repeated parent alone is insufficient.
3. Reconstruct broken literal fixtures, distinguish real outcomes from surrounding context, and account for every source clause through a gate, explicit contextual record or pending scope decision. Do not require normalized gate count to equal 424.
4. Restore implementation ownership to the misclassified behavior and fixture rows; track evidence limitations independently. Review all routes by the plan's capability owners rather than the historical rival workflow lead.
5. Normalize source-supported edition/version/deployment and entitlements per applicable capability. Carry unresolved evidence explicitly; do not substitute a general introduction for edition applicability.
6. Publish separate denominators for immutable source coverage, normalized acceptance gates/variations, edition/deployment coverage and pending scope decisions. Preserve material exclusions pending user decision. Run independent semantic reconciliation before enabling dispatch or match/exceed flags.

This audit approves only the observation that the proposed commit leaves the original inventory intact and preserves its row IDs/text. It does not approve atomicity, dispatch readiness, completed scope coverage or edition certification.
