"""Offline admission, transport and orchestration controls; never opens hardware."""
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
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
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import reference_watchdog_hil as h

BUILD = ROOT / 'runs/build/20261103_183708_d6db81_f411-nucleo_release_protected-reference'
RUN = ROOT / 'runs/reference-watchdog-hil-tests' / (datetime.now().strftime('%Y%m%d-%H%M%S-') + uuid4().hex[:6])
CASE = 'member-heartbeat-loss'


class Process:
    def __init__(self, code=None): self.code = code
    def poll(self): return self.code


class Socket:
    def __init__(self, replies, peer='127.0.0.1'):
        self.replies = iter(replies); self.sent = []; self.peer = peer
    def getpeername(self): return self.peer, 12345
    def settimeout(self, value): self.timeout = value
    def sendall(self, data): self.sent.append(data)
    def recv(self, size):
        item = next(self.replies, b'')
        if isinstance(item, Exception): raise item
        return item


class Sequence:
    def __init__(self, fail=None, serial=True, loss=True, reset=True):
        self.events = []; self.fail = fail; self.pins = {}
        self.serial = SimpleNamespace(close=lambda: self.step('serial-close') or dict(serial_verified=serial))
        self.result = dict(loss_stop_observed=loss, IWDG_reset_reason_observed=reset)
    def step(self, name):
        self.events.append(name)
        if name == self.fail: raise ValueError('synthetic ' + name)
    def preflight(self): self.step('preflight')
    def identify(self): self.step('identify')
    def precondition(self, name): self.step(name)
    def readback_stage(self, name): self.step(name)
    def reset(self): self.step('reset')
    def observe(self): self.step('observe'); return self.result
    def warm_smoke(self): self.step('warm-smoke')


