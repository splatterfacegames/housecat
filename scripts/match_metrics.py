"""L01-04B: read-only metric definitions and proposed, noncertifying crosswalk."""
from __future__ import annotations

from collections import Counter
from dataclasses import dataclass, field
import json
from pathlib import Path

try:
    from scripts import match_evidence as inputs
except ModuleNotFoundError:  # Direct script import from scripts/ is also supported.
    import match_evidence as inputs


METRICS = tuple(f"M{i:02}" for i in range(1, 19))
REVIEW = "pending-independent-semantic-review"
DOCUMENT_KEYS = frozenset({
    "schema", "registry_manifest", "registry_semantic_sha256", "programme_denominator_complete",
    "dispatch_ready", "certification_available", "successful_observations", "observations",
    "review_status", "definitions", "controls", "metric_gate_records", "links",
    "retained_registry_gate_ids", "retained_residual_obligation_ids", "unresolved",
})


def condition(subject, direction="qualitative", operator="required", value=None,
              unit=None, statistic=None, workload=None):
    return {"subject": subject, "direction": direction, "operator": operator,
            "value": value, "unit": unit, "statistic": statistic,
            "workload": workload, "unspecified_values_remain_unknown": True}


def all_of(*children):
    return {"all_of": list(children)}


def any_of(*children):
    return {"any_of": list(children)}


def zero(subject, workload=None):
    return condition(subject, "lower", "eq", 0, "events", workload=workload)


def ratio(subject, value, statistic=None, workload=None):
    return condition(subject, "lower", "lte", value, "HouseCat/comparable-rival ratio", statistic, workload)


def required(subject):
    return condition(subject)


