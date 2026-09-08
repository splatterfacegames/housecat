"""Independent JSON/XML no-op comparator; expects exports produced separately by HouseCat.

This never calls HouseCat and does not report its self-checks as product acceptance.
"""
import argparse
import json
import xml.etree.ElementTree as ET
from pathlib import Path


def json_semantics(value):
    if isinstance(value, dict):
        return ("object", sorted((key, json_semantics(item)) for key, item in value.items()))
    if isinstance(value, list):
        return ("array", [json_semantics(item) for item in value])
    return (type(value).__name__, value)


def xml_semantics(element):
    # Discard indentation only between document containers; retain mixed-content spacing.
    mixed = element.tag.rsplit("}", 1)[-1] in {"source", "target", "seg", "mrk", "g", "pc"}
    text = element.text or ""
    if not mixed and not text.strip():
        text = ""
    children = []
    for child in element:
        tail = child.tail or ""
        if not mixed and not tail.strip():
            tail = ""
        children.append((xml_semantics(child), tail))
    return (element.tag, sorted(element.attrib.items()), text, children)


def compare(kind, original, output):
    if kind == "json":
        read = lambda path: json_semantics(json.loads(path.read_text(encoding="utf-8")))
    else:
        read = lambda path: xml_semantics(ET.parse(path).getroot())
    if read(original) != read(output):
        raise SystemExit("FAIL: no-op semantics changed")
    print("PASS: selected JSON/XML no-op semantics retained; external application acceptance not implied")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("kind", choices=["json", "xml"])
    parser.add_argument("original", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    compare(args.kind, args.original, args.output)
