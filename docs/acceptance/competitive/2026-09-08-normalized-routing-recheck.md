# Independent recheck of normalized routing

Reviewed immutable correction: `b0aa99a06be20f34a5bbe3e446b3eacbaf4fb0a0`, against the findings in `2026-09-08-atomic-routing-audit.md` / evidence commit `cc7cee9` and the same frozen reports and ATTACK_PLAN scope rules.

**Decision: still rejected as normalized acceptance mapping or dispatch authority.** Source retention is intact and several labels improve, but the correction substitutes templates for substantive gate definitions. This is source/CSV evidence only, with no production edits, acceptance flag changes, Cargo, native runtime or new vendor verification.

## Reproducible independent observations

```powershell
python tests/acceptance/competitive/audit_normalized_proposal.py B:\housecat\.worktrees\attack-l01 b0aa99a06be20f34a5bbe3e446b3eacbaf4fb0a0
```

Exit 0. Reads immutable Git blobs rather than trusting the proposal's validator.

| Observation | Result |
| --- | --- |
| Source-map coverage | All 424 IDs appear exactly once, all source wording identical |
| Gates | 180: 123 capability, 56 acceptance-unit, one context-or-scope |
| Source-map roles | 123 capability source rows, 294 acceptance clauses, seven scope/context |
| Capability fixture/action/oracle | One identical template across all 123 capabilities |
| Original scenario fixture/action/oracle | One identical template across all 55 parents |
| Original parent primary owner equals rival lead | 55 of 55 |
| Supporting owners | Exactly `L01,L15` on all 180 gates |
| Edition applicability | Identical placeholder on all 180 gates |
| Edition facts | Eleven rival-level summaries |

The reviewed commit adds only the four proposal files. Original `requirements.csv` and historical reports remain unchanged. Proposed status does not claim accepted runtime results, which is appropriate.

## Blocker 1: gate text is still a placeholder

Every original scenario has the fixture “Use the complete frozen parent scenario text, including quoted examples and all setup data,” the action “Execute the full parent job, then exercise each named variation and outcome,” and the same generic no-loss oracle. Every capability similarly says to execute its complete user job on a disposable fixture. Those instructions refer to work that has not been written into the gates.

All gates claim the child clauses are tracked as named variations, but no named variation records or concrete per-variation oracles are provided. The source map still calls `omegat-scenario-3-2` (“Smith arrived.”) an acceptance clause. Grouping it into `gate-omegat-scenario-3` prevents a standalone fragment gate, but the fixture has not been reconstructed and the actionable segmentation cases have not been defined. Compound clauses such as `cafetran-scenario-1-6` and `weblate-scenario-5-3` remain unexpanded.

A workflow may legitimately group multiple checks. It needs the actual setup/actions and individually identified outcomes, rather than a promise to exercise every clause later. The 424 source records may remain untouched while a many-to-many mapping connects each to those actual gates/variations. The validator currently requires every source ID once and a fixed gate count; that should not constrain legitimate decomposition.

## Blocker 2: owner selection has reverted to rival routing

The real behavior rows previously classified evidence-only now map to acceptance parents. That is a useful repair, but it does not supply correct implementation ownership. All 55 parents use their rival lead as primary owner, and no gate names an implementation support lane.

Concrete remaining wrong routes:

| Gate / source ID | Current | Required correction |
| --- | --- | --- |
| `gate-cafetran-scenario-2` | L11 | TM retrieval/export needs L04 accountable ownership, with L11 insertion support and L01 metrics |
| `gate-cafetran-scenario-3` | L11 | Split package/bilingual L06 from DOCX/native fidelity L07 |
| `gate-omegat-scenario-1` / `-2` | L09 | Native fidelity L07; TMX L04; appropriate adapter/format support |
| `gate-wordfast-scenario-3` | L10 | SDLPPX/package workflow L06 |
| `gate-weblate-scenario-1` | L13 | Software plural/format behavior L08 |
| `gate-cap-124` / `trados-cap-11` | L14 | On-prem collaboration L13, review L10 support |
| `gate-cap-134` / `transit-cap-5` | L09 | Native document filters L07 |
| `gate-cap-071` / `phrase-cap-8` | L10 | Mapped visual context L12, format/UI support |

`phrase-cap-10` now routes LQA to L10, and the CafeTran capability owners include several useful corrections. These individual improvements do not justify accepting the remaining generic map. For example, `gate-weblate-icu-addendum` has appropriate L08 primary but omits L03 QA support. Broad repeated contract text does not name who implements each dependency.

## Blocker 3: edition applicability remains unpopulated

All 180 gates say exactly “See normalized edition facts; applicability remains proposal.” The eleven summaries now contain relevant distinctions rather than copied introductions, but several are instructions to obtain evidence, not applicable facts. They contain no per-capability entitlement/version/deployment mapping.

Examples still missing: `memoq-cap-7` combined multilingual export's PM license; `memoq-cap-10` Content Connector's TMS/server module; `crowdin-cap-8` Standard approval versus Enterprise workflow; Phrase desktop maintenance date and offline restrictions; Transit per-edition creation/package/filter entitlements and separately licensed TermStar variants. The prior audit provides the precise frozen-source distinctions. A broad “TMS/server capabilities require separate entitlement” summary cannot resolve the spreadsheet capability's PM-license constraint.

Keep the eleven summaries as source orientation if useful. Add supported applicability and provenance per relevant gate/variation, with unknowns explicit. Fresh rival certification remains a separate later gate; this review does not require unsupported claims about current editions.

## Blocker 4: source boundaries and scope decisions remain partially wrong

Seven Crowdin footer fragments (`5-6`, `5-7`, `5-10`, `5-11`, `5-15`, `5-16`, `5-17`) correctly move to `context-crowdin-s5-footer`, whose text preserves pending scope in the denominator. However, the other seven footer fragments (`5-8`, `5-9`, `5-12`, `5-13`, `5-14`, `5-18`, `5-19`) remain acceptance clauses under the numbered review scenario. Examples include the no-quality-benchmark caveat, no-proof-of-self-hosting statement, and limitation that source tests were not run. They need contextual/provenance mapping or separately derived explicit requirements, not review-scenario acceptance status.

`phrase-scenario-5-6` still treats the historical enterprise assignment/notification exclusion as an acceptance clause. Move it to an explicit pending scope decision under the superseding plan. The Crowdin context gate does not resolve Phrase or Smartcat's separate scope discussions.

`weblate-scenario-5-6` correctly moves to a concrete ICU addendum, but `weblate-scenario-5-7` (“It should accompany any advertised ARB/Format.JS support.”) still maps to team review. Attach it to the same ICU gate as a required format applicability variation. Otherwise the addendum loses the advertised-format condition.

## Bounded outcome and next correction

Accept only the source-retention observation, the direction of separating provenance from gates, the seven Crowdin context mappings, the ICU addendum direction, and individual corrected owners. Do not dispatch or mark this map accepted as a whole.

The next correction must write actual fixtures/actions/oracles with identifiable subcases, route each behavior by the plan's product owners, repair all footer/applicability mappings, and populate capability-specific edition constraints. The prior audit's required source-to-gate schema and exclusion denominator rules remain applicable. Count checks and nonempty strings cannot replace those edits.
