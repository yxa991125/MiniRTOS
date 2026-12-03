"""Offline CTS formal wiring, serial ledger and actual capture-method checks."""
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
sys.path.insert(0, str(ROOT/'scripts/test'))
import reference_cts_hil as h
import reference_cts as c
import reference_cts_transaction as t
from run_reference_cts_transaction_tests import Target, LAYOUT, TOKEN

RUN = ROOT/'runs/reference-cts-hil-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
BUILD = ROOT/'runs/build/20261103_183708_d6db81_f411-nucleo_release_protected-reference'
SOURCE = ROOT/'runs/mpu-reference-backpressure-hil/20261110-083429-b907d5/load/ordinary'
ARGS = SimpleNamespace(cts_log_saturation=True, debug_tx_pause=False, debug_backpressure_stimulus=False,
    build_meta=BUILD/'build_meta.json', resource_budget=ROOT/'runs/mpu-cts-stimulus-budget/20261110-v1/evidence/normal-budget.json',
    resource_evidence=ROOT/'runs/mpu-cts-stimulus-budget/20261110-v1/evidence/fresh-release-evidence.json',
    powershell=Path(shutil.which('powershell')), probe_rs=Path(shutil.which('probe-rs')),
    openocd=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe'),
    openocd_scripts=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts'),
    probe='0483:374b:02290191523200213638414B', port='not-opened')
PLAN = None


def write(path, value):
    path.write_text(json.dumps(value), encoding='utf-8')


