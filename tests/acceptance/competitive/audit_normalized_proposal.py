"""Immutable structural audit; equal counts do not certify semantic coverage."""
import argparse
from collections import Counter
import csv
import io
import json
import subprocess


def audit(worktree, commit):
    def rows(name):
        data = subprocess.check_output(
            ["git", "show", f"{commit}:docs/competitive/{name}"],
            cwd=worktree, encoding="utf-8",
        )
        return list(csv.DictReader(io.StringIO(data)))

    source = rows("requirements.csv")
    gates = rows("requirements-normalized-gates.csv")
    mapping = rows("requirements-source-map.csv")
    editions = rows("requirements-edition-facts.csv")
    original = {r["requirement_id"]: r for r in source}
    by_id = {r["source requirement_id"]: r for r in mapping}
    parents = [g for g in gates if g["title"].startswith("Complete ")]
    inspect_ids = [f"crowdin-scenario-5-{n}" for n in range(6, 20)] + [
        "phrase-scenario-5-6", "weblate-scenario-5-6", "weblate-scenario-5-7",
    ]
    result = {
        "commit": commit,
        "source_rows": len(source), "map_rows": len(mapping), "gates": len(gates),
        "source_id_counts_equal": Counter(r["source requirement_id"] for r in mapping)
            == Counter(r["requirement_id"] for r in source),
        "exact_source_wording_preserved": sum(
            r["source wording"] == original[r["source requirement_id"]]["source wording"]
            for r in mapping),
        "gate_kind_counts": dict(Counter(g["gate kind"] for g in gates)),
        "fragment_role_counts": dict(Counter(r["fragment role"] for r in mapping)),
        "fixture_context_counts": dict(Counter(g["fixture context"] for g in gates)),
        "action_counts": dict(Counter(g["action"] for g in gates)),
        "original_parent_gate_count": len(parents),
        "parent_primary_equals_rival_lead": sum(g["primary owner"] == g["rival lead"] for g in parents),
        "supporting_lane_counts": dict(Counter(g["supporting lanes"] for g in gates)),
        "edition_applicability_counts": dict(Counter(g["edition applicability"] for g in gates)),
        "edition_fact_rows": len(editions),
        "selected_mappings": {rid: {k: by_id[rid][k] for k in ("gate_id", "fragment role")}
            for rid in inspect_ids},
        "semantic_acceptance": "NOT CERTIFIED; inspect actual fixture, oracle, owner, edition and scope meaning",
    }
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("worktree")
    parser.add_argument("commit")
    args = parser.parse_args()
    audit(args.worktree, args.commit)
