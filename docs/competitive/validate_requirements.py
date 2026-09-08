"""Validate the competitive evidence inventory against the eleven source reports."""
import csv, re
from pathlib import Path
ROOT=Path(__file__).parent
reports=sorted(p for p in ROOT.glob("*.md") if p.name!="README.md")
rows=list(csv.DictReader((ROOT/"requirements.csv").open(encoding="utf-8")))
byid={r["requirement_id"]:r for r in rows}
assert len(reports)==11
cap_count=parent_count=0
for path in reports:
    rival=path.stem; lines=path.read_text(encoding="utf-8").splitlines()
    table=False; caps=[]
    for line in lines:
        if line.startswith("|"):
            c=[x.strip() for x in line.strip().strip("|").split("|")]
            if c and c[0].lower() in ("capability","capabilities"): table=True; continue
            if table and c and all(re.fullmatch(r":?-+:?",x) for x in c): continue
            if table and c: caps.append(c)
        elif table and line.strip(): table=False
    for i,c in enumerate(caps,1):
        cap_count+=1; row=byid[f"{rival}-cap-{i}"]
        assert row["source wording"]==" | ".join(c), (path.name,i)
        assert row["baseline evidence"]==" | ".join(c[2:]) if len(c)>=4 else row["baseline evidence"]
        assert row["report path"]==f"docs/competitive/{path.name}"
    start=next((i+1 for i,l in enumerate(lines) if re.match(r"^## .*Five .*scenario|^## .*Five .*acceptance",l,re.I)),None)
    if start is None: start=next((i for i,l in enumerate(lines) if re.match(r"^1\.\s+",l)),None)
    assert start is not None, path.name
    i=start
    for expected in range(1,6):
        while i<len(lines) and not re.match(rf"^{expected}\.\s+",lines[i]): i+=1
        assert i<len(lines), (path.name,expected)
        parent=re.match(rf"^{expected}\.\s+(.*)",lines[i]).group(1).strip(); i+=1
        while i<len(lines) and not re.match(r"^[1-5]\.\s+",lines[i]) and not lines[i].startswith("## "):
            if lines[i].strip(): parent+=" "+lines[i].strip()
            i+=1
        parent_count+=1
        matches=[r for r in rows if r["parent scenario"]==f"{rival}-scenario-{expected}"]
        assert matches and all(r["parent wording"]==parent for r in matches), (path.name,expected)
assert cap_count==123 and parent_count==55
assert len({r["requirement_id"] for r in rows})==len(rows)
assert all(r["edition caveat"] and "See report" not in r["edition caveat"] for r in rows)
print(f"PASS reports={len(reports)} capability_rows={cap_count} parent_scenarios={parent_count} inventory_rows={len(rows)}")
