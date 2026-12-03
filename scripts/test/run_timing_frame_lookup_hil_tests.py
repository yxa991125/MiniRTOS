"""Reuse the formal collector transaction tests with the current admitted pair."""
from pathlib import Path
import sys
from unittest.mock import Mock

import run_timing_svc_deferred_hil_tests as suite

ROOT = Path(__file__).resolve().parents[2]
suite.SELECTED = suite.hil.FrameLookupIrqBackend
suite.BUDGET = ROOT / 'runs/mpu-svc-frame-hil/20261117-v1/timing-budget.json'


class Tests(suite.Tests):
    def test_current_budget_matches_both_new_profile_images(self):
        budget = suite.json.loads(suite.BUDGET.read_bytes())
        self.assertTrue(budget['full_static_budget_verified'])
        self.assertEqual([(r['profile'], r['lifecycle_msp_bytes'], r['max_stage_bound_difference_bytes'])
            for r in budget['profiles']], [('debug', 7824, 24), ('release', 4304, 60)])
        self.assertEqual(budget['profiles'][1]['elf_sha256'], suite.SELECTED.image_sha)
        self.assertEqual(budget['profiles'][0]['elf_sha256'],
            '0C9676ED89EA711CAE8AA4E02193A870E055A152D5BD894CEFB4235BAD4ABFCD')
        self.assertFalse(budget['timing_performance_accepted'])

    def test_prior_pair_and_current_debug_do_not_replace_selected_release(self):
        for kind in (suite.hil.DeferredIrqBackend, suite.hil.FastpathIrqBackend, suite.hil.SvcNestedIrqBackend):
            for field, value in (('build_meta', ROOT/kind.meta_path), ('restore_meta', ROOT/kind.restore_path)):
                backend = suite.SELECTED(suite.arguments(), suite.retained.OUT)
                setattr(backend.args, field, value)
                backend.invoke = Mock()
                with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                    backend.prepare_plan()
                backend.invoke.assert_not_called()
        for field, folder in (
            ('build_meta', '20261117_192407_945bef_f411-nucleo_debug_protected-reference-timing'),
            ('restore_meta', '20261117_192413_9d1231_f411-nucleo_debug_protected-reference')):
            backend = suite.SELECTED(suite.arguments(), suite.retained.OUT)
            setattr(backend.args, field, ROOT/'runs/build'/folder/'build_meta.json')
            backend.invoke = Mock()
            with self.assertRaises(ValueError):
                backend.prepare_plan()
            backend.invoke.assert_not_called()


if __name__ == '__main__':
    suite.Tests = Tests
    raise SystemExit(suite.main())
