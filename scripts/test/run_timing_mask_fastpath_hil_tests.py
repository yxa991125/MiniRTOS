"""Run the existing IRQ/deferred transaction suite with the admitted fastpath pair."""
from pathlib import Path
import sys
from unittest.mock import Mock

import run_timing_svc_deferred_hil_tests as suite

ROOT = Path(__file__).resolve().parents[2]
suite.SELECTED = suite.hil.FastpathIrqBackend
suite.BUDGET = ROOT/'runs/mpu-mask-fastpath-hil/20261117-v1/timing-budget.json'


class Tests(suite.Tests):
    def test_previous_deferred_pair_cannot_replace_fastpath_pair(self):
        for field, value in (('build_meta', ROOT/suite.hil.DeferredIrqBackend.meta_path),
            ('restore_meta', ROOT/suite.hil.DeferredIrqBackend.restore_path),
            ('build_meta', ROOT/'runs/build/20261117_162151_4c68dd_f411-nucleo_debug_protected-reference-timing/build_meta.json')):
            backend = suite.SELECTED(suite.arguments(), suite.retained.OUT)
            setattr(backend.args, field, value)
            backend.invoke = Mock()
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                backend.prepare_plan()
            backend.invoke.assert_not_called()

    def test_full_static_budget_binds_both_exact_fastpath_images(self):
        budget = suite.json.loads(suite.BUDGET.read_bytes())
        self.assertTrue(budget['full_static_budget_verified'])
        self.assertEqual([(r['profile'], r['lifecycle_msp_bytes']) for r in budget['profiles']],
                         [('debug', 7824), ('release', 4304)])
        self.assertEqual(budget['profiles'][1]['elf_sha256'], suite.SELECTED.image_sha)
        self.assertEqual(budget['profiles'][0]['elf_sha256'],
            'AD415AA4B3CF05E751C37AD35B8FD83BE98C918B8810BD9B1DE009E2E4356612')
        self.assertFalse(budget['runtime_margin_accepted'])


if __name__ == '__main__':
    suite.Tests = Tests
    sys.exit(suite.main())
