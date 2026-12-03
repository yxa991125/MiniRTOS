"""Exact first-command publication tests. All target activity is synthetic."""
from copy import deepcopy
from datetime import datetime
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tkinter
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT/'scripts/lib'), str(ROOT/'scripts/test')]
import run_svc_observer_cost_tests as previous
import run_svc_span_tests as model
import svc_span_observation as span
import svc_span_transaction as tx
import svc_span_hil as hil

BASE = previous.snapshots
RUN = PLAN = ARGS = None


def snapshots(warm=False, padding=False):
    values = BASE(warm, padding)
    for index, value in enumerate(values):
        value['registers']['psp'] -= 0x2000
        if index in (0, 3):
            value['registers']['sp'] -= 0x2000
    return values


class Tests(previous.Tests):
    def test_actual_native_binding_and_distinct_protocol(self):
        self.assertEqual(PLAN['span_protocol'], span.FIRST_PUBLICATION_PROTOCOL)
        self.assertEqual(PLAN['thread_sites'], [0x08002818, 0x0800281A])
        self.assertEqual(PLAN['registered_command_stack'], list(span.COMMAND_STACK))
        self.assertNotIn('registered_health_stack', PLAN)
        self.assertEqual(PLAN['begin_pc'], 0x08018C8C)
        self.assertEqual(span.diagnostic_begin_pc(PLAN), 0x08000220)
        for change in (dict(span_protocol=span.PUBLICATION_COST_PROTOCOL),
                       dict(thread_sites=[0x080018D4, 0x080018D6]),
                       dict(registered_command_stack=[span.frames.LOW, span.frames.HIGH]),
                       dict(same_call_cost_frame_bytes=True)):
            with self.assertRaises(ValueError): span.checked_plan({**PLAN, **change})
        for options in ({}, dict(observer_costs=True), dict(first_update=True)):
            with self.assertRaises(ValueError): span.prepare(ARGS.build_meta, ROOT, **options)

    def test_cold_warm_padding_and_same_call_partitions(self):
        for padding in (False, True):
            result = tx.parse(self.execute(self.target(snapshots(padding=padding))), PLAN, previous.TOKEN)
            self.assertTrue(result['preceding_bank_cold'])
            self.assertEqual(result['publication_branch'], 'new-maximum')
            self.assertEqual(result['independent_maximum_before'], 0)
            self.assertEqual(result['independent_maximum_after'], 1728)
            self.assertEqual(result['outside_independent_span_active_cycles'], 750)
            self.assertEqual(result['frame']['padding_bytes'], 4 if padding else 0)
        data = snapshots(True)
        with self.assertRaises(ValueError): span.validate(PLAN, data)
        target = self.target(data)
        raw = self.execute(target)
        self.assertIn('First publication already has a preceding maximum', raw)
        self.assertEqual(int(target[1].eval('set sim_waits')), 1)

    def test_native_jim_has_no_interface_or_target(self):
        folder = RUN/self._testMethodName
        folder.mkdir()
        script = 'noinit\ngdb_port disabled\ntelnet_port disabled\ntcl_port disabled\n'
        script += model.target_init(snapshots(padding=True))
        script += tx.transaction_script(PLAN, previous.TOKEN, folder/'svc-tail.owned')
        script += '\nputs NATIVE_BEGIN\nputs $st_output\nputs NATIVE_END\nshutdown\n'
        config = folder/'synthetic-only.tcl'
        config.write_text(script, encoding='ascii')
        child = subprocess.run([str(ARGS.openocd), '-f', str(config)], capture_output=True,
                               timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
        (folder/'stdout.log').write_bytes(child.stdout)
        (folder/'stderr.log').write_bytes(child.stderr)
        self.assertEqual(child.returncode, 0)
        raw = (child.stdout+b'\n'+child.stderr).decode('ascii').replace('\r\n', '\n')
        tx.parse(raw.split('NATIVE_BEGIN\n', 1)[1].split('NATIVE_END', 1)[0], PLAN, previous.TOKEN)

    def test_actual_backend_preflight_and_shadow_completion(self):
        folder = RUN/self._testMethodName
        folder.mkdir()
        args = SimpleNamespace(**vars(ARGS), probe='0483:374b:02290191523200213638414B', port='COM6',
            observer_costs=True, clock_fixture=False, clock_reference=False, metrics=False,
            read_latency_diagnostic=False, normal_build_meta=None, budget_evidence=None,
            metrics_load='none', boundary='none', timing_protocol='full-v1')
        backend = hil.Backend(args, folder)
        backend.preflight()
        backend.initial_debug_cr = 0
        self.assertFalse(backend.hardware_access)
        self.assertEqual(backend.plan['normal_restore']['firmware_sha256'],
                         'DB745BF0D112CF386859E16C932BF43227C6C7AA7583916B72AB95ECD0FF9349')
        interp = tkinter.Tcl()
        interp.eval(model.target_init(snapshots()))
        calls = []
        def invoke(name, command, timeout):
            self.assertEqual(name, 'span-transaction')
            calls.append(name)
            body = Path(command[-1]).read_text(encoding='ascii').split('set st_owner ', 1)[1].split('\nputs $st_output', 1)[0]
            raw = interp.eval('set st_owner '+body)
            (folder/(name+'.stdout.log')).write_text(raw, encoding='ascii')
            (folder/(name+'.stderr.log')).write_text('', encoding='ascii')
            hil.h.write_json(folder/(name+'.result.json'), dict(started=True, pid=12345, exit_code=0,
                parent_live=False, process_tree_unknown=False, host_shadow_only=True))
            return raw, ''
        with patch.object(backend, 'invoke', side_effect=invoke): backend.reset()
        self.assertEqual(calls, ['span-transaction'])
        self.assertTrue(backend.reference_epoch_resumed and backend.reference_observer_stopped)
        self.assertEqual(backend.observe()['publication_branch'], 'new-maximum')

    def test_formal_switch_is_explicit_and_forwarded_without_a_device(self):
        base = [str(ARGS.powershell), '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'RemoteSigned',
                '-File', str(ROOT/'scripts/test/run_mpu_hil.ps1'), '-BuildMeta', 'unused',
                '-Port', 'COM6', '-Probe', 'offline-unused']
        fixture = ROOT/'scripts/test/fixtures/svc_cost_args.ps1'
        out = RUN/'forward-first.json'
        extra = ['-SvcSpanObservation', '-SvcSpanObserverCost', '-SvcSpanFirstPublication',
            '-SvcSpanRestoreBuildMeta', 'unused', '-ConfirmF411', '-MotionDisconnected',
            '-Python', str(fixture), '-OpenOcd', 'unused', '-OpenOcdScripts', 'unused']
        child = subprocess.run(base+extra, capture_output=True, timeout=15,
            env={**os.environ, 'CORTEXOS_OFFLINE_ARGS_OUT': str(out)}, creationflags=subprocess.CREATE_NO_WINDOW)
        self.assertEqual(child.returncode, 0, child.stderr)
        self.assertIn('--first-publication', json.loads(out.read_text(encoding='utf-8-sig')))
        child = subprocess.run(base+['-SvcSpanFirstPublication'], capture_output=True,
                               timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
        self.assertNotEqual(child.returncode, 0)

    def test_wrong_registered_stack_and_non_cold_bank_refused(self):
        original = dict(span.frames.SITES)
        bounds = span.frames.LOW, span.frames.HIGH
        for at in range(4):
            data = snapshots()
            data[at]['registers']['psp'] += 0x2000
            if at in (0, 3): data[at]['registers']['sp'] += 0x2000
            with self.assertRaises(ValueError): span.validate(PLAN, data)
        data = snapshots()
        data[0]['svc'][0] = 1
        with self.assertRaises(ValueError): span.validate(PLAN, data)
        target = self.target(data)
        self.assertIn('First publication bank is not cold', self.execute(target))
        self.assertEqual(span.frames.SITES, original)
        self.assertEqual((span.frames.LOW, span.frames.HIGH), bounds)


def main():
    global RUN, PLAN, ARGS
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ('build-meta', 'restore-build-meta', 'openocd', 'openocd-scripts', 'probe-rs', 'powershell'):
        parser.add_argument('--'+key, type=Path, required=True)
    ARGS = parser.parse_args()
    ARGS.first_publication = True
    RUN = ROOT/'runs/svc-first-publication-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    RUN.mkdir(parents=True)
    result = dict(status='incomplete', hardware_access=False, synthetic_only=True)
    output = io.StringIO()
    try:
        PLAN = span.prepare(ARGS.build_meta.resolve(), ROOT, observer_costs=True, first_update=True)
        previous.RUN, previous.PLAN, previous.ARGS = RUN, PLAN, ARGS
        model.PLAN = PLAN
        with patch.object(previous, 'snapshots', side_effect=snapshots):
            tested = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        result.update(status='passed' if tested.wasSuccessful() else 'failed', tests=tested.testsRun,
                      failures=len(tested.failures), errors=len(tested.errors))
        (RUN/'plan.json').write_text(json.dumps(PLAN, indent=2), encoding='utf-8')
    except Exception as error:
        result.update(status='failed', error=str(error))
    paths = {Path(__file__).resolve()}
    paths.update(Path(m.__file__).resolve() for m in tuple(sys.modules.values())
                 if getattr(m, '__file__', None) and Path(m.__file__).resolve().is_relative_to(ROOT/'scripts')
                 and Path(m.__file__).suffix == '.py')
    for path in paths:
        dest = RUN/'inputs'/path.relative_to(ROOT)
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(path.read_bytes())
    (RUN/'tests.log').write_text(output.getvalue(), encoding='utf-8')
    hil.h.write_json(RUN/'result.json', result)
    print(output.getvalue())
    print(json.dumps(result))
    print('Artifacts:', RUN)
    return int(result['status'] != 'passed')


if __name__ == '__main__':
    raise SystemExit(main())
