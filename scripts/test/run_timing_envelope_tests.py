"""Offline arithmetic controls; these are not CPU measurements."""
from fractions import Fraction as F
from pathlib import Path
import sys
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_envelope_budget as b


class Tests(unittest.TestCase):
    def budget(self, cycles, **kwargs):
        args=dict(endpoint_cycles=1,capture_ticks=2668216,periods=1024,
                  capture_error_ticks=2,drift_ppm=0)
        args.update(kwargs)
        return b.maximum_reference_error_ppm(cycles,85_382_912,**args)

    def test_equality_is_the_gate_not_float_rounding(self):
        self.assertEqual(b.upper_us(8538,85_390_000,endpoint_cycles=1),100)
        self.assertGreater(b.upper_us(8538,85_389_999,endpoint_cycles=1),100)

    def test_more_cycles_or_capture_error_reduce_remaining_tolerance(self):
        self.assertGreater(self.budget(8128),self.budget(8300))
        self.assertGreater(self.budget(8300),self.budget(8400))
        self.assertGreater(self.budget(8300),self.budget(8300,capture_error_ticks=10))
        self.assertGreater(self.budget(8300),self.budget(8300,drift_ppm=100))

    def test_excess_cycles_cannot_be_saved_by_precision(self):
        self.assertLess(self.budget(8539),0)

    def test_unknowns_and_floats_do_not_become_zero_error(self):
        for kwargs in (dict(drift_ppm=None),dict(capture_error_ticks=None),dict(endpoint_cycles=None),
                       dict(capture_error_ticks=True),dict(endpoint_cycles=1.0),dict(periods=0)):
            with self.subTest(kwargs=kwargs),self.assertRaises(ValueError):
                self.budget(8300,**kwargs)
        with self.assertRaises(ValueError):
            b.upper_us(8300,85_382_912.0,endpoint_cycles=1)

    def test_raw_reference_ratio_is_bound_to_the_input(self):
        with self.assertRaises(ValueError):
            b.maximum_reference_error_ppm(8300,84_000_000,endpoint_cycles=1,
                capture_ticks=2668216,periods=1024,capture_error_ticks=2,drift_ppm=0)

    def test_mask_envelope_remains_a_separate_metric(self):
        self.assertEqual(b.upper_us(88*84,77_280_000,endpoint_cycles=0),F(2200,23))
        self.assertGreater(b.upper_us(8128,77_280_000,endpoint_cycles=1),100)


if __name__=='__main__': unittest.main()