# Explicit interpretation of the pinned scorecard. The original entire cells
# remain mandatory alongside these trees; these annotations cannot replace text.
# None is a runtime evaluator. Null means the source does not give that value.
PREDICATES = {
    "M01": (
        all_of(zero("lost acknowledged edits", "all fault fixtures"), zero("silent overwrites", "all fault fixtures"),
               zero("corrupt deliveries", "all fault fixtures"), required("every injected write boundary tested")),
        all_of(required("preserve perfect integrity"), ratio("recovery task time", .75, "p95"),
               condition("forced-interruption cycles", "coverage", "eq", 1000, "cycles"), required("restore evidence"))),
    "M02": (
        all_of(condition("structural and semantic invariants", "higher", "eq", 100, "percent", workload="every required format and package fixture"),
               required("successful origin-tool reopen"), required("native target generation")),
        all_of(required("maintain perfect invariants"), ratio("handoff completion time", .80, "median"),
               zero("proprietary rescue steps", "supported workflows"))),
    "M03": (
        all_of(condition("exact and context recall", "higher", "eq", 100, "percent", workload="oracle corpus"),
               zero("export truncations"), zero("search truncations"),
               condition("calibrated fuzzy recall and precision", "higher", "gte", 1, "HouseCat/best-rival ratio"),
               condition("fragment recall and precision", "higher", "gte", 1, "HouseCat/best-rival ratio")),
        all_of(ratio("incorrect top-1 suggestions", .80, workload="challenge set"), required("no reduced recall"),
               zero("out-of-voice automatic reuse", "protected cases"))),
    "M04": (
        all_of(condition("seeded critical structural fault detection", "higher", "eq", 100, "percent"),
               condition("terminology F1", "higher", "gte", 1, "HouseCat/best-rival ratio"),
               zero("panics"), required("deterministic non-LLM checks")),
        all_of(ratio("false positives", .75), required("matched critical-error recall"),
               ratio("correction time", .80, "median"))),
    "M05": (
        all_of(ratio("task completion time", 1, "median", "each relevant task family"),
               ratio("task completion time", 1, "p95", "each relevant task family"),
               ratio("corrective actions", 1, workload="each relevant task family")),
        all_of(ratio("active task time", .80, "median"), ratio("unnecessary navigation and keystrokes", .80),
               required("non-inferior output quality"))),
    "M06": (
        all_of(condition("keystroke-to-paint time", "lower", "lte", 50, "ms", "p95"),
               condition("exact and context lookup time", "lower", "lte", 100, "ms", "p95", {"TUs": 1000000}),
               condition("fuzzy lookup time", "lower", "lte", 100, "ms", "p95", {"TUs": 100000}),
               condition("fuzzy lookup time", "lower", "lte", 250, "ms", "p95", {"TUs": 1000000}),
               zero("UI blocking", "during jobs")),
        all_of(ratio("responsive task time", .80, "p95", "where measurable"), ratio("responsive task time", 1, "p99"),
               condition("fuzzy lookup time", "lower", "lte", 1, "s", None, {"TUs": 10000000}), required("retain recall"))),
    "M07": (
        all_of(condition("cold ready-to-edit time", "lower", "lte", 3, "s", None, {"project_segments": 10000}),
               condition("structured-text import time", "lower", "lte", 5, "s", None, {"input_size": 10, "input_unit": "MB"}),
               condition("CAT process-tree memory excluding optional model", "lower", "lte", 1, "GB", None, {"segments": 100000, "TUs": 1000000})),
        all_of(ratio("startup latency", .80), ratio("import latency", .80), ratio("peak CAT memory", .80),
               required("equivalent visible functionality"))),
    "M08": (
        all_of(required("complete attributed review"), required("complete attributed return"), required("conflict resolution"),
               zero("permission bypass"), zero("configured QA gate bypass")),
        all_of(ratio("review task time", .80, "median"), zero("unexplained approval changes"),
               required("trace every accepted change to actor and source operation"))),
    "M09": (
        all_of(required("blind adequacy non-inferior to best comparator"), required("blind fluency non-inferior to best comparator"),
               required("exact speaker and phase policy across all write paths")),
        all_of(ratio("adjudicated voice-consistency errors", .70),
               condition("adequacy non-inferiority margin", "lower", "lte", .1, "points on 5-point anchored scale"))),
    "M10": (
        all_of(required("all plural forms preserved"), required("all nested ICU/select branches preserved"),
               required("keys, types and context preserved"), required("idempotent update"), required("idempotent export")),
        all_of(ratio("source-update-to-reviewed-delivery time", .75), zero("additional schema defects"), zero("additional placeholder defects"))),
    "M11": (
        all_of(required("applicable WCAG 2.2 AA criteria for web UI"), required("keyboard task acceptance"),
               required("screen-reader task acceptance"), required("native IME task acceptance"), required("native RTL task acceptance"),
               condition("usable zoom", "coverage", "eq", 200, "percent"), required("usable high contrast")),
        all_of(zero("inaccessible core tasks"), ratio("assistive/input-method task time", .80, "median", "strongest comparable accessible workflow"))),
    "M12": (
        all_of(required("installed solo workflow runs with outbound network blocked"), zero("unexpected egress"),
               required("selected MT destinations explicit"), zero("document logging"), zero("secret logging")),
        all_of(zero("unintended egress"), ratio("offline setup/migration steps", .80), ratio("offline setup/migration time", .80))),
    "M13": (
        all_of(condition("team sizes", "coverage", "all_of", [2, 3, 4, 5, 25], "users", workload="2–5 users and 25-user stress"),
               zero("lost updates"), required("scoped permissions"), condition("LAN change visibility", "lower", "lte", 500, "ms", "p95"),
               required("verified on-prem restore")),
        all_of(ratio("admin/review coordination task time", .80), ratio("conflict recovery time", .75, workload="best comparable on-prem rival"))),
    "M14": (
        all_of(required("desktop/CLI/MCP/optional server semantic equivalence"), required("resumable jobs"),
               required("stable machine-readable errors"), required("idempotent retries")),
        all_of(ratio("operator effort", .75, workload="recurring jobs"), zero("duplicate effects", "interrupted/resumed runs"))),
    "M15": (
        all_of(required("complete owner backup and restore"), required("complete project/package exchange"),
               required("complete multilingual resources"), required("no data hostage to paid subscription"), required("no data hostage to cloud account")),
        all_of(ratio("migration out/in effort", .75), required("prove counts"), required("prove metadata"), required("prove reusable-match fidelity"))),
    "M16": (
        all_of(required("native install/upgrade/uninstall/rollback on supported matrix"), zero("unresolved critical defects"),
               zero("unresolved high defects"), condition("crash-free soak", "coverage", "eq", 100, "hours", workload="per platform")),
        all_of(zero("certification soak crashes"), ratio("operational task time", .80),
               required("longitudinal crash-rate claims require opt-in local evidence"), required("never mandatory telemetry"))),
    "M17": (
        all_of(required("same inputs, provider/model, glossary/context and budget"), required("cancellation shown"),
               required("timeout shown"), required("provenance shown"), required("usage shown")),
        all_of(any_of(all_of(ratio("post-edit time", .80), required("matched quality"), ratio("inference cost", 1)),
                       all_of(ratio("inference cost", .80), required("matched quality"), ratio("post-edit time", 1))),
               required("disclose which branch passed"), ratio("post-edit time", 1), ratio("inference cost", 1))),
    "M18": (
        all_of(required("new user completes setup unaided"), required("new user completes import unaided"),
               required("new user completes translation unaided"), required("new user completes review unaided"),
               required("new user completes export unaided"), required("new user completes restore unaided"), required("all errors actionable")),
        all_of(ratio("onboarding time", .75), ratio("total workflow cost", .75, workload={"years": 3, "deployment": "best comparable complete deployment"}),
               required("include hardware cost"), required("include model/API use"), required("include administration"), required("not license price alone"))),
}


