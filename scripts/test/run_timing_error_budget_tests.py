"""Conditional timing arithmetic; no clock, board or calibration-reference access."""
from datetime import datetime, timezone
from fractions import Fraction as F
import hashlib
import io
import json
from pathlib import Path
import sys
import unittest
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import timing_error_budget as b


class Tests(unittest.TestCase):
    def test_pc_scale_direction_and_independent_drift_multiply_not_cancel(self):
        low, high = b.si_band(1_000_000, 1_000_000, pc_error_ppm=1000, drift_ppm=1000)
        self.assertEqual((low, high), (998001, 1002001))

    def test_unknown_pc_or_drift_never_defaults_to_zero(self):
        for kwargs in ({}, {"pc_error_ppm": 0}, {"drift_ppm": 0}):
            with self.assertRaises(b.Unbounded):
                b.si_band(1_000_000, 1_000_000, **kwargs)

    def test_explicit_zero_is_only_a_condition_not_a_verified_calibration(self):
        frequency = b.si_band(1_000_000, 1_000_000, pc_error_ppm=0, drift_ppm=0)
        lower, upper = b.count_interval_us(99, frequency, unwrapped_cost_us=0)
        self.assertEqual((lower, upper), (98, 100))
        result = b.compare_upper(upper, 100)
        self.assertTrue(result["conditional_upper_within_limit"])
        self.assertFalse(result["physical_calibration_verified"])
        self.assertFalse(result["timing_performance_accepted"])

    def test_single_tick_encloses_both_floor_endpoint_errors(self):
        self.assertEqual(b.count_interval_us(100, (1_000_000, 1_000_000), unwrapped_cost_us=0), (99, 101))
        self.assertEqual(b.count_interval_us(0, (1_000_000, 1_000_000), unwrapped_cost_us=0), (0, 1))

    def test_slowest_frequency_controls_upper_and_fastest_controls_lower(self):
        self.assertEqual(b.count_interval_us(100, (990_000, 1_010_000), unwrapped_cost_us=F(1, 10)),
                         (F(9900, 101), F(10100, 99) + F(1, 10)))

    def test_unwrapped_cost_unknown_or_negative_is_not_ignored(self):
        for extra in (None, -1):
            with self.assertRaises(b.Unbounded):
                b.count_interval_us(10, (1_000_000, 1_000_000), unwrapped_cost_us=extra)
            with self.assertRaises(b.Unbounded):
                b.nominal_upper_us(10, (1_000_000, 1_000_000), unwrapped_cost_us=extra)

    def test_fractional_over_limit_never_truncates_to_pass(self):
        value = F(100001, 1000)
        self.assertFalse(b.compare_upper(value, 100)["conditional_upper_within_limit"])
        self.assertEqual(b.ceil_us(value), 101)

    def test_histogram_nominal_upper_and_extra_cost_convert_conservatively(self):
        self.assertEqual(b.nominal_upper_us(100, (990_000, 1_010_000), unwrapped_cost_us=2), F(10000, 99) + 2)

    def test_float_bool_reversed_zero_negative_and_unbounded_inputs_rejected(self):
        for value in (True, 0.0, "100", None):
            with self.assertRaises(b.Unbounded):
                b.exact(value)
        for ppm in (-1, 1_000_000, 1_000_001):
            with self.assertRaises(b.Unbounded):
                b.si_band(1, 2, pc_error_ppm=ppm, drift_ppm=0)
        for frequency in ((0, 1), (2, 1), (-1, 1), (1,), None):
            with self.assertRaises(b.Unbounded):
                b.count_interval_us(1, frequency, unwrapped_cost_us=0)
        for count in (-1, True, F(1, 2)):
            with self.assertRaises(b.Unbounded):
                b.count_interval_us(count, (1, 2), unwrapped_cost_us=0)

    def test_reference_uncertainty_only_widens_time_enclosure(self):
        previous = None
        for ppm in (0, 1, 100, 1000, 10000):
            bounds = b.si_band(F(1_014_000), F(1_016_000), pc_error_ppm=ppm, drift_ppm=ppm)
            lower, upper = b.count_interval_us(99, bounds, unwrapped_cost_us=F(1, 3))
            if previous:
                self.assertLessEqual(lower, previous[0])
                self.assertGreaterEqual(upper, previous[1])
            previous = lower, upper


def main():
    run = ROOT / "runs/timing-error-budget-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    sources = {}
    for path in (Path(__file__), Path(b.__file__)):
        name = path.resolve().relative_to(ROOT).as_posix()
        data = path.read_bytes()
        target = run / "inputs" / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        sources[name] = hashlib.sha256(data).hexdigest().upper()
    output = io.StringIO()
    tests = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    (run / "tests.log").write_text(output.getvalue(), encoding="utf-8")
    print(output.getvalue(), end="")
    result = {"status": "passed" if tests.wasSuccessful() else "failed", "tests": tests.testsRun,
              "errors": len(tests.errors), "failures": len(tests.failures), "sources": sources,
              "hardware_access": False, "reference_assumptions_verified": False,
              "physical_calibration_verified": False, "timing_performance_accepted": False, "complete_goal": False}
    with (run / "result.json").open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2)
    print(f"Artifacts: {run}")
    return 0 if tests.wasSuccessful() else 1


if __name__ == "__main__":
    raise SystemExit(main())
