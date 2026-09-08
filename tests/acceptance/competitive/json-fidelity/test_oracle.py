"""Adversarial checks of the independent oracle, not product acceptance."""
import tempfile
import unittest
from decimal import Decimal
from pathlib import Path

import validate_json_fidelity as oracle


class JsonOracleTests(unittest.TestCase):
    def test_non_json_constants_are_rejected_at_any_depth(self):
        for token in (b"NaN", b"Infinity", b"-Infinity"):
            with self.subTest(token=token), self.assertRaises(ValueError):
                oracle.parse_json(b'{"nested":[' + token + b"]}")

    def test_fractional_precision_and_large_exponents_are_retained(self):
        left = oracle.parse_json(b'{"n":0.123456789012345678901,"large":1e400}')
        right = oracle.parse_json(b'{"n":0.123456789012345678902,"large":2e400}')
        self.assertEqual(left["large"], Decimal("1e400"))
        self.assertEqual(oracle.diff_pointers(left, right), {"/n", "/large"})

    def test_nested_boolean_number_changes_are_not_equal(self):
        self.assertEqual(oracle.diff_pointers({"a": [True]}, {"a": [1]}), {"/a/0"})

    def test_decoded_duplicate_keys_remain_rejected(self):
        with self.assertRaises(oracle.DuplicateDecodedKey):
            oracle.parse_json(b'{"a":1,"\\u0061":2}')

    def test_real_edit_oracle_rejects_wrong_types_and_extra_changes(self):
        case = oracle.require_case("typed-arrays-opaque")
        raw = oracle.fixture_bytes({**case, "input": case["edit"]["expected"]})
        with tempfile.TemporaryDirectory(prefix="housecat-json-oracle-") as directory:
            path = Path(directory) / "output.json"
            path.write_bytes(raw)
            oracle.compare_json(case["id"], str(path))
            # Preserve the intended title edit while corrupting an opaque value.
            self.assertIn(b"true", raw)
            path.write_bytes(raw.replace(b"true", b"1", 1))
            with self.assertRaises(AssertionError):
                oracle.compare_json(case["id"], str(path))


if __name__ == "__main__":
    unittest.main()
