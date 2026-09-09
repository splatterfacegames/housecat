#!/usr/bin/env python3
"""Generate the deterministic legacy-conversion fixture for L07-03.

`legacy-unique.docx` has four body paragraphs whose flattened text is unique:

  0: "Alpha one"      one plain Run
  1: " "              whitespace-only text slot (the legacy parser dropped it)
  2: "Beta two"       two styled Runs, so a plain target has two writable
                      intervals and `OnlyWritableTextInterval` is ambiguous
  3: "Gamma three"    one plain Run

The duplicate-source and locked cases reuse `../docx-target-graph/target-graph.docx`.
The package has never been opened by Word or any rival product; it is service
evidence only.
"""

from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parent
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"

CONTENT_TYPES = b'''<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>'''

ROOT_RELS = b'''<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdOffice" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>'''

DOCUMENT_RELS = b'''<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
</Relationships>'''

PARAGRAPHS = [
    '<w:p><w:r><w:t>Alpha one</w:t></w:r></w:p>',
    '<w:p><w:r><w:t xml:space="preserve"> </w:t></w:r></w:p>',
    '<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Beta </w:t></w:r><w:r><w:t>two</w:t></w:r></w:p>',
    '<w:p><w:r><w:t>Gamma three</w:t></w:r></w:p>',
]

DOCUMENT = (
    '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
    f'<w:document xmlns:w="{W}" xmlns:r="{R}"><w:body>\n  '
    + "\n  ".join(PARAGRAPHS)
    + "\n</w:body></w:document>"
).encode()


def write_docx(path: Path, document: bytes) -> None:
    members = [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS),
        ("word/document.xml", document),
    ]
    with ZipFile(path, "w") as archive:
        for name, payload in members:
            info = ZipInfo(name, (2024, 1, 2, 3, 4, 6))
            info.compress_type = ZIP_DEFLATED
            info.external_attr = 0o100644 << 16
            archive.writestr(info, payload)


if __name__ == "__main__":
    write_docx(ROOT / "legacy-unique.docx", DOCUMENT)
