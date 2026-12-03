"""Offline native-UART HIL admission, owned-process and completion boundaries."""
import argparse
import base64
from copy import deepcopy
from datetime import datetime
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
FAILED_CAPTURE = 'runs/mpu-uart-deadline-hil/20261031-231135-390128'
sys.path.insert(0, str(ROOT / 'scripts/lib'))
sys.path.insert(0, str(ROOT / 'scripts/test'))
import uart_deadline_probe_hil as hil
import run_uart_deadline_observation_tests as fixtures


def save(path, value):
    path.write_text(json.dumps(value), encoding='utf-8')


def artifacts(run, plan, token, process_id):
    want = hil.observe.expected(plan)
    ram = hil.observe.validate(fixtures.snapshot(plan), plan)
    raw = fixtures.serial(plan, ram)
    split = raw.index(b'watchdog=false\r\n') + len(b'watchdog=false\r\n')
    chunks = [dict(phase='pre-reset', elapsed_ticks=1, bytes_base64=base64.b64encode(b'old').decode()),
              dict(phase='capture', elapsed_ticks=2, bytes_base64=base64.b64encode(raw[:split]).decode())]
    chunks += [dict(phase='capture', elapsed_ticks=6 + index,
                   bytes_base64=base64.b64encode(raw[at:at + 512]).decode())
               for index, at in enumerate(range(split, len(raw), 512))]
    (run / 'serial.chunks.jsonl').write_text(''.join(json.dumps(v) + '\n' for v in chunks), encoding='utf-8')
    (run / 'serial.capture.bin').write_bytes(raw)
    (run / 'serial.pre-reset.bin').write_bytes(b'old')
    result = dict(status='passed', token=token, pid=process_id, armed=(run / 'serial.arm').exists(),
        bytes_pre_reset=3, bytes_capture=len(raw), serial_closed=True, error=None, elapsed_ticks=chunks[-1]['elapsed_ticks'] + 2,
        stopwatch_frequency=1000, uart_input=dict(variant=want['variant'], armed=True,
            requested=not want['tx'], attempted=not want['tx'], sent=not want['tx']))
    save(run / 'serial.result.json', result)
    for name, ticks in [('uart-input.intent.json', 3), ('uart-input.sent.json', 5)]:
        if not want['tx']:
            save(run / name, dict(token=token, pid=process_id, elapsed_ticks=ticks, stopwatch_frequency=1000,
                 input=dict(variant=want['variant'], operation=want['operation'], bytes_base64='0w==', count=1, attempt=1)))
    return raw, ram


class Process:
    pid = 12345
    def __init__(self, argv, run, plan, wrong_token=False):
        self.returncode, self.run, self.plan, self.wrong_token = None, run, plan, wrong_token
        self.token = argv[-1]
        assert argv[-4:-2] == ['-UartDeadlineVariant', str(plan['inspection']['variant'])]
        save(run / 'serial.ready.json', dict(token=self.token, pid=self.pid, port='COM6', baud=115200))

    def poll(self):
        return self.returncode

    def wait(self, timeout):
        if self.returncode is None:
            self.returncode = 0
            artifacts(self.run, self.plan, 'bad' if self.wrong_token else self.token, self.pid)
        return self.returncode

    def terminate(self):
        self.returncode = 1

    def kill(self):
        self.returncode = 2


