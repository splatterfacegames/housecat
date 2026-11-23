"""Independent L08 fixture oracle using only Python's standard library.

This validates fixture consistency by default or compares a separately produced
HouseCat output supplied as the second argument. It deliberately does not call
HouseCat and must not be described as a product, desktop, or rival run.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parent
SPACE_ONLY_SEPARATOR = b"@@SPACE_ONLY_SEPARATOR@@"


def fail(message: str) -> None:
    raise SystemExit(f"FAIL: {message}")


def po_entries(path: Path) -> list[dict[str, object]]:
    """Parse the deliberate one-line PO fixture subset without gettext libs."""
    return po_entries_from_bytes(path.read_bytes(), path.name)


def po_entries_from_bytes(data: bytes, name: str) -> list[dict[str, object]]:
    """Parse PO fixture bytes so encoded whitespace fixtures need no temp file."""
    entries: list[dict[str, object]] = []
    current: dict[str, object] = {"comments": [], "references": [], "flags": []}
    continuation: tuple[str, int | None] | None = None

    def flush() -> None:
        nonlocal current, continuation
        if any(key in current for key in ("msgid", "msgstr", "msgstr_plural")):
            entries.append(current)
        current = {"comments": [], "references": [], "flags": []}
        continuation = None

    for raw in data.decode("utf-8").splitlines():
        line = raw.strip()
        if not line:
            flush()
        elif line.startswith("#."):
            current["comments"].append(line[2:].strip())
        elif line.startswith("#:"):
            current["references"].extend(line[2:].strip().split())
        elif line.startswith("#,"):
            current["flags"].extend(item.strip() for item in line[2:].split(","))
        elif line.startswith("#"):
            # Plain comments are retained in PO output but are not part of the
            # entry-level semantic assertion for this compact fixture parser.
            continue
        elif line.startswith("msgctxt "):
            current["msgctxt"] = json.loads(line[len("msgctxt "):])
            continuation = ("msgctxt", None)
        elif line.startswith("msgid_plural "):
            current["msgid_plural"] = json.loads(line[len("msgid_plural "):])
            continuation = ("msgid_plural", None)
        elif line.startswith("msgid "):
            current["msgid"] = json.loads(line[len("msgid "):])
            continuation = ("msgid", None)
        elif line.startswith("msgstr["):
            end = line.index("]")
            index = int(line[len("msgstr["):end])
            current.setdefault("msgstr_plural", {})[index] = json.loads(line[end + 1:].strip())
            continuation = ("msgstr_plural", index)
        elif line.startswith("msgstr "):
            current["msgstr"] = json.loads(line[len("msgstr "):])
            continuation = ("msgstr", None)
        elif line.startswith('"'):
            if continuation is None:
                fail(f"PO continuation has no field in {name}")
            field, index = continuation
            value = json.loads(line)
            if field == "msgstr_plural":
                current[field][index] += value
            else:
                current[field] += value
        else:
            fail(f"unrecognized PO line in {name}: {raw}")
    flush()
    return entries


def json_tree(path: Path) -> object:
    return json.loads(path.read_text(encoding="utf-8"))


def materialized_po_fixture(path: Path) -> bytes:
    return path.read_bytes().replace(SPACE_ONLY_SEPARATOR, b" ")


def assert_po_noop(actual: Path) -> None:
    source = ROOT / "po-all-forms.input.po"
    expected = ROOT / "po-all-forms.noop.expected.po"
    if source.read_bytes() != expected.read_bytes():
        fail("PO no-op expected fixture is not byte-identical to input")
    if actual.read_bytes() != expected.read_bytes():
        fail("PO no-op output differs byte-for-byte from expected")
    entry = po_entries(actual)[1]
    expected_fields = {
        "msgctxt": "toolbar.delete",
        "msgid": "Delete one file",
        "msgid_plural": "Delete {count} files",
        "msgstr_plural": {0: "Supprimer un fichier", 1: "Supprimer {count} fichiers"},
        "comments": ["Shown beside the delete action."],
        "references": ["src/menu.rs:42", "src/toolbar.rs:9"],
        "flags": ["fuzzy"],
    }
    if {key: entry.get(key) for key in expected_fields} != expected_fields:
        fail("PO no-op lost or altered plural entry fields")


def assert_po_edit_variant_1(actual: Path) -> None:
    before = po_entries(ROOT / "po-all-forms.input.po")[1]
    expected = po_entries(ROOT / "po-all-forms.edit-variant-1.expected.po")[1]
    observed = po_entries(actual)[1]
    if observed != expected:
        fail("PO edited output does not equal expected entry semantics")
    changed = []
    for key in set(before) | set(observed):
        if before.get(key) != observed.get(key):
            changed.append(key)
    if changed != ["msgstr_plural"]:
        fail(f"PO edit changed fields other than plural targets: {changed}")
    if before["msgstr_plural"][0] != observed["msgstr_plural"][0]:
        fail("PO variant 1 edit changed variant 0")
    if before["msgstr_plural"][1] == observed["msgstr_plural"][1]:
        fail("PO variant 1 edit did not change variant 1")


ARABIC_FORM_COUNT = 6


def assert_po_arabic_noop(actual: Path) -> None:
    source = ROOT / "po-arabic-six-forms.input.po"
    expected = ROOT / "po-arabic-six-forms.noop.expected.po"
    if source.read_bytes() != expected.read_bytes():
        fail("Arabic PO no-op expected fixture is not byte-identical to input")
    if actual.read_bytes() != expected.read_bytes():
        fail("Arabic PO no-op output differs byte-for-byte from expected")
    entry = po_entries(actual)[1]
    forms = entry.get("msgstr_plural")
    if not isinstance(forms, dict) or sorted(forms) != list(range(ARABIC_FORM_COUNT)):
        fail(f"Arabic PO no-op did not retain all six plural forms: {forms}")


def assert_po_arabic_edit_all_forms(actual: Path) -> None:
    """Every one of Arabic's six forms is editable, and only they changed."""
    before = po_entries(ROOT / "po-arabic-six-forms.input.po")[1]
    expected = po_entries(ROOT / "po-arabic-six-forms.edit-all-forms.expected.po")[1]
    observed = po_entries(actual)[1]
    if observed != expected:
        fail("Arabic PO edited output does not equal expected entry semantics")
    changed = sorted(
        key for key in set(before) | set(observed) if before.get(key) != observed.get(key)
    )
    if changed != ["msgstr_plural"]:
        fail(f"Arabic PO edit changed fields other than plural targets: {changed}")
    observed_forms = observed["msgstr_plural"]
    before_forms = before["msgstr_plural"]
    if sorted(observed_forms) != list(range(ARABIC_FORM_COUNT)):
        fail(f"Arabic PO edit changed the index set: {sorted(observed_forms)}")
    unchanged = [i for i in range(ARABIC_FORM_COUNT) if observed_forms[i] == before_forms[i]]
    if unchanged:
        fail(f"Arabic PO forms that a translator could not edit: {unchanged}")
    if len(set(observed_forms.values())) != ARABIC_FORM_COUNT:
        fail("Arabic PO edit collapsed two forms onto the same text")


