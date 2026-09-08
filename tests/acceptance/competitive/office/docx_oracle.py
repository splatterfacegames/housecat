"""Independent standard-library DOCX package oracle for the L07 fixture.

This script never invokes HouseCat and does not claim native application
acceptance.  It checks the declared package preservation contract only.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
import xml.etree.ElementTree as ET
from pathlib import Path
from zipfile import ZipFile


HERE = Path(__file__).resolve().parent
MANIFEST = HERE / "fixture-manifest.json"
W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
R = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"
REL = "{http://schemas.openxmlformats.org/package/2006/relationships}"


def load_manifest() -> dict:
    return json.loads(MANIFEST.read_text(encoding="utf-8"))


def package(path: Path) -> dict[str, bytes]:
    with ZipFile(path) as archive:
        return {name: archive.read(name) for name in sorted(archive.namelist())}


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def text_at_italic_run(document: bytes) -> tuple[str, ET.Element]:
    root = ET.fromstring(document)
    body = root.find(f"{W}body")
    assert body is not None
    paragraph = body.findall(f"{W}p")[0]
    run = paragraph.findall(f"{W}r")[3]
    text = run.find(f"{W}t")
    assert text is not None
    return text.text or "", run


def text_span(run: ET.Element, identifier: str, relationship: str | None = None) -> dict:
    text = run.find(f"{W}t")
    assert text is not None
    result = {"id": identifier, "text": text.text or "", "kind": "text"}
    properties = run.find(f"{W}rPr")
    styles = []
    if properties is not None and properties.find(f"{W}b") is not None:
        styles.append("bold")
    if properties is not None and properties.find(f"{W}i") is not None:
        styles.append("italic")
    if styles:
        result["format"] = styles
    if relationship:
        result["hyperlink_relationship"] = relationship
    return result


def enumerate_spans(contents: dict[str, bytes]) -> list[dict]:
    """Derive the fixture's exposed w:t spans from ZIP members and XML only."""
    document = ET.fromstring(contents["word/document.xml"])
    body = document.find(f"{W}body")
    assert body is not None
    paragraphs = [child for child in body if child.tag == f"{W}p"]
    first = paragraphs[0]
    spans = []
    run_index = 0
    hyperlink_index = 0
    for child in first:
        if child.tag == f"{W}r":
            spans.append(text_span(child, f"docx:word/document.xml:p0:r{run_index}"))
            run_index += 1
        elif child.tag == f"{W}hyperlink":
            relationship = child.attrib[f"{R}id"]
            for link_run_index, run in enumerate(child.findall(f"{W}r")):
                spans.append(text_span(run, f"docx:word/document.xml:p0:hyperlink{hyperlink_index}:r{link_run_index}", relationship))
            hyperlink_index += 1
    spans.append(text_span(paragraphs[1].find(f"{W}r"), "docx:word/document.xml:p1:r0"))
    table = next(child for child in body if child.tag == f"{W}tbl")
    table_run = table.find(f"{W}tr/{W}tc/{W}p/{W}r")
    assert table_run is not None
    spans.append(text_span(table_run, "docx:word/document.xml:tbl0:r0:c0:p0:r0"))
    for part, root_name in (("word/header1.xml", "header1.xml"), ("word/footer1.xml", "footer1.xml")):
        root = ET.fromstring(contents[part])
        run = root.find(f"{W}p/{W}r")
        assert run is not None
        spans.append(text_span(run, f"docx:word/{root_name}:p0:r0"))
    notes = ET.fromstring(contents["word/footnotes.xml"])
    note = notes.find(f"{W}footnote[@{W}id='2']")
    assert note is not None
    run = note.find(f"{W}p/{W}r")
    assert run is not None
    spans.append(text_span(run, "docx:word/footnotes.xml:footnote2:p0:r0"))
    return spans


def require(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)


def inspect(path: Path) -> None:
    manifest = load_manifest()
    contents = package(path)
    expected = {member["name"] for member in manifest["members"]}
    require(set(contents) == expected, "package members differ from fixture manifest")
    for member in manifest["members"]:
        require(sha(contents[member["name"]]) == member["sha256"], f"hash differs: {member['name']}")
    spans = enumerate_spans(contents)
    require(spans == manifest["translatable_spans"], "independently enumerated text spans differ from manifest")
    text, run = text_at_italic_run(contents["word/document.xml"])
    require(text == "italic source", "fixture's addressed run changed")
    require(run.find(f"{W}rPr/{W}i") is not None, "fixture italic formatting is absent")
    relationships = ET.fromstring(contents["word/_rels/document.xml.rels"])
    hyperlink = relationships.find(f"{REL}Relationship[@Id='rId1']")
    require(hyperlink is not None and hyperlink.attrib.get("Target") == "https://example.test/l07", "hyperlink relation differs")
    print(json.dumps({"members": sorted(contents), "translatable_spans": spans}, ensure_ascii=False, indent=2))
    print("PASS: synthetic DOCX matches its package manifest; native application acceptance not implied")


def no_op(original: Path, output: Path) -> None:
    before, after = package(original), package(output)
    require(set(before) == set(after), "no-op package members differ")
    changed = [name for name in before if before[name] != after[name]]
    require(not changed, f"no-op changed members: {', '.join(changed)}")
    print("PASS: no-op package is byte-identical; native application acceptance not implied")


def single_edit(original: Path, output: Path) -> None:
    manifest = load_manifest()
    before, after = package(original), package(output)
    require(set(before) == set(after), "single-edit package members differ")
    mutable = manifest["single_target_expected_result"]["only_mutable_member"]
    changed = {name for name in before if before[name] != after[name]}
    require(changed == {mutable}, f"single edit changed unexpected members: {sorted(changed)}")
    source, before_run = text_at_italic_run(before[mutable])
    target, after_run = text_at_italic_run(after[mutable])
    expected = manifest["single_target_expected_result"]
    require(source == expected["source"], "fixture source at target address differs")
    require(target == expected["target"], f"expected target {expected['target']!r}, got {target!r}")
    require(ET.tostring(before_run.find(f"{W}rPr")) == ET.tostring(after_run.find(f"{W}rPr")), "target run formatting changed")
    before_texts = [(node.text or "") for node in ET.fromstring(before[mutable]).findall(f".//{W}t")]
    after_texts = [(node.text or "") for node in ET.fromstring(after[mutable]).findall(f".//{W}t")]
    require(before_texts[:3] + before_texts[4:] == after_texts[:3] + after_texts[4:], "a non-target text run changed")
    print("PASS: exactly the addressed text changed and all declared non-target members survived; native application acceptance not implied")


def main() -> None:
    parser = argparse.ArgumentParser()
    command = parser.add_subparsers(dest="command", required=True)
    inspect_cmd = command.add_parser("inspect")
    inspect_cmd.add_argument("fixture", type=Path)
    noop_cmd = command.add_parser("no-op")
    noop_cmd.add_argument("original", type=Path)
    noop_cmd.add_argument("output", type=Path)
    edit_cmd = command.add_parser("single-edit")
    edit_cmd.add_argument("original", type=Path)
    edit_cmd.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        if args.command == "inspect":
            inspect(args.fixture)
        elif args.command == "no-op":
            no_op(args.original, args.output)
        else:
            single_edit(args.original, args.output)
    except (AssertionError, ET.ParseError, KeyError, OSError) as error:
        raise SystemExit(f"FAIL: {error}")


if __name__ == "__main__":
    main()