# These are explicit candidates derived from accepted rival jobs, not suffix dispatch rules.
# The crosswalk itself remains pending independent semantic review.
# The two mixed handoff gates are partitioned below before assigning cases.
ROUTES = {
    "M01": "CT-M-recovery CR-M-recovery MQ-M-recovery OT-M-recovery PH-M-recovery SC-M-recovery SF-M-recovery TR-M-recovery ST-M-recovery WL-M-recovery WF-M-recovery",
    "M02": "CT-M-file-correctness CT-M-interoperability CR-M-file CR-M-handoff MQ-M-file-correctness MQ-M-interoperability OT-M-file-correctness OT-M-interoperability PH-M-file-correctness PH-M-interoperability SC-M-file-correctness SC-M-interoperability SF-M-file-correctness SF-M-interoperability TR-M-file-correctness TR-M-interoperability ST-M-file-correctness ST-M-interoperability WL-M-file-correctness WL-M-interoperability WF-M-file-correctness WF-M-interoperability",
    "M03": "CT-M-retrieval CR-M-retrieval MQ-M-retrieval OT-M-retrieval PH-M-retrieval SC-M-retrieval SF-M-retrieval TR-M-retrieval ST-M-retrieval WL-M-retrieval WF-M-retrieval",
    "M04": "CT-M-terminology CT-M-qa CR-M-terminology CR-M-qa MQ-M-terminology MQ-M-qa OT-M-terminology OT-M-qa PH-M-terminology PH-M-qa SC-M-terminology SC-M-qa SF-M-terminology SF-M-qa TR-M-terminology TR-M-qa ST-M-terminology ST-M-qa WL-M-qa WF-M-terminology WF-M-qa",
    "M05": "CT-M-task-time CR-M-task MQ-M-task-time OT-M-task-time PH-M-task-time SC-M-task-time SF-M-task-time TR-M-task-time ST-M-task-time WL-M-task-time WF-M-task-time SC-M-interoperability",
    "M06": "CT-M-latency CR-M-latency MQ-M-latency OT-M-latency PH-M-latency SC-M-latency SF-M-latency TR-M-latency ST-M-latency WL-M-latency WF-M-latency",
    "M07": "CT-M-resources CR-M-resources MQ-M-resources OT-M-resources PH-M-resources SC-M-resources SF-M-resources TR-M-resources ST-M-resources WL-M-resources WF-M-resources",
    "M08": "CR-M-review MQ-M-review PH-M-review TR-M-review-time",
    "M09": "CT-M-linguistic CR-M-linguistic MQ-M-linguistic OT-M-linguistic PH-M-linguistic SC-M-linguistic SF-M-linguistic TR-M-linguistic ST-M-linguistic WL-M-linguistic WF-M-linguistic",
    "M10": "CR-M-software MQ-M-updates PH-M-software WL-M-software",
    "M11": "CT-M-accessibility CR-M-accessibility MQ-M-accessibility OT-M-accessibility PH-M-accessibility SC-M-accessibility SF-M-accessibility TR-M-accessibility ST-M-accessibility WL-M-accessibility WF-M-accessibility",
    "M12": "CT-M-privacy CR-M-privacy MQ-M-privacy OT-M-privacy PH-M-privacy SC-M-privacy SF-M-privacy TR-M-privacy ST-M-privacy WL-M-privacy WF-M-privacy",
    "M13": "CT-M-team CR-M-team MQ-M-team OT-M-team PH-M-team SC-M-team SF-M-team TR-M-team ST-M-team WL-M-team WF-M-team",
    "M14": "CR-M-automation MQ-M-automation OT-M-automation PH-M-automation SF-M-automation WL-M-automation WF-M-automation WL-M-interoperability",
    "M15": "CT-M-resource-fidelity CR-M-resource CR-M-portability MQ-M-resource-fidelity OT-M-resource-fidelity PH-M-resource-fidelity PH-M-portability SC-M-resource-fidelity SF-M-resource-fidelity TR-M-resource-fidelity ST-M-resource-fidelity WL-M-resource-fidelity WF-M-resource-fidelity",
    "M16": "CT-M-installation CR-M-installation MQ-M-installation OT-M-installation PH-M-installation SC-M-installation SF-M-installation TR-M-installation ST-M-installation WL-M-installation WF-M-installation",
    "M17": "CR-M-ai CR-M-ai-post-edit MQ-M-mt PH-M-ai SC-M-ai-benefit OT-M-linguistic SF-M-linguistic TR-M-linguistic ST-M-linguistic WL-M-linguistic WF-M-linguistic",
    "M18": "CT-M-cost CR-M-cost MQ-M-cost OT-M-cost OT-M-onboarding PH-M-cost SC-M-cost SF-M-cost TR-M-cost ST-M-cost WL-M-cost WF-M-cost WL-M-installation",
}