def assert_po_noop_sparse(actual: Path) -> None:
    source = ROOT / "po-sparse-empty.input.po"
    expected = ROOT / "po-sparse-empty.noop.expected.po"
    if source.read_bytes() != expected.read_bytes():
        fail("sparse PO no-op expected fixture is not byte-identical to input")
    if actual.read_bytes() != expected.read_bytes():
        fail("sparse PO no-op output differs byte-for-byte from expected")
    entry = po_entries(actual)[1]
    if entry.get("msgstr_plural") != {1: "複数ファイル", 3: ""}:
        fail("sparse PO changed present forms, empty form, or index set")


def assert_po_noop_whitespace_separator(actual: Path) -> None:
    source = ROOT / "po-whitespace-separator.input.template.po"
    expected = ROOT / "po-whitespace-separator.noop.expected.template.po"
    expected_bytes = materialized_po_fixture(expected)
    actual_bytes = materialized_po_fixture(actual) if actual == expected else actual.read_bytes()
    if materialized_po_fixture(source) != expected_bytes or actual_bytes != expected_bytes:
        fail("whitespace-separated PO no-op differs byte-for-byte from expected")
    if actual == expected:
        actual = source
    entries = po_entries_from_bytes(actual_bytes, actual.name)
    if len(entries) != 3:
        fail("whitespace separator did not retain header plus two entries")
    if entries[1].get("msgstr_plural") != {0: "UN", 1: "UNS"}:
        fail("first whitespace-separated plural entry changed")
    if entries[2].get("msgstr_plural") != {0: "DEUX", 1: "DEUXS"}:
        fail("second whitespace-separated plural entry changed")


