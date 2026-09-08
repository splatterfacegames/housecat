"""Read immutable proposal blobs; structural evidence, not semantic certification."""
import argparse
import csv
import io
import json
import subprocess
from collections import Counter


def norm(value):
    return " ".join(value.split())


def audit(worktree, commit):
    def blob(name):
        return subprocess.check_output(
            ["git", "show", f"{commit}:docs/competitive/{name}"],
            cwd=worktree, encoding="utf-8",
        )

    def rows(name):
        return list(csv.DictReader(io.StringIO(blob(name))))

    base = rows("requirements.csv")
    proposal = rows("requirements-atomic-proposal.csv")
    routing = rows("requirements-routing-proposal.csv")
    base_by_id = {row["requirement_id"]: row for row in base}
    routes_by_id = {row["requirement_id"]: row for row in routing}
    scenario = [row for row in proposal if row["parent scenario"]]
    edition = {}
    for rival in sorted({row["requirement_id"].split("-")[0] for row in proposal}):
        selected = [row for row in proposal if row["requirement_id"].startswith(rival + "-")]
        facts = {row["normalized edition fact"] for row in selected}
        source = norm(blob(rival + ".md"))
        edition[rival] = {
            "distinct_facts": len(facts),
            "all_facts_are_source_substrings": all(norm(fact) in source for fact in facts),
        }
    changed = subprocess.check_output(
        ["git", "diff", "--name-only", f"{commit}^", commit],
        cwd=worktree, encoding="utf-8",
    ).splitlines()
    route_changes = [row["requirement_id"] for row in proposal
        if row["primary lane"] != routes_by_id[row["requirement_id"]]["proposed primary lane"]]
    result = {
        "commit": commit,
        "source_rows": len(base),
        "proposal_rows": len(proposal),
        "same_id_set": {row["requirement_id"] for row in proposal} == set(base_by_id),
        "classification_counts": dict(Counter(row["unit classification"] for row in proposal)),
        "child_focus_exactly_old_source_wording": sum(
            row["child focus"] == base_by_id[row["requirement_id"]]["source wording"] for row in proposal
        ),
        "scenario_atomic_unit_equals_old_full_parent": sum(
            norm(row["atomic unit"]) == norm(base_by_id[row["requirement_id"]]["parent wording"])
            for row in scenario
        ),
        "scenario_rows": len(scenario),
        "distinct_scenario_atomic_units": len({row["atomic unit"] for row in scenario}),
        "distinct_atomic_units_all_rows": len({row["atomic unit"] for row in proposal}),
        "primary_route_change_count_vs_routing_proposal": len(route_changes),
        "primary_route_change_sample": route_changes[:12],
        "evidence_only": [row["requirement_id"] for row in proposal
            if row["unit classification"] == "evidence-only"],
        "edition": edition,
        "requirements_csv_changed_by_commit": "docs/competitive/requirements.csv" in changed,
        "semantic_acceptance": "NOT CERTIFIED: independently review source meaning, exclusions and edition applicability",
    }
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("worktree")
    parser.add_argument("commit")
    args = parser.parse_args()
    audit(args.worktree, args.commit)
