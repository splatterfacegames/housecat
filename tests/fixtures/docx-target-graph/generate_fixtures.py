#!/usr/bin/env python3
"""Generate the deterministic, synthetic DOCX target-graph fixture package.

Every paragraph below is hand-authored OOXML for one named engine case. The
package has never been opened by Word or any rival; it is an engine fixture,
not native acceptance evidence.
"""

from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parent
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
MC = "http://schemas.openxmlformats.org/markup-compatibility/2006"
W14 = "http://schemas.microsoft.com/office/word/2010/wordml"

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
  <Relationship Id="rIdLink" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.test/target-graph" TargetMode="External"/>
  <Relationship Id="rIdA" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.test/a" TargetMode="External"/>
  <Relationship Id="rIdB" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.test/b" TargetMode="External"/>
  <Relationship Id="rIdC" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.test/c" TargetMode="External"/>
  <Relationship Id="rIdHeader" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
  <Relationship Id="rIdFooter" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
  <Relationship Id="rIdFootnotes" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>
</Relationships>'''

# Paragraph index -> hand-authored OOXML. Keep this order: tests address
# paragraphs by ordinal.
PARAGRAPHS = [
    # 0: hyperlink boundary movement; matches reordered-document.xml.
    '<w:p><w:hyperlink r:id="rIdLink"><w:r><w:t>body</w:t></w:r></w:hyperlink>'
    '<w:r><w:rPr><w:b/></w:rPr><w:t>Link</w:t></w:r>'
    '<w:r><w:rPr><w:i/></w:rPr><w:t>note</w:t><w:footnoteReference w:id="2"/></w:r></w:p>',
    # 1: the proposal's carrier example; matches carrier-document.xml.
    '<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Click </w:t></w:r>'
    '<w:r><w:t>here</w:t><w:footnoteReference w:id="3"/></w:r></w:p>',
    # 2: text on both sides of a point code in one Run.
    '<w:p><w:r><w:t>left</w:t><w:tab/><w:t>right</w:t></w:r></w:p>',
    # 3: bookmark pair with two styled Runs inside and one outside.
    '<w:p><w:r><w:t>one</w:t></w:r><w:bookmarkStart w:id="1" w:name="bm"/>'
    '<w:r><w:rPr><w:b/></w:rPr><w:t>two</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>three</w:t></w:r>'
    '<w:bookmarkEnd w:id="1"/><w:r><w:t>four</w:t></w:r></w:p>',
    # 4: fixed raw occurrences (empty hyperlinks) before, between and after Runs.
    '<w:p><w:hyperlink r:id="rIdA"/><w:r><w:t>a</w:t></w:r><w:hyperlink r:id="rIdB"/>'
    '<w:r><w:rPr><w:b/></w:rPr><w:t>b</w:t></w:r><w:r><w:t>c</w:t></w:r><w:hyperlink r:id="rIdC"/></w:p>',
    # 5: complex field with no cached result: a fixed source position.
    '<w:p><w:r><w:t xml:space="preserve">Page </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r>'
    '<w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>'
    '<w:r><w:t xml:space="preserve"> end</w:t></w:r></w:p>',
    # 6: namespace closure: ancestor-declared prefix, shadowing hyperlink,
    #    unclassified mc attribute, mc:Ignorable tokens.
    '<w:p xmlns:w2="' + W + '"><w2:r><w2:t>alpha</w2:t></w2:r>'
    '<w:hyperlink r:id="rIdLink" xmlns:w2="urn:shadow"><w:r><w:t>beta</w:t></w:r></w:hyperlink>'
    '<w:r mc:ProcessContent="w:t"><w:t>gamma</w:t></w:r>'
    '<w:r mc:Ignorable="w14"><w:t>delta</w:t></w:r></w:p>',
    # 7: tracked insertion with visible text: locked.
    '<w:p><w:ins w:id="9" w:author="a" w:date="2024-01-01T00:00:00Z"><w:r><w:t>new</w:t></w:r></w:ins>'
    '<w:r><w:t>keep</w:t></w:r></w:p>',
    # 8: comment range.
    '<w:p><w:r><w:t>out</w:t></w:r><w:commentRangeStart w:id="4"/>'
    '<w:r><w:rPr><w:b/></w:rPr><w:t>in1</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>in2</w:t></w:r>'
    '<w:commentRangeEnd w:id="4"/><w:r><w:commentReference w:id="4"/></w:r></w:p>',
    # 9: permission range.
    '<w:p><w:r><w:t>out</w:t></w:r><w:permStart w:id="5" w:edGrp="everyone"/>'
    '<w:r><w:rPr><w:b/></w:rPr><w:t>in1</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>in2</w:t></w:r>'
    '<w:permEnd w:id="5"/></w:p>',
    # 10: tracked move-from range.
    '<w:p><w:r><w:t>out</w:t></w:r>'
    '<w:moveFromRangeStart w:id="6" w:name="m1" w:author="a" w:date="2024-01-01T00:00:00Z"/>'
    '<w:r><w:rPr><w:b/></w:rPr><w:t>in1</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>in2</w:t></w:r>'
    '<w:moveFromRangeEnd w:id="6"/></w:p>',
    # 11: tracked move-to range.
    '<w:p><w:r><w:t>out</w:t></w:r>'
    '<w:moveToRangeStart w:id="7" w:name="m1" w:author="a" w:date="2024-01-01T00:00:00Z"/>'
    '<w:r><w:rPr><w:b/></w:rPr><w:t>in1</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>in2</w:t></w:r>'
    '<w:moveToRangeEnd w:id="7"/></w:p>',
    # 12: crossed bookmark pairs: locked.
    '<w:p><w:bookmarkStart w:id="11" w:name="x"/><w:bookmarkStart w:id="12" w:name="y"/>'
    '<w:bookmarkEnd w:id="11"/><w:bookmarkEnd w:id="12"/><w:r><w:t>x</w:t></w:r></w:p>',
    # 13: missing endpoint: locked.
    '<w:p><w:bookmarkStart w:id="13" w:name="lone"/><w:r><w:t>y</w:t></w:r></w:p>',
    # 14: duplicate start IDs: locked.
    '<w:p><w:bookmarkStart w:id="14" w:name="d"/><w:bookmarkStart w:id="14" w:name="d"/>'
    '<w:bookmarkEnd w:id="14"/><w:bookmarkEnd w:id="14"/><w:r><w:t>z</w:t></w:r></w:p>',
    # 15: endpoint nested at another parent: locked.
    '<w:p><w:bookmarkStart w:id="15" w:name="p"/><w:hyperlink r:id="rIdLink"><w:r><w:t>z</w:t></w:r>'
    '<w:bookmarkEnd w:id="15"/></w:hyperlink></w:p>',
    # 16: identity-bearing Run: its tab cannot become a carrier.
    '<w:p><w:r><w:rPr><w:rPrChange w:id="16" w:author="a" w:date="2024-01-01T00:00:00Z"><w:rPr/></w:rPrChange></w:rPr>'
    '<w:t>x</w:t><w:tab/></w:r><w:r><w:t>y</w:t></w:r></w:p>',
    # 17: inline SDT (fixed semantic container) with reorderable Runs inside.
    '<w:p><w:r><w:t>pre</w:t></w:r><w:sdt><w:sdtPr><w:alias w:val="x"/></w:sdtPr><w:sdtContent>'
    '<w:r><w:t>s1</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>s2</w:t></w:r></w:sdtContent></w:sdt>'
    '<w:r><w:t>post</w:t></w:r></w:p>',
    # 18: several w:t shells in one Run, including empty and whitespace.
    '<w:p><w:r><w:t xml:space="preserve"> a </w:t><w:t/><w:t>b</w:t></w:r></w:p>',
    # 19: a w:t with a foreign attribute locks only its Run.
    '<w:p><w:r><w:t w14:paraId="0">locked shell</w:t></w:r><w:r><w:t>free</w:t></w:r></w:p>',
    # 20: hyperlink whose relationship is unmatched: locked.
    '<w:p><w:hyperlink r:id="rIdMissing"><w:r><w:t>dangling</w:t></w:r></w:hyperlink></w:p>',
    # 21: fldSimple with no cached result: movable paragraph content.
    '<w:p><w:r><w:t>Date: </w:t></w:r><w:fldSimple w:instr=" DATE "/><w:r><w:t>.</w:t></w:r></w:p>',
    # 22: a Run whose text shell uses a prefix the hyperlink shadows.
    '<w:p xmlns:w2="' + W + '"><w:hyperlink r:id="rIdLink" xmlns:w2="urn:shadow"><w:r><w:t>b</w:t></w:r></w:hyperlink>'
    '<w:r><w2:t>x</w2:t></w:r></w:p>',
    # 23: anchor-only hyperlink (no relationship): locked.
    '<w:p><w:hyperlink w:anchor="bm"><w:r><w:t>internal</w:t></w:r></w:hyperlink><w:r><w:t>tail</w:t></w:r></w:p>',
    # 24-27: field instructions that render language text: locked.
    '<w:p><w:fldSimple w:instr=" QUOTE &quot;quoted text&quot; "/><w:r><w:t>q</w:t></w:r></w:p>',
    '<w:p><w:fldSimple w:instr=" TC &quot;Contents entry&quot; \l 1 "/><w:r><w:t>tc</w:t></w:r></w:p>',
    '<w:p><w:fldSimple w:instr=" XE &quot;Index entry&quot; "/><w:r><w:t>xe</w:t></w:r></w:p>',
    '<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> HYPERLINK &quot;https://example.test&quot; \o &quot;Tooltip text&quot; </w:instrText></w:r>'
    '<w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t>h</w:t></w:r></w:p>',
    # 28: a complex QUOTE field split across instrText fragments: locked.
    '<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> QUO</w:instrText></w:r>'
    '<w:r><w:instrText xml:space="preserve">TE &quot;hello&quot; </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>'
    '<w:r><w:t>k</w:t></w:r></w:p>',
]

DOCUMENT = (
    '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
    f'<w:document xmlns:w="{W}" xmlns:r="{R}" xmlns:mc="{MC}" xmlns:w14="{W14}"><w:body>\n  '
    + "\n  ".join(PARAGRAPHS)
    + "\n</w:body></w:document>"
).encode()

HEADER = f'''<?xml version="1.0" encoding="UTF-8"?>
<w:hdr xmlns:w="{W}"><w:p><w:r><w:t>Header</w:t><w:br/></w:r></w:p></w:hdr>'''.encode()

FOOTER = f'''<?xml version="1.0" encoding="UTF-8"?>
<w:ftr xmlns:w="{W}"><w:p><w:r><w:t>Footer</w:t></w:r></w:p></w:ftr>'''.encode()

FOOTNOTES = f'''<?xml version="1.0" encoding="UTF-8"?>
<w:footnotes xmlns:w="{W}"><w:footnote w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:id="-2"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote><w:footnote w:id="2"><w:p><w:r><w:footnoteRef/><w:t>Footnote two</w:t></w:r></w:p></w:footnote><w:footnote w:id="3"><w:p><w:r><w:footnoteRef/><w:t>Footnote three</w:t></w:r></w:p></w:footnote></w:footnotes>'''.encode()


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
    write_docx(ROOT / "target-graph.docx", DOCUMENT)
