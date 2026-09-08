"""Independent source/graph observations for e2a4e61; never product evidence."""
from collections import Counter
from copy import deepcopy
import csv
import importlib.util
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]


def read(name):
    with (HERE / name).open(encoding="utf-8", newline="") as handle:
        return list(csv.DictReader(handle))


gates = read("cafetran-gates.csv")
mapping = read("source-map.csv")
cases = read("cases.csv")
profiles = read("applicability.csv")
lock = json.loads((HERE / "source-lock.json").read_text(encoding="utf-8"))
with (ROOT / "docs/competitive/requirements.csv").open(encoding="utf-8", newline="") as handle:
    source = {r["requirement_id"]: r for r in csv.DictReader(handle)
              if r["requirement_id"].startswith("cafetran-")}
original_edges = [e for e in mapping if e["source_kind"] == "immutable-inventory"]
assert {e["source_id"] for e in original_edges} == set(source)
assert all(e["source_excerpt"] == source[e["source_id"]]["source wording"] for e in original_edges)
assert all(e["covered_clause"] in e["source_excerpt"] for e in mapping)
assert all(g["current_result"] == "unassessed" for g in gates)
assert all(c["current_result"] == "unassessed" for c in cases)

# This adversarial check uses the author's checker as the object under test.
# It removes an explicit native requirement while retaining every OS and gate.
spec = importlib.util.spec_from_file_location("pilot_validator", HERE / "validate_pilot.py")
validator = importlib.util.module_from_spec(spec)
spec.loader.exec_module(validator)
mutated = deepcopy(cases)
removed = next(c for c in mutated if c["gate_id"] == "CT-K09" and c["os"] == "Windows")
mutated.remove(removed)
mutation_errors = validator.check(gates, mapping, mutated, profiles, lock)

by_id = {g["gate_id"]: g for g in gates}
print(json.dumps({
    "reviewed_source_commit": "e2a4e616a8789a71c1b80f7825b94d8163b3fbb6",
    "original_ids_preserved": len(source),
    "original_edges_with_exact_source_text": len(original_edges),
    "all_edges": len(mapping),
    "gate_kinds": dict(Counter(g["gate_kind"] for g in gates)),
    "declared_cases": len(cases),
    "unique_actions": len({g["action"] for g in gates}),
    "unique_oracles": len({g["observable_oracle"] for g in gates}),
    "context_sources": sorted({e["source_id"] for e in mapping if e["source_kind"] == "report-context"}),
    "cost_case_profiles": sorted({c["applicability_id"] for c in cases if c["gate_id"] == "CT-M-cost"}),
    "cost_action": by_id["CT-M-cost"]["action"],
    "career_gate_case_labels": {gid: [c["variation_setup"] for c in cases if c["gate_id"] == gid]
                                for gid in ("CT-T07", "CT-T08", "CT-T09")},
    "missing_native_case_mutation": {"removed": removed["case_id"],
        "variation": removed["variation_setup"], "checker_rejected": bool(mutation_errors),
        "errors": mutation_errors},
    "acceptance": "Source representation observed; execution-template findings require independent review report",
}, ensure_ascii=False, indent=2))
