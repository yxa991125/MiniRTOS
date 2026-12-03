"""Offline running-CTS collector integration; no device or socket is opened."""
import argparse
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import timing_hil as h
import timing_metrics_cts_load as live
from run_timing_cts_tests import Target
from run_timing_metrics_tests import fixture as metric_fixture, encode
from run_timing_calibration_tests import sample
import timing_metrics_pressure_cases as pressure_cases

RUN = ROOT/'runs/timing-cts-hil-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
MEASUREMENT = ROOT/'runs/build/20261113_200910_710459_f411-nucleo_release_protected-reference-timing/build_meta.json'
DEBUG = ROOT/'runs/build/20261113_201451_e99152_f411-nucleo_debug_protected-reference-timing/build_meta.json'
NORMAL = ROOT/'runs/build/20261113_201508_c99dcf_f411-nucleo_release_protected-reference/build_meta.json'
BUDGET = ROOT/'runs/mpu-svc-cost-resource/20261113-v1/timing-budget.json'
EXPECTED_NORMAL = h.reference_capture.DEFERRED_NORMAL_SHA
NATIVE = ROOT/'runs/mpu-timing-metrics-hil/20261114-013430-1a8b66'


def write(path, data): path.write_text(json.dumps(data), encoding='utf-8')
def read(path): return json.loads(path.read_text(encoding='utf-8-sig'))


class Child:
    pid = 99999999
    def __init__(self): self.returncode = None
    def poll(self): return self.returncode
    def wait(self, **kwargs): return self.returncode


class Connection:
    def __init__(self, target): self.target, self.calls, self.reply, self.fail_arm = target, 0, b'', False
    def getpeername(self): return ('127.0.0.1', 3333)
    def settimeout(self, timeout): pass
    def sendall(self, request):
        self.calls += 1
        assert request.endswith(b'\x1a')
        script = request[:-1].decode('ascii')
        try: result = self.target.evaluate('exchange-'+str(self.calls), script)
        except Exception as error: result = str(error)
        self.reply = result.encode('ascii')+b'\x1a'
    def recv(self, count):
        if self.fail_arm and self.calls == 2: raise OSError('synthetic lost arm response')
        reply, self.reply = self.reply, b''
        return reply


class Reader:
    failed = False
    last_raw = b'synthetic-native-read'
    last_chunks = []
    def __init__(self, target, plan):
        self.connection = Connection(target)
        self.plan, self.words, self.phase, self.window_reads = plan, sample(1)['words'], 2, 0
        self.phases = {}
    def read(self, addresses): return deepcopy(self.words)
    def read_metric(self, label):
        assert label == 'window'
        self.window_reads += 1
        raw = metric_fixture(self.plan)['window']
        raw['phase']['v']['value'] = self.phases.get(self.window_reads, self.phase)
        return encode(raw, self.plan['metrics']['window']['layout'])