class Tests(unittest.TestCase):
    def folder(self):
        path = RUN / ('case-' + uuid4().hex[:8]); path.mkdir(parents=True); return path

    def backend(self):
        return h.Backend(SimpleNamespace(), self.folder())

    def reader(self, replies, peer='127.0.0.1'):
        b = SimpleNamespace(observer_process=Process(), serial=SimpleNamespace(process=Process()),
                            run=self.folder(), stimulus_script='fixed owned transaction')
        sock = Socket(replies, peer)
        return h.Reader(sock, b), b, sock

    def test_actual_release_receipt_and_complete_compiled_inputs(self):
        plan = h.prepare(BUILD / 'build_meta.json', CASE)
        self.assertEqual(plan['firmware_sha256'], h.w.ELF_SHA256)
        self.assertFalse(plan['flashed'])
        self.assertEqual(plan['serial_hard_seconds'], 90)
        self.assertIn((BUILD / 'CortexOS.map').relative_to(ROOT).as_posix(), plan['inputs'])
        self.assertTrue(set(plan['inputs']).issuperset({'crates/cortexos-core/src/task/scheduler.rs', 'scripts/test/run_mpu_hil.ps1'}))
        (RUN / 'actual-plan.json').write_text(json.dumps(plan, indent=2), encoding='utf-8')

    def test_invalid_case_fails_before_reading_receipt(self):
        with self.assertRaises(ValueError): h.prepare(ROOT / 'absent.json', 'other')

    def test_formal_preflight_captures_tools_without_identifying_devices(self):
        args = SimpleNamespace(build_meta=BUILD / 'build_meta.json', watchdog_loss='health-worker-stall',
            openocd=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe'),
            openocd_scripts=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts'),
            probe_rs=Path('C:/Users/XueAng/.cargo/bin/probe-rs.exe'),
            powershell=Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'),
            probe='0483:374b:02290191523200213638414B', port='COM6')
        b = h.Backend(args, self.folder()); b.preflight()
        self.assertFalse(b.hardware_access)
        self.assertEqual(b.plan['case'], 'health-worker-stall')
        self.assertEqual(b.data, (BUILD / 'CortexOS.elf').read_bytes())
        self.assertTrue((b.run / 'inputs.json').is_file())

    def test_precondition_fixed_output_and_foreign_debug_state(self):
        b = self.backend(); b.args = SimpleNamespace(probe='0483:374b:02290191523200213638414B',
            openocd='not-opened', openocd_scripts='not-opened')
        good = [1, 0, 0, 0, 0, 608] + [0] * 6 + [32]
        cases = [('good', good, False), ('halt', [1 | (1 << 17)] + good[1:], True),
                 ('freeze', good[:2] + [0x1800] + good[3:], True),
                 ('comparator', good[:6] + [1] + good[7:], True),
                 ('hardware-watchdog', good[:-1] + [0], True)]
        for name, words, reject in cases:
            b.invoke = lambda *args: ('WATCHDOG_PRECONDITION=' + ' '.join(map(str, words)), '')
            if reject:
                with self.subTest(case=name), self.assertRaises(ValueError): b.precondition(name)
            else: b.precondition(name)
        b.invoke = lambda *args: ('WATCHDOG_PRECONDITION=1\nWATCHDOG_PRECONDITION=1', '')
        with self.assertRaises(ValueError): b.precondition('duplicate')

    def test_receipt_mismatch_refused_before_geometry_or_hardware(self):
        path = BUILD / 'build_meta.json'
        original = path.read_bytes(); meta = json.loads(original)
        for key, value in [('status', 'failed'), ('runnable', False), ('profile', 'debug'),
                           ('board', 'other'), ('fault_case', 'fixture'), ('exit_code', False),
                           ('snapshot', str(ROOT / 'other.elf'))]:
            bad = deepcopy(meta); bad[key] = value
            native_read = Path.read_bytes
            def patched_read(p):
                return json.dumps(bad).encode() if p == path else native_read(p)
            with self.subTest(key=key), patch.object(Path, 'read_bytes', patched_read), self.assertRaises(ValueError):
                h.prepare(path, CASE)

    def test_flash_is_unconditionally_forbidden(self):
        with self.assertRaisesRegex(ValueError, 'never flashes'): self.backend().flash()

    def test_reset_clears_only_known_debug_sticky_reason_before_resume(self):
        script = h.reset_script('0483:374b:02290191523200213638414B', 0x20020000, 0x08000101)
        self.assertEqual(script.count('mww 0xE000ED30 $dfsr'), 1)
        self.assertIn('($dfsr & 0xFFFFFFF4) != 0', script)
        self.assertEqual([n for n in range(32) if n & 0xFFFFFFF4 == 0], [0, 1, 2, 3, 8, 9, 10, 11])
        self.assertLess(script.index('mww 0xE000ED30 $dfsr'), script.index('\nresume\n'))
        for forbidden in ('mww 0xE000ED28', 'mww 0xE000ED2C', 'flash write', 'option_write'):
            self.assertNotIn(forbidden, script)

    def test_original_failure_still_fails_without_loss_or_IWDG(self):
        run = ROOT / 'runs/mpu-reference-watchdog-hil/20261110-144254-2d3821'
        response = (run / 'transaction.response.bin').read_bytes().removesuffix(b'\x1a').decode('ascii')
        self.assertIn('WD_STATUS=failed\nWD_ERROR=Fixed identity or core state differs: dfsr\n', response)
        self.assertIn('WD_CLEANUP=restored-resumed', response)
        self.assertNotIn('WD_EDIT=', response)
        with self.assertRaisesRegex(ValueError, 'incomplete IWDG/recovery serial evidence'):
            h.observation.validate_serial((run / 'serial.capture.bin').read_bytes(),
                dict(boot_vectors_line='VEC PendSV=0x08018c39 SysTick=0x0800021b'))

    def test_sequence_order_and_no_extra_reset_or_flash(self):
        b = Sequence(); result, serial = h.sequence(b, True, True)
        self.assertTrue(result['loss_stop_observed'] and serial['serial_verified'])
        self.assertEqual(b.events, ['preflight', 'identify', 'before-precondition', 'before-readback',
                                   'reset', 'observe', 'serial-close', 'after-precondition', 'after-readback', 'warm-smoke'])

    def test_no_device_stage_without_existing_authorization(self):
        for flags in ((False, True), (True, False), (1, True)):
            b = Sequence()
            with self.assertRaises(ValueError): h.sequence(b, *flags)
            self.assertEqual(b.events, [])

    def test_each_failed_stage_stops_without_replay(self):
        expected = Sequence(); h.sequence(expected, True, True)
        for name in expected.events:
            b = Sequence(fail=name)
            with self.subTest(stage=name), self.assertRaises(ValueError): h.sequence(b, True, True)
            self.assertEqual(b.events, expected.events[:expected.events.index(name) + 1])

    def test_missing_loss_reset_or_serial_cannot_become_acceptance(self):
        for option in ('serial', 'loss', 'reset'):
            b = Sequence(**{option: False})
            with self.subTest(option=option), self.assertRaises(ValueError): h.sequence(b, True, True)
            self.assertEqual(b.events[-1], 'serial-close')

    def test_source_changed_before_acceptance_refused(self):
        path = self.folder() / 'input.bin'; path.write_bytes(b'changed')
        b = Sequence(); b.pins[str(path)] = hashlib.sha256(b'original').hexdigest().upper()
        with self.assertRaisesRegex(ValueError, 'source changed'): h.sequence(b, True, True)

    def test_cleanup_requires_actual_original_process_terminal(self):
        b = self.backend(); b.observer_process = Process()
        with self.assertRaisesRegex(ValueError, 'authoritatively terminal'): b.cleanup_transaction()
        b.observer_process = None
        with self.assertRaisesRegex(ValueError, 'authoritatively terminal'): b.cleanup_transaction()

    def test_reader_fixed_observation_and_liveness(self):
        reader, b, sock = self.reader([b'1 2\x1a'])
        self.assertEqual(reader.read_observation(), b'1 2')
        self.assertEqual(sock.sent, [h.observation.command().encode('ascii') + b'\x1a'])
        for proc in (b.observer_process, b.serial.process):
            proc.code = 0
            with self.assertRaises(ValueError): reader.read_observation()
            self.assertEqual(len(sock.sent), 1); proc.code = None

    def test_reader_nonloopback_refused(self):
        with self.assertRaises(ValueError): self.reader([], peer='192.0.2.1')

    def test_transaction_once_and_raw_receipt_retained(self):
        reader, b, sock = self.reader([b'WD_', b'STATUS=ok\x1a'])
        self.assertEqual(reader.transact(), 'WD_STATUS=ok')
        with self.assertRaises(ValueError): reader.transact()
        self.assertEqual(len(sock.sent), 1)
        self.assertEqual((b.run / 'transaction.response.bin').read_bytes(), b'WD_STATUS=ok\x1a')

    def test_transaction_bad_transport_no_retry_and_raw_prefix_kept(self):
        for replies in ([b''], [b'a\x1ab'], [b'a\x1a\x1a'], [b'\xff\x1a'], [b'a' * 16386],
                        [b'partial', TimeoutError('synthetic timeout')]):
            reader, b, sock = self.reader(replies)
            with self.subTest(replies=str(replies)[:40]), self.assertRaises((ValueError, OSError)): reader.transact()
            self.assertTrue(reader.failed)
            with self.assertRaises(ValueError): reader.transact()
            self.assertEqual(len(sock.sent), 1)
            self.assertTrue((b.run / 'transaction.response.bin').exists())

    def test_wrapper_exclusive_options_and_explicit_forwarding(self):
        # Record-Args is a local function. It never invokes Python or any device tool.
        script = """param([string]$Entry,[string]$Receipt,[string]$Record,[int]$Variant)
function Record-Args { $args | ConvertTo-Json | Set-Content -LiteralPath $Record -Encoding UTF8; $global:LASTEXITCODE=0 }
$p=@{BuildMeta=$Receipt;Port='COM6';Probe='0483:374b:02290191523200213638414B';ConfirmF411=$true;
 MotionDisconnected=$true;ReferenceWatchdogObservation=$true;WatchdogLoss='member-heartbeat-loss';
 Python='Record-Args';OpenOcd='not-opened';OpenOcdScripts='not-opened'}
switch($Variant) {
 1 {$p.WatchdogLoss='none'}
 2 {$p.TimingMetrics=$true}
 3 {$p.TimingProtocol='full-v1'}
 4 {$p.Remove('ReferenceWatchdogObservation')}
 5 {$p.Remove('OpenOcd')}
 6 {$p.WatchdogLoss='health-worker-stall'}
}
& $Entry @p
"""
        folder = self.folder(); launcher = folder / 'wrapper.ps1'; launcher.write_text(script, encoding='ascii')
        for variant in range(7):
            record = folder / ('args-%d.json' % variant)
            args = ['powershell', '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'RemoteSigned', '-File', str(launcher),
                    '-Entry', str(ROOT / 'scripts/test/run_mpu_hil.ps1'), '-Receipt', str(BUILD / 'build_meta.json'),
                    '-Record', str(record), '-Variant', str(variant)]
            result = subprocess.run(args, capture_output=True, timeout=30, creationflags=subprocess.CREATE_NO_WINDOW)
            (folder / ('wrapper-%d.stdout.log' % variant)).write_bytes(result.stdout)
            (folder / ('wrapper-%d.stderr.log' % variant)).write_bytes(result.stderr)
            self.assertEqual(result.returncode == 0, variant in (0, 6))
            self.assertEqual(record.exists(), variant in (0, 6))
            if record.exists():
                forwarded = json.loads(record.read_text(encoding='utf-8-sig'))
                self.assertEqual(forwarded[:2], ['-B', str(ROOT / 'scripts/lib/reference_watchdog_hil.py')])
                self.assertEqual(forwarded[forwarded.index('--watchdog-loss') + 1],
                                 CASE if variant == 0 else 'health-worker-stall')
                self.assertNotIn('--flash', forwarded)


