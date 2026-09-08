"""Independent v2.1 source/matrix/state-graph checks; no runtime certification."""
from collections import Counter, defaultdict
import csv
import io
import itertools
import json
from pathlib import Path
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
ORIGINAL = "e2a4e616a8789a71c1b80f7825b94d8163b3fbb6"


def blob(path):
    return subprocess.check_output(["git", "show", f"{ORIGINAL}:{path}"], cwd=ROOT)


def rows(path):
    with path.open(encoding="utf-8", newline="") as handle:
        return list(csv.DictReader(handle))


gates = rows(HERE / "cafetran-gates.csv")
cases = rows(HERE / "cases.csv")
by_gate = {g["gate_id"]: g for g in gates}
by_case = {c["case_id"]: c for c in cases}
original = {g["gate_id"]: g for g in csv.DictReader(io.StringIO(
    blob("tests/acceptance/competitive/ledger-pilot/cafetran-gates.csv").decode("utf-8")))}
# Git normalizes working-tree line endings; compare committed source blobs.
for path in ("docs/competitive/cafetran.md", "docs/competitive/requirements.csv",
             "tests/acceptance/competitive/ledger-pilot/source-map.csv"):
    assert subprocess.check_output(["git", "show", f"HEAD:{path}"], cwd=ROOT) == blob(path), path
controls = ("task-time", "retrieval", "latency", "resource-fidelity", "terminology", "qa", "cost")
for name in controls:
    gid = "CT-M-" + name
    assert by_gate[gid]["action"].startswith(original[gid]["action"]), gid
assert by_gate["CT-M-cost"]["action"] == original["CT-M-cost"]["action"]

sizes = (1000, 100000, 150000, 1000000)
routes = ("desktop", "CLI", "MCP")
for gid in ("CT-T07", "CT-T08", "CT-T09"):
    selected = [c for c in cases if c["gate_id"] == gid]
    assert Counter((int(c["corpus_size"]), c["adapter"]) for c in selected) == Counter(itertools.product(sizes, routes))
for c in cases:
    if c["corpus_size"]:
        n = int(c["corpus_size"])
        assert n in sizes and c["late_id"] == f"C{n-1:06d}" and c["last_id"] == f"C{n:06d}"
        assert int(c["expected_cardinality"]) == n
assert Counter((c["os"], c["variation_setup"]) for c in cases if c["gate_id"] == "CT-K09") == Counter(
    itertools.product(("Windows", "macOS", "Linux"), ("Japanese IME; popup open", "Japanese IME; popup closed")))
assert Counter(c["variation_setup"] for c in cases if c["gate_id"] == "CT-O06") == Counter(
    " / ".join(t) for t in itertools.product(("master-restricted", "client-restricted", "project-allowed"),
                                            ("desktop", "CLI", "MCP", "shared service")))
assert Counter((c["cost_stratum"], c["applicability_id"]) for c in cases if c["gate_id"] == "CT-M-cost") == Counter(
    (("desktop-only", "desktop-only"), ("LAN-TM", "rendezvous"), ("local-MT", "local-ai"), ("consented-cloud-MT", "ai")))
edges = {g["gate_id"]: json.loads(g["prerequisites_json"]) for g in gates}
graph = defaultdict(set)
for gid, values in edges.items():
    for edge in values:
        assert all(by_case[cid]["gate_id"] == edge["gate_id"] for cid in edge["case_ids"])
        graph[(gid, edge["for_state"])].add((edge["gate_id"], edge["required_state"]))
visited, active = set(), set()


def visit(node):
    assert node not in active, node
    if node in visited:
        return
    active.add(node)
    for target in graph.get(node, ()):
        visit(target)
    active.remove(node)
    visited.add(node)


for node in list(graph):
    visit(node)
timed = {c["case_id"] for c in cases if c["gate_id"] == "CT-M-task-time"
         and c["source_gate_id"] in ("CT-G03", "CT-T09")}
assert len(timed) == 13
assert any(e["gate_id"] == "CT-M-task-time" and e["for_state"] == e["required_state"] == "exceeded"
           and set(e["case_ids"]) == timed for e in edges["CT-M-resource-fidelity"])
assert all(g["current_result"] == "unassessed" and g["dispatch_review"] == "pending-L00-L15" for g in gates)
assert all(c["current_result"] == "unassessed" for c in cases)
print(json.dumps({"reviewed_commit": "1aed0b487e0b76e1c93bda85094bd55bf2500b61",
    "original_source_blobs_unchanged": 3, "original_metric_action_controls_preserved": len(controls),
    "career_size_route_cells": 36, "ime_cells": 6, "permission_cells": 12, "cost_strata": 4,
    "typed_edges": sum(map(len, edges.values())), "state_graph_acyclic": True,
    "timed_resource_subset_cases": len(timed), "cases": len(cases),
    "result": "PASS independent source/matrix/graph observations; no product or rival acceptance"}, indent=2))