FAMILY_REMAINDERS = {
    "M01": "Every injected boundary, zero acknowledged loss/overwrite/corrupt delivery, 1000 forced interruptions and restore evidence remain required; a local statistic must not replace the programme recovery p95/25% target.",
    "M02": "Named native/package cohorts address fidelity/handoff only for their enumerated consumers. All required formats, origin reopen AND native target generation, perfect invariants, median20% gain and no proprietary rescue remain separate required predicates.",
    "M03": "Exact/context100%, no search/export truncation, fuzzy AND fragment recall/precision versus the best comparator, incorrect-top1 reduction20% and protected wrong-voice reuse remain required. Recall@10 or late-unit success alone cannot discharge them.",
    "M04": "Mechanical critical recall100%, terminology F1, deterministic/no-panic behavior, false-positive reduction25% AND median correction-time reduction20% remain required; terminology-only and QA-only gold packs are not the full combined programme corpus.",
    "M05": "Median AND p95 time and corrective actions must be noninferior; active median time20% AND unnecessary navigation/keystrokes20% must improve with noninferior output. A correct handoff or a time-only gain cannot establish the input-count predicate.",
    "M06": "Keep50ms key-to-paint,100ms exact/context at1m,100/250ms fuzzy at100k/1m,10m fuzzy1s, no job blocking,20% p95 gain and no p99 regression. Missing query kinds/sizes or different cold/block populations remain unresolved.",
    "M07": "Keep1 GB (not1GiB),3s cold10k-project readiness,5s10 MB import,100k-segment/1m-TU memory excluding model; startup AND import AND peak memory20% improvements and visible-function parity remain mandatory. Unit/statistic conversion is not approved here.",
    "M08": "Review/return/conflict attribution, permission AND configured QA gates, review median20% gain, zero unexplained approval and actor/source-operation traceability all remain required across the programme scope.",
    "M09": "Keep blind adequacy AND fluency noninferiority, exact speaker/phase policy on ALL write paths, voice-error reduction30% and adequacy margin<=0.1/5. Weighted general-error improvement is a different measure; local ceiling alternatives are retained without certifying global sufficiency.",
    "M10": "All plurals, nested ICU/select, keys/types/context and idempotent updates/exports remain required, with25% complete update-to-reviewed-delivery improvement and no extra schema/placeholder defect. A limited connector/preview cohort cannot establish every format/branch.",
    "M11": "Keep applicable WCAG2.2AA web criteria AND keyboard/screen-reader/native IME/RTL,200% zoom, high contrast, no inaccessible core task and median20% assistive/input gain. A finite native matrix is not a waiver of unenumerated applicable criteria.",
    "M12": "Keep installed offline solo behavior, zero unintended egress/logging and selected MT destinations, plus20% setup/migration steps AND time. A local label, a15% threshold or unavailable rival workflow cannot substitute.",
    "M13": "All2,3,4,5-user and25-user stress scopes, permissions, no loss, LAN p95<=500ms and on-prem restore remain required; coordination20% AND conflict recovery25% cannot be replaced by just one measure or a different hosting model.",
    "M14": "All applicable desktop/CLI/MCP/optional-server effects, machine errors, resumability and idempotency remain required with25% recurring-job effort improvement and zero duplicates. One20% Git request or safe denial clock is a different workload, not recurring delivery evidence.",
    "M15": "Complete owner backup/restore, project/package exchange AND multilingual resources without subscription/cloud hostage remain required;25% migration out/in effort and proved counts/metadata/reusable matches cannot be replaced by narrower maintenance/export timing.",
    "M16": "Install/upgrade/uninstall/rollback on the supported matrix, no critical/high defect,100-hour crash-free soak per platform and20% operational time improvement remain required. Opt-in local evidence is required for longitudinal crash claims; short-soak parity is not that evidence.",
    "M17": "Both noninferiority dimensions and model/input/glossary/context/budget/control evidence remain required. Preserve (post-edit20% at matched quality/cost) OR (inference-cost20% at matched quality/time) and disclose the branch; a time-only prerequisite does not supply a cost-win cohort.",
    "M18": "Keep unaided setup/import/translate/review/export/restore and actionable errors, onboarding25% AND measured three-year total cost25% including hardware/model/API/admin. A cost-only or onboarding-only cohort cannot discharge both; monthly workloads/extrapolation require explicit reconciliation.",
}

