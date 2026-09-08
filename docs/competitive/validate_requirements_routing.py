"""Validate proposed routing coverage without certifying ownership."""
import csv
from pathlib import Path
root=Path(__file__).parent
base=list(csv.DictReader((root/"requirements.csv").open(encoding="utf-8")))
prop=list(csv.DictReader((root/"requirements-routing-proposal.csv").open(encoding="utf-8")))
ids=[r["requirement_id"] for r in base]; pids=[r["requirement_id"] for r in prop]
assert len(pids)==len(ids)==424 and len(set(pids))==424
assert set(pids)==set(ids)
valid={f"L{i:02d}" for i in range(2,15)}|{"needs-L00-decision"}
leads={"L06","L08","L09","L10","L11","L12","L13"}
contracts={"mutation and operation receipt","preserved document and variants","resource policy and matching","QA and review transition","UI and session commands","team and automation boundary",""}
assert all(r["proposed primary lane"] in valid for r in prop)
assert all((not s or all(x in valid for x in s.split(","))) for r in prop for s in [r["supporting lanes"]])
assert all(r["rival lead"] in leads for r in prop)
assert all(r["dependency contracts"] in contracts for r in prop)
assert all(r["decision status"]=="proposal; L00 acceptance required" for r in prop)
print(f"PASS exact_ids={len(set(pids))} rows={len(prop)} primary_lanes={len({r['proposed primary lane'] for r in prop})} needs_L00={sum(r['proposed primary lane']=='needs-L00-decision' for r in prop)}")
