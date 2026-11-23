#!/usr/bin/env python3
"""Independent OOXML observation oracle for reordered DOCX target paragraphs.

It never calls HouseCat. It reads a WordprocessingML part with the standard
library, selects one paragraph, and compares the complete pre-order tree of
EXACT expanded element names, expanded attribute names/values and text
against a hand-authored observation file. A paragraph in the wrong
namespace, with a fabricated relationship, a dropped style or a moved
footnote reference is rejected; XML well-formedness alone never passes.

Usage:
    expanded_name_oracle.py [--part PATH] [--expect PATH] [--paragraph N]
    expanded_name_oracle.py --self-test
"""
import argparse
import json
import pathlib
import sys
import xml.etree.ElementTree as ET

HERE = pathlib.Path(__file__).parent
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"


def observe(part_bytes: bytes, paragraph_index: int) -> dict:
    root = ET.fromstring(part_bytes)
    body = root.find(f"{{{W}}}body")
    if body is None:
        raise SystemExit("part has no {W}body element")
    paragraphs = [child for child in body if child.tag == f"{{{W}}}p"]
    if paragraph_index >= len(paragraphs):
        raise SystemExit(f"part has only {len(paragraphs)} paragraphs")
    paragraph = paragraphs[paragraph_index]
    elements = []
    for element in paragraph.iter():
        if element is paragraph:
            continue
        entry = {"name": element.tag}
        if element.attrib:
            entry["attributes"] = dict(sorted(element.attrib.items()))
        if element.text:
            entry["text"] = element.text
        if element.tail and element.tail.strip():
            raise SystemExit(f"unexpected mixed content after {element.tag}")
        elements.append(entry)
    return {
        "top_level_sequence": [child.tag for child in paragraph],
        "paragraph_text": "".join(node.text or "" for node in paragraph.iter(f"{{{W}}}t")),
        "elements": elements,
    }


def check(part_bytes: bytes, expected: dict) -> None:
    actual = observe(part_bytes, int(expected.get("paragraph_index", 0)))
    failures = []
    for key in ("top_level_sequence", "paragraph_text", "elements"):
        if actual[key] != expected[key]:
            failures.append(f"{key}: expected {expected[key]!r}, got {actual[key]!r}")
    if failures:
        raise SystemExit("reordered DOCX oracle rejected the part:\n  " + "\n  ".join(failures))


def self_test() -> None:
    expected = json.loads((HERE / "expected-reordered-observations.json").read_text("utf-8"))
    original = (HERE / "reordered-document.xml").read_bytes()
    check(original, expected)
    wrong_namespace = original.replace(
        b'<w:r><w:t>\xe6\x9c\xac\xe6\x96\x87</w:t></w:r>',
        b'<x:r xmlns:x="urn:wrong-run"><w:t>\xe6\x9c\xac\xe6\x96\x87</w:t></x:r>',
    )
    assert wrong_namespace != original, "self-test mutation did not apply"
    for label, mutated in (
        ("wrong namespace", wrong_namespace),
        ("dropped bold", original.replace(b"<w:rPr><w:b/></w:rPr>", b"")),
        ("changed relationship", original.replace(b'r:id="rIdLink"', b'r:id="rId9"')),
        ("moved footnote", original.replace(b'<w:footnoteReference w:id="2"/>', b"").replace(
            b"<w:t>\xe6\x9c\xac\xe6\x96\x87</w:t>",
            b'<w:t>\xe6\x9c\xac\xe6\x96\x87</w:t><w:footnoteReference w:id="2"/>')),
    ):
        try:
            check(mutated, expected)
        except SystemExit:
            continue
        raise SystemExit(f"self-test FAILED: the oracle accepted the {label} mutation")
    print("expanded-name oracle self-test: all four mutations rejected")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--part", type=pathlib.Path, default=HERE / "reordered-document.xml")
    parser.add_argument(
        "--expect", type=pathlib.Path, default=HERE / "expected-reordered-observations.json"
    )
    parser.add_argument("--paragraph", type=int, default=None)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return
    expected = json.loads(args.expect.read_text("utf-8"))
    if args.paragraph is not None:
        expected["paragraph_index"] = args.paragraph
    check(args.part.read_bytes(), expected)
    print(f"reordered DOCX expanded-name/text/style/relationship oracle: ok ({args.part.name})")


if __name__ == "__main__":
    try:
        main()
    except SystemExit as error:
        if error.code not in (None, 0):
            print(error, file=sys.stderr)
            sys.exit(1)