class Tests(unittest.TestCase):
    def setUp(self):
        self.folder = RUN/self._testMethodName
        self.folder.mkdir()

    def backend(self):
        backend = h.Backend(ARGS, self.folder)
        backend.plan = deepcopy(PLAN)
        backend.token = TOKEN
        return backend

    def fixture(self):
        folder = self.folder/'synthetic-load'
        folder.mkdir()
        for name in ('summary.json', 'soak_meta.json', 'pressure_bursts.jsonl', 'serial.jsonl', 'stat_frames.jsonl'):
            shutil.copyfile(SOURCE/name, folder/name)
        for name in ('summary.json', 'soak_meta.json'):
            value = h.read(folder/name)
            value['cts_log_saturation_requested'] = True
            write(folder/name, value)
        bursts = [json.loads(line) for line in (folder/'pressure_bursts.jsonl').read_text(encoding='utf-8-sig').splitlines()]
        ready = bursts[0]['completed_ms']
        for row in bursts[1:]:
            for key in ('start_ms', 'deadline_ms', 'completed_ms'):
                row[key] += 50000
        (folder/'pressure_bursts.jsonl').write_text(''.join(json.dumps(row)+'\n' for row in bursts), encoding='utf-8')
        journal = [json.loads(line) for line in (folder/'serial.jsonl').read_text(encoding='utf-8-sig').splitlines()]
        insert = [i for i, row in enumerate(journal) if row.get('phase') == 'pressure-tx-attempt'][1]
        journal[insert:insert] = [dict(phase=phase, endpoint='app', text=TOKEN, encoding='ascii') for phase in ('cts-ready', 'cts-released')]
        (folder/'serial.jsonl').write_text(''.join(json.dumps(row)+'\n' for row in journal), encoding='utf-8')
        gate = self.folder/'cts.released'
        gate.write_text('reference-cts-released-v1|'+TOKEN+'\n', encoding='ascii')
        Path(str(gate)+'.ready').write_text('reference-cts-ready-v1|'+TOKEN+'\n', encoding='ascii')
        receipt = dict(protocol='reference-cts-phase-v2', gate_token=TOKEN, ready_ms=ready, released_ms=ready+50000,
            hold_requested_ms=50000, release_deadline_ms=55000, after_completed_bursts=1, next_burst_index=2,
            outstanding_requests=0, input_bytes_during_hold=0, reply_deadline_ms=3000, retries=0, performance_sample=False)
        write(folder/'cts-phase.json', receipt)
        return folder, gate, receipt, journal

    def test_actual_prepare_and_explicit_load_preserve_original_limits(self):
        self.assertEqual((PLAN['profile'], PLAN['firmware_sha256'], PLAN['cts_hold_seconds']), ('release', c.ELF_SHA256, 50))
        self.assertEqual(PLAN['cts_release_gate_seconds'], 55)
        self.assertEqual(PLAN['layout']['ticks'], t.TICKS)
        self.assertEqual(PLAN['cts_idle_site']['pc'], t.IDLE_SITE)
        self.assertEqual(PLAN['cts_idle_site']['wait_ms'], 1000)
        self.assertEqual(PLAN['fixture_protocol'], 'reference-cts-full-hil-v3')
        command = h.Load(self.backend()).command()
        self.assertIn('-CtsLogSaturation', command)
        self.assertNotIn('-DebugTxPause', command)
        self.assertNotIn('-DebugBackpressureStimulus', command)
        for name, value in (('-DurationSec', '60'), ('-RetryLimit', '0'), ('-ReadSliceMs', '1800'), ('-Baud', '115200')):
            self.assertEqual(command[command.index(name)+1], value)
        self.assertEqual(h.Load(self.backend()).specification()['availability_injection']['reply_deadline_ms'], 3000)

    def test_synthetic_complete_phase_uses_actual_raw_structure(self):
        folder, gate, receipt, _ = self.fixture()
        self.assertEqual(h.validate_phase(folder, gate, TOKEN), receipt)

    def test_phase_counts_deadlines_and_gate_token_cannot_be_weakened(self):
        folder, gate, receipt, _ = self.fixture()
        for key, value in (('reply_deadline_ms', 4000), ('input_bytes_during_hold', 1), ('outstanding_requests', 1),
                ('retries', True), ('ready_ms', 1.0), ('released_ms', receipt['ready_ms']+49999),
                ('released_ms', receipt['ready_ms']+55000), ('gate_token', '0'*32),
                ('protocol', 'reference-cts-phase-v1'), ('hold_requested_ms', 30000),
                ('release_deadline_ms', 45000)):
            write(folder/'cts-phase.json', dict(receipt, **{key:value}))
            with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                h.validate_phase(folder, gate, TOKEN)

    def test_extra_submission_during_hold_and_duplicate_receipts_rejected(self):
        folder, gate, _, journal = self.fixture()
        at = next(i for i, row in enumerate(journal) if row.get('phase') == 'cts-ready')
        for extra in (dict(phase='pressure-tx-written'), dict(phase='tx-attempt'), journal[at]):
            changed = deepcopy(journal)
            changed.insert(at+1, extra)
            (folder/'serial.jsonl').write_text(''.join(json.dumps(row)+'\n' for row in changed), encoding='utf-8')
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                h.validate_phase(folder, gate, TOKEN)

    def test_short_after_frames_stale_heartbeat_and_missing_feed_progress_rejected(self):
        folder, gate, _, _ = self.fixture()
        frames = [json.loads(line) for line in (folder/'stat_frames.jsonl').read_text(encoding='utf-8-sig').splitlines()]
        for kind in ('short', 'stale', 'feeds', 'pid'):
            changed = deepcopy(frames)
            if kind == 'short':
                changed = changed[:4]
            elif kind == 'stale':
                changed[4]['Tasks']['health']['stale'] = True
            elif kind == 'feeds':
                changed[4]['Header']['feeds'] = changed[3]['Header']['feeds']
            else:
                changed[4]['Tasks']['rx']['pid'] = 7
            (folder/'stat_frames.jsonl').write_text(''.join(json.dumps(row)+'\n' for row in changed), encoding='utf-8')
            with self.subTest(kind=kind), self.assertRaises(ValueError):
                h.validate_phase(folder, gate, TOKEN)

    def test_reader_records_raw_framing_and_never_replays(self):
        class Socket:
            def __init__(self):
                self.sent = []
            def getpeername(self): return ('127.0.0.1', 12345)
            def settimeout(self, value): pass
            def sendall(self, value): self.sent.append(value)
            def recv(self, maximum): return b'bounded-reply\x1a'
        backend = self.backend()
        sock = Socket()
        reader = h.Reader(sock, backend)
        self.assertEqual(reader.exchange('query', 'fixed-command'), 'bounded-reply')
        with self.assertRaises(ValueError):
            reader.exchange('query', 'fixed-command')
        self.assertEqual(len(sock.sent), 1)
        self.assertEqual((self.folder/'query.response.bin').read_bytes(), b'bounded-reply\x1a')

    def test_actual_capture_method_restores_before_publishing_gate(self):
        backend = self.backend()
        target = Target(self.folder)
        events = []
        class Clock:
            n = 0
            def monotonic(self):
                self.n += 1
                return self.n
            def sleep(self, seconds): self.n += seconds
        class Process:
            def poll(self): return None
        class Load:
            def __init__(self, owner):
                self.owner, self.completed, self.failure, self.closed = owner, None, None, False
                self.process = Process()
                self.directory = owner.run/'load/ordinary'
                self.directory.mkdir(parents=True)
                self.completed_in_capture = False
            def start(self): pass
            def wait_for_burst(self): pass
            def wait_ready(self):
                Path(str(self.owner.gate)+'.ready').write_text('reference-cts-ready-v1|'+TOKEN+'\n', encoding='ascii')
            def check(self):
                if self.owner.gate.exists():
                    assert target.registers['cr3'] == ORIGINAL_CR3
                    assert target.debug['freeze'] == target.debug['dhcsr'] == 0
                    self.completed = dict(synthetic_only=True, observed=True)
            def close(self): self.closed = True
        class Reader:
            def exchange(self, name, script):
                if name == 'cts-finish': target.held()
                return target.evaluate(name, script)
        ORIGINAL_CR3 = 1
        with patch.object(h, 'Load', Load), patch.object(h, 'time', Clock()):
            name, result = backend.capture(Reader(), events.append, False)
        self.assertEqual(name, 'cts-observation.json')
        self.assertEqual(result['diagnostic_drop_delta'], 7)
        self.assertTrue(backend.restored)
        self.assertTrue(result['serial_deadlines_unchanged'])
        self.assertFalse(result['continuous_requests_during_hold_proven'])
        write(self.folder/'synthetic-capture-result.json', dict(synthetic_only=True, hardware_access=False, value=result))

    def test_formal_option_guards_stop_before_device_setup(self):
        base = [str(ARGS.powershell), '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File',
                str(ROOT/'scripts/test/run_mpu_hil.ps1'), '-BuildMeta', 'not-used', '-Port', 'not-opened',
                '-Probe', ARGS.probe, '-CtsLogSaturation']
        for index, options in enumerate(([], ['-ReferenceBackpressureObservation', '-DebugTxPause'],
                ['-ReferenceBackpressureObservation', '-DebugBackpressureStimulus'], ['-ReferenceEntryObservation'])):
            result = subprocess.run(base+options, capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
            (self.folder/('%d.stdout.log' % index)).write_bytes(result.stdout)
            (self.folder/('%d.stderr.log' % index)).write_bytes(result.stderr)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b'CtsLogSaturation requires', result.stdout+result.stderr)

    def test_external_cleanup_requires_stopped_observer_and_exact_owner(self):
        backend = self.backend()
        target = Target(self.folder)
        backend.query = target.query()
        t.parse_phase(target.evaluate('arm', t.arm_script(backend.query, TOKEN, target.owner, LAYOUT)), 'arm')
        count = target.write_count
        with self.assertRaises(ValueError):
            backend.emergency_cleanup()
        self.assertEqual(target.write_count, count)
        write(self.folder/'observer.result.json', dict(owned_process_stopped=True))
        original = target.owner.read_text(encoding='ascii')
        target.owner.write_text('foreign\n', encoding='ascii')
        with self.assertRaises(ValueError):
            backend.emergency_cleanup()
        self.assertEqual(target.write_count, count)
        target.owner.write_text(original, encoding='ascii')
        backend.process_tree_unknown = True
        with self.assertRaises(ValueError):
            backend.emergency_cleanup()
        self.assertEqual(target.write_count, count)
        backend.process_tree_unknown = False
        echoes = []
        target.interpreter.createcommand('echo', lambda value: echoes.append(value) or '')
        target.interpreter.createcommand('shutdown', lambda: '')
        def invoke(name, arguments, limit):
            self.assertEqual((name, limit), ('cts-failure-cleanup', 15))
            script = Path(arguments[-1]).read_text(encoding='ascii')
            target.evaluate('external-cleanup', script[script.index(t.PRELUDE):])
            return '\n'.join(echoes), ''
        backend.invoke = invoke
        backend.emergency_cleanup()
        self.assertEqual(target.registers['cr3'], 1)
        self.assertEqual((target.debug['freeze'], target.debug['dhcsr']), (0, 0))
        self.assertTrue(backend.restored)
        self.assertFalse(backend.gate.exists())
        self.assertEqual(backend.board_state, 'CTS-test-failed-cleaned-resumed-no-acceptance')

    def test_post_readback_waits_for_owned_observer_termination(self):
        backend = self.backend()
        backend.restored = True
        backend.data = (BUILD/'CortexOS.elf').read_bytes()
        with self.assertRaises(ValueError):
            backend.post_readback()
        write(self.folder/'observer.result.json', dict(owned_process_stopped=True))
        calls = []
        def readback(inner):
            self.assertEqual(inner.data, backend.data)
            self.assertEqual(inner.run, self.folder/'post-readback')
            calls.append(inner)
        with patch.object(h.common.Backend, 'readback', readback):
            backend.post_readback()
        self.assertEqual(len(calls), 1)
        self.assertIn('post-Flash-matched', backend.board_state)

    def test_warm_smoke_delegates_to_formal_entry_without_flash_or_reset(self):
        backend = self.backend()
        source = ROOT/'runs/smoke/20261110_083833_bcb051_f411-nucleo'
        calls = []
        def invoke(name, arguments, limit):
            self.assertEqual((name, limit), ('cts-warm-smoke', 60))
            self.assertIn(ROOT/'scripts/test/run_app_smoke.ps1', arguments)
            self.assertNotIn('-Flash', arguments)
            self.assertNotIn('-ResetBeforeCapture', arguments)
            self.assertEqual(arguments[arguments.index('-ReadTimeoutMs')+1], '3000')
            calls.append(arguments)
            return 'smoke ok: '+str(source)+'\n', ''
        backend.invoke = invoke
        backend.warm_smoke()
        self.assertEqual(len(calls), 1)
        self.assertTrue((self.folder/'warm-smoke-association.json').is_file())
        self.assertIn('warm-smoke-passed', backend.board_state)