def assert_po_noop_leading_newline(actual: Path) -> None:
    source = ROOT / "po-leading-newline.input.po"
    expected = ROOT / "po-leading-newline.noop.expected.po"
    if source.read_bytes() != expected.read_bytes() or actual.read_bytes() != expected.read_bytes():
        fail("leading-newline PO no-op differs byte-for-byte from expected")
    if po_entries(actual)[0].get("msgstr_plural") != {0: "\nOne", 1: "many"}:
        fail("leading newline was not retained in plural form zero")


def assert_json_noop(actual: Path) -> None:
    before = json_tree(ROOT / "json-typed.input.json")
    if before != json_tree(ROOT / "json-typed.noop.expected.json"):
        fail("JSON no-op expected fixture differs from input semantics")
    if before != json_tree(actual):
        fail("JSON no-op output changed JSON value or type")


def assert_json_edit_title(actual: Path) -> None:
    before = json_tree(ROOT / "json-typed.input.json")
    expected = json_tree(ROOT / "json-typed.edit-title.expected.json")
    observed = json_tree(actual)
    if observed != expected:
        fail("JSON edited output does not equal expected tree")
    changed = {key for key in before if before[key] != observed[key]}
    if changed != {"title"}:
        fail(f"JSON edit changed fields other than /title: {sorted(changed)}")
    if not isinstance(observed["maxItems"], int) or isinstance(observed["maxItems"], bool):
        fail("JSON number was not retained as a number")
    if not isinstance(observed["featureEnabled"], bool):
        fail("JSON boolean was not retained as a boolean")
    if observed["unset"] is not None:
        fail("JSON null was not retained")
    if observed["items"] != before["items"]:
        fail("JSON array was changed")
    if observed["literal.dot"] != before["literal.dot"]:
        fail("literal-dot key was split or changed")
    if observed["chrome"] != before["chrome"]:
        fail("Chrome-style object sibling was changed")


def assert_json_icu_message(actual: Path) -> None:
    expected = json_tree(ROOT / "icu-message.edit.expected.json")
    if json_tree(actual) != expected:
        fail("ICU raw-message output does not equal expected string leaf")


def main(argv: list[str]) -> None:
    cases = {
        "po-noop": (assert_po_noop, ROOT / "po-all-forms.noop.expected.po"),
        "po-edit-variant-1": (assert_po_edit_variant_1, ROOT / "po-all-forms.edit-variant-1.expected.po"),
        "po-arabic-noop": (assert_po_arabic_noop, ROOT / "po-arabic-six-forms.noop.expected.po"),
        "po-arabic-edit-all-forms": (assert_po_arabic_edit_all_forms, ROOT / "po-arabic-six-forms.edit-all-forms.expected.po"),
        "po-noop-sparse": (assert_po_noop_sparse, ROOT / "po-sparse-empty.noop.expected.po"),
        "po-noop-whitespace-separator": (assert_po_noop_whitespace_separator, ROOT / "po-whitespace-separator.noop.expected.template.po"),
        "po-noop-leading-newline": (assert_po_noop_leading_newline, ROOT / "po-leading-newline.noop.expected.po"),
        "json-noop": (assert_json_noop, ROOT / "json-typed.noop.expected.json"),
        "json-edit-title": (assert_json_edit_title, ROOT / "json-typed.edit-title.expected.json"),
        "json-icu-message": (assert_json_icu_message, ROOT / "icu-message.edit.expected.json"),
    }
    selected = list(cases) if len(argv) == 1 else [argv[1]]
    supplied = Path(argv[2]) if len(argv) == 3 else None
    for name in selected:
        if name not in cases:
            fail(f"unknown case {name}; choose one of {', '.join(cases)}")
        check, expected = cases[name]
        check(supplied if supplied else expected)
        print(f"PASS: {name}")


if __name__ == "__main__":
    main(sys.argv)
