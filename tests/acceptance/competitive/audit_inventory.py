"""Independent lossless-coverage checks; does not certify semantic decomposition."""
import argparse
import csv
import io
import json
import re
import subprocess
from pathlib import Path


def normalized(text):
    return " ".join(text.split())


def audit(root, commit):
    def read(path):
        if commit:
            return subprocess.check_output(["git", "show", f"{commit}:docs/competitive/{path.name}"],
                cwd=root, encoding="utf-8")
        return path.read_text(encoding="utf-8-sig")
    rows = list(csv.DictReader(io.StringIO(read(root / "requirements.csv"))))
    results = {}
    errors = []
    ids = [row["requirement_id"] for row in rows]
    if len(ids) != len(set(ids)):
        errors.append("Duplicate requirement IDs")
    for report in sorted(root.glob("*.md")):
        if report.name == "README.md":
            continue
        text = read(report)
        selected = [r for r in rows if r["report path"] == f"docs/competitive/{report.name}"]
        # Locate the capability table; Transit also has a separate edition table.
        table_rows = []
        in_capability_table = False
        for line in text.splitlines():
            if not line.startswith("|"):
                in_capability_table = False
                continue
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            if cells[0].lower() == "capability":
                in_capability_table = True
                continue
            if not in_capability_table:
                continue
            if all(re.fullmatch(r":?-+:?", c) for c in cells):
                continue
            table_rows.append(normalized(" | ".join(cells)))
        imported_table = [normalized(r["source wording"]) for r in selected if "-cap-" in r["requirement_id"]]
        if table_rows != imported_table:
            errors.append(f"{report.stem}: capability text/order mismatch")
        parents = list(re.finditer(r"^([1-5])\. (.*?)(?=^\d\. |^## |\Z)", text, re.M | re.S))
        if len(parents) != 5:
            errors.append(f"{report.stem}: independently found {len(parents)} parents")
        for parent in parents:
            prefix = f"{report.stem}-scenario-{parent[1]}-"
            children = [r for r in selected if r["requirement_id"].startswith(prefix)]
            reconstructed = normalized(" ".join(r["source wording"] for r in children))
            exact_parent = normalized(parent[2])
            stored_parents = [normalized(r.get("parent wording", "")) for r in children]
            # A split can consume semicolon separators only when exact parent text also survives.
            separators_only = (stored_parents and all(p == exact_parent for p in stored_parents)
                and normalized(exact_parent.replace(";", " ")) == normalized(reconstructed.replace(";", " ")))
            if exact_parent != reconstructed and not separators_only:
                errors.append(f"{prefix}: parent text not losslessly reconstructed")
        results[report.stem] = {"capability_rows": len(table_rows), "parent_scenarios": len(parents),
            "scenario_rows": len(selected) - len(imported_table),
            "lanes": sorted({r["lane"] for r in selected})}
    caveats = sorted({r["edition caveat"] for r in rows})
    result = {"commit": commit, "rows": len(rows), "reports": results, "text_coverage_errors": errors,
        "distinct_edition_caveats": len(caveats),
        "placeholder_edition_rows": sum(r["edition caveat"] == "See report edition/deployment caveats" for r in rows),
        "semantic_acceptance": "NOT CERTIFIED: compound clauses, editions and accountable routing need review"}
    print(json.dumps(result, ensure_ascii=True, indent=2))
    return 1 if errors else 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("report_directory", type=Path)
    parser.add_argument("--commit", help="Read immutable Git blobs, avoiding a concurrently edited inventory")
    args = parser.parse_args()
    raise SystemExit(audit(args.report_directory, args.commit))