OVERRIDES = {
    "CT-M-task-time": "The local threshold is paired median ratio<=0.85, input count only no worse and key feedback<=100ms; M05 requires0.80 time AND0.80 unnecessary inputs and median/p95 noninferiority.",
    "CT-M-retrieval": "The local match recall@10>=0.95 and exceed+5 percentage-point recall (or timing ceiling) are different observables from exact/context100% and20% fewer incorrect top1 in M03.",
    "CT-M-latency": "Local warm block p95<=200ms/p99<=500ms and cold p95<=2000ms, with median of paired block-p95 ratios, do not equal programme50/100/250ms typing/query floors or a full10m cohort.",
    "CT-M-file-correctness": "Local fidelity borrows CT-M-interoperability's15% delivery gain; M02 retains20% median handoff gain. Its retained native/TMX case set cannot establish unnamed-format scope.",
    "CT-M-interoperability": "Local safe handoff requires15% improvement, while M02 retains20% plus the complete fidelity/native-output conjunction.",
    "CT-M-resource-fidelity": "Local G03/T09 maintenance/export timing requires15%; complete owner migration in M15 requires25% and broader backup/project/package/resource semantics.",
    "CT-M-terminology": "Local recall>=0.98/FPR<=0.02 and+5-point recall or15% correction ceiling do not replace M04's comparative F1,25% fewer false positives AND20% median correction time.",
    "CT-M-qa": "Local overall recall>=0.95/FPR<=0.02 and+5-point recall or15% correction ceiling do not establish programme critical100% recall,25% false-positive reduction AND20% median correction gain.",
    "CT-M-linguistic": "Local critical100/major5/minor1 weighted-error reduction15% on120 lines is not M09's30% adjudicated voice-error reduction and explicit<=0.1/5 adequacy margin.",
    "CT-M-recovery": "Local30 seeded repetitions per fault and20% paired median recovery gain differ from M01's1000 forced cycles and25% recovery p95 gain; no median-to-tail equivalence is inferred.",
    "CT-M-team": "Local20% median conflict-recovery gain does not supply M13's coordination20% AND conflict25%,500ms visibility and full2–5/25 user scopes.",
    "CT-M-privacy": "Local3 fresh runs and15% setup-time win differ from M12's20% setup/migration steps AND time; the separately measured privacy clock is not installation superiority.",
    "CT-M-installation": "Local60 OS/path image trials and20% median setup/recovery gain do not alone establish the programme supported install/upgrade/uninstall/rollback matrix and100-hour per-platform soak.",
    "CT-M-resources": "Local2GiB/5s at1m TUs/100k segments and RSS OR disk OR startup20% gain differ from M07's1GB budget,3s10k-project start,5s10MB import, and startup AND import AND memory20% gains.",
    "CT-M-accessibility": "Local15% accessible task gain and its single declared native cohort retain their protocol but do not replace M11's20% gain and complete applicable web/native input criteria.",
    "CT-M-cost": "Local15% monthly cost at100000 words/10 projects/2 users with36-month hardware amortization is not M18's25% three-year TOTAL workflow cost AND25% unaided onboarding gain.",
    "SF-M-latency": "The quoted gate budgets query latency in cold/warm blocks; it does not itself include the50ms typing floor. SF-M-accessibility's separate input clock cannot silently substitute without an explicit evidence crosswalk.",
    "OT-M-team": "The declared local2/5/25 synchronization cohorts omit separately observed3/4-user cells required by programme2–5 coverage; Git/SVN shared-resource semantics remain distinct from a generic writable team server.",
    "SF-M-recovery": "The local statistic is median of30 paired block-p95 recovery ratios; M01 names recovery-task p95. Identical0.75 numeric ratios do not establish identical quantile populations or aggregation.",
    "WF-M-recovery": "Local p95 is defined over12 operator medians in aggregation_rule; M01's recovery p95 and1000-cycle scope require explicit population reconciliation, not equal numeric-threshold inference.",
    "CR-M-ai-post-edit": "Only the exact six source post-edit-time cohorts can establish this local prerequisite; inference-cost cases are excluded from its exceeded proof. This is narrower than M17's two permitted benefit branches.",
    "ST-M-linguistic": "The local combined gate requires voice gain/zero-error parity AND20% post-edit time gain; a cost-only M17 gain cannot fulfill its retained stricter local post-edit requirement.",
}


def source_reference(programme, path, start_line, end_line):
    text = programme.manifest["canonical_plan_text"][path]
    selected = "".join(text.splitlines(keepends=True)[start_line - 1:end_line])
    return {"path": path, "git_blob_sha256": inputs.sha256(text.encode()),
            "start_line": start_line, "end_line": end_line, "text": selected,
            "text_sha256": inputs.sha256(selected.encode())}


def definitions(programme):
    residuals = {r["obligation_id"]: r for r in programme.manifest["residual_obligations"]}
    result = []
    for mid in METRICS:
        row = residuals[mid]
        _, label, match, exceed = [s.strip() for s in row["source_text"].strip().strip("|").split("|")]
        trees = PREDICATES[mid]
        result.append({"metric_id": mid, "label": label, "relevance": "required",
                       "source": source_reference(programme, "MATCH_PLAN.md", row["start_line"], row["end_line"]),
                       "match": {"verbatim_all_conditions": match, "structured_predicates": trees[0]},
                       "exceed": {"verbatim_all_conditions": exceed,
                                  "structured_predicates": all_of({"required_state": mid + ".matched"}, trees[1])},
                       "direction_policy": "lower: stricter absolute and relative requirement; higher: stronger requirement; qualitative/coverage conjunctions remain mandatory",
                       "controls_ref": "programme-controls", "case_crosswalk_status": "unresolved",
                       "review_status": REVIEW, "current_result": "unassessed"})
    return result


