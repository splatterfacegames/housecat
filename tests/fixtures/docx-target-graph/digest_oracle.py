#!/usr/bin/env python3
"""Independent frozen DOCX target-graph digest oracle."""
import hashlib
import json
import pathlib
import uuid


def lp(value: bytes) -> bytes:
    return len(value).to_bytes(8, "big") + value


path = pathlib.Path(__file__).with_name("target-graph-digest-v1.json")
case = json.loads(path.read_text(encoding="utf-8"))
transcript = b"".join(
    [
        lp(b"HOUSECAT-DOCX-TARGET-GRAPH"),
        (1).to_bytes(8, "big"),
        lp(uuid.UUID(case["document_epoch"]).bytes),
        lp(uuid.UUID(case["segment_id"]).bytes),
        lp(bytes.fromhex(case["source_graph_sha256"])),
        lp(bytes.fromhex(case["target_skeleton_sha256"])),
        bytes([case["target_present"]]),
        lp(case["canonical_target"].encode("utf-8")),
    ]
)
actual = hashlib.sha256(transcript).hexdigest()
expected = case["expected_target_graph_sha256"]
if expected == "TO_BE_GENERATED":
    case["expected_target_graph_sha256"] = actual
    path.write_text(json.dumps(case, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
elif actual != expected:
    raise SystemExit(f"digest mismatch: expected {expected}, got {actual}")
print(actual)
