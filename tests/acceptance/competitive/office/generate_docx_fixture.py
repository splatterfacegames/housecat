"""Create the L07 synthetic DOCX preservation fixture without a DOCX library.

The archive is deliberately small and redistribution-safe.  It is not a file
saved by Word, LibreOffice, or a competitor, and must never be cited as native
application acceptance evidence.

Run from the repository root:
  python tests/acceptance/competitive/office/generate_docx_fixture.py
"""
from __future__ import annotations

import base64
import hashlib
import json
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo


HERE = Path(__file__).resolve().parent
FIXTURE = HERE / "synthetic-rich-preservation.docx"
MANIFEST = HERE / "fixture-manifest.json"

# A transparent 1x1 PNG.  It is embedded media, deliberately excluded from
# translation and required to survive unchanged.
PNG = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/"
    "z8e0YQAAAABJRU5ErkJggg=="
)


def xml(text: str) -> bytes:
    return ("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>" + text).encode("utf-8")


PARTS = {
    "[Content_Types].xml": xml(
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/>'
        '<Default Extension="png" ContentType="image/png"/>'
        '<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>'
        '<Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>'
        '<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>'
        '<Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/>'
        '<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>'
        '</Types>'
    ),
    "_rels/.rels": xml(
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>'
        '<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>'
        '</Relationships>'
    ),
    "docProps/core.xml": xml(
        '<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" '
        'xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" '
        'xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>Synthetic rich preservation fixture</dc:title>'
        '<dc:creator>HouseCat test fixture</dc:creator><dcterms:created xsi:type="dcterms:W3CDTF">2026-09-08T00:00:00Z</dcterms:created>'
        '</cp:coreProperties>'
    ),
    "word/_rels/document.xml.rels": xml(
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.test/l07" TargetMode="External"/>'
        '<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>'
        '<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>'
        '<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>'
        '<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/nontranslatable-object.png"/>'
        '</Relationships>'
    ),
    "word/header1.xml": xml(
        '<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Header source</w:t></w:r></w:p></w:hdr>'
    ),
    "word/footer1.xml": xml(
        '<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Footer source</w:t></w:r></w:p></w:ftr>'
    ),
    "word/footnotes.xml": xml(
        '<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">'
        '<w:footnote w:id="-1" w:type="separator"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>'
        '<w:footnote w:id="0" w:type="continuationSeparator"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>'
        '<w:footnote w:id="2"><w:p><w:r><w:t>Footnote source</w:t></w:r></w:p></w:footnote></w:footnotes>'
    ),
    "word/media/nontranslatable-object.png": PNG,
    "word/document.xml": xml(
        '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" '
        'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" '
        'xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" '
        'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" '
        'xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>'
        '<w:p><w:r><w:t>Translate </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>bold source</w:t></w:r>'
        '<w:r><w:t> and </w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>italic source</w:t></w:r>'
        '<w:hyperlink r:id="rId1"><w:r><w:rPr><w:rStyle w:val="Hyperlink"/></w:rPr><w:t>linked source</w:t></w:r></w:hyperlink></w:p>'
        '<w:p><w:r><w:t>Body plain source</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r></w:p>'
        '<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tr><w:tc><w:p><w:r><w:t>Table source</w:t></w:r></w:p></w:tc></w:tr></w:tbl>'
        '<w:p><w:r><w:drawing><wp:inline><wp:extent cx="9525" cy="9525"/><wp:docPr id="1" name="nontranslatable-object" descr="Nontranslatable embedded image"/>'
        '<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:blipFill><a:blip r:embed="rId5"/>'
        '<pic:stretch><a:fillRect/></pic:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="9525" cy="9525"/></a:xfrm>'
        '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>'
        '<w:sectPr><w:headerReference w:type="default" r:id="rId2"/><w:footerReference w:type="default" r:id="rId3"/>'
        '<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>'
        '</w:body></w:document>'
    ),
}


def write_archive() -> None:
    with ZipFile(FIXTURE, "w", compression=ZIP_DEFLATED, compresslevel=9) as archive:
        for name in sorted(PARTS):
            entry = ZipInfo(name, (2026, 9, 8, 0, 0, 0))
            entry.compress_type = ZIP_DEFLATED
            entry.external_attr = 0o100644 << 16
            archive.writestr(entry, PARTS[name])


def member_manifest() -> list[dict[str, str]]:
    immutable = {
        "[Content_Types].xml", "_rels/.rels", "docProps/core.xml", "word/_rels/document.xml.rels",
        "word/header1.xml", "word/footer1.xml", "word/footnotes.xml", "word/media/nontranslatable-object.png",
    }
    with ZipFile(FIXTURE) as archive:
        return [
            {
                "name": name,
                "sha256": hashlib.sha256(archive.read(name)).hexdigest(),
                "write_policy": "must-be-byte-identical" if name in immutable else "may-change-only-for-addressed-text",
            }
            for name in sorted(archive.namelist())
        ]


def write_manifest() -> None:
    manifest = {
        "provenance": {
            "kind": "synthetic",
            "generator": "tests/acceptance/competitive/office/generate_docx_fixture.py",
            "source": "hand-authored OOXML and a transparent 1x1 PNG",
            "native_application_observation": "none",
            "claim_limit": "The fixture validates an archive/XML preservation contract only. It is not proof that Word, LibreOffice, or a rival accepts any output.",
        },
        "validation": {
            "command": "python tests/acceptance/competitive/office/docx_oracle.py inspect tests/acceptance/competitive/office/synthetic-rich-preservation.docx",
            "expected_exit_code": 0,
        },
        "members": member_manifest(),
        "translatable_spans": [
            {"id": "docx:word/document.xml:p0:r0", "text": "Translate ", "kind": "text"},
            {"id": "docx:word/document.xml:p0:r1", "text": "bold source", "kind": "text", "format": ["bold"]},
            {"id": "docx:word/document.xml:p0:r2", "text": " and ", "kind": "text"},
            {"id": "docx:word/document.xml:p0:r3", "text": "italic source", "kind": "text", "format": ["italic"]},
            {"id": "docx:word/document.xml:p0:hyperlink0:r0", "text": "linked source", "kind": "text", "hyperlink_relationship": "rId1"},
            {"id": "docx:word/document.xml:p1:r0", "text": "Body plain source", "kind": "text"},
            {"id": "docx:word/document.xml:tbl0:r0:c0:p0:r0", "text": "Table source", "kind": "text"},
            {"id": "docx:word/header1.xml:p0:r0", "text": "Header source", "kind": "text"},
            {"id": "docx:word/footer1.xml:p0:r0", "text": "Footer source", "kind": "text"},
            {"id": "docx:word/footnotes.xml:footnote2:p0:r0", "text": "Footnote source", "kind": "text"},
        ],
        "single_target_expected_result": {
            "address": "docx:word/document.xml:p0:r3",
            "source": "italic source",
            "target": "italic target",
            "only_mutable_member": "word/document.xml",
            "all_other_members": "must be byte-identical",
            "same_run_properties": ["italic"],
            "hyperlink_relationship": {"id": "rId1", "target": "https://example.test/l07", "target_mode": "External"},
            "nontranslatable_object_member": "word/media/nontranslatable-object.png",
        },
    }
    MANIFEST.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    write_archive()
    write_manifest()
    print(f"wrote {FIXTURE.relative_to(HERE.parents[3])}")