def controls(programme):
    text = programme.manifest["canonical_plan_text"]["MATCH_PLAN.md"]
    lines = text.splitlines(keepends=True)
    start = next(i for i, s in enumerate(lines) if s.startswith("## 4."))
    end = next(i for i, s in enumerate(lines[start:], start) if s.startswith("| ID |"))
    attack = next(r for r in programme.manifest["residual_obligations"] if r["obligation_id"] == "ATTACK-S02")
    fixture = next(r for r in programme.manifest["residual_obligations"] if r["obligation_id"] == "MATCH-S05")
    return {"control_id": "programme-controls",
            "sources": [source_reference(programme, "MATCH_PLAN.md", start + 1, end),
                        source_reference(programme, "ATTACK_PLAN.md", attack["start_line"], attack["end_line"]),
                        source_reference(programme, "MATCH_PLAN.md", fixture["start_line"], fixture["end_line"])],
            "performance": {"minimum_repetitions_per_timed_scenario": 30, "cache_states": ["cold", "warm"],
                            "quantiles": ["p50", "p95", "p99"], "project_segments": [1000, 10000, 100000],
                            "TM_units": [100000, 1000000, 10000000], "glossary_concepts": [10000, 100000],
                            "record": ["peak memory", "CPU", "outliers and environmental interference with reasons"],
                            "release_debug_comparison_allowed": False},
            "human": {"minimum_translators": 12, "translator_scope": "across tested language groups",
                      "minimum_blind_raters_per_evaluated_language_pair": 3,
                      "counterbalanced_workflows": True, "training_each_tool": True,
                      "separate_held_out_corpus": True, "pilot_required": True,
                      "target_power": .80, "alpha": .05, "multiplicity_correction_required": True,
                      "multiplicity_method": None, "confidence_interval_level": None,
                      "larger_sample_size": None, "insufficient_power": "unverified",
                      "publish": ["confidence intervals", "disagreements"]},
            "environment": {"same_machine_per_comparable_pair": True, "platforms_separate": True,
                            "reference_clients": ["8-logical-core/16 GB/NVMe Windows", "Apple Silicon/16 GB Mac", "8-logical-core/16 GB Linux"],
                            "reference_server": "8-core/32 GB, controlled LAN", "actual_hardware_must_be_recorded": True,
                            "model_overhead_separate_and_in_complete_cost": True},
            "required_records": ["separate baseline and candidate runs", "commit", "build mode", "rival version/edition",
                                 "OS", "hardware", "fixture hashes", "settings", "model versions", "warm/cold state",
                                 "run count", "raw observations", "reproducible reports", "fixture licensing", "actual pinned schema/data versions",
                                 "native/origin-tool evidence where required", "retained failed/incomplete/outlier trials"],
            "ceiling_policy": "perfect binary/saturated invariants remain perfect; require a separate measured advantage, never an invented error percentage; exact branch reconciliation remains open",
            "unknown_access": "retained unresolved obligation, never an assumed zero denominator or waived user workflow",
            "current_result": "unassessed", "review_status": REVIEW}


def selected_cases(mid, gid, rows):
    if gid == "WL-M-interoperability":
        git = {"WL-G06", "WL-G07"}
        return [r for r in rows if (r["source_gate_id"] in git) == (mid == "M14")]
    if gid == "SC-M-interoperability":
        return [r for r in rows if (r["source_gate_id"] == "SC-V02") == (mid == "M05")]
    return rows


def scope(rows, rid):
    return {"case_ids": [r["case_id"] for r in rows], "case_records_sha256": inputs.fingerprint(rows),
            "applicability_ids": [[rid, aid] for aid in sorted({r["applicability_id"] for r in rows})],
            "source_gates": dict(sorted(Counter(r["source_gate_id"] or "inline-metric-fixture" for r in rows).items())),
            "source_case_bindings_sha256": inputs.fingerprint([{k: r[k] for k in ("case_id", "source_gate_id", "source_case_id")} for r in rows]),
            "dimensions": {key: sorted({r[key] for r in rows if r[key]}) for key in
                           ("os", "corpus_size", "adapter", "cache_mode", "segment_count", "measurement", "cost_stratum", "edit_variation")}}


