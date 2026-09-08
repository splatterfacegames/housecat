#!/usr/bin/env python3
"""Independent fixture/oracle for JSON parser-to-writer fidelity.

Default mode checks fixture integrity. A product harness can use:
  compare-bytes CASE ACTUAL_OUTPUT
  compare-json CASE ACTUAL_EDIT_OUTPUT
  expect-error CASE ERROR_CODE OUTPUT_PATH_OR_DASH
"""

from __future__ import annotations

import base64
import hashlib
import json
import sys
from decimal import Decimal
from pathlib import Path
from typing import Any


ROOT = Path(__file__).resolve().parent
MANIFEST = json.loads((ROOT / "manifest.json").read_text(encoding="utf-8"))
CASES = {case["id"]: case for case in MANIFEST["cases"]}


class DuplicateDecodedKey(ValueError):
    pass


def unique_object(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    value: dict[str, Any] = {}
    for key, item in pairs:
        if key in value:
            raise DuplicateDecodedKey(key)
        value[key] = item
    return value


def fixture_bytes(case: dict[str, Any], field: str = "input") -> bytes:
    path = ROOT / case[field]
    raw = path.read_bytes()
    if case.get("encoding") == "base64":
        return base64.b64decode(raw.strip(), validate=True)
    return raw


def parse_json(raw: bytes) -> Any:
    # A valid UTF-8 BOM is an input encoding marker, not JSON content.
    def reject_constant(value: str) -> Any:
        raise ValueError(f"non-JSON numeric constant: {value}")

    return json.loads(
        raw.decode("utf-8-sig"), object_pairs_hook=unique_object,
        parse_float=Decimal, parse_constant=reject_constant,
    )


def pointer_token(token: str) -> str:
    return token.replace("~", "~0").replace("/", "~1")


def diff_pointers(before: Any, after: Any, pointer: str = "") -> set[str]:
    if type(before) is not type(after):
        return {pointer}
    if isinstance(before, dict):
        changed: set[str] = set()
        for key in before.keys() | after.keys():
            child = f"{pointer}/{pointer_token(key)}"
            if key not in before or key not in after:
                changed.add(child)
            else:
                changed |= diff_pointers(before[key], after[key], child)
        return changed
    if isinstance(before, list):
        if len(before) != len(after):
            return {pointer}
        changed: set[str] = set()
        for index, (left, right) in enumerate(zip(before, after)):
            changed |= diff_pointers(left, right, f"{pointer}/{index}")
        return changed
    return set() if before == after else {pointer}


def expected_edit(case: dict[str, Any]) -> Any:
    expected_case = dict(case)
    expected_case["input"] = case["edit"]["expected"]
    return parse_json(fixture_bytes(expected_case))


def require_case(case_id: str) -> dict[str, Any]:
    try:
        return CASES[case_id]
    except KeyError as error:
        raise SystemExit(f"unknown case: {case_id}") from error


def validate_fixture(case: dict[str, Any]) -> None:
    raw = fixture_bytes(case)
    digest = hashlib.sha256(raw).hexdigest()
    if "expected_error" in case:
        if case["expected_error"] == "invalid_utf8":
            try:
                parse_json(raw)
            except UnicodeDecodeError:
                return
            raise AssertionError(f"{case['id']}: expected invalid UTF-8 ({digest})")
        if case["expected_error"] == "duplicate_decoded_key":
            try:
                parse_json(raw)
            except DuplicateDecodedKey:
                return
            raise AssertionError(f"{case['id']}: expected duplicate decoded key ({digest})")
        value = parse_json(raw)
        if not isinstance(value, dict):
            return
        raise AssertionError(f"{case['id']}: expected non-object root ({digest})")

    source = parse_json(raw)
    if not isinstance(source, dict):
        raise AssertionError(f"{case['id']}: editable documents need object root")
    expected = expected_edit(case)
    changed = diff_pointers(source, expected)
    required = set(case["edit"]["changed_pointers"])
    if changed != required:
        raise AssertionError(f"{case['id']}: expected edit {required}, got {changed}")


def compare_bytes(case_id: str, actual_path: str) -> None:
    case = require_case(case_id)
    expected = fixture_bytes(case)
    actual = Path(actual_path).read_bytes()
    if actual != expected:
        raise AssertionError(f"{case_id}: no-op bytes differ")


def compare_json(case_id: str, actual_path: str) -> None:
    case = require_case(case_id)
    if "edit" not in case:
        raise AssertionError(f"{case_id}: case has no edit oracle")
    actual = parse_json(Path(actual_path).read_bytes())
    expected = expected_edit(case)
    if diff_pointers(expected, actual):
        raise AssertionError(f"{case_id}: edited JSON differs from expected semantic tree")
    source = parse_json(fixture_bytes(case))
    changed = diff_pointers(source, actual)
    if changed != set(case["edit"]["changed_pointers"]):
        raise AssertionError(f"{case_id}: unexpected changed pointers: {changed}")


def expect_error(case_id: str, error_code: str, output_path: str) -> None:
    case = require_case(case_id)
    if case.get("expected_error") != error_code:
        raise AssertionError(
            f"{case_id}: expected {case.get('expected_error')}, got {error_code}"
        )
    if case.get("output_must_not_exist") and output_path != "-" and Path(output_path).exists():
        raise AssertionError(f"{case_id}: error path emitted output")


def main(args: list[str]) -> None:
    if not args:
        for case in MANIFEST["cases"]:
            validate_fixture(case)
            print(f"PASS {case['id']} sha256={hashlib.sha256(fixture_bytes(case)).hexdigest()}")
        return
    if len(args) == 3 and args[0] == "compare-bytes":
        compare_bytes(args[1], args[2])
        return
    if len(args) == 3 and args[0] == "compare-json":
        compare_json(args[1], args[2])
        return
    if len(args) == 4 and args[0] == "expect-error":
        expect_error(args[1], args[2], args[3])
        return
    raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
