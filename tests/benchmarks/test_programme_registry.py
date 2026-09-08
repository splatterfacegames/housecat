"""Registry integrity tests; synthetic fixtures never provide product evidence."""
import copy
import csv
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from scripts import match_evidence as registry


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def write_csv(path, columns, rows):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=columns, lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def test_pin(path, data, allow_crlf=False):
    """Author finite synthetic byte variants, never transform observed inputs."""
    variants = [{"sha256": registry.sha256(data), "provenance": ["synthetic LF fixture authored before validation"]}]
    crlf = data.replace(b"\n", b"\r\n")
    if allow_crlf and crlf != data:
        variants.append({"sha256": registry.sha256(crlf), "provenance": ["synthetic CRLF fixture authored before validation"]})
    return {"path": path, "git_blob_sha256": registry.sha256(data), "accepted_byte_variants": variants}


def fixture_tree(root):
    """Eleven tiny protocols, 33 cohorts; no copying megabytes of rival fixtures.

    Membership and byte pins are authored independently of later supplied records.
    The 424 source identities are retained, while all jobs/content here are fake.
    """
    real = registry.decode_json((ROOT / "benchmarks/manifest.json").read_bytes())
    columns, originals = real["columns"], real["original_source_ids"]
    manifest = {"schema": "housecat-programme-inputs-v1", "repository_root": "..",
                "snapshot_commit": "1" * 40, "programme_denominator_complete": False,
                "certification_available": False, "dispatch_ready": False,
                "successful_observations": 0, "observations": [], "expected_rivals": list(registry.RIVALS),
                "columns": columns, "original_source_ids": originals, "expected_membership": {}}
    rivals = {"schema": manifest["schema"], "snapshot_commit": "1" * 40, "rivals": []}
    sources = {name: ("Synthetic " + name + "\n").encode() for name in registry.SOURCE_FILES}
    sources["ATTACK_PLAN.md"] = b"# Synthetic attack\n\n## 1. Scope\nAll jobs retained.\n"
    sources["MATCH_PLAN.md"] = ("# Synthetic match\n\n## 4. Metrics\n" + "".join(
        f"| M{i:02} | synthetic workload {i} | match | exceed |\n" for i in range(1, 19))).encode()
    stream = io.StringIO(newline="")
    writer = csv.DictWriter(stream, fieldnames=["requirement_id"], lineterminator="\n")
    writer.writeheader()
    writer.writerows({"requirement_id": source} for source in originals)
    sources["docs/competitive/requirements.csv"] = stream.getvalue().encode()
    for name, data in sources.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    scope_gates, scope_cases, total_sources = [], [], 0
    for rid in registry.RIVALS:
        directory = "tests/acceptance/competitive/" + ("ledger-pilot" if rid == "cafetran" else "rival-ledgers/" + rid)
        table_paths = {kind: directory + "/" + ("cafetran-gates.csv" if rid == "cafetran" and kind == "gates" else name)
                       for kind, name in registry.TABLE_FILES.items()}
        tables = {kind: [] for kind in columns}
        for suffix, kind in (("I", "implementation"), ("S", "scope-resolution"), ("M", "metric")):
            gid, cid = rid + "-" + suffix, rid + "-" + suffix + "-case"
            gate = dict.fromkeys(columns["gates"], "")
            gate.update(gate_id=gid, gate_kind=kind, relevance="required", primary_owner="L01",
                        current_result="unassessed", fixture_state="specified-not-materialized",
                        dispatch_review="pending-L00-L15", applicability_id="shared", gate_dependencies="none",
                        prerequisites_json="[]", fixture_setup='Literal "input"\n第二行',
                        action="Edit one value; preserve the rest.", observable_oracle="Exact output and no unrelated effect.")
            if suffix == "M":
                gate["prerequisites_json"] = json.dumps([
                    {"for_state": "matched", "branch": "always", "gate_id": rid + "-I", "required_state": "matched", "case_ids": [rid + "-I-case"]},
                    {"for_state": "exceeded", "branch": "always", "gate_id": gid, "required_state": "matched", "case_ids": [cid]},
                ])
            tables["gates"].append(gate)
            case = dict.fromkeys(columns["cases"], "")
            case.update(case_id=cid, gate_id=gid, applicability_id="shared", fixture_state="specified-not-materialized", current_result="unassessed")
            if suffix == "M":
                case.update(source_case_id=rid + "-I-case", source_gate_id=rid + "-I")
            tables["cases"].append(case)
            if suffix == "S":
                scope_gates.append(gid)
                scope_cases.append(cid)
        profile = dict.fromkeys(columns["profiles"], "")
        profile.update(applicability_id="shared", product=rid + "-product", entitlement_and_unknowns="synthetic unresolved")
        tables["profiles"].append(profile)
        for source in originals:
            if source.startswith(rid + "-"):
                text = 'Source "quoted"\n第二行'
                edge = dict.fromkeys(columns["sources"], "")
                edge.update(source_id=source, source_kind="immutable-inventory", source_excerpt=text,
                            source_sha256=registry.sha256(text.encode()), covered_clause="第二行",
                            relation="requirement", gate_id=rid + "-I")
                tables["sources"].append(edge)
        total_sources += len(tables["sources"])
        for kind, name in table_paths.items():
            write_csv(root / name, columns[kind], tables[kind])
        (root / directory / "source-lock.json").write_bytes(b'{"synthetic": true}\n')
        (root / directory / "validate.py").write_bytes(b'# synthetic input; never executed\n')
        files = [test_pin(p.relative_to(root).as_posix(), p.read_bytes(), allow_crlf=p.suffix != ".csv")
                 for p in sorted((root / directory).iterdir())]
        rivals["rivals"].append({"rival_id": rid, "directory": directory, "tables": table_paths, "files": files,
                                "accepted_authoring_source_commit": "1" * 40,
                                "review_provenance": {"scope": "authoring-only", "limitations": "Synthetic test reference, not an actual review.",
                                                      "source_path": "ATTACK_PLAN.md", "source_commit": "1" * 40,
                                                      "source_text": "Synthetic", "source_text_sha256": registry.sha256(b"Synthetic")}})
        manifest["expected_membership"][rid] = registry.membership(tables)
    write_json(root / "benchmarks/rivals.json", rivals)
    manifest["rivals_file"] = test_pin("benchmarks/rivals.json", (root / "benchmarks/rivals.json").read_bytes(), allow_crlf=True)
    manifest["source_files"] = [test_pin(name, data, allow_crlf=not name.endswith(".csv")) for name, data in sorted(sources.items())]
    manifest["scope_gate_ids"], manifest["scope_case_ids"] = sorted(scope_gates), sorted(scope_cases)
    manifest["residual_obligations"] = registry.residual_obligations(sources)
    manifest["canonical_plan_text"] = {path: sources[path].decode() for path in ("ATTACK_PLAN.md", "MATCH_PLAN.md")}
    manifest["expected_totals"] = {"gates": 33, "cases": 33, "profiles": 11, "source_edges": total_sources,
                                   "gate_kinds": {"implementation": 11, "scope-resolution": 11, "metric": 11},
                                   "typed_edges": 22, "typed_case_memberships": 22, "original_source_ids": 424, "scope_cases": 11}
    write_json(root / "benchmarks/manifest.json", manifest)


class TemporaryRegistryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.template = tempfile.TemporaryDirectory(prefix="housecat-registry-template-")
        fixture_tree(Path(cls.template.name))

    @classmethod
    def tearDownClass(cls):
        cls.template.cleanup()

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="housecat-registry-test-")
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        shutil.copytree(self.template.name, self.root, dirs_exist_ok=True)
        self.path = self.root / "benchmarks/manifest.json"
        self.programme = registry.load_programme(self.path)

    def assert_invalid(self, programme=None, code=None):
        result = registry.validate_programme(programme or self.programme)
        self.assertFalse(result["valid"], result)
        self.assertFalse(result["summary"]["programme_denominator_complete"])
        self.assertFalse(result["summary"]["dispatch_ready"])
        if code:
            self.assertIn(code, {e["code"] for e in result["errors"]}, result["errors"])

    def rewrite_manifest(self, change):
        m = json.loads(self.path.read_text(encoding="utf-8"))
        change(m)
        write_json(self.path, m)
        return registry.load_programme(self.path)

    def test_valid_small_tree_and_same_named_scoped_profiles(self):
        result = registry.validate_programme(self.programme)
        self.assertTrue(result["valid"], result["errors"])
        indexes = self.programme.indexes()
        self.assertEqual(11, len(indexes["profiles"]))
        self.assertNotEqual(indexes["profiles"][("cafetran", "shared")], indexes["profiles"][("weblate", "shared")])
        self.assertEqual(424, len(indexes["sources"]))
        self.assertEqual('Literal "input"\n第二行', indexes["gates"]["cafetran-I"]["fixture_setup"])

    def test_loading_is_independent_of_process_directory(self):
        previous = Path.cwd()
        try:
            os.chdir(self.root / "docs")
            result = registry.validate_programme(registry.load_programme(self.path))
            self.assertTrue(result["valid"], result["errors"])
        finally:
            os.chdir(previous)

    def test_missing_manifest_returns_structured_errors(self):
        self.assert_invalid(registry.load_programme(self.root / "benchmarks/missing.json"), "manifest")

    def test_omit_cafetran_and_another_rival(self):
        for rid in ("cafetran", "crowdin"):
            with self.subTest(rival=rid):
                p = copy.deepcopy(self.programme)
                del p.protocols[rid]
                self.assert_invalid(p, "rival_membership")

    def test_caller_cannot_reduce_expected_rival_list(self):
        p = self.rewrite_manifest(lambda m: m["expected_rivals"].remove("cafetran"))
        self.assert_invalid(p, "rival_membership")

    def test_omit_expected_member_even_when_other_supplied_lists_shrink(self):
        p = copy.deepcopy(self.programme)
        del p.protocols["cafetran"]["tables"]["gates"][0]
        del p.protocols["cafetran"]["tables"]["cases"][0]
        p.protocols["cafetran"]["tables"]["sources"] = []
        self.assert_invalid(p, "record_membership")

    def test_omitted_gate_case_source_edge_and_profile(self):
        for kind in registry.TABLE_FILES:
            with self.subTest(table=kind):
                p = copy.deepcopy(self.programme)
                p.protocols["cafetran"]["tables"][kind].pop()
                self.assert_invalid(p, "record_membership")

    def test_omitted_input_file(self):
        victim = self.root / "tests/acceptance/competitive/ledger-pilot/source-lock.json"
        victim.unlink()
        self.assert_invalid(registry.load_programme(self.path), "input")

    def test_omitted_file_pin_even_with_updated_rivals_hash(self):
        path = self.root / "benchmarks/rivals.json"
        r = json.loads(path.read_text(encoding="utf-8"))
        r["rivals"][0]["files"] = [pin for pin in r["rivals"][0]["files"] if not pin["path"].endswith("source-lock.json")]
        write_json(path, r)
        p = self.rewrite_manifest(lambda m: m.update(rivals_file=test_pin("benchmarks/rivals.json", path.read_bytes())))
        self.assert_invalid(p, "input_membership")

    def test_omitted_source_file_pin(self):
        p = self.rewrite_manifest(lambda m: m["source_files"].pop())
        self.assert_invalid(p, "source_file_membership")

    def test_changed_input_hash_and_lf_to_crlf_are_rejected(self):
        victim = self.root / "tests/acceptance/competitive/ledger-pilot/cafetran-gates.csv"
        victim.write_bytes(victim.read_bytes().replace(b"\n", b"\r\n"))
        self.assert_invalid(registry.load_programme(self.path), "file_hash")

    def test_exact_registered_crlf_fixture_tree(self):
        # Fixture generation is explicit and happens before loading; validators
        # accept its registered bytes without changing them.
        pins = [self.programme.manifest["rivals_file"]] + self.programme.manifest["source_files"]
        pins += [pin for rival in self.programme.rivals["rivals"] for pin in rival["files"]]
        for pin in pins:
            path = self.root / pin["path"]
            if len(pin["accepted_byte_variants"]) > 1:
                path.write_bytes(path.read_bytes().replace(b"\n", b"\r\n"))
        result = registry.validate_programme(registry.load_programme(self.path))
        self.assertTrue(result["valid"], result["errors"])
        self.assertEqual(33, result["summary"]["cases"])
        self.assertFalse(result["summary"]["programme_denominator_complete"])

    def test_unregistered_mixed_newlines_are_not_normalized(self):
        path = self.root / "MATCH_PLAN.md"
        path.write_bytes(path.read_bytes().replace(b"\n", b"\r\n", 1))
        self.assert_invalid(registry.load_programme(self.path), "file_hash")

    def test_canonical_plan_text_cannot_weaken_threshold(self):
        p = self.rewrite_manifest(lambda m: m["canonical_plan_text"].update({"MATCH_PLAN.md": "weakened source"}))
        self.assert_invalid(p, "plan_sources")

    def test_duplicate_gate_case_profile_and_source_edge(self):
        for kind in registry.TABLE_FILES:
            with self.subTest(table=kind):
                p = copy.deepcopy(self.programme)
                rows = p.protocols["cafetran"]["tables"][kind]
                rows.append(copy.deepcopy(rows[0]))
                self.assert_invalid(p, "record_membership")

    def test_cross_rival_gate_identity_collision(self):
        p = copy.deepcopy(self.programme)
        p.protocols["crowdin"]["tables"]["gates"][0]["gate_id"] = "cafetran-I"
        self.assert_invalid(p, "duplicate_identity")

    def test_profile_misreference_cannot_borrow_another_rival(self):
        p = copy.deepcopy(self.programme)
        p.protocols["crowdin"]["tables"]["profiles"][0]["applicability_id"] = "crowdin-only"
        p.protocols["cafetran"]["tables"]["cases"][0]["applicability_id"] = "crowdin-only"
        self.assert_invalid(p, "profile_reference")

    def test_bad_input_paths(self):
        for path in ("../secret", "/absolute", "C:/absolute", "C:relative", "\\\\host\\share", "a/../../escape", "a\\..\\escape", "a//b"):
            with self.subTest(path=path):
                with self.assertRaises(ValueError):
                    registry.input_path(self.root, path)

    def test_escaping_path_through_loader(self):
        p = self.rewrite_manifest(lambda m: m["rivals_file"].update(path="../outside.json"))
        self.assert_invalid(p, "input")

    def test_missing_scope_and_metric_obligation(self):
        for field in ("scope_gate_ids", "scope_case_ids", "residual_obligations"):
            with self.subTest(field=field):
                p = copy.deepcopy(self.programme)
                p.manifest[field].pop()
                self.assert_invalid(p)
        p = self.rewrite_manifest(lambda m: m.update(residual_obligations=[r for r in m["residual_obligations"] if r["obligation_id"] != "M18"]))
        self.assert_invalid(p, "residual_obligations")

    def test_false_completeness_certification_and_dispatch_claims(self):
        for field in ("programme_denominator_complete", "certification_available", "dispatch_ready"):
            with self.subTest(field=field):
                p = copy.deepcopy(self.programme)
                p.manifest[field] = True
                self.assert_invalid(p)
        p = self.rewrite_manifest(lambda m: m.update(programme_denominator_complete=True))
        self.assert_invalid(p, "false_completeness")

    def test_observation_and_success_claims(self):
        for kind in ("gates", "cases"):
            for changes in ({"current_result": "matched"}, {"fixture_state": "materialized"}, {"artifact": "fake.json"}, {"reviewer": "author"}):
                with self.subTest(kind=kind, changes=changes):
                    p = copy.deepcopy(self.programme)
                    p.protocols["cafetran"]["tables"][kind][0].update(changes)
                    self.assert_invalid(p, "false_claim")
        p = self.rewrite_manifest(lambda m: m.update(observations=[{"pass": True}], successful_observations=1))
        self.assert_invalid(p, "false_claim")

    def test_typed_subset_cannot_borrow_unrelated_case(self):
        p = copy.deepcopy(self.programme)
        gate = p.protocols["cafetran"]["tables"]["gates"][2]
        edges = json.loads(gate["prerequisites_json"])
        edges[0]["case_ids"] = ["cafetran-S-case"]
        gate["prerequisites_json"] = json.dumps(edges)
        self.assert_invalid(p, "typed_subset")

    def test_state_graph_cycle(self):
        p = copy.deepcopy(self.programme)
        gate = p.protocols["cafetran"]["tables"]["gates"][0]
        gate["prerequisites_json"] = json.dumps([{"for_state": "matched", "branch": "always", "gate_id": "cafetran-M", "required_state": "exceeded", "case_ids": ["cafetran-M-case"]}])
        self.assert_invalid(p, "typed_cycle")

    def test_duplicate_json_keys_are_rejected(self):
        self.path.write_bytes(b'{"repository_root":"..","repository_root":"elsewhere"}')
        self.assert_invalid(registry.load_programme(self.path), "manifest")

    def test_no_certification_api(self):
        self.assertFalse(hasattr(registry, "is_certified"))


