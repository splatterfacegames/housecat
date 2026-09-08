"""Read-only completeness and local-link checks for the rival-parity Markdown set."""
import csv
import json
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
with (ROOT / "docs/competitive/requirements.csv").open(encoding="utf-8-sig") as stream:
    source = list(csv.DictReader(stream))
requirements = {row["requirement_id"]: row for row in source}
assert len(requirements) == len(source), "Duplicate source IDs"
seen = []
for path in sorted((HERE / "rivals").glob("*.md")):
    content = path.read_text(encoding="utf-8")
    ids = re.findall(r"^## (\S+)$", content, re.M)
    for requirement_id in ids:
        assert requirement_id in requirements, requirement_id
        row = requirements[requirement_id]
        assert row["source wording"] in content, requirement_id
        if row["parent wording"]:
            assert row["parent wording"] in content, requirement_id
    seen.extend(ids)
assert len(seen) == len(set(seen)), "Repeated requirement IDs"
assert set(seen) == set(requirements), "Missing or additional requirements"
assert {p.stem for p in (HERE / "lanes").glob("*.md")} == {f"L{i:02d}" for i in range(16)}
errors = []
for path in HERE.rglob("*.md"):
    for target in re.findall(r"\]\(([^)]+)\)", path.read_text(encoding="utf-8")):
        if "://" in target or target.startswith("#"):
            continue
        if not (path.parent / target.split("#")[0]).exists():
            errors.append((str(path.relative_to(ROOT)), target))
assert not errors, errors
print(json.dumps({"valid": True, "requirements": len(seen), "lanes": 16,
                  "rivals": len(list((HERE / "rivals").glob("*.md"))),
                  "scope": "Documentation coverage only; no parity observations"}))
