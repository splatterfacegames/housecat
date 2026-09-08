"""Independent byte/XML oracle for the L06 synthetic SDLXLIFF fixture.

The oracle uses only Python's standard library. It never imports HouseCat code
and a pass does not imply validation by Trados Studio.
"""

from __future__ import annotations

import argparse
import hashlib
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

XLIFF = "urn:oasis:names:tc:xliff:document:1.2"
SDL = "http://sdl.com/FileTypes/SdlXliff/1.0"
FIXTURE = "urn:housecat:acceptance:fixture:1"
XML = "http://www.w3.org/XML/1998/namespace"
NS = {"x": XLIFF, "sdl": SDL, "fixture": FIXTURE}
EDIT_KEY = ("client/source/readme.txt", "tu-alpha", "m2", "ja-JP")
EDIT_TEXT = "ユーザー  のサインイン状態を保持します。"
ORIGINAL_FRAGMENT = 'ユーザー <x id="ph-user" ctype="x-placeholder"/> のログインを維持します。'.encode()
EDITED_FRAGMENT = 'ユーザー <x id="ph-user" ctype="x-placeholder"/> のサインイン状態を保持します。'.encode()


def parser() -> ET.XMLParser:
    return ET.XMLParser(target=ET.TreeBuilder(insert_comments=True))


def load(path: Path) -> ET.Element:
    try:
        return ET.parse(path, parser=parser()).getroot()
    except (ET.ParseError, OSError) as error:
        raise AssertionError(f"cannot parse {path}: {error}") from error


def local(tag: object) -> str:
    if not isinstance(tag, str):
        return "#comment"
    return tag.rsplit("}", 1)[-1]


def semantic(element: ET.Element):
    """Namespace-aware tree including mixed text, tails, attrs, and comments."""
    return (
        element.tag,
        tuple(sorted(element.attrib.items())),
        element.text or "",
        tuple((semantic(child), child.tail or "") for child in element),
    )


def file_identity(file_element: ET.Element) -> str:
    return file_element.attrib.get("original", "")


def target_markers(root: ET.Element):
    found = {}
    order = []
    for file_element in root.findall("x:file", NS):
        original = file_identity(file_element)
        for unit in file_element.findall(".//x:trans-unit", NS):
            unit_id = unit.attrib.get("id", "")
            target = unit.find("x:target", NS)
            if target is None:
                continue
            for marker in target.findall("x:mrk", NS):
                key = (
                    original,
                    unit_id,
                    marker.attrib.get("mid", ""),
                    marker.attrib.get(f"{{{XML}}}lang", file_element.attrib.get("target-language", "")),
                )
                if key in found:
                    raise AssertionError(f"ambiguous target marker identity: {key!r}")
                found[key] = marker
                order.append(key)
    return found, order


def source_markers(root: ET.Element):
    found = {}
    order = []
    for file_element in root.findall("x:file", NS):
        original = file_identity(file_element)
        for unit in file_element.findall(".//x:trans-unit", NS):
            unit_id = unit.attrib.get("id", "")
            source = unit.find("x:seg-source", NS)
            if source is None:
                source = unit.find("x:source", NS)
            if source is None:
                continue
            for marker in source.findall("x:mrk", NS):
                key = (original, unit_id, marker.attrib.get("mid", ""))
                if key in found:
                    raise AssertionError(f"ambiguous source marker identity: {key!r}")
                found[key] = marker
                order.append(key)
    return found, order


def code_signature(marker: ET.Element):
    def code(element: ET.Element):
        return (
            local(element.tag),
            element.attrib.get("id"),
            element.attrib.get("rid"),
            element.attrib.get("ctype"),
            tuple(code(child) for child in element if local(child.tag) in {"g", "x", "bpt", "ept", "ph", "it", "bx", "ex"}),
        )

    return tuple(
        code(child)
        for child in marker
        if local(child.tag) in {"g", "x", "bpt", "ept", "ph", "it", "bx", "ex"}
    )


def check_fixture_shape(root: ET.Element) -> None:
    if root.tag != f"{{{XLIFF}}}xliff" or root.attrib.get("version") != "1.2":
        raise AssertionError("fixture must be XLIFF 1.2")
    file_element = root.find("x:file", NS)
    if file_element is None:
        raise AssertionError("fixture must contain one XLIFF file")
    expected_file_attrs = {
        "original": "client/source/readme.txt",
        "source-language": "en-US",
        "target-language": "ja-JP",
        f"{{{SDL}}}version": "1.0",
        f"{{{FIXTURE}}}file-token": "keep-file-token",
    }
    for name, value in expected_file_attrs.items():
        if file_element.attrib.get(name) != value:
            raise AssertionError(f"missing fixture file attribute {name}={value!r}")
    if file_element.find("x:header/x:skl/x:external-file", NS) is None:
        raise AssertionError("fixture skeleton reference is missing")
    unit = file_element.find(".//x:trans-unit[@id='tu-alpha']", NS)
    if unit is None or unit.find("x:note", NS) is None:
        raise AssertionError("fixture unit/note is missing")
    definitions = {
        item.attrib.get("id"): item for item in unit.findall("sdl:seg-defs/sdl:seg", NS)
    }
    if definitions.get("m1") is None or definitions["m1"].attrib.get("locked") != "true":
        raise AssertionError("m1 must carry the locked SDL definition")
    if definitions.get("m1").attrib.get("conf") != "ApprovedTranslation":
        raise AssertionError("m1 confirmation state is missing")
    if definitions.get("m2") is None or definitions["m2"].attrib.get("locked") != "false":
        raise AssertionError("m2 must be the unlocked SDL definition")
    if unit.find("fixture:opaque-data", NS) is None:
        raise AssertionError("opaque extension fixture is missing")
    targets, order = target_markers(root)
    if [key[2] for key in order] != ["m2", "m1"]:
        raise AssertionError(f"target marker order is not reversed: {order!r}")
    if EDIT_KEY not in targets:
        raise AssertionError(f"editable target identity is missing: {EDIT_KEY!r}")
    sources, source_order = source_markers(root)
    if [key[2] for key in source_order] != ["m1", "m2"]:
        raise AssertionError(f"source marker order changed: {source_order!r}")
    for target_key, target in targets.items():
        source_key = target_key[:3]
        source = sources.get(source_key)
        if source is None:
            raise AssertionError(f"target has no scoped source marker: {target_key!r}")
        if code_signature(source) != code_signature(target):
            raise AssertionError(f"source/target inline relationship changed: {target_key!r}")
    signatures = {key[2]: code_signature(marker) for key, marker in sources.items()}
    if signatures != {
        "m1": (("g", "fmt-bold", None, "bold", ()),),
        "m2": (("x", "ph-user", None, "x-placeholder", ()),),
    }:
        raise AssertionError(f"inline-code graph changed: {signatures!r}")


