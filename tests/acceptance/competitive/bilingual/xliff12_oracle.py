"""Independent oracle for HouseCat's XLIFF 1.2 bilingual output.

Standard library only. It never imports HouseCat code, and a pass does not
imply validation by any commercial CAT tool — it asserts the structural
requirements XLIFF 1.2 states for the subset HouseCat writes, plus a semantic
tree comparison for a no-op round trip.

Modes:

  schema CANDIDATE
      The candidate is well-formed, is XLIFF 1.2, and every element the
      standard makes mandatory is present with a non-empty value. Inline codes
      must be *markup*: any XLIFF inline element that appears as escaped text
      in a character node is a failure, because that is precisely the defect
      this oracle exists to catch (`<g id="1">` delivered as `&lt;g id="1"&gt;`).

  noop ORIGINAL CANDIDATE
      Everything `schema` checks, on both documents, and then the semantic
      trees of every trans-unit must be equal: same ids in the same order,
      same source and target inline trees including attribute values, same
      notes, same state. Whitespace *between* structural elements is ignored
      (HouseCat re-indents); whitespace inside source, target and note is not.

Exit status is 0 on PASS and 1 on FAIL, with the reason on stderr.
"""

from __future__ import annotations

import argparse
import hashlib
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

XLIFF = "urn:oasis:names:tc:xliff:document:1.2"
NS = {"x": XLIFF}

# XLIFF 1.2 inline elements, section 3.3. `mrk` is included: it is what an
# annotation looks like inside a segment.
INLINE = {"g", "x", "bx", "ex", "bpt", "ept", "sub", "ph", "it", "mrk"}
# Elements that carry no content of their own in the profile HouseCat writes.
EMPTY_INLINE = {"x", "bx", "ex"}


def load(path: Path) -> ET.Element:
    try:
        return ET.parse(path).getroot()
    except ET.ParseError as error:
        raise AssertionError(f"{path.name} is not well-formed XML: {error}") from error
    except OSError as error:
        raise AssertionError(f"cannot read {path}: {error}") from error


def local(tag: object) -> str:
    if not isinstance(tag, str):
        return "#comment"
    return tag.rsplit("}", 1)[-1]


def namespace(tag: object) -> str:
    if isinstance(tag, str) and tag.startswith("{"):
        return tag[1:].split("}", 1)[0]
    return ""


def require(condition: object, message: str) -> None:
    if not condition:
        raise AssertionError(message)


def check_root(root: ET.Element, where: str) -> None:
    require(local(root.tag) == "xliff", f"{where}: root element is <{local(root.tag)}>, not <xliff>")
    require(
        namespace(root.tag) == XLIFF,
        f"{where}: root namespace is {namespace(root.tag)!r}, not {XLIFF!r}",
    )
    version = root.attrib.get("version", "")
    require(version == "1.2", f"{where}: xliff version is {version!r}, not '1.2'")


def check_file_elements(root: ET.Element, where: str) -> list[ET.Element]:
    files = root.findall("x:file", NS)
    require(files, f"{where}: no <file> element")
    for element in files:
        # XLIFF 1.2 makes all three required attributes of <file>.
        for attribute in ("source-language", "datatype", "original"):
            value = element.attrib.get(attribute)
            require(
                value is not None,
                f"{where}: <file> has no required {attribute} attribute",
            )
            require(
                value.strip() != "",
                f"{where}: <file> {attribute} is empty",
            )
        target_language = element.attrib.get("target-language")
        if target_language is not None:
            require(
                target_language.strip() != "",
                f"{where}: <file> target-language is present but empty",
            )
        require(
            element.find("x:body", NS) is not None,
            f"{where}: <file> has no <body>",
        )
    return files


def escaped_markup(text: str) -> str | None:
    """An XLIFF inline element spelled out as text, e.g. `&lt;g id="1"&gt;`.

    By the time ElementTree hands us character data the entities are decoded,
    so escaped markup appears as a literal `<g ...>` in a *text node*.
    """
    index = 0
    while True:
        index = text.find("<", index)
        if index < 0:
            return None
        rest = text[index + 1 :]
        name = rest[1:] if rest.startswith("/") else rest
        for element in INLINE:
            if name.startswith(element) and name[len(element) : len(element) + 1] in (
                "",
                " ",
                ">",
                "/",
                "\t",
                "\n",
            ):
                return text[index : index + 40]
        index += 1


