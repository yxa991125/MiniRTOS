"""Offline exact deferred-candidate admission and inherited IRQ transaction tests."""
import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import timing_lse_metrics_hil as hil
import run_timing_lse_irq_hil_tests as retained

BUDGET = ROOT/'runs/mpu-svc-deferred-hil/20261117-v1/timing-budget.json'
SELECTED = hil.DeferredIrqBackend


def arguments():
    return argparse.Namespace(build_meta=ROOT/SELECTED.meta_path,
        restore_meta=ROOT/SELECTED.restore_path, budget_evidence=BUDGET,
        port='COM6', probe='0483:374b:02290191523200213638414B', metrics=True,
        metrics_load='normal', metrics_cts=False, normal_build_meta=None,
        timing_protocol='full-v1', read_latency_diagnostic=False)


class Tests(retained.Tests):
    def test_new_selector_retains_all_prior_exact_bindings(self):
        for kind in (hil.IrqBackend, hil.PublisherIrqBackend, hil.WitnessIrqBackend, hil.DeferredIrqBackend, SELECTED):
            self.assertIs(hil.irq_backend(ROOT/kind.meta_path), kind)
        for name in ('unreviewed', '20261117_142019_ce3a19_f411-nucleo_debug_protected-reference-timing'):
            with self.assertRaises(ValueError):
                hil.irq_backend(ROOT/'runs/build'/name/'build_meta.json')

    def test_new_plan_preserves_existing_records_and_adds_only_deferred_readout(self):
        plan = retained.PLAN
        self.assertEqual(plan['svc_deferred']['bytes'], 36)
        self.assertEqual(plan['svc_deferred']['field_offsets'], {'pending': 0, 'maximum': 32})
        self.assertEqual(plan['svc_envelope_witness']['bytes'], 32)
        self.assertEqual(plan['lse_irq_reference']['bytes'], 60)
        self.assertEqual(plan['sampling']['measurement_bytes'], 3972)
        self.assertEqual(plan['firmware_sha256'], SELECTED.image_sha)
        self.assertIsNone(plan['lse_acquisition']['frequency_floor_hz'])
        self.assertFalse(plan['timing_performance_accepted'])

    def test_missing_or_changed_deferred_descriptor_cannot_be_admitted(self):
        variants = [None, {}, dict(protocol='other', bytes=36),
            {**retained.PLAN['svc_deferred'], 'bytes': 32},
            {**retained.PLAN['svc_deferred'], 'field_offsets': {'pending': 0, 'maximum': 28}}]
        for value in variants:
            plan = deepcopy(retained.PLAN)
            plan['svc_deferred'] = value
            backend = SELECTED(arguments(), retained.OUT)
            backend.invoke = Mock()
            with patch.object(hil.WitnessIrqBackend, 'prepare_plan', return_value=plan), self.assertRaises(ValueError):
                backend.prepare_plan()
            backend.invoke.assert_not_called()

    def test_new_loads_keep_original_wire_contracts_and_stopped_readout(self):
        for mode in ('errors', 'pressure'):
            args = arguments()
            args.metrics_load = mode
            backend = SELECTED(args, retained.OUT)
            plan = backend.prepare_plan()
            self.assertEqual(plan['metrics'], retained.PLAN['metrics'])
            self.assertEqual(plan['svc_deferred'], retained.PLAN['svc_deferred'])
            self.assertEqual(plan['lse_acquisition'], retained.PLAN['lse_acquisition'])
            expected = hil.h.metrics_load.errors.specification(plan['load']['nonce']) if mode == 'errors' \
                else hil.h.metrics_load.pressure.specification()
            self.assertEqual(plan['load'], expected)
            kind = hil.h.metrics_load.ErrorLoad if mode == 'errors' else hil.h.metrics_load.PressureLoad
            self.assertIsInstance(backend.irq_load(), kind)
            self.frozen('deferred-'+mode, mode=mode)

    def test_running_cts_uses_same_hold_gate_and_exact_restore(self):
        args = arguments()
        args.metrics_load, args.metrics_cts = 'pressure', True
        args.normal_build_meta = args.restore_meta
        backend = SELECTED(args, retained.OUT)
        plan = backend.prepare_plan()
        self.assertEqual(plan['cts_load'], hil.h.metrics_cts.specification(SELECTED.image_sha))
        self.assertEqual(plan['cts_load']['hold_seconds'], 50)
        self.assertEqual(plan['normal_restore']['firmware_sha256'], SELECTED.normal_sha)
        self.assertNotIn(SELECTED.image_sha, hil.h.metrics_cts.transaction.IMAGES)
        self.assertIn(SELECTED.image_sha, hil.h.metrics_cts.transaction.IRQ_IMAGES)

    def test_old_or_debug_receipts_cannot_replace_new_candidates(self):
        for field, value in [('build_meta', ROOT/hil.WitnessIrqBackend.meta_path),
            ('build_meta', ROOT/'runs/build/20261117_142019_ce3a19_f411-nucleo_debug_protected-reference-timing/build_meta.json'),
            ('restore_meta', ROOT/hil.WitnessIrqBackend.restore_path)]:
            backend = SELECTED(arguments(), retained.OUT)
            setattr(backend.args, field, value)
            backend.invoke = Mock()
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                backend.prepare_plan()
            backend.invoke.assert_not_called()

    def test_live_and_archival_inputs_are_both_required(self):
        backend = SELECTED(arguments(), retained.OUT)
        backend.verify_archives()
        bad = retained.OUT/'bad-budget.json'
        data = json.loads(BUDGET.read_bytes())
        key = next(iter(data['archival_inputs']))
        data['archival_inputs'][key] = '0'*64
        with bad.open('x', encoding='utf-8') as out:
            json.dump(data, out)
        backend.args.budget_evidence = bad
        backend.invoke = Mock()
        with self.assertRaises(ValueError):
            backend.verify_archives()
        backend.invoke.assert_not_called()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    retained.OUT = args.output.resolve()
    retained.OUT.relative_to(ROOT/'runs')
    retained.OUT.mkdir(parents=True, exist_ok=False)
    retained.SELECTED, retained.arguments = SELECTED, arguments
    retained.POWERSHELL = 'C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'
    retained.PLAN = SELECTED(arguments(), retained.OUT).prepare_plan()
    hil.h.write_json(retained.OUT/'plan.json', retained.PLAN)
    with (retained.OUT/'tests.log').open('x', encoding='utf-8') as out:
        result = unittest.TextTestRunner(stream=out, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    inputs = {p.relative_to(ROOT).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest().upper() for p in
        (Path(__file__), Path(retained.__file__), ROOT/'scripts/lib/timing_lse_metrics_hil.py',
         ROOT/'scripts/lib/timing_metrics_cts.py', ROOT/'scripts/test/run_mpu_hil.ps1', BUDGET)}
    value = dict(passed=result.wasSuccessful(), tests=result.testsRun, failures=len(result.failures),
        errors=len(result.errors), skipped=len(result.skipped), inputs=inputs,
        hardware_access=False, timing_performance_accepted=False)
    hil.h.write_json(retained.OUT/'result.json', value)
    print(json.dumps(value))
    return int(not result.wasSuccessful())


if __name__ == '__main__':
    raise SystemExit(main())