def main():
    RUN.mkdir(parents=True)
    paths = {Path(__file__).resolve()}
    for module in tuple(sys.modules.values()):
        source = getattr(module, '__file__', None)
        if source and Path(source).resolve().is_relative_to(ROOT / 'scripts') and Path(source).suffix == '.py':
            paths.add(Path(source).resolve())
    paths.add(ROOT / 'scripts/test/run_mpu_hil.ps1')
    inputs = {}
    for path in paths:
        data = path.read_bytes(); name = path.relative_to(ROOT).as_posix()
        inputs[name] = hashlib.sha256(data).hexdigest().upper()
        dest = RUN / 'inputs' / name; dest.parent.mkdir(parents=True, exist_ok=True); dest.write_bytes(data)
    with (RUN / 'tests.log').open('x', encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    payload = dict(passed=result.wasSuccessful(), tests=result.testsRun, failures=len(result.failures), errors=len(result.errors),
                   inputs=inputs, hardware_access=False, CPU_runs=0, watchdog_reset_verified=False,
                   complete_goal=False, finished_utc=datetime.now(timezone.utc).isoformat())
    (RUN / 'result.json').write_text(json.dumps(payload, indent=2), encoding='utf-8')
    print(json.dumps({k:v for k,v in payload.items() if k != 'inputs'}, indent=2)); print('Artifacts:', RUN)
    return 0 if result.wasSuccessful() else 1


if __name__ == '__main__': raise SystemExit(main())