class IntegratedRegistryTests(unittest.TestCase):
    def test_exact_git_lf_snapshot_in_a_separate_tree(self):
        # This source-provenance check uses Git read-only. Runtime loading does
        # not invoke Git or depend on it being installed on an observer machine.
        m = registry.decode_json((ROOT / "benchmarks/manifest.json").read_bytes())
        r = registry.decode_json((ROOT / "benchmarks/rivals.json").read_bytes())
        pins = [m["rivals_file"]] + m["source_files"] + [pin for rival in r["rivals"] for pin in rival["files"]]
        with tempfile.TemporaryDirectory(prefix="housecat-registry-git-lf-") as tmp:
            root = Path(tmp)
            for pin in pins:
                path = root / pin["path"]
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(subprocess.check_output(["git", "show", ":" + pin["path"]], cwd=ROOT))
            write_json(root / "benchmarks/manifest.json", m)
            result = registry.validate_programme(registry.load_programme(root / "benchmarks/manifest.json"))
            self.assertTrue(result["valid"], result["errors"])
            self.assertEqual(21765, result["summary"]["cases"])
            self.assertFalse(result["summary"]["programme_denominator_complete"])

    def test_exact_integrated_protocol_membership_and_lossless_views(self):
        programme = registry.load_programme(ROOT / "benchmarks/manifest.json")
        result = registry.validate_programme(programme)
        self.assertTrue(result["valid"], result["errors"])
        summary = result["summary"]
        for key, value in {"rivals": 11, "gates": 753, "cases": 21765, "profiles": 212,
                           "source_edges": 2414, "typed_edges": 1561, "typed_case_memberships": 33055,
                           "scope_cases": 60, "residual_obligations": 44}.items():
            self.assertEqual(value, summary[key], key)
        indexes = programme.indexes()
        self.assertEqual(25, sum(row["gate_kind"] == "scope-resolution" for row in indexes["gates"].values()))
        for rid, protocol in programme.protocols.items():
            for kind, rows in protocol["tables"].items():
                self.assertEqual(programme.manifest["columns"][kind], list(rows[0]), (rid, kind))
        self.assertEqual(0, summary["successful_observations"])
        self.assertFalse(summary["programme_denominator_complete"])


if __name__ == "__main__":
    unittest.main()
