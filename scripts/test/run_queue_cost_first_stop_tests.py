"""Historical first-stop contract and current-source refusal; no board access."""
from pathlib import Path
import struct
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import queue_cost_clock_fixed_admission as a
import queue_cost_first_stop as d
import queue_cost_hil as h


class Tests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        saved = a.read_json(ROOT/'runs/queue-cost-hil/20261124-151857-a1149d/offline-plan.json')
        cls.resource = saved['resource_admission']
        cls.spec = d.contract(cls.resource)

    def args(self):
        return SimpleNamespace(build_meta=ROOT/'runs/build'/a.CASES['control'][1]/'build_meta.json',
            restore_build_meta=h.RESTORE/'build_meta.json', probe=h.PROBE, port='COM6',
            cases='22', first_stop=True, clock_startup=False, offline_plan=True,
            confirmed_f411=True, motion_disconnected=True)

    def test_native_contract(self):
        self.assertEqual(self.spec['panic'], 0x08018680)
        self.assertEqual(self.spec['waits_bytes'], 252)
        self.assertEqual(self.spec['timeout_seconds'], 5)

    def test_wrong_candidate_refused(self):
        for key, value in [('variant','fine'), ('elf_sha256','0'*64)]:
            resource = dict(self.resource, **{key:value})
            with self.assertRaises(ValueError): d.contract(resource)

    def test_historical_contract_does_not_authorize_current_execution(self):
        with self.assertRaisesRegex(ValueError, 'source changed'):
            h.make_plan(self.args())

    def test_historical_plan_shape_without_device_admission(self):
        # Replay only the planner with an archived resource fixture. The separate
        # stale-source test above exercises the real, rejecting admission gate.
        with patch.object(a, 'preflight', return_value=self.resource), \
             patch('subprocess.Popen', side_effect=AssertionError('no device access')):
            plan = h.make_plan(self.args())
        self.assertTrue(plan['first_stop_diagnostic'])
        self.assertEqual(plan['target_calls'], 0)
        self.assertFalse(plan['performance_acceptance'])

    def test_other_condition_and_combined_mode_refused(self):
        for changes in [dict(cases='0'), dict(cases='22,23'), dict(clock_startup=True)]:
            args = self.args()
            args.__dict__.update(changes)
            with patch.object(a, 'preflight', return_value=self.resource), \
                 patch('subprocess.Popen', side_effect=AssertionError('no device access')):
                with self.assertRaises(ValueError): h.make_plan(args)

    def result(self, pc=None):
        before = dict(pc=self.spec['panic'] if pc is None else pc, xpsr=0x01000000)
        raw = bytearray(1100)
        struct.pack_into('<3I', raw, 0, 22, 1, 0)
        return before, dict(before), raw

    def test_first_panic_and_reset_not_counted_as_calls(self):
        for pc, expected in [(self.spec['panic'],'panic'),(self.spec['reset'],'reset')]:
            result = d.classify(self.spec, *self.result(pc))
            self.assertEqual(result['stop'], expected)
            self.assertEqual(result['calls'], 0)
            self.assertFalse(result['performance_acceptance'])

    def test_cross_epoch_readout_refused(self):
        before, after, raw = self.result()
        after['pc'] = self.spec['reset']
        with self.assertRaises(ValueError): d.classify(self.spec,before,after,raw)
        after = dict(before)
        struct.pack_into('<I', raw, 0, 0xffffffff)
        with self.assertRaises(ValueError): d.classify(self.spec,before,after,raw)

    def test_truncated_and_unselected_stops_refused(self):
        before, after, raw = self.result()
        with self.assertRaises(ValueError): d.classify(self.spec,before,after,raw[:-1])
        before['pc'] += 2
        after['pc'] += 2
        with self.assertRaises(ValueError): d.classify(self.spec,before,after,raw)


if __name__ == '__main__': unittest.main()
