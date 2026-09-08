"""Standard-library validation for L11 synthetic native-acceptance inputs.

This validates fixture structure only. It never launches HouseCat and is not
evidence of native rendering, IME composition, or competitor behavior.
"""
import json
import sys
from pathlib import Path


REQUIRED = {
    "fixture_id", "provenance", "native_matrix", "project", "segments",
    "tm_results", "ime_autocomplete_case", "independent_validation",
}


def require(condition, message):
    if not condition:
        raise SystemExit(f"FAIL: {message}")


def main(path: Path) -> None:
    data = json.loads(path.read_text(encoding="utf-8"))
    require(isinstance(data, dict), "fixture root must be an object")
    require(REQUIRED <= data.keys(), f"missing keys: {sorted(REQUIRED - data.keys())}")
    matrix = data["native_matrix"]
    require(matrix["logical_window"] == {"width": 1024, "height": 768}, "baseline must be 1024x768 logical")
    require(matrix["display_scaling_percent"] == 150, "baseline must be 150% scaling")
    require(set(matrix["themes"]) == {"dark", "light"}, "both themes are required")
    require(matrix["follow_up_scaling_percent"] == [100, 200], "100% and 200% follow-ups are required")
    require(len(matrix["resize_sequence"]) == 3 and matrix["resize_sequence"][0] == matrix["resize_sequence"][2], "resize must return small after large")
    require(len(data["segments"]) >= 2, "at least two segments are required")
    require(any(segment.get("tags") for segment in data["segments"]), "at least one segment needs tags")
    require(any(segment.get("notes") for segment in data["segments"]), "at least one segment needs notes")
    require(len(data["tm_results"]) >= 1, "at least one nonempty TM result is required")
    composition = data["ime_autocomplete_case"]["composition"]
    expected = data["ime_autocomplete_case"]["expected"]
    require(composition["event_requirement"] == "the native keydown observed by the WebView reports isComposing=true", "fixture must require native composition evidence")
    require(expected["confirmation"] == "not invoked", "composition commit must not confirm")
    require(expected["database_write"] == "not invoked by the composition-commit key", "composition commit must not write")
    require(data["provenance"]["personal_data"] is False, "fixture must exclude personal data")
    print("PASS: L11 synthetic UI fixture schema and native matrix are internally consistent; native acceptance not implied")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: validate_ui_fixture.py FIXTURE.json")
    main(Path(sys.argv[1]))