def expected_links(programme):
    tables = programme.indexes()
    gate_rivals = {g["gate_id"]: rid for rid, p in programme.protocols.items() for g in p["tables"]["gates"]}
    metric_gates = {gid: g for gid, g in tables["gates"].items() if g["gate_kind"] == "metric"}
    by_gate = {gid: [] for gid in metric_gates}
    for rid, protocol in programme.protocols.items():
        for row in protocol["tables"]["cases"]:
            if row["gate_id"] in by_gate:
                by_gate[row["gate_id"]].append(row)
    route_ids = {gid for ids in ROUTES.values() for gid in ids.split()}
    if route_ids != set(metric_gates):
        raise ValueError("explicit route catalogue does not equal all pinned metric gates")
    links = []
    for mid, ids in ROUTES.items():
        for gid in ids.split():
            rid, g = gate_rivals[gid], metric_gates[gid]
            rows = selected_cases(mid, gid, by_gate[gid])
            relation = "narrower"
            detail = OVERRIDES.get(gid, FAMILY_REMAINDERS[mid])
            if gid.startswith("CT-M-"):
                relation = "different-workload" if gid in {"CT-M-cost", "CT-M-latency", "CT-M-resources"} else "unresolved"
            if mid == "M07" and gid != "CT-M-resources" and "GiB" in g["match_criterion"]:
                relation = "unresolved"
                detail = "This gate literally permits1GiB, while M07 retains1GB; the bound is not numerically equivalent. Preserve the exact quoted startup/import/memory conjunction and separately reconcile unit, workload and sampling differences."
                if gid == "MQ-M-resources":
                    detail += " Its import fixture is10MiB rather than programme10MB."
            if gid == "WL-M-interoperability" and mid == "M14":
                relation = "different-workload"
                detail = "Only WL-G06/G07 GitLab/GitHub allow/deny desktop/CLI/MCP cohorts:20% request-to-ack or safe-rejection time, exact zero remote effects on denial. M14 retains25% recurring-job operator effort; these are not native consumer outputs or successful deliveries on denial."
            if gid == "SC-M-interoperability" and mid == "M05":
                detail = "Only SC-V02's three333-unit/1000-word vendor handoff/return/conflict cohorts.20% safe-handoff time plus intervention nonincrease does not establish M05's20% unnecessary navigation/keystroke reduction or all translator task families."
            if gid == "WL-M-installation" and mid == "M18":
                detail = "The gate's12 unaided new-user/3-reset onboarding protocol and25% onboarding ratio are retained across its exact OS/deployment/path cohorts. It does not supply M18's three-year cost predicate; WL-M-cost remains a separate required mapped gate."
            if gid in {"OT-M-onboarding", "OT-M-cost", "SC-M-cost", "SF-M-cost", "WL-M-cost", "WF-M-cost"}:
                detail += " This gate measures " + ("onboarding without the cost branch." if gid == "OT-M-onboarding" else "cost without independently declaring M18's full unaided onboarding gain; those obligations stay separate.")
            links.append({"link_id": gid + "::" + mid, "rival_id": rid, "gate_id": gid, "programme_metric_id": mid,
                          "relationship": relation, "scope": scope(rows, rid),
                          "rationale": {"rival_user_job": g["user_job"], "rival_match": g["match_criterion"],
                                        "rival_exceed": g["exceed_criterion"], "specific_comparison": detail,
                                        "programme_remainder": FAMILY_REMAINDERS[mid],
                                        "statistical_comparability": "Unresolved: compare the retained gate action/aggregation, exact cohorts, timed populations, independent resampling unit and programme-controls before accepting reuse; matching numeric ratios alone proves no equivalence.",
                                        "scope_comparability": "Only the exact listed cases/profiles/source bindings are proposed; all source gate fields and typed evidence prerequisites remain mandatory. No other case, OS, model, edition or workflow is implied."},
                          "semantic_review": REVIEW, "reviewer": None, "review_artifact": None,
                          "current_result": "unassessed", "discharges_programme_predicate": False})
    return sorted(links, key=lambda link: link["link_id"])


def gate_records(programme):
    return [{"rival_id": rid, "record": g} for rid, p in programme.protocols.items()
            for g in p["tables"]["gates"] if g["gate_kind"] == "metric"]


def definition_document(programme):
    """Pure authoring projection; caller chooses whether to serialize. No I/O."""
    return {"schema": "housecat-metric-crosswalk-v1", "registry_manifest": "benchmarks/manifest.json",
            "registry_semantic_sha256": inputs.fingerprint(programme.manifest),
            "programme_denominator_complete": False, "dispatch_ready": False, "certification_available": False,
            "successful_observations": 0, "observations": [], "review_status": REVIEW,
            "definitions": definitions(programme), "controls": controls(programme),
            "metric_gate_records": gate_records(programme), "links": expected_links(programme),
            "retained_registry_gate_ids": sorted(programme.indexes()["gates"]),
            "retained_residual_obligation_ids": [r["obligation_id"] for r in programme.manifest["residual_obligations"]],
            "unresolved": {"all_programme_predicates": "required; none discharged by this crosswalk",
                           "all_44_plan_reconciliations": "retained unchanged in accepted registry",
                           "equivalence_reviews": "none available; pending independent review",
                           "unknown_statistics_or_units": "null/explicit unresolved, never inferred from similar labels",
                           "dispatch_and_runtime_evaluation": "future separately reviewed slice"}}


@dataclass
class MetricCrosswalk:
    path: Path
    programme: inputs.Programme | None = None
    document: dict = field(default_factory=dict)
    load_errors: list = field(default_factory=list)


def load_metrics(metrics_path) -> MetricCrosswalk:
    path = Path(metrics_path).resolve()
    result = MetricCrosswalk(path)
    try:
        result.document = inputs.decode_json(path.read_bytes())
        if path.parent.name != "benchmarks":
            raise ValueError("metric file must be under repository benchmarks")
        root = path.parent.parent
        manifest = inputs.input_path(root, result.document["registry_manifest"])
        if result.document["registry_manifest"] != "benchmarks/manifest.json":
            raise ValueError("accepted programme registry path is required")
        result.programme = inputs.load_programme(manifest)
    except (OSError, ValueError, TypeError, KeyError) as exc:
        result.load_errors.append(inputs.error("metrics_load", path, exc))
    return result


