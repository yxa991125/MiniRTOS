"""Offline formal TX-pause wiring, real Tcl recovery and load-ledger checks."""
import argparse
from datetime import datetime
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tkinter
from types import SimpleNamespace
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
sys.path.insert(0, str(ROOT/'scripts/test'))
import reference_backpressure_hil as h
import reference_backpressure_capture as capture
from run_reference_backpressure_hil_tests import Target as DebugTarget

READ = lambda p: json.loads(p.read_text(encoding='utf-8-sig'))
RUN = ROOT/'runs/reference-tx-pause-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
PLAN = None
LEGACY_PLAN = ROOT/'runs/reference-tx-pause-tests/20261101-171022-772cc4/plan.json'
ARGS = SimpleNamespace(
    build_meta=ROOT/'runs/build/20261101_141339_ccbebe_f411-nucleo_debug_protected-reference/build_meta.json',
    resource_budget=ROOT/'runs/mpu-current-resource-admission/20261101-v1/normal-budget.json',
    resource_evidence=ROOT/'runs/mpu-current-resource-admission/20261101-v1/debug-evidence.json',
    debug_tx_pause=True, debug_backpressure_stimulus=False,
    powershell=Path(shutil.which('powershell')), probe_rs=Path(shutil.which('probe-rs')),
    port='not-opened', probe='0483:374b:02290191523200213638414B',
    openocd=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe'),
    openocd_scripts=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts'))


class Target(DebugTarget):
    def __init__(self, *args, irq=(0x80000001, 0x140), **kwargs):
        super().__init__(*args, **kwargs)
        self.irq = list(irq)

    def read(self, address, width, count):
        if int(address, 0) in (0xe000e100, 0xe000e104):
            offset = (int(address, 0)-0xe000e100)//4
            if width != '32' or count not in ('1', '2') or offset+int(count) > 2:
                raise tkinter.TclError('unexpected IRQ read')
            return tuple(self.irq[offset:offset+int(count)])
        return super().read(address, width, count)

    def write(self, address, value):
        if int(address, 0) == 0xe000e100:
            if int(value, 0) != 0x40:
                raise tkinter.TclError('unowned IRQ write')
            self.calls.append(('irq-restore',))
            self.inject('irq-restore')
            self.irq[0] |= 0x40
            return ''
        return super().write(address, value)

    def resume(self):
        if self.irq != [0x80000041, 0x140]:
            raise tkinter.TclError('IRQ must be restored before resume')
        return super().resume()


class Tests(unittest.TestCase):
    def setUp(self):
        self.folder = RUN/self._testMethodName
        self.folder.mkdir()

    def backend(self, folder=None):
        backend = h.Backend(ARGS, folder or self.folder)
        backend.plan = PLAN
        return backend

    def test_current_explicit_plan_preserves_original_limits(self):
        self.assertTrue(PLAN['debug_tx_pause'])
        self.assertFalse(PLAN['debug_backpressure_stimulus'])
        self.assertEqual(PLAN['firmware_sha256'], READ(ARGS.build_meta)['firmware_sha256'])
        self.assertIn(PLAN['firmware_sha256'], capture.TX_PAUSE_IMAGES)
        msp=7848 if PLAN['firmware_sha256']=='569F04B67AEA644C69D243136AFD3BBD3F4CB1D55368B69D747BF1F978DB5D3C' else 7824
        self.assertEqual((PLAN['msp_static_bound'], PLAN['tx_psp_static_bound']), (msp, 1688))
        backend = self.backend()
        load = h.Load(backend)
        spec = load.specification()['availability_injection']
        self.assertEqual((spec['commands'], spec['input_bytes'], spec['writes_added']), (4, 20, 0))
        self.assertEqual((spec['reply_deadline_ms'], spec['breakpoint_deadline_ms']), (3000, 10000))
        command = load.command()
        self.assertIn('-DebugTxPause', command)
        self.assertNotIn('-DebugBackpressureStimulus', command)
        self.assertEqual(command[command.index('-TxPauseToken')+1], backend.arm_gate['token'])
        self.assertEqual(Path(backend.arm_gate['path']).name, 'debug-tx-pause.armed')
        backend.plan = dict(PLAN, debug_tx_pause=False)
        self.assertNotIn('-DebugTxPause', h.Load(backend).command())
        self.assertNotIn('0xE000E180', capture.command(PLAN['event']))

    def cleanup_case(self, folder, *, irq=(0x80000001, 0x140), halted=True, token=None, failure=None, receipt=True):
        target = Target(PLAN['event'], freeze=0x1800, halted=halted, irq=irq, failure=failure)
        pc = PLAN['event']['trigger']['breakpoint_pc']
        target.comparators[0] = (pc & 0x1ffffffc) | 1 | (0x80000000 if pc & 2 else 0x40000000)
        target.fpb |= 1
        target.tcl.createcommand('shutdown', lambda: '')
        class Backend(h.Backend):
            def invoke(self, name, arguments, timeout):
                script = (self.run/'failure-cleanup.tcl').read_text(encoding='ascii')
                try:
                    target.tcl.eval(script[script.index('set expected'):])
                finally:
                    (self.run/'simulated-echoes.txt').write_text('\n'.join(target.echoes), encoding='ascii')
                return '\n'.join(target.echoes), ''
        backend = Backend(ARGS, folder)
        backend.plan = PLAN
        if receipt:
            Path(backend.arm_gate['path']).with_suffix('.owned').write_text(
                'debug-tx-pause-v1|%s|80000041|00000140|00000260\n' % (token or backend.arm_gate['token']), encoding='ascii')
        return backend, target

    def test_external_cleanup_survives_loss_of_transport_and_log_tail(self):
        for label, irq, halted in (
                ('before-disable', (0x80000041, 0x140), True),
                ('after-disable', (0x80000001, 0x140), True),
                ('already-restored', (0x80000041, 0x140), True),
                ('running-timeout', (0x80000001, 0x140), False)):
            folder = self.folder/label
            folder.mkdir()
            backend, target = self.cleanup_case(folder, irq=irq, halted=halted)
            backend.emergency_cleanup()
            self.assertEqual(target.irq, [0x80000041, 0x140])
            self.assertEqual((target.freeze, target.comparators, target.halted), (0, [0]*6, False))
            self.assertEqual(backend.board_state, 'event-failed-cleaned-resumed-no-acceptance')
            self.assertEqual(sum(c[0] == 'resume' for c in target.calls), int(halted))

    def test_external_cleanup_rejects_foreign_irq_before_writes_or_resume(self):
        backend, target = self.cleanup_case(self.folder, irq=(0x80000005, 0x140))
        with self.assertRaises(tkinter.TclError):backend.emergency_cleanup()
        self.assertFalse(any(c[0] in ('irq-restore', 'write', 'resume') for c in target.calls))
        self.assertTrue(target.halted)

    def test_external_cleanup_restore_failure_does_not_resume(self):
        backend, target = self.cleanup_case(self.folder, failure='irq-restore')
        with self.assertRaises(tkinter.TclError):backend.emergency_cleanup()
        self.assertTrue(target.halted)
        self.assertFalse(any(c[0] == 'resume' for c in target.calls))

    def test_external_cleanup_requires_ownership_token_and_known_tree(self):
        backend, target = self.cleanup_case(self.folder, token='0'*32)
        with self.assertRaises(ValueError):backend.emergency_cleanup()
        self.assertFalse(target.calls)
        receipt = Path(backend.arm_gate['path']).with_suffix('.owned')
        receipt.write_text(receipt.read_text().replace('0'*32, backend.arm_gate['token']), encoding='ascii')
        backend.process_tree_unknown = True
        with self.assertRaises(ValueError):backend.emergency_cleanup()
        self.assertFalse(target.calls)

    def test_external_cleanup_without_ownership_does_not_touch_target(self):
        backend, target = self.cleanup_case(self.folder, receipt=False)
        backend.emergency_cleanup()
        self.assertFalse(target.calls)
        self.assertEqual(backend.board_state, 'capture-failed-without-owned-debug-state-see-raw')

    def test_preserved_actual_load_ledger_accepts_only_explicit_synthetic_gate(self):
        source = ROOT/'runs/soak/20261101_163107_077427'
        load_dir = self.folder/'synthetic-load'
        load_dir.mkdir()
        for name in ('summary.json', 'health_summary.json', 'soak_meta.json', 'image_preflight.json',
                     'serial.jsonl', 'session.log', 'stat_frames.jsonl', 'pressure_summary.json', 'pressure_bursts.jsonl'):
            shutil.copyfile(source/name, load_dir/name)
        for name in ('summary.json', 'soak_meta.json'):
            data = READ(load_dir/name)
            data['debug_tx_pause_requested'] = True
            (load_dir/name).write_text(json.dumps(data), encoding='utf-8')
        backend = self.backend()
        # This wire ledger belongs to D9, not the explicitly selected candidate.
        backend.plan = READ(LEGACY_PLAN)
        self.assertEqual(backend.plan['firmware_sha256'], READ(source/'image_preflight.json')['firmware_sha256'])
        self.assertEqual(backend.plan['firmware_sha256'], capture.TX_PAUSE_IMAGE)
        Path(backend.arm_gate['path']).write_text('debug-tx-pause-v1|'+backend.arm_gate['token'], encoding='ascii')
        bursts = [json.loads(line) for line in (load_dir/'pressure_bursts.jsonl').read_text(encoding='utf-8-sig').splitlines()]
        gate = dict(protocol='debug-tx-pause-v1', gate_token=backend.arm_gate['token'], after_completed_bursts=1,
            next_burst_index=2, input_bytes=20, commands=4, writes_added=0, retries=0, reply_deadline_ms=3000,
            performance_sample=False, gate_wait_start_ms=bursts[0]['completed_ms'], gate_seen_ms=bursts[1]['start_ms'])
        class Load(h.Load):
            @property
            def directory(self):return load_dir
        def validate(value):
            (load_dir/'debug-tx-pause.json').write_text(json.dumps(value), encoding='utf-8')
            return Load(backend).validate()
        if PLAN['firmware_sha256'] != capture.TX_PAUSE_IMAGE:
            historical = backend.plan
            backend.plan = PLAN
            with self.assertRaisesRegex(ValueError, 'image/receipt mismatch'):
                validate(gate)
            backend.plan = historical
        self.assertEqual(validate(gate)['availability_injection']['input_bytes'], 20)
        for changed in (dict(gate, input_bytes=512), dict(gate, gate_token='0'*32),
                        dict(gate, gate_seen_ms=bursts[1]['start_ms']+1), dict(gate, writes_added=1)):
            with self.assertRaises(ValueError):validate(changed)

    def test_formal_option_conflicts_fail_before_device_setup(self):
        base = [str(ARGS.powershell), '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File',
                str(ROOT/'scripts/test/run_mpu_hil.ps1'), '-BuildMeta', str(ARGS.build_meta),
                '-Port', 'not-opened', '-Probe', ARGS.probe, '-DebugTxPause']
        for index, options in enumerate(([], ['-ReferenceBackpressureObservation', '-DebugBackpressureStimulus'],
                                        ['-ReferenceResourceObservation'])):
            completed = subprocess.run(base+options, capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
            self.assertNotEqual(completed.returncode, 0)
            self.assertIn(b'DebugTxPause requires', completed.stdout+completed.stderr)
            (self.folder/('%d.stdout.log' % index)).write_bytes(completed.stdout)
            (self.folder/('%d.stderr.log' % index)).write_bytes(completed.stderr)

    def test_partial_current_input_selection_is_refused_before_preparation(self):
        completed = subprocess.run([sys.executable, '-B', __file__, '--build-meta', str(ARGS.build_meta)],
            capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
        self.assertNotEqual(completed.returncode, 0)
        self.assertIn(b'all three current input selectors are required', completed.stderr)
        (self.folder/'selector.stderr.log').write_bytes(completed.stderr)


def main():
    global PLAN,RUN
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta', 'resource-budget', 'resource-evidence'):
        parser.add_argument('--'+name, type=Path)
    parser.add_argument('--output-dir',type=Path)
    selected = parser.parse_args()
    values = vars(selected)
    output=values.pop('output_dir')
    if output is not None: RUN=output.resolve()
    if any(value is not None for value in values.values()):
        if not all(value is not None for value in values.values()):
            parser.error('all three current input selectors are required')
        for name, value in values.items():
            setattr(ARGS, name, value.resolve())
    RUN.mkdir(parents=True)
    PLAN = h.prepare(ARGS)
    with (RUN/'plan.json').open('x', encoding='utf-8') as stream:json.dump(PLAN, stream, indent=2)
    inputs = dict(PLAN['inputs'])
    inputs[LEGACY_PLAN.relative_to(ROOT).as_posix()] = h.common.image.sha(LEGACY_PLAN.read_bytes())
    for name in ('scripts/test/run_reference_tx_pause_tests.py', 'scripts/test/run_reference_backpressure_hil_tests.py',
                 'scripts/test/run_reference_backpressure_tests.py', 'scripts/test/run_mpu_hil.ps1'):
        source = ROOT/name
        target = RUN/'source'/name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
        inputs[name] = h.common.image.sha(source.read_bytes())
    with (RUN/'stdout.log').open('x', encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    for name, digest in inputs.items():assert h.common.image.sha((ROOT/name).read_bytes()) == digest
    with (RUN/'result.json').open('x', encoding='utf-8') as stream:
        json.dump(dict(passed=result.wasSuccessful(), tests=result.testsRun, errors=len(result.errors), failures=len(result.failures),
            skipped=len(result.skipped), inputs=inputs, hardware_access=False, synthetic_gate_ledger=True,
            complete_goal=False), stream, indent=2)
    print(json.dumps(dict(passed=result.wasSuccessful(), tests=result.testsRun, artifacts=str(RUN))))
    return int(not result.wasSuccessful())


if __name__ == '__main__':raise SystemExit(main())
