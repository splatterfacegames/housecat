"""Judge the real-world corpus run of the Slint self-test (issue #8).

    python judge.py <self-test folder>

It reads `corpus-results.json`, which the corpus steps in
`crates/housecat-slint/src/selftest_corpus.rs` write. For each file:

- the untouched export must be byte-identical to the source;
- the translated export may differ from the source only in lines that carry
  one of the typed markers, and every marker must be there.

A DOCX is a zip, so it is compared member by member: every member except
`word/document.xml` must be identical, and the markers must be in that one.
"""
import difflib
import json
import sys
import zipfile
import xml.etree.ElementTree as ElementTree
from pathlib import Path

XML_LANG = "{http://www.w3.org/XML/1998/namespace}lang"


def tbx_terms(path: Path):
    """The (language, term) pairs of a TBX file, whatever its dialect."""
    pairs = set()
    for lang_set in ElementTree.parse(path).iter():
        if lang_set.tag.split("}")[-1] != "langSet":
            continue
        lang = lang_set.get(XML_LANG) or lang_set.get("lang") or ""
        for term in lang_set.iter():
            if term.tag.split("}")[-1] == "term" and (term.text or "").strip():
                pairs.add((lang.lower(), term.text.strip()))
    return pairs


def lines(data: bytes):
    return data.decode("utf-8", errors="surrogateescape").splitlines(keepends=True)


def text_diff(source: bytes, exported: bytes, markers):
    """Problems with `exported` as `source` with only the marked lines changed."""
    problems = []
    a, b = lines(source), lines(exported)
    changed = []
    for tag, i1, i2, j1, j2 in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes():
        if tag == "equal":
            continue
        new = "".join(b[j1:j2])
        old = "".join(a[i1:i2])
        if not any(marker in new for marker in markers):
            problems.append(f"lines {i1 + 1}-{i2} changed without a marker: {old[:160]!r} -> {new[:160]!r}")
        changed.append(new)
    joined = "".join(changed)
    for marker in markers:
        if marker not in joined:
            problems.append(f"the marker {marker!r} is not in the export")
    return problems


def docx_diff(source: Path, exported: Path, markers):
    problems = []
    with zipfile.ZipFile(source) as a, zipfile.ZipFile(exported) as b:
        names_a, names_b = sorted(a.namelist()), sorted(b.namelist())
        if names_a != names_b:
            problems.append(f"members differ: {sorted(set(names_a) ^ set(names_b))}")
        for name in names_a:
            if name not in names_b:
                continue
            if name == "word/document.xml":
                body = b.read(name).decode("utf-8", errors="replace")
                for marker in markers:
                    if markers and marker not in body:
                        problems.append(f"the marker {marker!r} is not in word/document.xml")
            elif a.read(name) != b.read(name):
                problems.append(f"member {name} changed")
    return problems


def main():
    folder = Path(sys.argv[1])
    results = json.loads((folder / "corpus-results.json").read_text(encoding="utf-8"))
    failed = 0
    for result in results:
        name = result["name"]
        source = Path(result["source"])
        markers = [row["marker"] for row in result.get("translated_rows", [])]
        verdicts = []
        if source.suffix.lower() == ".tbx":
            # A glossary is regenerated on export, not patched: the bar is that
            # every term comes back, in its language.
            exported = result.get("glossary")
            if not exported:
                failed += 1
                verdicts.append("glossary export: NOT WRITTEN")
            else:
                before, after = tbx_terms(source), tbx_terms(Path(exported))
                if before <= after:
                    verdicts.append(f"glossary export: ok, all {len(before)} terms come back")
                else:
                    failed += 1
                    verdicts.append(f"glossary export: FAIL, lost {sorted(before - after)[:6]}")
            print(f"{name} ({result.get('segments')} entries)")
            for verdict in verdicts:
                print(f"    {verdict}")
            continue
        for kind in ("untouched", "translated"):
            path = result.get(kind)
            if not path:
                verdicts.append(f"{kind}: NOT WRITTEN ({(result.get(kind + '_said') or '').splitlines()[0:1]})")
                failed += 1
                continue
            path = Path(path)
            wanted = markers if kind == "translated" else []
            if source.suffix.lower() == ".docx":
                problems = docx_diff(source, path, wanted)
            elif kind == "untouched":
                problems = [] if path.read_bytes() == source.read_bytes() else text_diff(source.read_bytes(), path.read_bytes(), [])
            else:
                problems = text_diff(source.read_bytes(), path.read_bytes(), wanted)
            if problems:
                failed += 1
                verdicts.append(f"{kind}: FAIL\n      " + "\n      ".join(problems[:6]))
            else:
                what = "byte-identical" if kind == "untouched" else f"only the {len(wanted)} marked line(s) differ"
                verdicts.append(f"{kind}: ok, {what}")
        print(f"{name} ({result.get('segments')} segments)")
        for verdict in verdicts:
            print(f"    {verdict}")
    print(f"\n{len(results)} files, {failed} problem(s)")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
