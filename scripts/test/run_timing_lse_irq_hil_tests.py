"""Offline formal IRQ collector, owned cleanup and exact-image checks."""
import argparse
from copy import deepcopy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import struct
import sys
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import timing_lse_metrics_hil as hil
import timing_lse_transaction as tx
import run_timing_lse_transaction_irq_tests as transaction


def arguments():
    return argparse.Namespace(build_meta=ROOT / SELECTED.meta_path,
        restore_meta=ROOT / SELECTED.restore_path,
        budget_evidence=ROOT / ('runs/mpu-svc-publisher-resource/20261117-v1/timing-budget.json'
            if SELECTED is hil.PublisherIrqBackend else 'runs/mpu-lse-psp/20261117-v1/timing-budget.json'),
        port='COM6', probe='0483:374b:02290191523200213638414B', metrics=True,
        metrics_load='normal', timing_protocol='full-v1', read_latency_diagnostic=False)


def query(*, timer=False, armed=False, pending=False):
    q = transaction.before()
    q.update(enable=q['enable'] | tx.PWR | (tx.TIMER if timer else 0), pwr=0x8100, bdcr=3)
    if timer:
        q.update({'t_' + name: value for name, value in tx.IRQ_CONFIG.items()})
        if armed:
            q.update(t_dier=16, t_ccer=4096)
    if pending:
        q['irq_pending1'] |= tx.IRQ_BIT
    return q


def encoded(q):
    return ' '.join(hex(q[name]) for name in tx.query_keys(True)).encode('ascii')