def check_inline(container: ET.Element, where: str) -> None:
    for text in (container.text, *(child.tail for child in container.iter())):
        if not text:
            continue
        found = escaped_markup(text)
        require(
            found is None,
            f"{where}: inline code delivered as escaped text: {found!r}",
        )
    for child in container.iter():
        if child is container:
            continue
        name = local(child.tag)
        require(
            name in INLINE,
            f"{where}: <{name}> is not an XLIFF 1.2 inline element",
        )
        require(
            namespace(child.tag) == XLIFF,
            f"{where}: <{name}> is in namespace {namespace(child.tag)!r}, not the XLIFF one",
        )
        if name in {"g", "x", "bx", "ex", "bpt", "ept", "ph", "it"}:
            require(
                child.attrib.get("id", "").strip() != "",
                f"{where}: <{name}> has no id attribute",
            )
        if name in EMPTY_INLINE:
            require(
                not list(child) and not (child.text or ""),
                f"{where}: <{name}> must be empty",
            )
        if name == "it":
            require(
                child.attrib.get("pos") in {"open", "close"},
                f"{where}: <it id={child.attrib.get('id')!r}> needs pos=open|close",
            )
    opened = [child.attrib.get("id") for child in container.iter() if local(child.tag) == "bpt"]
    closed = [child.attrib.get("id") for child in container.iter() if local(child.tag) == "ept"]
    require(
        sorted(filter(None, opened)) == sorted(filter(None, closed)),
        f"{where}: <bpt>/<ept> ids do not pair: {opened} vs {closed}",
    )


def units(root: ET.Element) -> list[ET.Element]:
    return root.findall(".//x:trans-unit", NS)


def check_schema(root: ET.Element, where: str) -> None:
    check_root(root, where)
    check_file_elements(root, where)
    found = units(root)
    require(found, f"{where}: no <trans-unit> at all")
    seen = set()
    for unit in found:
        unit_id = unit.attrib.get("id", "")
        require(unit_id.strip() != "", f"{where}: a <trans-unit> has no id")
        require(unit_id not in seen, f"{where}: duplicate trans-unit id {unit_id!r}")
        seen.add(unit_id)
        sources = unit.findall("x:source", NS)
        require(
            len(sources) == 1,
            f"{where}: trans-unit {unit_id!r} has {len(sources)} <source>, expected exactly one",
        )
        targets = unit.findall("x:target", NS)
        require(
            len(targets) <= 1,
            f"{where}: trans-unit {unit_id!r} has {len(targets)} <target>, expected at most one",
        )
        check_inline(sources[0], f"{where}: trans-unit {unit_id!r} source")
        for target in targets:
            check_inline(target, f"{where}: trans-unit {unit_id!r} target")


def semantic(element: ET.Element):
    """Inline tree, attribute values and mixed text — indentation aside."""
    return (
        local(element.tag),
        tuple(sorted(element.attrib.items())),
        element.text or "",
        tuple((semantic(child), child.tail or "") for child in element),
    )


def unit_semantics(root: ET.Element):
    out = []
    for unit in units(root):
        source = unit.find("x:source", NS)
        target = unit.find("x:target", NS)
        out.append(
            (
                unit.attrib.get("id", ""),
                unit.attrib.get("resname"),
                semantic(source) if source is not None else None,
                semantic(target) if target is not None else None,
                target.attrib.get("state") if target is not None else None,
                tuple((note.text or "") for note in unit.findall("x:note", NS)),
            )
        )
    return out


def check_noop(original: ET.Element, candidate: ET.Element) -> None:
    before = unit_semantics(original)
    after = unit_semantics(candidate)
    require(
        len(before) == len(after),
        f"no-op changed the unit count: {len(before)} in, {len(after)} out",
    )
    for left, right in zip(before, after):
        require(left == right, f"no-op changed unit {left[0]!r}:\n  in  {left}\n  out {right}")
    for attribute in ("source-language", "target-language"):
        left = [element.attrib.get(attribute) for element in original.findall("x:file", NS)]
        right = [element.attrib.get(attribute) for element in candidate.findall("x:file", NS)]
        require(left == right, f"no-op changed {attribute}: {left} -> {right}")


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> int:
    cli = argparse.ArgumentParser()
    cli.add_argument("mode", choices=("schema", "noop"))
    cli.add_argument("first", type=Path)
    cli.add_argument("second", type=Path, nargs="?")
    args = cli.parse_args()

    if args.mode == "schema":
        if args.second is not None:
            cli.error("schema mode takes only CANDIDATE")
        check_schema(load(args.first), args.first.name)
        print(f"PASS schema {args.first.name} {digest(args.first)}")
        return 0

    if args.second is None:
        cli.error("noop mode requires ORIGINAL and CANDIDATE")
    original = load(args.first)
    candidate = load(args.second)
    check_schema(original, args.first.name)
    check_schema(candidate, args.second.name)
    check_noop(original, candidate)
    print(f"PASS no-op semantics {args.second.name} {digest(args.second)}")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except AssertionError as error:
        print(f"FAIL: {error}", file=sys.stderr)
        raise SystemExit(1) from error
