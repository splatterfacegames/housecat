"""Validate the CafeTran reference contract, never runtime parity or semantics."""
from __future__ import annotations

import argparse
import copy
import csv
import hashlib
import json
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]


def read_csv(name):
    with (HERE / name).open(encoding="utf-8", newline="") as handle:
        return list(csv.DictReader(handle))


def check(gates, mapping, cases, profiles, lock):
    errors = []

    def require(ok, message):
        if not ok:
            errors.append(message)

    for name, expected in lock["files"].items():
        require(hashlib.sha256((ROOT / name).read_bytes()).hexdigest() == expected,
                "immutable source changed: " + name)
    with (ROOT / "docs/competitive/requirements.csv").open(encoding="utf-8-sig", newline="") as handle:
        inventory = list(csv.DictReader(handle))
    require(len(inventory) == lock["inventory_rows"] == 424, "source inventory must retain 424 rows")
    source = {row["requirement_id"]: row for row in inventory if row["requirement_id"].startswith("cafetran-")}
    require(sorted(source) == lock["cafetran_inventory_ids"], "original CafeTran ID set changed")
    by_id = {row["gate_id"]: row for row in gates}
    profile_ids = {row["applicability_id"] for row in profiles}
    require(len(by_id) == len(gates), "duplicate gate ID")
    require(len(profile_ids) == len(profiles), "duplicate applicability profile")
    require(len({c["case_id"] for c in cases}) == len(cases), "duplicate case ID")
    for gate in gates:
        gid = gate["gate_id"]
        require(gate["gate_kind"] in {"implementation", "metric", "scope-resolution"}, gid + " invalid kind")
        require(gate["current_result"] == "unassessed" and gate["dispatch_review"] == "pending-L00-L15", gid + " unauthorized acceptance/dispatch claim")
        require(gate["relevance"] == "required", gid + " silently excluded")
        require(gate["fixture_state"] == "specified-not-materialized", gid + " invented fixture acquisition")
        require(not any(gate[k] for k in ("artifact", "tested_commit", "reviewer")), gid + " invented observation evidence")
        require(gate["applicability_id"] in profile_ids, gid + " missing applicability")
        for field in ("fixture_setup", "action", "observable_oracle", "contract_dependencies", "rival_edition_entitlement", "external_blocker"):
            require(bool(gate[field].strip()), gid + " missing " + field)
        require(gate["primary_owner"] != "L15", gid + " reviewer assigned implementation")
        require(gate["primary_owner"] not in gate["support_owners"].split(";"), gid + " duplicated primary/support owner")
        require(gate["primary_owner"] in {f"L{x:02}" for x in range(1, 15)}, gid + " invalid primary owner")
        if gate["gate_kind"] == "metric":
            require(gate["primary_owner"] == "L01", gid + " metric needs measurement owner")
            require(any(c.isdigit() for c in gate["observable_oracle"]), gid + " metric lacks numerical rule")
            require("95%" in gate["observable_oracle"] or gid == "CT-M-cost", gid + " statistical rule missing")
        if gate["gate_kind"] == "implementation":
            require(bool(gate["metric_gate_ids"]), gid + " no actual metric linkage")
        for mid in filter(None, gate["metric_gate_ids"].split(";")):
            require(mid in by_id and by_id[mid]["gate_kind"] == "metric", gid + " invalid metric reference " + mid)
        for dep in gate["gate_dependencies"].split(";"):
            require(dep == "none" or dep in by_id, gid + " missing dependency " + dep)
        require(any(c["gate_id"] == gid for c in cases), gid + " no declared observations")
        require(any(m["gate_id"] == gid for m in mapping), gid + " has no source")
    # Repeated generic fixture context is allowed only as a deliberate fixture ID;
    # actions and oracles must actually distinguish jobs.
    require(len({g["action"] for g in gates}) == len(gates), "repeated generic action")
    require(len({g["observable_oracle"] for g in gates}) == len(gates), "repeated parent oracle")
    for edge in mapping:
        require(edge["gate_id"] in by_id, "dangling source edge")
        require(edge["relation"] in {"requirement", "fixture", "baseline-context", "evidence-context", "metric"}, "invalid map relation")
        require(edge["covered_clause"] in edge["source_excerpt"], "covered clause is not verbatim")
        require(hashlib.sha256(edge["source_excerpt"].encode()).hexdigest() == edge["source_sha256"], "source edge hash mismatch")
        if edge["source_kind"] == "immutable-inventory":
            original = source.get(edge["source_id"])
            require(original is not None and edge["source_excerpt"] == original["source wording"], "source excerpt changed")
        else:
            path = "docs/competitive/cafetran.md" if edge["source_kind"] == "report-context" else "ATTACK_PLAN.md"
            require(edge["source_excerpt"] in (ROOT / path).read_text(encoding="utf-8"), "additional source absent from report/plan")
    represented = {m["source_id"] for m in mapping if m["source_kind"] == "immutable-inventory"}
    require(represented == set(source), "missing/extra original source coverage")
    for case in cases:
        require(case["gate_id"] in by_id and case["applicability_id"] in profile_ids, "dangling case/profile")
        require(case["current_result"] == "unassessed", "unauthorized case success")
        require(not any(case[k] for k in ("artifact", "tested_commit", "reviewer")), "invented case evidence")
    for rid, needed in {
        "cafetran-scenario-1-6": {"CT-K06", "CT-K07", "CT-K08"},
        "cafetran-scenario-2-3": {"CT-T01", "CT-T02", "CT-T03"},
        "cafetran-scenario-2-5": {"CT-T08", "CT-T09"},
        "cafetran-scenario-2-6": {"CT-M-retrieval", "CT-M-latency"},
        "cafetran-scenario-4-2": {"CT-G01", "CT-G02"},
        "cafetran-scenario-5-3": {"CT-W04", "CT-W05", "CT-W06"},
    }.items():
        actual = {m["gate_id"] for m in mapping if m["source_id"] == rid and m["relation"] in {"requirement", "metric"}}
        require(needed <= actual, rid + " lost independently observable outcomes")
    for rid in ("cafetran-scenario-1-3", "cafetran-scenario-1-7"):
        require(any(m["source_id"] == rid and m["relation"] == "requirement" for m in mapping), rid + " behavior hidden as context")
    owner_contract = {
        **{f"CT-K{n:02}": "L11" for n in range(1, 12)},
        **{f"CT-T{n:02}": "L04" for n in (1, 2, 5, 6, 7, 8, 9)},
        "CT-T03": "L11", "CT-T04": "L11", "CT-T10": "L11",
        "CT-G02": "L03", "CT-D01": "L07", "CT-D02": "L07", "CT-D03": "L01",
        "CT-W03": "L11", "CT-W05": "L04", "CT-A04": "L12", "CT-O04": "L13", "CT-O05": "L14", "CT-O06": "L04",
    }
    for gid, owner in owner_contract.items():
        require(gid in by_id and by_id[gid]["primary_owner"] == owner, gid + " capability owner regression")
    require({c["variation_setup"] for c in cases if c["gate_id"] == "CT-K04"} == {"Tab", "Enter"}, "autocomplete acceptance variants collapsed")
    require({c["os"] for c in cases if c["gate_id"] == "CT-K09"} == {"Windows", "macOS", "Linux"}, "native IME OS matrix collapsed")
    require(len([c for c in cases if c["gate_id"] == "CT-O06"]) == 12, "permission route matrix collapsed")
    require(by_id.get("CT-D03", {}).get("gate_kind") == "scope-resolution", "unknown format scope removed")
    # Detect prerequisite cycles, including indirect cycles.
    def visit(gid, active, done):
        if gid in active:
            errors.append("gate dependency cycle at " + gid)
            return
        if gid in done or gid not in by_id:
            return
        for dep in by_id[gid]["gate_dependencies"].split(";"):
            if dep != "none":
                visit(dep, active | {gid}, done)
        done.add(gid)
    done = set()
    for gid in by_id:
        visit(gid, set(), done)
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    inputs = [read_csv("cafetran-gates.csv"), read_csv("source-map.csv"), read_csv("cases.csv"), read_csv("applicability.csv"), json.loads((HERE / "source-lock.json").read_text(encoding="utf-8"))]
    errors = check(*inputs)
    if errors:
        raise SystemExit("\n".join(errors))
    mutations = []
    if args.self_test:
        def reject(label, mutate):
            altered = copy.deepcopy(inputs)
            mutate(altered)
            if not check(*altered):
                raise SystemExit("validator accepted invalid mutation: " + label)
            mutations.append(label)
        reject("missing source", lambda x: x[1].__setitem__(slice(None), [m for m in x[1] if m["source_id"] != "cafetran-scenario-1-7"]))
        reject("wrong DOCX owner", lambda x: next(g for g in x[0] if g["gate_id"] == "CT-D01").update(primary_owner="L06"))
        reject("hidden IME requirement", lambda x: [m.update(relation="evidence-context") for m in x[1] if m["source_id"] == "cafetran-scenario-1-7"])
        reject("collapsed Tab/Enter", lambda x: x[2].__setitem__(slice(None), [c for c in x[2] if not (c["gate_id"] == "CT-K04" and c["variation_setup"] == "Enter")]))
        reject("missing metric linkage", lambda x: x[0][0].update(metric_gate_ids=""))
        reject("unauthorized matched claim", lambda x: x[0][0].update(current_result="matched"))
        reject("parent oracle duplication", lambda x: x[0][1].update(observable_oracle=x[0][0]["observable_oracle"]))
    gates, mapping, cases, profiles, _ = inputs
    print(json.dumps({
        "validation": "PASS: structural contract only; semantic review and runtime acceptance not certified",
        "original_inventory_rows": 424,
        "original_cafetran_source_ids_represented": len({m["source_id"] for m in mapping if m["source_kind"] == "immutable-inventory"}),
        "gates_by_kind": dict(Counter(g["gate_kind"] for g in gates)),
        "declared_cases": len(cases),
        "case_applicability_profiles": len({c["applicability_id"] for c in cases}),
        "profiles_with_unverified_entitlements_or_versions": len(profiles),
        "scope_obligations_pending": [g["gate_id"] for g in gates if g["gate_kind"] == "scope-resolution"],
        "successful_observations": 0,
        "rejected_mutations": mutations,
    }, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
