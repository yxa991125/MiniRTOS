"""Offline modulo-span arithmetic and native epoch checks, without device I/O."""
import argparse
import ast
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import timing_lse_irq as reference
from run_timing_calibration_tests import sample
from run_timing_lse_irq_tests import reference_data


def clock(tick, *, acquired=False):
    words = sample(raw_start=tick & 0xffffffff)['words']
    words['epoch'][1] = tick >> 20
    if acquired:
        words['enable'][0] |= (1 << 28) | 8
    return words


class Tests(unittest.TestCase):
    def bound(self, start=1000, delta=40_000, **changes):
        return reference.captured_span_bound(reference_data(**changes), self.layout,
            clock(start), clock(start + delta, acquired=True))

    def test_ordinary_wrapped_reference_excludes_only_captured_span_aliases(self):
        result = self.bound()
        self.assertTrue(result['counter_alias_excluded'])
        self.assertEqual(result['captured_modulo_cycle_lower'], 2_667_520)
        self.assertEqual(result['enclosing_cycle_upper'], 84 * 40_001)
        self.assertEqual(result['scope'], 'first-through-last-accepted-capture')
        for key in ('endpoint_provenance_verified', 'capture_freshness_verified',
                    'full_metric_window_covered', 'physical_calibration_verified', 'timing_performance_accepted'):
            self.assertIs(result[key], False)
        self.assertIsNone(result['frequency_floor_hz'])

    def test_threshold_rejects_the_first_possible_hidden_full_revolution(self):
        threshold = 2_667_520 + (1 << 32)
        first_rejected_delta = (threshold + 83) // 84 - 1
        self.assertTrue(self.bound(delta=first_rejected_delta - 1)['counter_alias_excluded'])
        for delta in (first_rejected_delta, first_rejected_delta + 1, first_rejected_delta * 2):
            with self.subTest(delta=delta), self.assertRaisesRegex(ValueError, 'hidden TIM5'):
                self.bound(delta=delta)

    def test_capture_lower_bound_cannot_exceed_enclosing_timer_span(self):
        with self.assertRaisesRegex(ValueError, 'exceed enclosing'):
            self.bound(delta=1)

    def test_partial_tail_contributes_cycles_but_not_extra_reference_periods(self):
        base = (0xffffffff - 10_000 + 128 * 20_840) & 0xffffffff
        result = self.bound(captures=130, in_window=2, last=(base + 20_840) & 0xffffffff)
        self.assertEqual(result['captured_modulo_cycle_lower'], 2_667_520 + 20_840)

    def test_native_epoch_projects_through_counter_and_coarse_boundaries(self):
        for start in ((1 << 20) - 1000, (1 << 32) - 1000, (1 << 32) + 1000):
            with self.subTest(start=start):
                result = self.bound(start=start)
                self.assertEqual(result['first_tim2_tick'], start)
                self.assertEqual(result['last_tim2_tick'], start + 40_000)

    def test_epoch_allows_one_forward_coarse_step_not_two_or_exhaustion(self):
        words = clock((3 << 20) + 1000)
        words['epoch'][1] = 2
        self.assertEqual(reference.epoch_tick(words), (3 << 20) + 1000)
        words['epoch'][1] = 1
        with self.assertRaisesRegex(ValueError, 'cannot be projected'):
            reference.epoch_tick(words)
        words = clock(1000)
        words['epoch'][1] = 0xffffffff
        with self.assertRaisesRegex(ValueError, 'cannot be projected'):
            reference.epoch_tick(words)

    def test_failed_stale_or_untyped_epoch_words_are_refused(self):
        for key, value in (('epoch', [2, 0, 0]), ('epoch', [1, 0, True]),
                           ('epoch', [1, 0, 2_000_000]), ('timer', [1000, 82, 0xffffffff])):
            words = clock(1000)
            words[key] = value
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                reference.epoch_tick(words)

    def test_reversed_or_identical_native_ticks_are_refused(self):
        for after in (1000, 999):
            with self.subTest(after=after), self.assertRaisesRegex(ValueError, 'reversed or empty'):
                reference.captured_span_bound(reference_data(), self.layout,
                    clock(1000), clock(after, acquired=True))

    def test_clock_change_cannot_create_a_captured_span_certificate(self):
        before, after = clock(1000), clock(41_000, acquired=True)
        for key, value in (('dwt', [3, 0]), ('reset', [8]), ('sleep_enable', [9]),
                           ('enable', [1]), ('enable', [1 | (1 << 28) | 8 | 32]),
                           ('timer', [41_000, 83, 0xfffffffe])):
            changed = deepcopy(after)
            changed[key] = value
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                reference.captured_span_bound(reference_data(), self.layout, before, changed)
        before['enable'][0] |= 8
        with self.assertRaises(ValueError):
            reference.captured_span_bound(reference_data(), self.layout, before, after)

    def test_alternative_valid_clock_tree_cannot_relabel_the_reference_timer_ratio(self):
        before, after = clock(1000), clock(41_000, acquired=True)
        for words in (before, after):
            words['boot'][2], words['boot'][3], words['boot'][9] = 42_000_000, 0x140a, 41
            words['rcc'][2], words['timer'][1] = 0x140a, 41
            reference.c.validate_words(words)
        with self.assertRaisesRegex(ValueError, 'reference timer ratio'):
            reference.captured_span_bound(reference_data(), self.layout, before, after)

    def test_invalid_or_incomplete_reference_is_not_repaired_by_a_good_bracket(self):
        for change in (dict(publication=1), dict(publication=0x80000002), dict(error=2),
                       dict(windows=0), dict(captures=128), dict(minimum_first=0)):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.bound(**change)

    def test_old_decoder_and_default_readout_code_are_unchanged(self):
        old = ast.parse(self.retained.read_text(encoding='utf-8'))
        new = ast.parse(Path(reference.__file__).read_text(encoding='utf-8'))
        extra = {'epoch_tick', 'captured_span_bound'}
        new.body = [n for n in new.body if not isinstance(n, ast.FunctionDef) or n.name not in extra]
        self.assertEqual(ast.dump(old), ast.dump(new))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--plan', action='append', required=True, type=Path)
    parser.add_argument('--retained-source', required=True, type=Path)
    args = parser.parse_args()
    out = args.output.resolve()
    out.relative_to(ROOT / 'runs')
    out.mkdir(parents=True, exist_ok=False)
    suite = unittest.TestSuite()
    for path in args.plan:
        plan = json.loads(path.read_text(encoding='utf-8-sig'))
        cls = type('Span_' + plan['profile'], (Tests,), dict(layout=plan['lse_irq_reference'],
            retained=args.retained_source))
        suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(cls))
    with (out / 'tests.log').open('x', encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream, verbosity=2).run(suite)
    files = [Path(__file__).resolve(), Path(reference.__file__).resolve(), args.retained_source,
             ROOT / 'scripts/test/run_timing_calibration_tests.py', ROOT / 'scripts/test/run_timing_lse_irq_tests.py',
             ROOT / 'scripts/lib/timing_calibration.py', *args.plan]
    value = dict(passed=result.wasSuccessful(), tests=result.testsRun, failures=len(result.failures),
        errors=len(result.errors), inputs={p.resolve().relative_to(ROOT).as_posix():
            hashlib.sha256(p.read_bytes()).hexdigest().upper() for p in files},
        hardware_access=False, timing_performance_accepted=False)
    with (out / 'result.json').open('x', encoding='utf-8') as stream:
        json.dump(value, stream, indent=2)
    print(json.dumps({k: v for k, v in value.items() if k != 'inputs'}))
    raise SystemExit(0 if result.wasSuccessful() else 1)