class Tests(unittest.TestCase):
    cli = pressure_cases.NormalTests.cli
    root = ROOT

    @property
    def tools(self): return self.args

    @property
    def artifacts(self): return self.folder

    @classmethod
    def setUpClass(cls):
        cls.args = SimpleNamespace(build_meta=MEASUREMENT, budget_evidence=BUDGET, metrics=True, metrics_load='pressure',
            metrics_cts=True, normal_build_meta=NORMAL, port='COM6', probe='0483:374b:02290191523200213638414B',
            powershell=Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'),
            openocd=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe'),
            openocd_scripts=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts'),
            probe_rs=Path('C:/Users/XueAng/.cargo/bin/probe-rs.exe'))
        cls.plan = h.MetricsBackend(cls.args, RUN).prepare_plan()
        write(RUN/'formal-plan.json', cls.plan)

    def setUp(self):
        self.folder = RUN/self._testMethodName
        self.folder.mkdir()
        self.instances = []

    def tearDown(self):
        for load, child in self.instances:
            child.returncode = 0
            try: load.close()
            except Exception: pass  # Assertions inspect failure receipts before teardown.

    def build(self, name='case'):
        folder = self.folder/name
        folder.mkdir()
        target = Target(folder, self.plan['firmware_sha256'])
        backend = h.MetricsBackend(deepcopy(self.args), folder)
        backend.plan, backend.pins = deepcopy(self.plan), {}
        backend.data = (MEASUREMENT.parent/'CortexOS.elf').read_bytes()
        reader, events, clock, child = Reader(target, backend.plan), [], SimpleNamespace(now=10.0), Child()
        load = live.Load(backend, reader, events.append, now=lambda: clock.now)
        target.owner = load.owner
        # The native fixture validates its journal using the production token.
        load.token = '1'*32
        with patch.object(live.loads.subprocess, 'Popen', return_value=child):
            load.start(dict(phase=2, invalid=0, end_lo=120_000_000, end_hi=0), reader.words)
        self.instances.append((load, child))
        backend.cts_load = load
        return SimpleNamespace(target=target, backend=backend, reader=reader, events=events, clock=clock, child=child, load=load)

    def arm(self, case):
        Path(str(case.load.gate)+'.ready').write_bytes(('reference-cts-ready-v1|'+case.load.token+'\n').encode('ascii'))
        case.load.check()

    def test_exact_image_plan_has_separate_load_and_ordinary_restore(self):
        self.assertEqual(self.plan['cts_load'], live.specification(self.plan['firmware_sha256']))
        self.assertEqual(self.plan['load'], live.loads.pressure.specification())
        self.assertEqual(self.plan['normal_restore']['firmware_sha256'], EXPECTED_NORMAL)
        h.validate_reference_options(self.args)
        h.validate_metrics_options(self.args)
        for changes in (dict(metrics=False), dict(metrics_load='none'), dict(metrics_load='normal'),
                        dict(metrics_load='errors'), dict(normal_build_meta=None), dict(target_connect_diagnostic=True)):
            args = SimpleNamespace(**{**vars(self.args), **changes})
            with self.assertRaises(ValueError): h.validate_metrics_options(args)
        args = SimpleNamespace(**{**vars(self.args), 'build_meta': DEBUG})
        with self.assertRaisesRegex(ValueError, 'exact measurement Release'): h.MetricsBackend(args, self.folder).prepare_plan()

    def test_current_pair_rejects_other_ordinary_restore_before_device_access(self):
        wrong = (h.reference_capture.DEFERRED_NORMAL_SHA if EXPECTED_NORMAL == h.reference_capture.STARTUP_NORMAL_SHA
                 else h.reference_capture.STARTUP_NORMAL_SHA)
        directory = h.reference_capture.RESTORE_PROFILES[wrong][0]
        args = SimpleNamespace(**{**vars(self.args), 'normal_build_meta': ROOT/directory/'build_meta.json'})
        with patch.object(h.MetricsBackend, 'invoke', side_effect=AssertionError('unexpected device access')) as invoke:
            with self.assertRaisesRegex(ValueError, 'explicit reviewed ordinary restore receipt'):
                h.MetricsBackend(args, self.folder).prepare_plan()
            invoke.assert_not_called()

    def test_owned_continuous_cpu_hold_and_restoration_are_inside_capture(self):
        case = self.build()
        self.arm(case)
        self.assertEqual(case.load.armed_at, 10)
        self.assertEqual(case.target.memory[0x40004414], 0x201)
        case.clock.now = 59.999
        case.load.check()
        self.assertFalse(case.load.restored)
        case.clock.now = 60.001
        case.load.check()
        self.assertTrue(case.load.restored)
        self.assertEqual(case.load.gate.read_text(), 'reference-cts-released-v1|'+'1'*32+'\n')
        self.assertEqual([row['label'] for row in case.load.guards], ['before-arm', 'after-arm', 'before-restore', 'after-restore'])
        self.assertTrue(all(row['phase'] == 2 for row in case.load.guards))
        self.assertEqual(case.target.memory[0x40004414], 1)
        command = case.load.command()
        self.assertIn('-TimingPressure', command)
        self.assertIn('-TimingCtsLogSaturation', command)
        self.assertNotIn('-CtsLogSaturation', command)

    def test_changed_image_or_load_identity_refused_before_start(self):
        for key in ('firmware_sha256', 'cts_load'):
            case = self.build(key)
            case.child.returncode = 0
            case.load.close()
            backend = case.backend
            if key == 'firmware_sha256': backend.plan[key] = '0'*64
            else: backend.plan[key] = {**backend.plan[key], 'image_sha256': '0'*64}
            load = live.Load(backend, case.reader, case.events.append)
            with patch.object(live.loads.subprocess, 'Popen', side_effect=AssertionError('no child for a mismatched image')):
                with self.assertRaisesRegex(ValueError, 'running CTS'):
                    load.start(dict(phase=2, invalid=0, end_lo=120_000_000, end_hi=0), case.reader.words)
            self.assertEqual(case.reader.connection.calls, 0)

    def test_release_gate_is_exact_LF_bytes_not_normalized_text(self):
        case = self.build()
        self.arm(case)
        case.clock.now = 60.001
        case.load.check()
        expected = ('reference-cts-released-v1|'+case.load.token+'\n').encode('ascii')
        self.assertEqual(case.load.gate.read_bytes(), expected)
        # Use the same .NET read as the real serial worker, not Python's
        # universal-newline decoder that hid the initial Windows-only defect.
        code = "$value=[IO.File]::ReadAllText('"+str(case.load.gate).replace("'", "''")+"'); " + \
               "if($value -cne ('reference-cts-released-v1|"+case.load.token+"'+\"`n\")){throw 'not exact LF'}; 'LF_GATE_MATCH'"
        result = subprocess.run([str(self.args.powershell), '-NoProfile', '-NonInteractive', '-Command', code],
                                capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
        (self.folder/'dotnet-read.stdout.log').write_bytes(result.stdout)
        (self.folder/'dotnet-read.stderr.log').write_bytes(result.stderr)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(b'LF_GATE_MATCH', result.stdout)

    def test_no_transaction_until_one_owned_ready_gate(self):
        case = self.build()
        case.load.check()
        self.assertFalse(case.reader.connection.calls)
        Path(str(case.load.gate)+'.ready').write_text('foreign\n', encoding='ascii')
        with self.assertRaisesRegex(ValueError, 'ready token'): case.load.check()
        self.assertFalse(case.reader.connection.calls)

    def test_capture_end_before_arm_refuses_without_writes(self):
        case = self.build()
        case.reader.phase = 3
        with self.assertRaisesRegex(ValueError, 'within CAPTURE'): self.arm(case)
        self.assertEqual(case.target.writes, 0)
        self.assertIn('window_hex', case.events[-1])
        self.assertIn('error', case.events[-1])

    def test_capture_end_after_arm_stops_and_cleans_without_releasing_gate(self):
        case = self.build()
        case.reader.phases[2] = 3
        with self.assertRaisesRegex(ValueError, 'within CAPTURE'): self.arm(case)
        case.child.returncode = 0
        case.load.close()
        self.assertTrue(case.load.restored)
        self.assertFalse(case.load.gate.exists())
        self.assertEqual(case.target.memory[0x40004414], 1)

    def test_capture_end_before_restore_does_not_publish_completion(self):
        case = self.build()
        self.arm(case)
        case.reader.phase = 3
        case.clock.now = 60
        with self.assertRaisesRegex(ValueError, 'within CAPTURE'): case.load.check()
        self.assertFalse(case.load.gate.exists())

    def test_worker_failure_still_restores_owned_fields(self):
        case = self.build()
        self.arm(case)
        case.child.returncode = 5
        with self.assertRaisesRegex(ValueError, 'worker exit 5'): case.load.check()
        case.load.close()
        self.assertTrue(case.load.restored)
        self.assertFalse(case.load.gate.exists())

    def test_lost_reply_requires_terminated_observer_before_external_cleanup(self):
        case = self.build()
        case.reader.connection.fail_arm = True
        with self.assertRaises(OSError): self.arm(case)
        case.child.returncode = 0
        case.load.close()
        self.assertTrue(case.load.exchange.failed)
        self.assertFalse(case.load.restored)
        with self.assertRaisesRegex(ValueError, 'terminated owned observer'): case.backend.cleanup_cts_after_observer()
        write(case.backend.run/'observer.result.json', dict(owned_process_stopped=True))
        def invoke(name, argv, timeout):
            script = (case.backend.run/'metrics-cts-external-cleanup.tcl').read_text(encoding='ascii')
            body = script[script.index('proc cts_read'):].rsplit('\nputs $live_receipt\nshutdown\n', 1)[0]
            result = case.target.evaluate('external-cleanup', body)
            return result+'\n', ''
        case.backend.invoke = invoke
        case.backend.cleanup_cts_after_observer()
        self.assertTrue(case.load.restored)
        self.assertEqual(case.target.memory[0x40004414], 1)
        self.assertFalse(case.load.gate.exists())

    def test_changed_clock_refuses_before_arm(self):
        case = self.build()
        case.reader.words['freeze'] = [1]
        with self.assertRaises(ValueError): self.arm(case)
        self.assertEqual(case.target.writes, 0)

    def test_actual_preflight_pins_new_controller_and_existing_stimulus(self):
        folder = self.folder/'preflight'
        folder.mkdir()
        backend = h.MetricsBackend(deepcopy(self.args), folder)
        backend.preflight()
        for name in (*live.SOURCES, *live.loads.pressure.SOURCES):
            self.assertIn(str((ROOT/name).resolve()), backend.pins)
        self.assertFalse(backend.hardware_access)
        self.assertEqual(hashlib.sha256(MEASUREMENT.with_name('CortexOS.elf').read_bytes()).hexdigest().upper(),
                         backend.plan['cts_load']['image_sha256'])

    def test_complete_soak_reaches_only_the_guarded_serial_constructor(self):
        case = self.build()
        arguments = case.load.command()[6:]
        arguments[arguments.index('-Port')+1] = 'OFFLINE_FORBIDDEN'
        code = '& '+' '.join(arg if arg.startswith('-') else "'"+arg.replace("'", "''")+"'" for arg in arguments)
        process, _ = self.cli('timing-cts-boundary', code)
        self.assertNotEqual(process.returncode, 0)
        self.assertIn(b'OFFLINE_SERIAL_BOUNDARY', process.stderr)
        self.assertNotIn(b'UNEXPECTED_', process.stderr)
        meta = read(case.backend.run/'load/pressure/soak_meta.json')
        self.assertTrue(meta['timing_cts_log_saturation_requested'])
        self.assertFalse(meta['flash_requested'])
        self.assertFalse(meta['reset_requested'])

    def test_main_restores_ordinary_image_without_accepting_failed_or_partial_timing(self):
        for kind in ('within', 'over', 'capture-error'):
            root = self.folder/kind
            root.mkdir()
            argv = ['timing_hil.py', *[part for name, value in (
                ('build-meta', MEASUREMENT), ('budget-evidence', BUDGET), ('normal-build-meta', NORMAL),
                ('openocd', self.args.openocd), ('openocd-scripts', self.args.openocd_scripts),
                ('probe-rs', self.args.probe_rs), ('powershell', self.args.powershell),
                ('probe', self.args.probe), ('port', self.args.port)) for part in ('--'+name, str(value))],
                '--confirmed-f411', '--motion-disconnected', '--metrics', '--metrics-load', 'pressure', '--metrics-cts']
            result = dict(nominal_budgets_within=kind == 'within', metrics_readout_verified=True,
                          pressure_load=dict(observed=True),
                          pressure_assessment=dict(pressure_path_observed=True, log_queue_full_observed=True))
            with patch.object(h, 'ROOT', root), patch.object(sys, 'argv', argv), \
                 patch.object(h, 'sequence', return_value=result, side_effect=ValueError('original capture error') if kind == 'capture-error' else None), \
                 patch.object(h.MetricsBackend, 'restore_cts_normal', return_value=dict(attempted=True, normal_app_restored=True)) as restore, \
                 patch('sys.stdout', io.StringIO()):
                code = h.main()
            self.assertEqual(code, 0 if kind == 'within' else 1)
            self.assertEqual(restore.call_count, 1)
            summary = read(next((root/'runs/mpu-timing-metrics-hil').glob('*/result.json')))
            self.assertTrue(summary['metrics_cts'])
            self.assertTrue(summary['normal_app_restored'])
            self.assertFalse(summary['timing_performance_accepted'])
            self.assertFalse(summary['workload_coverage_accepted'])
            if kind == 'capture-error': self.assertEqual(summary['error'], 'original capture error')

    def test_cleanup_error_does_not_replace_original_capture_error(self):
        case = self.build()
        with patch.object(h.Backend, 'observe', side_effect=ValueError('original capture refusal')), \
             patch.object(case.backend, 'cleanup_cts_after_observer', side_effect=ValueError('cleanup refusal')):
            with self.assertRaisesRegex(ValueError, '^original capture refusal$'): case.backend.observe()
        result = read(case.backend.run/'metrics-cts-cleanup-error.json')
        self.assertEqual(result, dict(error='cleanup refusal', original_error='original capture refusal'))

    def test_ordinary_restore_requires_terminal_ownership_and_is_not_retried(self):
        for good in (True, False):
            case = self.build(str(good))
            calls = []
            case.backend.invoke = lambda *args: calls.append(args)
            self.assertFalse(case.backend.restore_cts_normal()['attempted'])
            case.backend.cts_epoch_started = True
            with self.assertRaisesRegex(ValueError, 'terminal CTS/load'): case.backend.restore_cts_normal()
            self.assertFalse(calls)
            case.child.returncode = 0
            case.load.close()
            write(case.backend.run/'observer.result.json', dict(owned_process_stopped=True))
            folder = self.folder/str(good)/'model-root/runs/smoke/normal'
            folder.mkdir(parents=True)
            digest = EXPECTED_NORMAL
            write(folder/'summary.json', dict(mode='protected-reference', firmware_sha256=digest if good else '0'*64,
                  protocol_passed=True, commands_sent=5, commands_passed=5, commands_failed=0, flash_completed=False))
            write(folder/'smoke_meta.json', dict(reset_before_capture=False, flash=False, status='protocol-completed'))
            def invoke(name, argv, timeout):
                calls.append((name, argv, timeout))
                if name == 'cts-normal-warm-smoke':
                    self.assertNotIn('-ResetBeforeCapture', argv)
                    self.assertNotIn('-RequireBootBanner', argv)
                    return 'smoke ok: '+str(folder)+'\n', ''
                return '', ''
            case.backend.invoke = invoke
            with patch.object(h, 'ROOT', folder.parents[2]), patch.object(case.backend, 'readback_image') as comparison:
                if good:
                    result = case.backend.restore_cts_normal()
                    self.assertTrue(result['normal_app_restored'])
                    self.assertFalse(result['strict_boot_banner_test'])
                else:
                    with self.assertRaisesRegex(ValueError, 'warm recovery failed'): case.backend.restore_cts_normal()
                self.assertEqual(comparison.call_args.args[1], 'normal-')
                self.assertEqual(hashlib.sha256(comparison.call_args.args[0]).hexdigest().upper(), digest)
                count = len(calls)
                self.assertFalse(case.backend.restore_cts_normal()['attempted'])
                self.assertEqual(len(calls), count)

    def phase_fixture(self):
        case = self.build()
        directory = case.backend.run/'load/pressure'
        pressure_cases.fixture(directory, case.backend.plan)
        for name in ('summary.json', 'soak_meta.json'):
            data = read(directory/name)
            data.update(timing_cts_log_saturation_requested=True, cts_log_saturation_requested=False)
            write(directory/name, data)
        receipt = dict(protocol='metrics-cts-phase-v1', gate_token=case.load.token, ready_ms=120, released_ms=50121,
            hold_requested_ms=50000, release_deadline_ms=55000, after_completed_bursts=1, next_burst_index=2,
            outstanding_requests=0, input_bytes_during_hold=0, reply_deadline_ms=3000, retries=0,
            performance_sample=True, cpu_halt_requested=False)
        write(directory/'timing-cts-phase.json', receipt)
        bursts = [json.loads(s) for s in (directory/'pressure_bursts.jsonl').read_text().splitlines()]
        bursts[1].update(start_ms=50200, deadline_ms=53200, completed_ms=50300)
        (directory/'pressure_bursts.jsonl').write_text('\n'.join(json.dumps(row) for row in bursts)+'\n')
        journal = [json.loads(s) for s in (directory/'serial.jsonl').read_text().splitlines()]
        for phase in ('cts-released', 'cts-ready'):
            journal.insert(2, dict(phase=phase, text=case.load.token, encoding='ascii', endpoint='app'))
        (directory/'serial.jsonl').write_text('\n'.join(json.dumps(row) for row in journal)+'\n')
        case.load.gate.write_bytes(('reference-cts-released-v1|'+case.load.token+'\n').encode('ascii'))
        Path(str(case.load.gate)+'.ready').write_bytes(('reference-cts-ready-v1|'+case.load.token+'\n').encode('ascii'))
        frames = [json.loads(s) for s in (directory/'stat_frames.jsonl').read_text().splitlines()]
        for index, frame in enumerate(frames):
            frame['Header'].update(reset='software', uptime=1000+index*10000, feeds=100+index)
            frame['Tasks'] = {role: dict(pid=pid, runtime=100+index, hb=True, stale=False, age=1, timeout=1000)
                              for pid, role in enumerate(('idle', 'command', 'rx', 'tx', 'health'))}
        (directory/'stat_frames.jsonl').write_text('\n'.join(json.dumps(row) for row in frames)+'\n')
        return case, directory, receipt

    def test_declared_phase_keeps_original_burst_and_drop_validation(self):
        case, directory, receipt = self.phase_fixture()
        self.assertEqual(live.validate_phase(directory, case.load.gate, case.load.token), receipt)
        case.load.restored, case.load.guards = True, [{}]*4
        result = case.load.validate()
        self.assertEqual(result['diagnostic_drop_delta'], 3)
        self.assertEqual(result['cts_protocol'], live.PROTOCOL)
        self.assertFalse(result['timing_performance_accepted'])

    def test_modified_hold_deadline_protocol_inputs_or_restoration_rejected(self):
        case, directory, baseline = self.phase_fixture()
        for key, value in (('released_ms', 50119), ('released_ms', 55120), ('protocol', 'reference-cts-phase-v2'),
                           ('outstanding_requests', 1), ('input_bytes_during_hold', 1), ('retries', 1),
                           ('reply_deadline_ms', 4000), ('performance_sample', False), ('cpu_halt_requested', True),
                           ('ready_ms', True), ('gate_token', '0'*32)):
            write(directory/'timing-cts-phase.json', {**baseline, key: value})
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                live.validate_phase(directory, case.load.gate, case.load.token)
        write(directory/'timing-cts-phase.json', baseline)
        with self.assertRaisesRegex(ValueError, 'interval/restoration incomplete'): case.load.validate()

    def test_CRLF_gate_and_ready_are_rejected_without_normalization(self):
        case, directory, receipt = self.phase_fixture()
        for path in (case.load.gate, Path(str(case.load.gate)+'.ready')):
            original = path.read_bytes()
            path.write_bytes(original.replace(b'\n', b'\r\n'))
            with self.assertRaisesRegex(ValueError, 'ownership differs'): live.validate_phase(directory, case.load.gate, case.load.token)
            path.write_bytes(original)

    def test_stale_members_epoch_change_feed_stall_and_hold_input_refused(self):
        case, directory, receipt = self.phase_fixture()
        original = (directory/'stat_frames.jsonl').read_text()
        for kind in ('stale', 'pid', 'reset', 'feed', 'runtime'):
            frames = [json.loads(line) for line in original.splitlines()]
            if kind == 'stale': frames[4]['Tasks']['health']['stale'] = True
            if kind == 'pid': frames[4]['Tasks']['rx']['pid'] = 9
            if kind == 'reset': frames[4]['Header']['reset'] = 'pin_reset'
            if kind == 'feed': frames[4]['Header']['feeds'] = frames[3]['Header']['feeds']
            if kind == 'runtime': frames[4]['Tasks']['tx']['runtime'] = 0
            (directory/'stat_frames.jsonl').write_text('\n'.join(json.dumps(row) for row in frames)+'\n')
            with self.subTest(kind=kind), self.assertRaises(ValueError): live.validate_phase(directory, case.load.gate, case.load.token)
        (directory/'stat_frames.jsonl').write_text(original)
        journal = [json.loads(line) for line in (directory/'serial.jsonl').read_text().splitlines()]
        journal.insert(3, dict(phase='pressure-tx-attempt', encoding='base64', text='U1RBVAo='))
        (directory/'serial.jsonl').write_text('\n'.join(json.dumps(row) for row in journal)+'\n')
        with self.assertRaisesRegex(ValueError, 'submitted during CTS hold'): live.validate_phase(directory, case.load.gate, case.load.token)

    def test_real_completed_load_has_textual_reset_reason(self):
        directory = NATIVE/'load/pressure'
        plan = read(NATIVE/'plan.json')
        result = live.loads.validate_result(directory, plan, load_mode='pressure')
        result = live.loads.pressure.validate_result(directory, plan, result)
        receipt = read(directory/'timing-cts-phase.json')
        validated = live.validate_phase(directory, NATIVE/'cts.released', receipt['gate_token'])
        self.assertEqual(validated, receipt)
        self.assertEqual(result['commands'], 80)
        self.assertEqual(result['diagnostic_drop_delta'], 3)
        frames = [json.loads(line) for line in (directory/'stat_frames.jsonl').read_text(encoding='utf-8-sig').splitlines()]
        self.assertEqual(frames[3]['Header']['reset'], 'software')
        self.assertEqual(frames[4]['Header']['reset'], 'software')

    def test_reset_reasons_match_existing_text_contract_and_reject_wrong_types(self):
        case, directory, receipt = self.phase_fixture()
        original = (directory/'stat_frames.jsonl').read_text()
        for reason in live.RESET_REASONS:
            frames = [json.loads(line) for line in original.splitlines()]
            for index in (3, 4): frames[index]['Header']['reset'] = reason
            (directory/'stat_frames.jsonl').write_text('\n'.join(json.dumps(row) for row in frames)+'\n')
            self.assertEqual(live.validate_phase(directory, case.load.gate, case.load.token), receipt)
        for reason in (0, False, None, 'unknown', 'SOFTWARE'):
            frames = [json.loads(line) for line in original.splitlines()]
            for index in (3, 4): frames[index]['Header']['reset'] = reason
            (directory/'stat_frames.jsonl').write_text('\n'.join(json.dumps(row) for row in frames)+'\n')
            with self.subTest(reason=reason), self.assertRaisesRegex(ValueError, 'reset reason'):
                live.validate_phase(directory, case.load.gate, case.load.token)


def main():
    global MEASUREMENT, DEBUG, NORMAL, BUDGET, EXPECTED_NORMAL
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument('--publication', action='store_true')
    group.add_argument('--startup-pair', action='store_true')
    args = parser.parse_args()
    if args.publication:
        MEASUREMENT = ROOT/'runs/build/20261114_035306_d5a678_f411-nucleo_release_protected-reference-timing/build_meta.json'
        DEBUG = ROOT/'runs/build/20261114_035344_76e6de_f411-nucleo_debug_protected-reference-timing/build_meta.json'
        NORMAL = ROOT/'runs/build/20261114_035559_e05c79_f411-nucleo_release_protected-reference/build_meta.json'
        BUDGET = ROOT/'runs/mpu-svc-publication-resource/20261114-v1/timing-budget.json'
    if args.startup_pair:
        MEASUREMENT = ROOT/'runs/build/20261115_191057_3996b0_f411-nucleo_release_protected-reference-timing/build_meta.json'
        DEBUG = ROOT/'runs/build/20261115_191158_46f98b_f411-nucleo_debug_protected-reference-timing/build_meta.json'
        NORMAL = ROOT/'runs/build/20261115_184211_59c637_f411-nucleo_release_protected-reference/build_meta.json'
        BUDGET = ROOT/'runs/mpu-startup-cts-admission/20261115-v1/timing-budget-v2.json'
        EXPECTED_NORMAL = h.reference_capture.STARTUP_NORMAL_SHA
    RUN.mkdir(parents=True)
    output = io.StringIO()
    tests = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    (RUN/'tests.log').write_text(output.getvalue(), encoding='utf-8')
    print(output.getvalue(), end='')
    inputs = {}
    paths = {Path(__file__), ROOT/'scripts/test/run_mpu_hil.ps1', ROOT/'scripts/test/soak_default_app.ps1', ROOT/'scripts/lib/app_pressure.ps1'}
    paths.update(NATIVE/'load/pressure'/name for name in (
        'summary.json', 'health_summary.json', 'soak_meta.json', 'image_preflight.json', 'serial.jsonl',
        'session.log', 'stat_frames.jsonl', 'pressure_summary.json', 'pressure_bursts.jsonl', 'timing-cts-phase.json'))
    paths.update(NATIVE/name for name in ('plan.json', 'result.json', 'cts.released', 'cts.released.ready'))
    for module in tuple(sys.modules.values()):
        source = getattr(module, '__file__', None)
        if source:
            path = Path(source).resolve()
            if path.is_relative_to(ROOT/'scripts') and path.suffix == '.py': paths.add(path)
    for path in paths:
        name = path.resolve().relative_to(ROOT).as_posix()
        data = path.read_bytes()
        inputs[name] = hashlib.sha256(data).hexdigest().upper()
        destination = RUN/'inputs'/name
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
    result = dict(status='passed' if tests.wasSuccessful() else 'failed', tests=tests.testsRun,
        failures=len(tests.failures), errors=len(tests.errors), inputs=inputs, hardware_access=False,
        qemu_executions=0, timing_performance_accepted=False, complete_goal=False,
        utc=datetime.now(timezone.utc).isoformat(), publication_candidate=args.publication,
        startup_pair_candidate=args.startup_pair)
    write(RUN/'result.json', result)
    print(json.dumps({k: v for k, v in result.items() if k != 'inputs'}, indent=2))
    print('Artifacts:', RUN)
    return 0 if tests.wasSuccessful() else 1


if __name__ == '__main__':
    raise SystemExit(main())
