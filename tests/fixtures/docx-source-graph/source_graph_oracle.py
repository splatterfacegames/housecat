#!/usr/bin/env python3
"""Independent literal oracle for the DOCX v1 source-graph transcript."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import struct
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parent
DOCX = ROOT / "source-graph.docx"
EXPECTED = ROOT / "expected-source-graph.json"
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"


def q(local: str) -> str:
    return f"{{{W}}}{local}"


def p(parent: str, local: str, ordinal: int = 0) -> str:
    return f"{parent}/{q(local)}[{ordinal}]"


DOC = f"/{q('document')}[0]"
BODY = p(DOC, "body")
HDR = f"/{q('hdr')}[0]"
FTR = f"/{q('ftr')}[0]"
FNS = f"/{q('footnotes')}[0]"


def text(node: str, run: str, source: str, relationship_id: str | None = None) -> dict:
    return {
        "kind": "text",
        "node_path": node,
        "run_path": run,
        "relationship_id": relationship_id,
        "source": source,
    }


def opaque(node: str, kind: str, raw_xml: str) -> dict:
    return {"kind": "opaque", "node_path": node, "opaque_kind": kind, "raw_xml": raw_xml}


def literal_units() -> list[dict]:
    p0 = p(BODY, "p", 0)
    r0, r1, r2 = p(p0, "r", 0), p(p0, "r", 1), p(p0, "r", 2)
    hyperlink = p(p0, "hyperlink", 0)
    hr = p(hyperlink, "r", 0)
    first = [
        text(p(r0, "t"), r0, "Lead & <tag>"),
        text(p(r1, "t"), r1, ""),
        text(p(hr, "t"), hr, "link", "rIdLink"),
        opaque(p(r2, "tab"), "tab", "<w:tab/>"),
        opaque(p(r2, "ptab"), "positional_tab", "<w:ptab/>"),
        opaque(p(r2, "br", 0), "line_break", "<w:br/>"),
        opaque(p(r2, "br", 1), "page_break", '<w:br w:type="page"/>'),
        opaque(p(r2, "br", 2), "column_break", '<w:br w:type="column"/>'),
        opaque(p(r2, "cr"), "carriage_return", "<w:cr/>"),
        opaque(p(r2, "noBreakHyphen"), "no_break_hyphen", "<w:noBreakHyphen/>"),
        opaque(p(r2, "softHyphen"), "soft_hyphen", "<w:softHyphen/>"),
        opaque(p(r2, "sym"), "symbol", '<w:sym w:font="Wingdings" w:char="F0A7"/>'),
        opaque(p(r2, "footnoteReference"), "footnote_reference", '<w:footnoteReference w:id="2"/>'),
        opaque(p(r2, "endnoteReference"), "endnote_reference", '<w:endnoteReference w:id="3"/>'),
        opaque(p(r2, "commentReference"), "comment_reference", '<w:commentReference w:id="4"/>'),
        opaque(p(r2, "lastRenderedPageBreak"), "rendered_page_break", "<w:lastRenderedPageBreak/>"),
    ]

    p1 = p(BODY, "p", 1)
    p1_r0, p1_r1 = p(p1, "r", 0), p(p1, "r", 1)
    fld_simple = p(p1, "fldSimple")
    second = [
        opaque(
            fld_simple,
            "field",
            '<w:fldSimple w:instr="DATE"><w:r><w:drawing><w:object/></w:drawing></w:r></w:fldSimple>',
        ),
        text(p(p1_r0, "t"), p1_r0, " after field"),
        opaque(p(p1_r1, "object"), "embedded_object", "<w:object/>"),
    ]

    p2 = p(BODY, "p", 2)
    p2_runs = [p(p2, "r", index) for index in range(9)]
    complex_raw = (
        '<w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> DATE </w:instrText></w:r>'
        '<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> TIME </w:instrText></w:r>'
        '<w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>'
        '<w:r><w:t>field result</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/>'
    )
    third = [
        opaque(p(p2_runs[0], "fldChar"), "field", complex_raw),
        text(p(p2_runs[8], "t"), p2_runs[8], " tail"),
    ]

    p3 = p(BODY, "p", 3)
    fourth = [
        opaque(
            p(p3, "ins"),
            "revision_insertion",
            '<w:ins w:id="5"><w:r><w:t>inserted</w:t><w:drawing/></w:r></w:ins>',
        ),
        opaque(
            p(p3, "del"),
            "revision_deletion",
            '<w:del w:id="6"><w:r><w:delText>deleted</w:delText></w:r></w:del>',
        ),
        opaque(
            p(p3, "moveFrom"),
            "revision_move_from",
            '<w:moveFrom w:id="7"><w:r><w:t>from</w:t></w:r></w:moveFrom>',
        ),
        opaque(
            p(p3, "moveTo"),
            "revision_move_to",
            '<w:moveTo w:id="8"><w:r><w:t>to</w:t></w:r></w:moveTo>',
        ),
    ]

    hp = p(HDR, "p")
    hr0 = p(hp, "r")
    fp = p(FTR, "p")
    fr0 = p(fp, "r")

    fn0 = p(FNS, "footnote", 0)
    fn0p, fn0r = p(fn0, "p"), p(p(fn0, "p"), "r")
    fn1 = p(FNS, "footnote", 1)
    fn1p, fn1r = p(fn1, "p"), p(p(fn1, "p"), "r")
    fn2 = p(FNS, "footnote", 2)
    fn2p, fn2r = p(fn2, "p"), p(p(fn2, "p"), "r")

    return [
        {"part_uri": "word/document.xml", "paragraph_path": p0, "items": first},
        {"part_uri": "word/document.xml", "paragraph_path": p1, "items": second},
        {"part_uri": "word/document.xml", "paragraph_path": p2, "items": third},
        {"part_uri": "word/document.xml", "paragraph_path": p3, "items": fourth},
        {
            "part_uri": "word/header1.xml",
            "paragraph_path": hp,
            "items": [text(p(hr0, "t"), hr0, "Header"), opaque(p(hr0, "br"), "line_break", "<w:br/>")],
        },
        {
            "part_uri": "word/footer1.xml",
            "paragraph_path": fp,
            "items": [text(p(fr0, "t"), fr0, "Footer")],
        },
        {
            "part_uri": "word/footnotes.xml",
            "paragraph_path": fn0p,
            "items": [opaque(p(fn0r, "separator"), "footnote_separator", "<w:separator/>")],
        },
        {
            "part_uri": "word/footnotes.xml",
            "paragraph_path": fn1p,
            "items": [
                opaque(
                    p(fn1r, "continuationSeparator"),
                    "footnote_continuation_separator",
                    "<w:continuationSeparator/>",
                )
            ],
        },
        {
            "part_uri": "word/footnotes.xml",
            "paragraph_path": fn2p,
            "items": [
                opaque(p(fn2r, "footnoteRef"), "footnote_marker", "<w:footnoteRef/>"),
                text(p(fn2r, "t"), fn2r, "Footnote text"),
            ],
        },
    ]


def lp(value: bytes) -> bytes:
    return struct.pack(">Q", len(value)) + value


def optional(value: str | None) -> bytes:
    return b"\x00" if value is None else b"\x01" + lp(value.encode())


def resolve(root: ET.Element, path: str) -> ET.Element:
    segments = re.findall(r"/(\{[^}]*\}[^/\[]+|[^/\[]+)\[(\d+)\]", path)
    if not segments or segments[0] != (root.tag, "0"):
        raise AssertionError(f"path does not start at root: {path}")
    node = root
    for tag, ordinal in segments[1:]:
        matches = [child for child in node if child.tag == tag]
        node = matches[int(ordinal)]
    return node


def annotated(items: list[dict]) -> str:
    output = []
    for index, item in enumerate(items, 1):
        if item["kind"] == "opaque":
            output.append(f'<x id="{index}"/>')
        else:
            value = item["source"].replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\r", "&#xD;")
            output.append(f'<g id="{index}">{value}</g>')
    return "".join(output)


def graph_digest(package_digest: bytes, unit: dict) -> str:
    transcript = lp(b"HOUSECAT-DOCX-SOURCE-GRAPH") + struct.pack(">Q", 1)
    transcript += lp(package_digest) + lp(unit["part_uri"].encode()) + lp(unit["paragraph_path"].encode())
    transcript += struct.pack(">Q", len(unit["items"]))
    for item in unit["items"]:
        if item["kind"] == "text":
            transcript += b"\x01" + lp(item["span_id"].encode()) + lp(item["node_path"].encode())
            transcript += optional(item["run_path"]) + optional(item["relationship_id"]) + lp(item["source"].encode())
        else:
            transcript += b"\x02" + lp(item["code_id"].encode()) + lp(item["node_path"].encode())
            transcript += lp(item["opaque_kind"].encode()) + lp(bytes.fromhex(item["payload_sha256"]))
    return hashlib.sha256(transcript).hexdigest()


def build_expected() -> dict:
    package = DOCX.read_bytes()
    package_sha = hashlib.sha256(package).hexdigest()
    package_digest = bytes.fromhex(package_sha)
    units = literal_units()
    with ZipFile(DOCX) as archive:
        roots = {name: ET.fromstring(archive.read(name)) for name in {u["part_uri"] for u in units}}
        payloads = {name: archive.read(name) for name in roots}
    for unit in units:
        root = roots[unit["part_uri"]]
        resolve(root, unit["paragraph_path"])
        raw_part = payloads[unit["part_uri"]]
        for item in unit["items"]:
            if item["kind"] == "text":
                node = resolve(root, item["node_path"])
                if (node.text or "") != item["source"]:
                    raise AssertionError(f"literal source mismatch at {item['node_path']}")
                item["span_id"] = f"docx:v1:{package_sha}:{unit['part_uri']}:{item['node_path']}"
            else:
                raw = item.pop("raw_xml").encode()
                if raw_part.count(raw) == 0:
                    raise AssertionError(f"opaque literal absent at {item['node_path']}")
                item["payload_sha256"] = hashlib.sha256(raw).hexdigest()
                item["code_id"] = f"docx-code:v1:{package_sha}:{unit['part_uri']}:{item['node_path']}"
        unit["annotated_source"] = annotated(unit["items"])
        unit["source_graph_sha256"] = graph_digest(package_digest, unit)
    return {"package_sha256": package_sha, "units": units}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    actual = build_expected()
    if args.write:
        EXPECTED.write_text(json.dumps(actual, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    expected = json.loads(EXPECTED.read_text(encoding="utf-8"))
    if actual != expected:
        raise SystemExit("source graph fixture or literal digest expectation changed")
    print(f"ok: {len(actual['units'])} units, package {actual['package_sha256']}")


if __name__ == "__main__":
    main()
