"""Validate the CafeTran reference contract, never runtime parity or semantics."""
from __future__ import annotations

import argparse
import copy
import csv
import hashlib
import itertools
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
    by_case = {row["case_id"]: row for row in cases}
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
        for field in ("fixture_setup", "action", "observable_oracle", "match_criterion", "exceed_criterion", "aggregation_rule", "contract_dependencies", "rival_edition_entitlement", "external_blocker"):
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
    # Dimension products, including multiplicity, are the invariant. Case IDs
    # alone and total counts cannot detect a missing/replaced combination.
    contract = lock["execution_contract"]
    require(contract["career_sizes"] == [1000, 100000, 150000, 1000000], "career scope changed")
    require(contract["career_routes"] == ["desktop", "CLI", "MCP"], "career adapter scope changed")
    require(contract["ime_os"] == ["Windows", "macOS", "Linux"] and contract["ime_popup"] == ["open", "closed"], "IME scope changed")
    ime_expected = Counter(itertools.product(contract["ime_os"], ["Japanese IME; popup " + p for p in contract["ime_popup"]]))
    ime_actual = Counter((c["os"], c["variation_setup"]) for c in cases if c["gate_id"] == "CT-K09")
    require(ime_actual == ime_expected, "native IME OS x popup matrix collapsed")
    permission_expected = Counter(" / ".join(t) for t in itertools.product(contract["permission_resources"], contract["permission_routes"]))
    permission_actual = Counter(c["variation_setup"] for c in cases if c["gate_id"] == "CT-O06")
    require(permission_actual == permission_expected, "permission resource x route matrix collapsed")
    sizes = [str(n) for n in contract["career_sizes"]]
    for gid in ("CT-T07", "CT-T08", "CT-T09"):
        actual = Counter((c.get("corpus_size"), c.get("adapter")) for c in cases if c["gate_id"] == gid)
        require(actual == Counter(itertools.product(sizes, contract["career_routes"])), gid + " size x adapter matrix collapsed")
    for case in cases:
        if case.get("corpus_size"):
            try:
                n = int(case["corpus_size"])
                require(n in contract["career_sizes"], case["case_id"] + " undeclared size")
                require(case["late_id"] == f"C{n-1:06d}" and case["last_id"] == f"C{n:06d}" and case["expected_cardinality"] == str(n), case["case_id"] + " incorrect size-bound IDs/cardinality")
            except (ValueError, KeyError):
                errors.append(case["case_id"] + " malformed size binding")
        if case.get("source_case_id"):
            original = by_case.get(case["source_case_id"])
            require(original is not None and case["source_gate_id"] == original["gate_id"], case["case_id"] + " invalid source observation")
            if original:
                for field in ("corpus_size", "late_id", "last_id", "expected_cardinality", "adapter", "os", "applicability_id"):
                    require(case.get(field) == original.get(field), case["case_id"] + " source observation dimension drift: " + field)
    for gid in ("CT-M-retrieval", "CT-M-latency"):
        actual = Counter((c.get("corpus_size"), c.get("cache_mode")) for c in cases if c["gate_id"] == gid)
        require(actual == Counter(itertools.product(sizes, ("cold", "warm"))), gid + " size x cache matrix collapsed")
    require(Counter((c.get("corpus_size"), c.get("segment_count")) for c in cases if c["gate_id"] == "CT-M-resources") == Counter(itertools.product(sizes, ("1000", "100000"))), "resource size x segment matrix collapsed")
    for gid in ("CT-M-task-time", "CT-M-file-correctness", "CT-M-resource-fidelity"):
        deps = set(by_id[gid]["gate_dependencies"].split(";"))
        expected = Counter(c["case_id"] for c in cases if c["gate_id"] in deps)
        actual = Counter(c.get("source_case_id") for c in cases if c["gate_id"] == gid and c.get("source_case_id"))
        require(actual == expected, gid + " does not measure every declared source workflow case")
    require(Counter((c.get("source_gate_id"), c.get("edit_variation")) for c in cases if c["gate_id"] == "CT-M-file-correctness" and c.get("source_gate_id") in {"CT-D01", "CT-D02"}) == Counter(itertools.product(("CT-D01", "CT-D02"), ("no-op", "single-edit"))), "native file-correctness no-op/single-edit matrix collapsed")
    for gid in ("CT-M-terminology", "CT-M-qa"):
        expected_profiles = {by_id[d]["applicability_id"] for d in by_id[gid]["gate_dependencies"].split(";")}
        actual = Counter((c["applicability_id"], c.get("measurement")) for c in cases if c["gate_id"] == gid)
        require(actual == Counter(itertools.product(expected_profiles, ("quality", "operator-correction-time"))), gid + " quality/correction observations missing")
    expected_cost = {"desktop-only": "desktop-only", "LAN-TM": "rendezvous", "local-MT": "local-ai", "consented-cloud-MT": "ai"}
    require(contract["cost_strata"] == expected_cost, "cost deployment scope changed")
    require(Counter((c.get("cost_stratum"), c["applicability_id"]) for c in cases if c["gate_id"] == "CT-M-cost") == Counter(expected_cost.items()), "cost stratum matrix collapsed")
    for gid, prefix in lock["original_metric_actions"].items():
        require(by_id[gid]["action"].startswith(prefix), gid + " original workload/adjudication/protocol removed")
    require(by_id["CT-M-cost"]["action"] == lock["original_metric_actions"]["CT-M-cost"], "original cost controls changed")
    require("cannot pass declared preservation until resolved" in by_id["CT-T09"]["observable_oracle"], "unsupported TMX conversion guard removed")
    require("15%" not in by_id["CT-M-interoperability"]["match_criterion"], "interoperability match includes superiority gain")
    require(all(c.get("expected_target") == "閉鎖じる" and c.get("replacement_start_utf8") == "0" and c.get("replacement_end_utf8") == "3" for c in cases if c["gate_id"] == "CT-K04"), "autocomplete completion oracle drift")
    require(all(c.get("expected_target") == "前圧力逃し弁後" for c in cases if c["gate_id"] == "CT-T10"), "typing/assembly completion oracle drift")
    require(by_id.get("CT-D03", {}).get("gate_kind") == "scope-resolution", "unknown format scope removed")

    # Typed state graph: interoperability:matched -> file-correctness:matched,
    # file-correctness:exceeded -> interoperability:exceeded -> its own matched.
    # Collapsing states to gate names would invent an artificial cycle here.
    edges_by_gate = {}
    graph = {}
    edge_fields = {"for_state", "branch", "gate_id", "required_state", "case_ids"}
    for gate in gates:
        gid = gate["gate_id"]
        try:
            edges = json.loads(gate.get("prerequisites_json", ""))
        except (ValueError, TypeError):
            errors.append(gid + " malformed typed prerequisites")
            edges = []
        if not isinstance(edges, list):
            errors.append(gid + " prerequisites must be an array")
            edges = []
        valid = []
        for edge in edges:
            if not isinstance(edge, dict) or set(edge) != edge_fields:
                errors.append(gid + " prerequisite fields missing/invalid")
                continue
            if edge["for_state"] not in {"matched", "exceeded"} or edge["required_state"] not in {"matched", "exceeded"} or edge["branch"] not in {"always", "ceiling"}:
                errors.append(gid + " invalid prerequisite state/branch")
                continue
            require(edge["branch"] == "always" or edge["for_state"] == "exceeded", gid + " conditional match prerequisite")
            require(edge["gate_id"] in by_id, gid + " missing typed prerequisite gate")
            case_ids = edge["case_ids"]
            if not isinstance(case_ids, list) or not case_ids or not all(isinstance(v, str) for v in case_ids):
                errors.append(gid + " prerequisite needs explicit evidence case IDs")
                continue
            require(len(set(case_ids)) == len(case_ids), gid + " repeated prerequisite evidence case")
            require(all(cid in by_case and by_case[cid]["gate_id"] == edge["gate_id"] for cid in case_ids), gid + " prerequisite evidence is not from referenced gate")
            graph.setdefault((gid, edge["for_state"]), set()).add((edge["gate_id"], edge["required_state"]))
            valid.append(edge)
        edges_by_gate[gid] = valid
        require(len({(e["for_state"], e["branch"], e["gate_id"], e["required_state"]) for e in valid}) == len(valid), gid + " duplicate typed prerequisite")

    def has_edge(gid, target, required="matched", for_state="matched", branch="always", selected=None):
        return any(e["gate_id"] == target and e["required_state"] == required and e["for_state"] == for_state and e["branch"] == branch and (selected is None or set(e["case_ids"]) == set(selected)) for e in edges_by_gate.get(gid, []))

    for gate in gates:
        for dep in gate["gate_dependencies"].split(";"):
            if dep != "none":
                require(has_edge(gate["gate_id"], dep, selected=[c["case_id"] for c in cases if c["gate_id"] == dep]), gate["gate_id"] + " untyped/incomplete implementation prerequisite " + dep)
        if gate["gate_kind"] == "metric":
            require(has_edge(gate["gate_id"], gate["gate_id"], for_state="exceeded", selected=[c["case_id"] for c in cases if c["gate_id"] == gate["gate_id"]]), gate["gate_id"] + " exceed bypasses its matched state")
    for gid, target, required, for_state, branch in [
        ("CT-M-interoperability", "CT-M-file-correctness", "matched", "matched", "always"),
        ("CT-M-file-correctness", "CT-M-interoperability", "exceeded", "exceeded", "always"),
        ("CT-M-retrieval", "CT-M-task-time", "exceeded", "exceeded", "ceiling"),
        ("CT-M-resources", "CT-M-retrieval", "matched", "matched", "always"),
        ("CT-M-resources", "CT-M-latency", "matched", "matched", "always"),
        ("CT-M-privacy", "CT-M-installation", "matched", "exceeded", "always"),
        ("CT-M-cost", "CT-O05", "matched", "matched", "always"),
        ("CT-M-cost", "CT-W08", "matched", "matched", "always"),
    ]:
        require(has_edge(gid, target, required, for_state, branch), gid + " missing state-qualified prerequisite " + target + ":" + required)
    timed_resource_cases = [c["case_id"] for c in cases if c["gate_id"] == "CT-M-task-time" and c.get("source_gate_id") in {"CT-G03", "CT-T09"}]
    require(len(timed_resource_cases) == 13, "maintenance/export timing subset incomplete")
    require(has_edge("CT-M-resource-fidelity", "CT-M-task-time", "exceeded", "exceeded", selected=timed_resource_cases), "resource fidelity does not require the exact exceeded maintenance/export subset")

    def visit(node, active, done):
        if node in active:
            errors.append("typed prerequisite cycle at " + ":".join(node))
            return
        if node in done:
            return
        for dep in graph.get(node, set()):
            visit(dep, active | {node}, done)
        done.add(node)
    done = set()
    for node in graph:
        visit(node, set(), done)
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
        for case in inputs[2]:
            if case["gate_id"] == "CT-K09" or case["gate_id"] in {"CT-T07", "CT-T08", "CT-T09"}:
                cid = case["case_id"]
                reject("missing matrix cell " + cid, lambda x, cid=cid: x[2].__setitem__(slice(None), [c for c in x[2] if c["case_id"] != cid]))
        permission_cases = [c for c in inputs[2] if c["gate_id"] == "CT-O06"]
        for i, case in enumerate(permission_cases):
            other = permission_cases[(i + 1) % len(permission_cases)]["variation_setup"]
            cid = case["case_id"]
            reject("duplicate permission tuple " + cid, lambda x, cid=cid, other=other: next(c for c in x[2] if c["case_id"] == cid).update(variation_setup=other))
        reject("missing desktop-only cost", lambda x: x[2].__setitem__(slice(None), [c for c in x[2] if c.get("cost_stratum") != "desktop-only"]))
        reject("wrong late-ID/cardinality", lambda x: next(c for c in x[2] if c["gate_id"] == "CT-T09" and c["corpus_size"] == "1000").update(late_id="C149999", expected_cardinality="150000"))
        reject("missing operator export timing", lambda x: x[2].__setitem__(slice(None), [c for c in x[2] if not (c["gate_id"] == "CT-M-task-time" and c.get("source_gate_id") == "CT-T09" and c.get("corpus_size") == "150000")]))
        reject("missing native no-op observation", lambda x: x[2].__setitem__(slice(None), [c for c in x[2] if not (c["gate_id"] == "CT-M-file-correctness" and c.get("source_gate_id") == "CT-D01" and c.get("edit_variation") == "no-op")]))
        reject("lost original terminology gold controls", lambda x: next(g for g in x[0] if g["gate_id"] == "CT-M-terminology").update(action="Time corrections on a 100-term gold set."))
        reject("lost original QA gold controls", lambda x: next(g for g in x[0] if g["gate_id"] == "CT-M-qa").update(action="Time corrections on a 200-unit gold set."))
        reject("lost original cost controls", lambda x: next(g for g in x[0] if g["gate_id"] == "CT-M-cost").update(action="Meter one desktop workload."))

        def change_edge(x, consumer, target, op):
            gate = next(g for g in x[0] if g["gate_id"] == consumer)
            edges = json.loads(gate["prerequisites_json"])
            e = next(e for e in edges if e["gate_id"] == target)
            op(edges, e)
            gate["prerequisites_json"] = json.dumps(edges)

        reject("missing typed cross-metric edge", lambda x: change_edge(x, "CT-M-file-correctness", "CT-M-interoperability", lambda es, e: es.remove(e)))
        reject("untyped prerequisite state", lambda x: change_edge(x, "CT-M-file-correctness", "CT-M-interoperability", lambda es, e: e.pop("required_state")))
        reject("invalid prerequisite state", lambda x: change_edge(x, "CT-M-file-correctness", "CT-M-interoperability", lambda es, e: e.update(required_state="partial")))
        reject("weakened interoperability evidence", lambda x: change_edge(x, "CT-M-file-correctness", "CT-M-interoperability", lambda es, e: e.update(required_state="matched")))
        reject("artificial matched-exceeded cycle", lambda x: change_edge(x, "CT-M-interoperability", "CT-M-file-correctness", lambda es, e: e.update(required_state="exceeded")))
        reject("wrong timed evidence subset", lambda x: change_edge(x, "CT-M-resource-fidelity", "CT-M-task-time", lambda es, e: e.update(case_ids=[next(c["case_id"] for c in x[2] if c["gate_id"] == "CT-M-task-time" and c.get("source_gate_id") == "CT-K01")])))
        reject("interoperability gain required for match", lambda x: next(g for g in x[0] if g["gate_id"] == "CT-M-interoperability").update(match_criterion="Requires >=15% faster handoff."))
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
        "typed_prerequisite_edges": sum(len(json.loads(g["prerequisites_json"])) for g in gates),
        "rejected_mutation_count": len(mutations),
        "rejected_mutations": mutations,
    }, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
