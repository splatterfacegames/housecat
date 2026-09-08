"""Independent standard-library structural oracle for the L10 synthetic contract fixture."""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent
FIXTURE = ROOT / "review-transition-cases.json"
STATUSES = {"draft", "translated", "reviewed", "approved", "rejected"}

def require(condition: bool, message: str) -> None:
    if not condition:
        raise SystemExit(f"review fixture invalid: {message}")

def main() -> None:
    document = json.loads(FIXTURE.read_text(encoding="utf-8"))
    require(document["fixture_version"] == 1, "fixture_version must be 1")
    require(document["fixture_kind"] == "synthetic-review-transition-contract", "wrong fixture kind")
    require(document["not_a_native_or_rival_run"] is True, "provenance marker missing")
    cases = document["cases"]
    require(len(cases) == 5, "expected exactly five required contract cases")
    required_ids = {
        "failed-qa-confirmation", "stale-reviewer-approval", "unauthorized-reviewer",
        "retry-after-successful-acknowledgement", "external-return-revision-conflict",
    }
    require({case["id"] for case in cases} == required_ids, "required cases differ")
    for case in cases:
        require(case["provenance"].strip(), f'{case["id"]} has no provenance')
        require(case["validation_command"] == "python tests/acceptance/competitive/review/validate_review_transition_cases.py", f'{case["id"]} has no reproducible command')
        before, expected = case["before"], case["expected"]
        require(before["status"] in STATUSES, f'{case["id"]} has invalid before status')
        require(isinstance(before["revision"], int) and before["revision"] >= 0, f'{case["id"]} has invalid before revision')
        require(expected["status"] in STATUSES, f'{case["id"]} has invalid expected status')
        require(isinstance(expected["revision"], int) and expected["revision"] >= 0, f'{case["id"]} has invalid expected revision')
        if expected.get("outcome") in {"rejected", "conflict"}:
            require(expected["segment_write"] is False and expected["tm_write"] is False, f'{case["id"]} violates zero-write failure contract')
            require(expected["status"] == before["status"] and expected["revision"] == before["revision"], f'{case["id"]} changes state on failure')
    retry = next(case for case in cases if case["id"] == "retry-after-successful-acknowledgement")
    require(retry["expected"]["first_outcome"] == "applied", "retry first result must apply")
    require(retry["expected"]["retry_outcome"] == "replay_identical_receipt", "retry must replay receipt")
    require(retry["expected"]["segment_write_count"] == 1, "retry must not duplicate segment write")
    print(f"validated {len(cases)} review transition cases")

if __name__ == "__main__":
    main()