def validate_metrics(crosswalk: MetricCrosswalk) -> dict:
    errors = list(crosswalk.load_errors)
    summary = {"validation_scope": "proposed metric definitions and crosswalk structure only",
               "programme_denominator_complete": False, "dispatch_ready": False,
               "certification_available": False, "successful_observations": 0, "semantic_review": REVIEW}

    def require(ok, code, location, message):
        if not ok:
            errors.append(inputs.error(code, location, message))
    if errors:
        return {"valid": False, "errors": errors, "summary": summary}
    try:
        p, d = crosswalk.programme, crosswalk.document
        checked = inputs.validate_programme(p)
        errors.extend(checked["errors"])
        if not checked["valid"]:
            return {"valid": False, "errors": errors, "summary": summary}
        require(set(d) == DOCUMENT_KEYS, "document_fields", "metrics", "unknown fields cannot introduce parallel success claims or alternate definitions")
        require(d["registry_manifest"] == "benchmarks/manifest.json", "source_pin", "registry", "accepted registry path required")
        require(d["schema"] == "housecat-metric-crosswalk-v1", "schema", "metrics", "unsupported schema")
        require(d["registry_semantic_sha256"] == inputs.fingerprint(p.manifest), "source_pin", "registry", "accepted registry definition changed")
        for field_name in ("programme_denominator_complete", "dispatch_ready", "certification_available"):
            require(d[field_name] is False, "false_claim", field_name, "no completeness/dispatch/certification claim allowed")
        require(d["successful_observations"] == 0 and d["observations"] == [] and d["review_status"] == REVIEW,
                "false_claim", "metrics", "no observed success or semantic acceptance exists")
        mids = [m["metric_id"] for m in d["definitions"]]
        require(Counter(mids) == Counter(METRICS), "metric_membership", "definitions", "exactly all eighteen metric IDs required")
        require(d["definitions"] == definitions(p), "metric_predicates", "definitions", "source cells, numeric predicates and conjunctions must remain exact")
        require(d["controls"] == controls(p), "measurement_controls", "controls", "all source sampling, artifacts and workload controls required")
        expected_gates = gate_records(p)
        require(d["metric_gate_records"] == expected_gates, "metric_gate_membership", "gates", "all198 complete pinned metric records required")
        require(d["retained_registry_gate_ids"] == sorted(p.indexes()["gates"]), "retained_scope", "gates", "all753 registry gates retained")
        require(d["retained_residual_obligation_ids"] == [r["obligation_id"] for r in p.manifest["residual_obligations"]],
                "retained_scope", "residuals", "all44 unresolved plan records retained")
        expected = expected_links(p)
        expected_by_id = {link["link_id"]: link for link in expected}
        link_ids = [link["link_id"] for link in d["links"]]
        require(Counter(link_ids) == Counter(expected_by_id.keys()), "link_membership", "links", "no omitted or duplicate gate relationships")
        case_index = p.indexes()["cases"]
        for link in d["links"]:
            lid = link["link_id"]
            require(link["relationship"] in {"narrower", "different-workload", "additional", "unresolved"},
                    "unsupported_equivalence", lid, "no equivalent/stronger-on-same-workload relationship has independent proof")
            require(link["semantic_review"] == REVIEW and link["reviewer"] is None and link["review_artifact"] is None
                    and link["current_result"] == "unassessed" and link["discharges_programme_predicate"] is False,
                    "false_claim", lid, "crosswalk authoring cannot discharge programme evidence")
            require(link["programme_metric_id"] in METRICS, "metric_reference", lid, "unknown programme metric")
            ids = link["scope"]["case_ids"]
            require(ids and len(set(ids)) == len(ids) and all(cid in case_index and case_index[cid]["gate_id"] == link["gate_id"] for cid in ids),
                    "case_reference", lid, "nonempty exact gate-owned case subset required")
            if lid in expected_by_id:
                require(link["scope"] == expected_by_id[lid]["scope"], "case_membership", lid, "scope/cohort/source bindings cannot be partial or borrowed")
                require(link == expected_by_id[lid], "relationship_semantics", lid, "explicit source-based relationship/rationale differs from proposed catalogue")
        require(d["unresolved"] == definition_document(p)["unresolved"], "unresolved", "metrics", "pending semantic and programme obligations cannot be removed")
        summary.update(programme_metrics=len(mids), rival_metric_gates=len(expected_gates), links=len(link_ids),
                       required_metric_cohorts=len({cid for link in expected for cid in link["scope"]["case_ids"]}),
                       relationship_counts=dict(Counter(link["relationship"] for link in d["links"])),
                       mapped_rivals_by_metric={mid: sorted({l["rival_id"] for l in d["links"] if l["programme_metric_id"] == mid}) for mid in METRICS},
                       retained_registry_gates=753, retained_plan_reconciliations=44)
    except (OSError, ValueError, TypeError, KeyError, AttributeError) as exc:
        errors.append(inputs.error("metrics_shape", "metrics", exc))
    return {"valid": not errors, "errors": errors, "summary": summary}


def main():
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("metrics", nargs="?", default=str(Path(__file__).resolve().parents[1] / "benchmarks/metrics.json"))
    args = parser.parse_args()
    report = validate_metrics(load_metrics(args.metrics))
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report["valid"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
