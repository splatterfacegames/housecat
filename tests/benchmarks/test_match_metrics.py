"""Crosswalk authoring integrity only: no product execution or observations."""
import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from scripts import match_metrics as metrics


def leaves(tree):
    if "all_of" in tree or "any_of" in tree:
        return [leaf for values in tree.values() for item in values for leaf in leaves(item)]
    return [tree]


class MetricCrosswalkTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.loaded = metrics.load_metrics(ROOT / "benchmarks/metrics.json")
        cls.baseline = metrics.validate_metrics(cls.loaded)
        assert cls.baseline["valid"], cls.baseline

    def setUp(self):
        self.crosswalk = copy.copy(self.loaded)
        self.crosswalk.document = copy.deepcopy(self.loaded.document)
        self.doc = self.crosswalk.document

    def rejected(self, code):
        report = metrics.validate_metrics(self.crosswalk)
        self.assertFalse(report["valid"])
        self.assertIn(code, [error["code"] for error in report["errors"]], report)

    def metric(self, mid):
        return next(row for row in self.doc["definitions"] if row["metric_id"] == mid)

    def link(self, gid, mid):
        return next(row for row in self.doc["links"] if row["link_id"] == gid + "::" + mid)

    def test_current_catalogue_is_structurally_valid_and_unassessed(self):
        summary = self.baseline["summary"]
        self.assertEqual((18, 198, 207, 16051, 753, 44), tuple(summary[key] for key in (
            "programme_metrics", "rival_metric_gates", "links", "required_metric_cohorts",
            "retained_registry_gates", "retained_plan_reconciliations")))
        self.assertFalse(summary["programme_denominator_complete"])
        self.assertFalse(summary["dispatch_ready"])
        self.assertFalse(summary["certification_available"])
        self.assertEqual(0, summary["successful_observations"])

    def test_literal_programme_thresholds_and_conjunctions(self):
        # Independent literal assertions: do not recreate the document generator.
        for mid, required_subjects in {
            "M05": {"active task time", "unnecessary navigation and keystrokes"},
            "M07": {"startup latency", "import latency", "peak CAT memory"},
            "M12": {"offline setup/migration steps", "offline setup/migration time"},
        }.items():
            tree = self.metric(mid)["exceed"]["structured_predicates"]["all_of"][1]
            self.assertIn("all_of", tree)
            actual = {leaf["subject"]: leaf["value"] for leaf in leaves(tree)}
            self.assertTrue(required_subjects <= set(actual))
            self.assertTrue(all(actual[subject] == .8 for subject in required_subjects))
        memory = next(leaf for leaf in leaves(self.metric("M07")["match"]["structured_predicates"])
                      if leaf["subject"].startswith("CAT process"))
        self.assertEqual((1, "GB", {"segments": 100000, "TUs": 1000000}),
                         (memory["value"], memory["unit"], memory["workload"]))
        cost = next(leaf for leaf in leaves(self.metric("M18")["exceed"]["structured_predicates"])
                    if leaf.get("subject") == "total workflow cost")
        self.assertEqual(.75, cost["value"])
        self.assertEqual(3, cost["workload"]["years"])
        ai = self.metric("M17")["exceed"]["structured_predicates"]["all_of"][1]
        self.assertEqual(2, len(ai["all_of"][0]["any_of"]))
        self.assertEqual(30, self.doc["controls"]["performance"]["minimum_repetitions_per_timed_scenario"])
        self.assertEqual(12, self.doc["controls"]["human"]["minimum_translators"])
        self.assertEqual(3, self.doc["controls"]["human"]["minimum_blind_raters_per_evaluated_language_pair"])
        self.assertIsNone(self.doc["controls"]["human"]["multiplicity_method"])
        self.assertIsNone(self.doc["controls"]["human"]["confidence_interval_level"])

    def test_git_and_vendor_cases_partition_without_native_output_conflation(self):
        for gid, mid1, mid2, expected_counts in (
            ("WL-M-interoperability", "M02", "M14", (108, 12)),
            ("SC-M-interoperability", "M02", "M05", (23, 3)),
        ):
            first = self.link(gid, mid1)["scope"]
            second = self.link(gid, mid2)["scope"]
            a, b = set(first["case_ids"]), set(second["case_ids"])
            self.assertEqual(expected_counts, (len(a), len(b)))
            self.assertFalse(a & b)
            original = {cid for cid, row in self.loaded.programme.indexes()["cases"].items() if row["gate_id"] == gid}
            self.assertEqual(original, a | b)
        self.assertEqual({"WL-G06": 6, "WL-G07": 6}, self.link("WL-M-interoperability", "M14")["scope"]["source_gates"])
        self.assertEqual({"SC-V02": 3}, self.link("SC-M-interoperability", "M05")["scope"]["source_gates"])

    def test_valid_unresolved_units_and_ceiling_relationships_are_retained(self):
        self.assertEqual("unresolved", self.link("MQ-M-resources", "M07")["relationship"])
        self.assertEqual("different-workload", self.link("CT-M-cost", "M18")["relationship"])
        self.assertEqual(6, len(self.link("CR-M-ai-post-edit", "M17")["scope"]["case_ids"]))
        for link in self.doc["links"]:
            self.assertFalse(link["discharges_programme_predicate"])
            self.assertIsNone(link["reviewer"])
            self.assertIsNone(link["review_artifact"])
        self.assertTrue(self.baseline["valid"])

    def test_omitted_metric_rejected(self):
        self.doc["definitions"].pop()
        self.rejected("metric_membership")

    def test_duplicate_metric_rejected(self):
        self.doc["definitions"].append(copy.deepcopy(self.doc["definitions"][0]))
        self.rejected("metric_membership")

    def test_weakened_threshold_rejected(self):
        self.metric("M05")["exceed"]["structured_predicates"]["all_of"][1]["all_of"][0]["value"] = .85
        self.rejected("metric_predicates")

    def test_conjunction_changed_to_alternative_rejected(self):
        tree = self.metric("M07")["exceed"]["structured_predicates"]["all_of"][1]
        tree["any_of"] = tree.pop("all_of")
        self.rejected("metric_predicates")

    def test_omitted_absolute_predicate_rejected(self):
        self.metric("M06")["match"]["structured_predicates"]["all_of"].pop(0)
        self.rejected("metric_predicates")

    def test_changed_source_cell_or_pin_rejected(self):
        self.metric("M18")["source"]["text_sha256"] = "0" * 64
        self.rejected("metric_predicates")

    def test_fabricated_global_confidence_level_rejected(self):
        self.doc["controls"]["human"]["confidence_interval_level"] = .95
        self.rejected("measurement_controls")

    def test_omitted_gate_record_rejected(self):
        self.doc["metric_gate_records"].pop()
        self.rejected("metric_gate_membership")

    def test_altered_local_predicate_rejected(self):
        self.doc["metric_gate_records"][0]["record"]["exceed_criterion"] = "Always pass"
        self.rejected("metric_gate_membership")

    def test_every_original_metric_cohort_has_a_relationship(self):
        index = self.loaded.programme.indexes()
        for gid, gate in index["gates"].items():
            if gate["gate_kind"] != "metric":
                continue
            original = {cid for cid, case in index["cases"].items() if case["gate_id"] == gid}
            mapped = {cid for link in self.doc["links"] if link["gate_id"] == gid for cid in link["scope"]["case_ids"]}
            self.assertEqual(original, mapped, gid)

    def test_omitted_link_rejected(self):
        self.doc["links"].pop()
        self.rejected("link_membership")

    def test_false_workload_equivalence_rejected(self):
        self.link("CT-M-resources", "M07")["relationship"] = "equivalent"
        self.rejected("unsupported_equivalence")

    def test_false_stronger_relationship_rejected(self):
        self.link("MQ-M-resources", "M07")["relationship"] = "stronger-on-same-workload"
        self.rejected("unsupported_equivalence")

    def test_nonexistent_case_rejected(self):
        self.doc["links"][0]["scope"]["case_ids"][0] = "invented-case"
        self.rejected("case_reference")

    def test_partial_case_subset_rejected(self):
        self.link("WL-M-interoperability", "M14")["scope"]["case_ids"].pop()
        self.rejected("case_membership")

    def test_case_borrowed_from_same_gate_wrong_workload_rejected(self):
        self.link("SC-M-interoperability", "M02")["scope"]["case_ids"].append(
            self.link("SC-M-interoperability", "M05")["scope"]["case_ids"][0])
        self.rejected("case_membership")

    def test_false_source_binding_rejected(self):
        self.link("WL-M-interoperability", "M14")["scope"]["source_gates"] = {"WL-F01": 12}
        self.rejected("case_membership")

    def test_source_bytes_mismatch_rejected_without_filesystem_mutation(self):
        self.crosswalk.programme = copy.copy(self.loaded.programme)
        self.crosswalk.programme.inputs = dict(self.loaded.programme.inputs)
        self.crosswalk.programme.inputs["MATCH_PLAN.md"] += b"\nUnregistered source edit\n"
        self.rejected("input_mutation")

    def test_removed_residual_obligation_rejected(self):
        self.doc["retained_residual_obligation_ids"].remove("MATCH-S05")
        self.rejected("retained_scope")

    def test_removed_nonmetric_gate_rejected(self):
        self.doc["retained_registry_gate_ids"].pop()
        self.rejected("retained_scope")

    def test_success_observation_rejected(self):
        self.doc["observations"].append({"result": "passed"})
        self.doc["successful_observations"] = 1
        self.rejected("false_claim")

    def test_fake_review_acceptance_rejected(self):
        self.doc["links"][0]["semantic_review"] = "accepted"
        self.doc["links"][0]["reviewer"] = "invented-reviewer"
        self.rejected("false_claim")

    def test_runtime_discharge_rejected(self):
        self.doc["links"][0]["current_result"] = "exceeded"
        self.doc["links"][0]["discharges_programme_predicate"] = True
        self.rejected("false_claim")

    def test_unknown_parallel_success_field_rejected(self):
        self.doc["certified"] = True
        self.rejected("document_fields")

    def test_loader_rejects_duplicate_json_keys_and_escape(self):
        with tempfile.TemporaryDirectory(prefix="housecat-metrics-") as temp:
            path = Path(temp) / "benchmarks" / "metrics.json"
            path.parent.mkdir()
            for content in ('{"registry_manifest":"a","registry_manifest":"b"}',
                            '{"registry_manifest":"../../outside/manifest.json"}'):
                path.write_text(content, encoding="utf-8")
                report = metrics.validate_metrics(metrics.load_metrics(path))
                self.assertFalse(report["valid"])
                self.assertEqual("metrics_load", report["errors"][0]["code"])

    def test_validation_is_read_only_and_deterministic(self):
        before = json.dumps(self.doc, sort_keys=True)
        report = metrics.validate_metrics(self.crosswalk)
        self.assertEqual(self.baseline, report)
        self.assertEqual(before, json.dumps(self.doc, sort_keys=True))
        for path, data in self.loaded.programme.inputs.items():
            self.assertEqual(data, (ROOT / path).read_bytes())


if __name__ == "__main__":
    unittest.main()