def changed_target_only(original: ET.Element, expected: ET.Element) -> None:
    original_targets, original_order = target_markers(original)
    expected_targets, expected_order = target_markers(expected)
    if original_order != expected_order or set(original_targets) != set(expected_targets):
        raise AssertionError("expected edit changed target identities/order")
    for key in original_order:
        before = original_targets[key]
        after = expected_targets[key]
        if key == EDIT_KEY:
            if semantic(before) == semantic(after):
                raise AssertionError("expected edit did not change the selected target")
            if "".join(after.itertext()) != EDIT_TEXT:
                raise AssertionError("expected edit target text is not the declared value")
        elif semantic(before) != semantic(after):
            raise AssertionError(f"expected edit changed unrelated target {key!r}")

    # Replace only the selected expected marker with the original marker's
    # semantic value; then the complete XML trees must match. This proves the
    # checked-in expected document differs nowhere else at XML level.
    if semantic_without_selected(original) != semantic_without_selected(expected):
        raise AssertionError("expected edit changed XML outside the selected target")


def changed_bytes_only(original: Path, expected: Path) -> None:
    before = original.read_bytes()
    after = expected.read_bytes()
    if before.count(ORIGINAL_FRAGMENT) != 1:
        raise AssertionError("original target fragment is not uniquely bound")
    if EDITED_FRAGMENT in before:
        raise AssertionError("edited target fragment already exists in original")
    if after != before.replace(ORIGINAL_FRAGMENT, EDITED_FRAGMENT, 1):
        raise AssertionError("expected edit changed bytes outside the selected target fragment")


def semantic_without_selected(root: ET.Element):
    targets, _ = target_markers(root)
    selected = targets[EDIT_KEY]

    def walk(element: ET.Element):
        if element is selected:
            return ("#selected-target",)
        return (
            element.tag,
            tuple(sorted(element.attrib.items())),
            element.text or "",
            tuple((walk(child), child.tail or "") for child in element),
        )

    return walk(root)


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> int:
    cli = argparse.ArgumentParser()
    cli.add_argument("mode", choices=("fixture", "noop", "single-edit", "reject"))
    cli.add_argument("original", type=Path)
    cli.add_argument("candidate", type=Path, nargs="?")
    cli.add_argument("--expected", type=Path)
    args = cli.parse_args()

    if args.mode == "reject":
        if args.candidate is not None or args.expected is not None:
            cli.error("reject mode takes only ORIGINAL")
        try:
            ET.parse(args.original, parser=parser())
        except ET.ParseError:
            print(f"PASS independent XML parser rejected {args.original.name}")
            return 0
        except OSError as error:
            raise AssertionError(f"cannot read {args.original}: {error}") from error
        raise AssertionError(f"independent XML parser accepted malformed {args.original}")

    original = load(args.original)
    check_fixture_shape(original)
    if args.mode == "fixture":
        if args.candidate is not None or args.expected is not None:
            cli.error("fixture mode takes only ORIGINAL")
        print(f"PASS fixture {digest(args.original)}")
        return 0
    if args.candidate is None:
        cli.error(f"{args.mode} mode requires CANDIDATE")

    candidate = load(args.candidate)
    check_fixture_shape(candidate)
    if args.mode == "noop":
        if args.expected is not None:
            cli.error("noop mode does not take --expected")
        if args.original.read_bytes() != args.candidate.read_bytes():
            raise AssertionError("no-op output is not byte-identical to the imported document")
        if semantic(original) != semantic(candidate):
            raise AssertionError("no-op output changed XML semantics")
        print(f"PASS no-op exact bytes/XML {digest(args.candidate)}")
        return 0

    if args.expected is None:
        cli.error("single-edit mode requires --expected EXPECTED")
    expected = load(args.expected)
    check_fixture_shape(expected)
    changed_target_only(original, expected)
    changed_bytes_only(args.original, args.expected)
    if args.candidate.read_bytes() != args.expected.read_bytes():
        raise AssertionError("single-edit output differs from the exact expected artifact")
    if semantic(candidate) != semantic(expected):
        raise AssertionError("single-edit output differs from expected XML semantics")
    print(f"PASS single edit exact bytes/XML {digest(args.candidate)}")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except AssertionError as error:
        print(f"FAIL: {error}", file=sys.stderr)
        raise SystemExit(1) from error