class Tests(unittest.TestCase):
    def backend(self, name):
        directory = OUT / name
        directory.mkdir()
        backend = SELECTED(arguments(), directory)
        backend.plan = deepcopy(PLAN)
        return backend

    def test_exact_current_candidate_and_four_slot_resource_plan(self):
        self.assertEqual(PLAN['firmware_sha256'], SELECTED.image_sha)
        self.assertEqual(PLAN['metric_abi'], hil.h.metrics_image.LSE_ABI)
        self.assertEqual(PLAN['metrics']['ready']['bytes'], 712)
        self.assertEqual(PLAN['lse_irq_reference']['bytes'], 60)
        self.assertEqual(PLAN['load'], hil.h.metrics_load.specification())
        self.assertNotIn('lse_reference', PLAN)
        for name in ('scripts/lib/timing_lse_irq.py', 'scripts/lib/timing_lse_metrics_hil.py',
                     'scripts/lib/timing_lse_transaction.py'):
            self.assertEqual(PLAN['inputs'][name], hil.h.image.sha((ROOT / name).read_bytes()))

    def test_plan_does_not_sign_uncovered_cold_counts_or_frequency(self):
        acquisition = PLAN['lse_acquisition']
        for key in ('counter_alias_excluded', 'capture_freshness_verified', 'cold_prefix_covered',
                    'full_metric_window_covered', 'timing_performance_accepted'):
            self.assertIs(acquisition[key], False)
        self.assertIsNone(acquisition['frequency_floor_hz'])
        self.assertIsNone(acquisition['reference_error_ppm'])
        self.assertEqual(acquisition['automatic_retries'], 0)

    def test_mixed_receipts_or_endpoint_are_refused_before_any_device_call(self):
        for field, value in (('build_meta', ROOT / hil.META), ('restore_meta', ROOT / hil.RESTORE),
                             ('port', 'COM7'), ('probe', '0483:374b:' + '0' * 24)):
            backend = SELECTED(arguments(), OUT)
            setattr(backend.args, field, value)
            backend.invoke = Mock()
            with self.subTest(field=field), self.assertRaises(ValueError):
                backend.prepare_plan()
            backend.invoke.assert_not_called()

    def test_exact_selector_retains_old_and_new_bindings(self):
        for kind in (hil.IrqBackend, hil.PublisherIrqBackend):
            self.assertIs(hil.irq_backend(ROOT/kind.meta_path), kind)
        with self.assertRaises(ValueError):
            hil.irq_backend(ROOT/'runs/build/unreviewed/build_meta.json')
        other = hil.IrqBackend if SELECTED is hil.PublisherIrqBackend else hil.PublisherIrqBackend
        args = arguments()
        args.restore_meta = ROOT/other.restore_path
        backend = SELECTED(args, OUT)
        backend.invoke = Mock()
        with self.assertRaises(ValueError):
            backend.prepare_plan()
        backend.invoke.assert_not_called()

    def test_publisher_plans_reuse_existing_error_and_pressure_contracts(self):
        if SELECTED is not hil.PublisherIrqBackend:
            self.skipTest('publisher-only load extension')
        for mode in ('errors', 'pressure'):
            args = arguments(); args.metrics_load = mode
            backend = SELECTED(args, OUT)
            plan = backend.prepare_plan()
            self.assertEqual(plan['firmware_sha256'], PLAN['firmware_sha256'])
            self.assertEqual(plan['metrics'], PLAN['metrics'])
            self.assertEqual(plan['lse_irq_reference'], PLAN['lse_irq_reference'])
            self.assertEqual(plan['lse_acquisition'], PLAN['lse_acquisition'])
            expected = (hil.h.metrics_load.errors.specification(plan['load']['nonce']) if mode=='errors'
                else hil.h.metrics_load.pressure.specification())
            self.assertEqual(plan['load'], expected)
            backend.plan = plan
            load = backend.irq_load()
            kind = hil.h.metrics_load.ErrorLoad if mode=='errors' else hil.h.metrics_load.PressureLoad
            self.assertIsInstance(load, kind)
            self.assertIsNone(load.process)
            for old in (hil.IrqBackend, hil.Backend):
                old_args = arguments()
                old_args.build_meta, old_args.restore_meta = ROOT/old.meta_path, ROOT/old.restore_path
                old_args.metrics_load = mode
                with self.assertRaises(ValueError):
                    old(old_args, OUT).prepare_plan()
            hil.h.write_json(OUT/(mode+'-plan.json'), plan)

    def acquire(self, name, *, arm_error=False, publication=False):
        backend = self.backend(name)
        initial = transaction.before()
        power = dict(initial, enable=initial['enable'] | tx.PWR, pwr=0x8000)
        lse = query()
        configured, armed = query(timer=True), query(timer=True, armed=True)
        backend.control = None
        control = Mock()
        replies = iter([encoded(initial), encoded(power), encoded(lse), encoded(configured), encoded(armed)])
        calls = []
        def command(label, script):
            calls.append((label, script))
            for path in ('lse-power-intent.json',) if label == 'acquire-power' else ():
                self.assertTrue((backend.run / path).is_file())
            if label == 'enable-lse':
                self.assertTrue((backend.run / 'lse-start-intent.json').is_file())
            if label == 'configure-timer':
                self.assertTrue((backend.run / 'lse-timer-intent.json').is_file())
            if label == 'arm-native-irq':
                self.assertTrue((backend.run / 'lse-arm-intent.json').is_file())
                self.assertLess(script.index('mww 0x40000c0c 16'), script.index('mww 0x40000c20 4096'))
                if arm_error:
                    raise hil.h.clock.Refusal('model arm stopped after DIER')
            return next(replies)
        control.call.side_effect = command
        reader = Mock()
        words = dict(boot=[2, 84_000_000, 84_000_000, initial['cfgr'], initial['dck'], initial['pll'], initial['cr']])
        reader.read.return_value = words
        with patch.object(hil, 'Control', return_value=control), patch.object(hil.h.clock, 'validate_words'), \
             patch.object(hil.h.metrics, 'window', return_value=dict(phase=2)):
            if arm_error:
                with self.assertRaisesRegex(ValueError, 'model arm'):
                    backend.acquire(reader, Mock())
            else:
                backend.acquire(reader, Mock())
        self.assertEqual([row[0] for row in calls],
            ['before', 'acquire-power', 'enable-lse', 'configure-timer', 'arm-native-irq'])
        self.assertTrue(backend.power_attempted and backend.lse_attempted and backend.timer_attempted)
        self.assertEqual((backend.run / 'lse-armed.json').exists(), not arm_error)
        self.assertTrue(all('read_memory 0x40000c40' not in script for _, script in calls))
        return backend

    def test_acquisition_journals_each_write_and_arms_irq_before_capture(self):
        backend = self.acquire('acquired')
        self.assertFalse(json.loads((backend.run / 'lse-armed.json').read_text())['full_metric_window_covered'])

    def test_partial_arm_stops_without_reacquisition_and_keeps_cleanup_ownership(self):
        self.acquire('partial-arm', arm_error=True)

    def frozen(self, name, *, pending=False, failed=False, invalid=False, mode='normal'):
        backend = self.backend(name)
        backend.args.metrics_load = mode
        backend.before, backend.pwr_before = transaction.before(), 0x8000
        backend.snapshot = Mock(return_value=query(timer=True, pending=pending))
        backend.verify_archives = Mock()
        backend.sample_reference = Mock(side_effect=AssertionError('host CCR polling forbidden'))
        value = dict(metrics_readout_verified=True, timing_performance_accepted=False,
            lse_irq_reference=dict(record_integrity_verified=True, raw=dict(windows=2000, captures=256001),
                                   physical_calibration_verified=False))
        load = Mock(failure=None)
        load.finish.return_value = dict(observed=True)
        failure = hil.h.clock.Refusal('frozen invalid window' if invalid else 'collector stopped')
        if invalid:
            failure.invalid_window_payload = b'header'
            backend.save_invalid_window = Mock()
        with patch.object(hil.h.metrics_load, 'NormalLoad', return_value=load), \
             patch.object(hil.h.metrics_load, 'ErrorLoad', return_value=load), \
             patch.object(hil.h.metrics_load, 'PressureLoad', return_value=load), \
             patch.object(hil.h.metrics_load.pressure, 'assess_capture', return_value={'assessed':True}) as assess, \
             patch.object(hil.h.metrics, 'collect', side_effect=failure if failed else None,
                          return_value=value) as collect:
            if failed or pending:
                with self.assertRaises(ValueError):
                    backend.capture_irq(Mock(), Mock())
            else:
                path, result = backend.capture_irq(Mock(), Mock())
                self.assertEqual(path, 'frozen-metrics.json')
                self.assertTrue(result[mode+'_load']['observed'])
                if mode=='pressure':
                    self.assertEqual(result['pressure_assessment'], {'assessed':True})
                    assess.assert_called_once_with(result)
                else:
                    assess.assert_not_called()
                self.assertEqual(result['lse_acquisition']['capture_count'], 256001)
                self.assertTrue(result['lse_acquisition']['native_stop_verified'])
                self.assertFalse(result['lse_acquisition']['full_metric_window_covered'])
                self.assertIsNone(result['lse_acquisition']['frequency_floor_hz'])
                self.assertFalse(result['timing_performance_accepted'])
            self.assertEqual(collect.call_count, 1)
        self.assertTrue(load.close.called)
        backend.sample_reference.assert_not_called()
        if failed:
            backend.snapshot.assert_not_called()
        if invalid:
            backend.save_invalid_window.assert_called_once()
        return backend

    def test_native_frozen_readout_uses_original_normal_load_and_requires_stop(self):
        self.frozen('frozen')

    def test_publisher_additional_loads_keep_stop_failure_and_cleanup_rules(self):
        if SELECTED is not hil.PublisherIrqBackend:
            self.skipTest('publisher-only load extension')
        for mode in ('errors', 'pressure'):
            self.frozen(mode+'-frozen', mode=mode)
            self.frozen(mode+'-pending', mode=mode, pending=True)
            self.frozen(mode+'-failed', mode=mode, failed=True)
            self.frozen(mode+'-invalid', mode=mode, failed=True, invalid=True)

    def test_pending_tim5_at_native_stop_refuses_result(self):
        self.frozen('pending', pending=True)

    def test_collect_failure_stops_load_and_does_not_retry_or_sample_again(self):
        self.frozen('collect-failed', failed=True)
        self.frozen('invalid-frozen', failed=True, invalid=True)

    def test_irq_cleanup_uses_terminated_observer_and_irq_protocol(self):
        backend = self.backend('cleanup')
        backend.power_attempted = backend.lse_attempted = backend.timer_attempted = True
        backend.before, backend.pwr_before, backend.last_tick = transaction.before(), 0x8000, 123456
        backend.args.openocd, backend.args.openocd_scripts = Path('model-openocd'), Path('model-scripts')
        backend.verify_pins = Mock()
        backend.invoke = Mock(return_value=('LSE_FIELDS_RESTORED', ''))
        backend.load = Mock(closed=True)
        hil.h.write_json(backend.run / 'observer.result.json', dict(owned_process_stopped=False))
        with self.assertRaises(ValueError):
            backend.restore_fields()
        backend.invoke.assert_not_called()
        # Preserve both terminal-state model inputs rather than overwrite.
        terminal = backend.run / 'terminal'
        terminal.mkdir()
        backend.run = terminal
        hil.h.write_json(terminal / 'observer.result.json', dict(owned_process_stopped=True))
        self.assertTrue(backend.restore_fields()['restored'])
        script = (terminal / 'lse-cleanup.tcl').read_text()
        self.assertIn('LSE_IRQ_NOT_QUIET', script)
        self.assertIn('LSE_IRQ_STOP_FAILED', script)
        self.assertNotIn('read_memory 0x40000c40', script)
        backend.invoke.assert_called_once()

    def test_irq_swd_disconnect_stops_all_new_connections_and_restoration(self):
        backend = self.backend('disconnect')
        (backend.run / 'observer.stderr.log').write_text('Error: JtagNoDeviceConnected\n', encoding='ascii')
        backend.power_attempted = True
        backend.invoke = Mock()
        for action in (backend.restore_fields, backend.restore_normal):
            with self.assertRaisesRegex(ValueError, 'unexplained SWD'):
                action()
        backend.invoke.assert_not_called()

    def failed_reference(self, name, mode):
        backend = self.backend(name)
        words = [0] * 15
        words[0], words[1], words[12], words[13] = 0x80000002, 129, 2, 0x1010
        first = struct.pack('<15I', *words)
        header = b'\x00' * 32
        second = first if mode != 'changed' else first[:-4] + b'\x01\x00\x00\x00'
        reads = [first, second, b'other-window' if mode == 'reset' else header]
        if mode == 'transport':
            reads[1] = OSError('single diagnostic read failure')
        reader = Mock()
        reader.read_metric.side_effect = reads
        reader.last_raw, reader.last_chunks = b'raw', []
        error = hil.h.clock.Refusal('original measurement failed')
        error.invalid_window_payload = header
        with patch.object(hil.h.MetricsBackend, 'save_invalid_window') as original:
            backend.save_invalid_window(reader, Mock(), error)
            original.assert_called_once()
        record = json.loads((backend.run / 'lse-invalid-record.json').read_text())
        self.assertFalse(record['timing_performance_accepted'])
        self.assertFalse(record['metrics_readout_verified'])
        self.assertFalse(record['measurement_retry'])
        self.assertEqual(record['original_error'], 'original measurement failed')
        self.assertEqual(record['copies'][0]['words']['rejected_before'], 0x1010)
        self.assertEqual(reader.read_metric.call_count, 2 if mode == 'transport' else 3)
        return record

    def test_failed_reference_copies_keep_the_native_first_error(self):
        record = self.failed_reference('reference-failed', 'stable')
        self.assertTrue(record['stable'] and record['reference_terminal'] and record['window_stable'])
        self.assertEqual(record['copies'][0]['words']['publication'], 0x80000002)

    def test_changing_reference_is_kept_without_a_terminal_record_claim(self):
        record = self.failed_reference('reference-changing', 'changed')
        self.assertFalse(record['stable'] or record['reference_terminal'])
        self.assertEqual(len(record['copies']), 2)

    def test_reference_diagnostic_failure_keeps_first_copy_and_does_not_retry(self):
        record = self.failed_reference('reference-transport', 'transport')
        self.assertFalse(record['reference_terminal'])
        self.assertEqual(len(record['copies']), 1)
        self.assertEqual(record['diagnostic_error'], 'single diagnostic read failure')

    def test_reference_diagnostic_rejects_a_changed_window(self):
        record = self.failed_reference('reference-reset', 'reset')
        self.assertFalse(record['reference_terminal'])
        self.assertEqual(record['diagnostic_error'], 'failed window changed during LSE diagnostic')

    def test_formal_entry_rejects_missing_and_mixed_modes_before_tool_resolution(self):
        combinations = [[], ['-TimingMetrics'], ['-TimingMetrics', '-TimingMetricsLoad', 'none'],
            ['-TimingMetrics', '-TimingMetricsLoad', 'normal', '-TimingLseLoad'],
            ['-TimingMetrics', '-TimingMetricsLoad', 'normal', '-TimingProbe']]
        for index, flags in enumerate(combinations):
            command = [POWERSHELL, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'RemoteSigned',
                '-File', str(ROOT / 'scripts/test/run_mpu_hil.ps1'), '-BuildMeta', 'not-a-receipt',
                '-Probe', 'not-a-probe', '-Port', 'not-a-port', '-TimingLseIrqLoad', *flags]
            result = subprocess.run(command, capture_output=True, timeout=10, cwd=ROOT)
            (OUT / f'entry-{index}.stdout.log').write_bytes(result.stdout)
            (OUT / f'entry-{index}.stderr.log').write_bytes(result.stderr)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b'TimingLseLoad requires exclusive', result.stderr)
            self.assertNotIn(b'Artifacts:', result.stdout)

    def test_formal_entry_forwards_declared_load_without_device_access(self):
        for mode in ('normal','errors','pressure'):
            path = OUT/('forwarded-'+mode+'.json')
            command = [POWERSHELL, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'RemoteSigned',
                '-File', str(ROOT/'scripts/test/run_mpu_hil.ps1'), '-BuildMeta', 'unused',
                '-Port', 'COM6', '-Probe', 'unused', '-ConfirmF411', '-MotionDisconnected',
                '-TimingLseIrqLoad', '-TimingLseOfflinePlan', '-TimingMetrics', '-TimingMetricsLoad', mode,
                '-TimingBudgetEvidence', 'unused', '-TimingRestoreBuildMeta', 'unused',
                '-OpenOcd', 'unused', '-OpenOcdScripts', 'unused',
                '-Python', str(ROOT/'scripts/test/fixtures/svc_cost_args.ps1')]
            child = subprocess.run(command, capture_output=True, timeout=15, cwd=ROOT,
                env={**os.environ,'CORTEXOS_OFFLINE_ARGS_OUT':str(path)})
            self.assertEqual(child.returncode, 0, child.stderr)
            forwarded = json.loads(path.read_text(encoding='utf-8-sig'))
            self.assertEqual(forwarded[forwarded.index('--load')+1], mode)
            self.assertIn('--offline-plan', forwarded)
            self.assertIn('--irq-capture', forwarded)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--publisher-leaf', action='store_true')
    args = parser.parse_args()
    SELECTED = hil.PublisherIrqBackend if args.publisher_leaf else hil.IrqBackend
    OUT = args.output.resolve()
    OUT.relative_to(ROOT / 'runs')
    OUT.mkdir(parents=True, exist_ok=False)
    POWERSHELL = 'C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'
    PLAN = SELECTED(arguments(), OUT).prepare_plan()
    hil.h.write_json(OUT / 'plan.json', PLAN)
    with (OUT / 'tests.log').open('x', encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream, verbosity=2).run(
            unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    inputs = {p.relative_to(ROOT).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest().upper()
        for p in (Path(__file__).resolve(), ROOT / 'scripts/lib/timing_lse_metrics_hil.py',
                  ROOT / 'scripts/lib/timing_lse_transaction.py', ROOT / 'scripts/test/run_mpu_hil.ps1')}
    value = dict(passed=result.wasSuccessful(), tests=result.testsRun, failures=len(result.failures),
        errors=len(result.errors), inputs=inputs, hardware_access=False, timing_performance_accepted=False)
    hil.h.write_json(OUT / 'result.json', value)
    print(json.dumps(value))
    raise SystemExit(0 if result.wasSuccessful() else 1)
