#!/usr/bin/env python3
"""Independent OOXML observation oracle for the reordered target fixture."""
import json
import pathlib
import xml.etree.ElementTree as ET

HERE = pathlib.Path(__file__).parent
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
expected = json.loads(
    (HERE / "expected-reordered-observations.json").read_text(encoding="utf-8")
)
root = ET.parse(HERE / "reordered-document.xml").getroot()
paragraph = root.find(f".//{{{W}}}p")
children = list(paragraph)
sequence = [
    "run" if child.tag.rsplit("}", 1)[-1] == "r" else child.tag.rsplit("}", 1)[-1]
    for child in children
]
texts = [node.text or "" for node in paragraph.iter(f"{{{W}}}t")]
hyperlink = paragraph.find(f"{{{W}}}hyperlink")
footnotes = list(paragraph.iter(f"{{{W}}}footnoteReference"))
assert "".join(texts) == expected["paragraph_text"]
assert sequence == expected["top_level_sequence"]
assert hyperlink.attrib[f"{{{R}}}id"] == expected["hyperlink_relationship_id"]
assert hyperlink.find(f".//{{{W}}}b") is not None
assert children[1].find(f"{{{W}}}rPr") is None
assert len(footnotes) == expected["footnote_reference_count"]
assert children[2].find(f".//{{{W}}}i") is not None
print("reordered DOCX expanded-name/style/relationship oracle: ok")