def main():
    global PLAN
    RUN.mkdir(parents=True)
    PLAN = h.prepare(ARGS)
    write(RUN/'plan.json', PLAN)
    names = {Path(__file__).resolve(), ROOT/'scripts/test/run_mpu_hil.ps1', ROOT/'scripts/lib/app_pressure.ps1',
        ROOT/'scripts/test/soak_default_app.ps1', ROOT/'scripts/lib/reference_cts.py',
        ROOT/'scripts/lib/reference_cts_transaction.py', ROOT/'scripts/lib/reference_cts_hil.py'}
    for module in tuple(sys.modules.values()):
        source = getattr(module, '__file__', None)
        if source:
            path = Path(source).resolve()
            if path.is_relative_to(ROOT/'scripts') and path.suffix == '.py': names.add(path)
    inputs = {}
    for path in names:
        name = path.relative_to(ROOT).as_posix()
        data = path.read_bytes()
        inputs[name] = hashlib.sha256(data).hexdigest().upper()
        destination = RUN/'inputs'/name
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
    with (RUN/'tests.log').open('x', encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    payload = dict(passed=result.wasSuccessful(), tests=result.testsRun, errors=len(result.errors), failures=len(result.failures),
        inputs=inputs, synthetic_only=True, hardware_access=False, CPU_runs=0, hardware_entry_ready=False,
        complete_goal=False, finished_utc=datetime.now(timezone.utc).isoformat())
    write(RUN/'result.json', payload)
    print(json.dumps({k:v for k,v in payload.items() if k != 'inputs'}, indent=2))
    print('Artifacts:', RUN)
    return 0 if result.wasSuccessful() else 1


if __name__ == '__main__':
    raise SystemExit(main())
