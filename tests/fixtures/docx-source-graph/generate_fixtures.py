#!/usr/bin/env python3
"""Generate deterministic, synthetic DOCX source-graph fixtures."""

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
  <Relationship Id="rIdLink" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.test/source-graph" TargetMode="External"/>
  <Relationship Id="rIdHeader" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
  <Relationship Id="rIdFooter" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
  <Relationship Id="rIdFootnotes" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>
</Relationships>'''

DOCUMENT = f'''<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W}" xmlns:r="{R}"><w:body>
  <w:p><w:r><w:t>Lead &amp; &lt;tag&gt;</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t></w:t></w:r><w:hyperlink r:id="rIdLink"><w:r><w:t>link</w:t></w:r></w:hyperlink><w:r><w:tab/><w:ptab/><w:br/><w:br w:type="page"/><w:br w:type="column"/><w:cr/><w:noBreakHyphen/><w:softHyphen/><w:sym w:font="Wingdings" w:char="F0A7"/><w:footnoteReference w:id="2"/><w:endnoteReference w:id="3"/><w:commentReference w:id="4"/><w:lastRenderedPageBreak/></w:r></w:p>
  <w:p><w:fldSimple w:instr="DATE"><w:r><w:drawing><w:object/></w:drawing></w:r></w:fldSimple><w:r><w:t> after field</w:t></w:r><w:r><w:object/></w:r></w:p>
  <w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> DATE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> TIME </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>field result</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t> tail</w:t></w:r></w:p>
  <w:p><w:ins w:id="5"><w:r><w:t>inserted</w:t><w:drawing/></w:r></w:ins><w:del w:id="6"><w:r><w:delText>deleted</w:delText></w:r></w:del><w:moveFrom w:id="7"><w:r><w:t>from</w:t></w:r></w:moveFrom><w:moveTo w:id="8"><w:r><w:t>to</w:t></w:r></w:moveTo></w:p>
</w:body></w:document>'''.encode()

HEADER = f'''<?xml version="1.0" encoding="UTF-8"?>
<w:hdr xmlns:w="{W}"><w:p><w:r><w:t>Header</w:t><w:br/></w:r></w:p></w:hdr>'''.encode()

FOOTER = f'''<?xml version="1.0" encoding="UTF-8"?>
<w:ftr xmlns:w="{W}"><w:p><w:r><w:t>Footer</w:t></w:r></w:p></w:ftr>'''.encode()

FOOTNOTES = f'''<?xml version="1.0" encoding="UTF-8"?>
<w:footnotes xmlns:w="{W}"><w:footnote w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:id="-2"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote><w:footnote w:id="2"><w:p><w:r><w:footnoteRef/><w:t>Footnote text</w:t></w:r></w:p></w:footnote></w:footnotes>'''.encode()

UNSUPPORTED = f'''<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="{W}"><w:body><w:p><w:r><w:pict><w:t>visible legacy drawing</w:t></w:pict></w:r></w:p></w:body></w:document>'''.encode()


def write_docx(path: Path, document: bytes) -> None:
    members = [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", ROOT_RELS),
        ("word/footer1.xml", FOOTER),
        ("word/header1.xml", HEADER),
        ("word/footnotes.xml", FOOTNOTES),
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
    write_docx(ROOT / "source-graph.docx", DOCUMENT)
    write_docx(ROOT / "unsupported-visible.docx", UNSUPPORTED)
