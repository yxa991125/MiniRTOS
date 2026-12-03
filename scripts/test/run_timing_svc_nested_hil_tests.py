"""Exercise the unchanged transaction suite with the admitted SVC-nested pair."""
from pathlib import Path
import sys
from unittest.mock import Mock

import run_timing_svc_deferred_hil_tests as suite

ROOT = Path(__file__).resolve().parents[2]
suite.SELECTED = suite.hil.SvcNestedIrqBackend
suite.BUDGET = ROOT/'runs/mpu-svc-nested-hil/20261117-v1/timing-budget.json'


class Tests(suite.Tests):
    def test_previous_pairs_and_current_debug_do_not_replace_this_release(self):
        for kind in (suite.hil.DeferredIrqBackend,suite.hil.FastpathIrqBackend):
            for field,value in (('build_meta',ROOT/kind.meta_path),('restore_meta',ROOT/kind.restore_path)):
                backend = suite.SELECTED(suite.arguments(),suite.retained.OUT)
                setattr(backend.args,field,value)
                backend.invoke = Mock()
                with self.subTest(field=field,value=value),self.assertRaises(ValueError):backend.prepare_plan()
                backend.invoke.assert_not_called()
        backend = suite.SELECTED(suite.arguments(),suite.retained.OUT)
        backend.args.build_meta = ROOT/'runs/build/20261117_173410_4c3ef6_f411-nucleo_debug_protected-reference-timing/build_meta.json'
        backend.invoke = Mock()
        with self.assertRaises(ValueError):backend.prepare_plan()
        backend.invoke.assert_not_called()

    def test_complete_static_budget_matches_the_actual_nested_pair(self):
        budget = suite.json.loads(suite.BUDGET.read_bytes())
        self.assertTrue(budget['full_static_budget_verified'])
        self.assertEqual([(p['profile'],p['lifecycle_msp_bytes']) for p in budget['profiles']],
                         [('debug',7824),('release',4304)])
        self.assertEqual(budget['profiles'][0]['elf_sha256'],
            '2796880D359FBF35601260E33272EBD6C660E73AD471087B695E47A6F65EBC0A')
        self.assertEqual(budget['profiles'][1]['elf_sha256'],suite.SELECTED.image_sha)
        self.assertFalse(budget['runtime_margin_accepted'])


if __name__ == '__main__':
    suite.Tests = Tests
    sys.exit(suite.main())
