"""Verify TMX property/date output using only Python's XML standard library.

Usage: python tests/acceptance/competitive/tmx_properties.py PATH_TO_TMX
"""

import sys
import xml.etree.ElementTree as element_tree


def main(path: str) -> None:
    root = element_tree.parse(path).getroot()
    unit = root.find("./body/tu")
    assert unit is not None, "TMX has no translation unit"

    assert unit.attrib["creationdate"] == "2025-01-02T03:04:05Z & later"
    assert unit.attrib["creationid"] == "Author & Co <team>"
    assert unit.attrib["changedate"] == "2025-02-03T04:05:06Z & later"

    properties = {prop.attrib["type"]: prop.text or "" for prop in unit.findall("prop")}
    assert properties == {
        "a-context": "previous & context",
        "empty": "",
        "z-custom&kind": "日本語😀 <&>",
    }


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} PATH_TO_TMX")
    main(sys.argv[1])