class Tests(unittest.TestCase):
    plan, tools, output = None, None, None

    def test_current_resource_admission_and_real_preflight_are_offline(self):
        with tempfile.TemporaryDirectory(dir=self.output) as directory:
            backend = hil.Backend(self.tools, Path(directory))
            backend.preflight()
            self.assertFalse(backend.hardware_access)
            self.assertEqual(backend.plan['inspection']['case'], self.plan['inspection']['case'])
            for name in ('scripts/lib/uart_deadline_probe_hil.py', 'scripts/lib/uart_deadline_input.ps1',
                         'scripts/lib/uart_deadline_probe_observation.py', 'scripts/test/run_mpu_hil.ps1'):
                self.assertIn(str((ROOT / name).resolve()), backend.pins)
            self.assertTrue(backend.plan['historical_inputs'])
            self.assertEqual(hil.read(Path(directory) / 'historical-inputs.json'), backend.plan['historical_inputs'])
            for name, digest in backend.plan['historical_inputs'].items():
                self.assertEqual(backend.pins[str((ROOT / name).resolve())], digest)
                self.assertFalse((Path(directory) / 'inputs' / name).exists())

    def test_resource_proof_does_not_cover_other_cases_profiles_or_forged_receipts(self):
        other_case = 'read-at' if self.plan['inspection']['case'] != 'read-at' else 'read-before'
        for field, value in [('profile', 'debug'), ('firmware_sha256', '0' * 64), ('case', other_case)]:
            plan = deepcopy(self.plan)
            if field == 'case':
                plan['inspection'][field] = value
            else:
                plan[field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                hil.resource_inputs(self.tools.uart_resource_evidence, plan)
        with tempfile.TemporaryDirectory(dir=self.output) as directory:
            path = Path(directory) / 'fake.json'
            path.write_bytes(self.tools.uart_resource_evidence.read_bytes() + b' ')
            with self.assertRaises(ValueError):
                hil.resource_inputs(path, self.plan)

    def test_only_native_collector_enables_input_and_default_is_unchanged(self):
        backend = SimpleNamespace(plan=self.plan)
        self.assertEqual(hil.shared.SerialCollector(backend).extra_arguments(), [])
        self.assertEqual(hil.SerialCollector(backend).extra_arguments(),
                         ['-UartDeadlineVariant', str(self.plan['inspection']['variant'])])

    def test_owned_capture_cross_checks_ram_and_input_before_acceptance(self):
        for wrong_token in (False, True):
            with tempfile.TemporaryDirectory(dir=self.output) as directory:
                folder = Path(directory)
                backend = hil.Backend(self.tools, folder)
                backend.plan, backend.board = deepcopy(self.plan), {'baud': 115200}
                collector = backend.make_serial_collector()
                backend.serial = collector
                backend.ram_result = dict(samples=[dict(observation=hil.observe.validate(fixtures.snapshot(self.plan), self.plan))])
                with patch.object(hil.shared.subprocess, 'Popen', side_effect=lambda argv, **kw:
                                  Process(argv, folder, self.plan, wrong_token)):
                    collector.start()
                    collector.arm()
                    if wrong_token:
                        with self.assertRaises(ValueError):
                            collector.close()
                    else:
                        result = collector.close()
                        self.assertTrue(result['ram_cross_checked'])
                        self.assertTrue(result['owned_input_verified'])
                        self.assertEqual(result['transmitted_input_bytes'], int(not hil.observe.expected(self.plan)['tx']))
                self.assertTrue(all(handle.closed for handle in collector.handles))
                self.assertIsNotNone(collector.process.poll())

    def test_input_records_journal_and_owner_are_mandatory(self):
        tx = hil.observe.expected(self.plan)['tx']
        mutations = ('forged-intent', 'forged-sent', 'wrong-token', 'wrong-pid', 'clock', 'unarmed',
                     'journal', 'oversized-journal-chunk', 'raw-size', 'claimed-send') if tx else (
                     'missing-intent', 'missing-sent', 'wrong-token', 'wrong-pid', 'wrong-byte', 'repeated',
                     'early', 'reversed', 'clock', 'unarmed', 'journal', 'oversized-journal-chunk', 'raw-size', 'not-sent')
        for mutation in mutations:
            with tempfile.TemporaryDirectory(dir=self.output) as directory:
                folder = Path(directory)
                (folder / 'serial.arm').touch()
                artifacts(folder, self.plan, 'a' * 32, 12345)
                intent_path, sent_path = folder / 'uart-input.intent.json', folder / 'uart-input.sent.json'
                result = hil.read(folder / 'serial.result.json')
                if tx:
                    self.assertFalse(intent_path.exists() or sent_path.exists())
                    if mutation == 'forged-intent': save(intent_path, {})
                    elif mutation == 'forged-sent': save(sent_path, {})
                    elif mutation == 'wrong-token': result['token'] = 'b' * 32
                    elif mutation == 'wrong-pid': result['pid'] = 99
                    elif mutation == 'clock': result['stopwatch_frequency'] = 0
                    elif mutation == 'unarmed': result['armed'] = False
                    elif mutation == 'journal': (folder / 'serial.chunks.jsonl').write_text('', encoding='utf-8')
                    elif mutation == 'raw-size': result['bytes_capture'] += 1
                    elif mutation == 'claimed-send': result['uart_input']['sent'] = True
                    if mutation == 'oversized-journal-chunk':
                        rows = [json.loads(line) for line in (folder / 'serial.chunks.jsonl').read_text(encoding='utf-8').splitlines()]
                        rows[1]['bytes_base64'] = base64.b64encode(b'x' * 513).decode()
                        (folder / 'serial.chunks.jsonl').write_text(''.join(json.dumps(v) + '\n' for v in rows), encoding='utf-8')
                    save(folder / 'serial.result.json', result)
                    with self.subTest(mutation=mutation), self.assertRaises(ValueError):
                        hil.transport(folder, self.plan, 'a' * 32, 12345)
                    continue
                intent, sent = hil.read(intent_path), hil.read(sent_path)
                if mutation == 'missing-intent': intent_path.unlink()
                elif mutation == 'missing-sent': sent_path.unlink()
                elif mutation == 'wrong-token': intent['token'] = 'b' * 32
                elif mutation == 'wrong-pid': sent['pid'] = 99
                elif mutation == 'wrong-byte': sent['input']['bytes_base64'] = 'AA=='
                elif mutation == 'repeated': sent['input']['attempt'] = 2
                elif mutation == 'early': intent['elapsed_ticks'] = 1
                elif mutation == 'reversed': sent['elapsed_ticks'] = 2
                elif mutation == 'clock': sent['stopwatch_frequency'] = 2000
                elif mutation == 'unarmed': result['armed'] = False
                elif mutation == 'journal': (folder / 'serial.chunks.jsonl').write_text('', encoding='utf-8')
                elif mutation == 'raw-size': result['bytes_capture'] += 1
                elif mutation == 'not-sent': result['uart_input']['sent'] = False
                elif mutation == 'oversized-journal-chunk':
                    rows = [json.loads(line) for line in (folder / 'serial.chunks.jsonl').read_text(encoding='utf-8').splitlines()]
                    rows[1]['bytes_base64'] = base64.b64encode(b'x' * 513).decode()
                    (folder / 'serial.chunks.jsonl').write_text(''.join(json.dumps(v) + '\n' for v in rows), encoding='utf-8')
                if intent_path.exists(): save(intent_path, intent)
                if sent_path.exists(): save(sent_path, sent)
                save(folder / 'serial.result.json', result)
                with self.subTest(mutation=mutation), self.assertRaises((ValueError, FileNotFoundError)):
                    hil.transport(folder, self.plan, 'a' * 32, 12345)

    def test_ram_is_required_and_wire_must_match_it(self):
        backend = hil.Backend(self.tools, self.output)
        raw = fixtures.serial(self.plan, hil.observe.validate(fixtures.snapshot(self.plan), self.plan))
        with self.assertRaises(ValueError):
            backend.validate_serial(raw, self.plan)
        backend.ram_result = dict(samples=[dict(observation=hil.observe.validate(fixtures.snapshot(self.plan), self.plan))])
        self.assertTrue(backend.validate_serial(raw, self.plan)['ram_cross_checked'])
        backend.ram_result['samples'][0]['observation']['registered'] += 1
        with self.assertRaises(ValueError):
            backend.validate_serial(raw, self.plan)

    def test_actual_failed_boot_prefix_is_consumed_verbatim_not_reclassified_as_pass(self):
        folder = ROOT / FAILED_CAPTURE
        raw = (folder / 'serial.capture.bin').read_bytes()
        self.assertTrue(raw.startswith(b'boot ok (F411)\nreset=software\n'))
        self.assertTrue(raw.endswith(b'watchdog=false\r\n'))
        self.assertEqual(hil.read(folder / 'result.json')['status'], 'failed')
        self.assertFalse((folder / 'uart-input.sent.json').exists())
        historical_plan = hil.read(folder / 'plan.json')
        ram = hil.observe.validate(fixtures.snapshot(historical_plan), historical_plan)
        # Only the observed boot prefix is real. The appended terminal is synthetic.
        tail = fixtures.serial(historical_plan, ram).split(b'UART_DEADLINE_RESULT ', 1)[1]
        parsed = hil.observe.validate_serial(raw + b'UART_DEADLINE_RESULT ' + tail, historical_plan, ram)
        self.assertTrue(parsed['ram_cross_checked'])
        path = ROOT / 'scripts/lib/uart_deadline_input.ps1'
        encoded = base64.b64encode(raw).decode()
        source = (f"$ErrorActionPreference='Stop'; . '{path}'; $s=New-UartDeadlineInput 1; "
                  f"$bytes=[Convert]::FromBase64String('{encoded}'); "
                  "if (-not (Update-UartDeadlineInput $s $bytes)) { throw 'Actual boot prefix not admitted' }; "
                  "if (Update-UartDeadlineInput $s $bytes) { throw 'Repeated input request' }")
        argv = [str(self.tools.powershell), '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
                '-EncodedCommand', base64.b64encode(source.encode('utf-16le')).decode()]
        result = subprocess.run(argv, cwd=ROOT, capture_output=True, timeout=30, creationflags=subprocess.CREATE_NO_WINDOW)
        (self.output / 'actual-prefix.stdout.log').write_bytes(result.stdout)
        (self.output / 'actual-prefix.stderr.log').write_bytes(result.stderr)
        self.assertEqual(result.returncode, 0, result.stderr.decode(errors='replace'))

    def test_fixed_reader_refuses_destructive_dr_reset_halt_or_other_reads(self):
        class Connection:
            def getpeername(self): return ('127.0.0.1', 1234)
            def settimeout(self, value): pass
            def sendall(self, data): raise AssertionError('forbidden socket write')
        reader = hil.FixedReader(Connection(), self.plan)
        for request in ('reset run', 'halt', 'mww 0x20000000 0', 'read_memory 0x40004404 32 1'):
            with self.subTest(request=request), self.assertRaises(ValueError):
                reader._exchange(request)

    def test_actual_cli_conflicts_missing_options_and_default_role_rejection(self):
        path = ROOT / 'scripts/test/run_mpu_hil.ps1'
        prefix = ("$ErrorActionPreference='Stop'; function global:probe-rs { throw 'DEVICE_FORBIDDEN' }; "
                  f"& '{path}' -BuildMeta '{self.tools.build_meta}' -Port COM6 -Probe OFFLINE -ConfirmF411 -MotionDisconnected ")
        flags = ('-StartupProbe', '-ContextProbe', '-ReferenceFaultProbe', '-AppIsolationProbe',
                 '-ReferenceResourceObservation', '-ResourceBudgetEvidence BAD', '-ResourceEvidence BAD',
                 '-ReferenceReadDiagnostic', '-ReferenceRxErrors', '-ReferenceRxLatency', '-FailureEvidence BAD',
                 '-TimingCalibration', '-TimingMetrics', '-TimingBudgetEvidence BAD', '-TargetConnectDiagnostic',
                 '-TimingMetricsLoad normal', '-TimingProbe', '-TimingReadDiagnostic',
                 '-TimingBoundary reset', '-TimingProtocol endpoint-v2')
        cases = [(f'-UartDeadlineProbe -UartResourceEvidence BAD {flag}', 'cannot be combined') for flag in flags]
        cases += [('-UartDeadlineProbe', 'requires explicit UartResourceEvidence'),
                  ('-UartResourceEvidence BAD', 'requires explicit UartResourceEvidence'),
                  ('-UartDeadlineProbe -UartResourceEvidence BAD', 'requires explicit OpenOcd'),
                  ('', 'Only dedicated F411 MPU fixtures may be flashed')]
        for index, (flags, message) in enumerate(cases):
            source = prefix + flags
            command = [str(self.tools.powershell), '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-EncodedCommand',
                       base64.b64encode(source.encode('utf-16le')).decode()]
            result = subprocess.run(command, cwd=ROOT, capture_output=True, timeout=30,
                                    creationflags=subprocess.CREATE_NO_WINDOW)
            (self.output / f'cli-{index}.stdout.log').write_bytes(result.stdout)
            (self.output / f'cli-{index}.stderr.log').write_bytes(result.stderr)
            text = (result.stdout + result.stderr).decode(errors='replace')
            with self.subTest(flags=flags):
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(message, text)
                self.assertNotIn('DEVICE_FORBIDDEN', text)

    def test_sequence_failure_stops_without_retry(self):
        stages = ('preflight', 'identify', 'flash', 'readback', 'reset', 'observe')
        for broken in stages:
            calls, backend = [], SimpleNamespace()
            for stage in stages:
                def call(stage=stage):
                    calls.append(stage)
                    if stage == broken: raise ValueError(stage)
                setattr(backend, stage, call)
            with self.assertRaises(ValueError):
                hil.common.sequence(backend, True, True)
            self.assertEqual(calls, list(stages[:stages.index(broken) + 1]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta', 'uart-resource-evidence', 'openocd', 'openocd-scripts', 'probe-rs', 'powershell'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    run = ROOT / 'runs/uart-deadline-hil-tests' / (datetime.now().strftime('%Y%m%d-%H%M%S-') + uuid4().hex[:6])
    run.mkdir(parents=True)
    error, success, count, inputs = None, False, 0, {}
    try:
        Tests.plan = hil.image.prepare(args.build_meta, ROOT)
        hil.clock.require(Tests.plan['inspection']['case'] in hil.image.CASES,
                          'this owned-input suite requires an actual native UART case')
        inputs.update(Tests.plan['inputs'])
        Tests.tools = SimpleNamespace(**vars(args), probe='0483:374b:02290191523200213638414B', port='COM6')
        Tests.output = run
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(Tests)
        count = suite.countTestCases()
        with (run / 'unittest.log').open('x', encoding='utf-8') as stream:
            result = unittest.TextTestRunner(stream=stream, verbosity=2).run(suite)
        success = result.wasSuccessful()
    except Exception as failure:
        error = repr(failure)
    finally:
        for name in ('scripts/test/run_uart_deadline_hil_tests.py', 'scripts/lib/uart_deadline_probe_hil.py',
                     'scripts/lib/app_isolation_hil.py', 'scripts/lib/app_isolation_serial.ps1',
                     'scripts/lib/uart_deadline_input.ps1', 'scripts/lib/uart_deadline_probe_observation.py',
                     'scripts/test/run_uart_deadline_observation_tests.py', 'scripts/test/run_mpu_hil.ps1'):
            inputs[name] = hil.image.sha((ROOT / name).read_bytes())
        inputs[args.uart_resource_evidence.resolve().relative_to(ROOT).as_posix()] = hil.image.sha(args.uart_resource_evidence.read_bytes())
        for name in ('serial.capture.bin', 'serial.result.json', 'plan.json', 'result.json'):
            relative = FAILED_CAPTURE + '/' + name
            inputs[relative] = hil.image.sha((ROOT / relative).read_bytes())
        for name, digest in inputs.items():
            path = ROOT / name
            assert hil.image.sha(path.read_bytes()) == digest, name
            target = run / 'inputs' / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(path.read_bytes())
        save(run / 'result.json', dict(status='passed' if success and error is None else 'failed', error=error,
            tests=count, inputs=inputs, hardware_access=False, physical_verified=False, complete_goal=False))
        print('Artifacts:', run)
    return 0 if success and error is None else 2


if __name__ == '__main__':
    raise SystemExit(main())
