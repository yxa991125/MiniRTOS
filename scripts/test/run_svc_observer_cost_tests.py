"""Exact same-call diagnostic checks with synthetic Tcl/Jim, never a device."""
import argparse
from copy import deepcopy
from datetime import datetime, timezone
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
sys.path[:0] = [str(ROOT / 'scripts/lib'), str(ROOT / 'scripts/test')]
import svc_span_observation as span
import svc_span_transaction as tx
import svc_span_hil as hil
import run_svc_span_tests as model
import run_svc_span_hil_tests as backend_model
from timing_calibration_image import sha

BASE_SNAPSHOTS = model.snapshots
RUN = PLAN = ARGS = None
TOKEN = '1' * 32


def snapshots(warm=False, padding=False):
    values = BASE_SNAPSHOTS(warm, padding)
    original_r4 = 0x12345678
    for value in values:
        value['registers']['r4'] = original_r4
    before, end, returned, after = values
    end['registers'].update(pc=span.diagnostic_begin_pc(PLAN), msp=span.tail.MSP_HIGH-8,
        sp=span.tail.MSP_HIGH-8, r0=1, r1=85200, r4=83500)
    end['cycles'] = [85205] * 2
    end['svc'] = list(returned['svc'])
    prior = 2000 if warm else 0
    for value in (before, end):
        value['window'][7] = (prior << 16) | (0x97 if value is end else 0)
    for value in (returned, after):
        value['window'][7] = max(prior, 1700) << 16
    if span.tail.has_publication(PLAN):
        end['registers']['r0'] = PLAN['metrics']['window']['address']
        before['window'][7] = (prior << 16) | ((32 if warm else 0) << 8)
        end['window'][7] = (max(prior,1600) << 16) | ((32 if warm else 0) << 8) | 0x97
        for value in (returned, after):
            value['window'][7] = (max(prior,1600) << 16) | ((32 if warm else 27) << 8)
    return values


class Tests(unittest.TestCase):
    def target(self, values=None, **options):
        folder = RUN / self._testMethodName / uuid4().hex[:6]
        folder.mkdir(parents=True)
        init = model.target_init(values or snapshots(), **options)
        (folder / 'fixture.tcl').write_text(init, encoding='ascii')
        interp = tkinter.Tcl()
        interp.eval(init)
        return folder, interp

    def execute(self, target, cleanup=False):
        folder, interp = target
        script = (tx.cleanup_script if cleanup else tx.transaction_script)(PLAN, TOKEN, folder/'svc-tail.owned')
        (folder / ('cleanup.tcl' if cleanup else 'transaction.tcl')).write_text(script, encoding='ascii')
        raw = interp.eval(script)
        (folder / ('cleanup.txt' if cleanup else 'transaction.txt')).write_text(raw, encoding='ascii')
        return raw

    def test_actual_native_binding_and_distinct_protocol(self):
        publication = span.tail.has_publication(PLAN)
        self.assertEqual(PLAN['span_protocol'], span.PUBLICATION_COST_PROTOCOL if publication else span.COST_PROTOCOL)
        self.assertEqual(PLAN['begin_pc'], 0x08018C40 if publication else 0x08018C08)
        self.assertEqual(span.diagnostic_begin_pc(PLAN), 0x08000220 if publication else 0x08000214)
        self.assertEqual(span.diagnostic_frame_bytes(PLAN), 8)
        self.assertEqual(len(span.diagnostic_names(PLAN)), 17)
        for change in (dict(same_call_cost_pc=0x08000216), dict(same_call_cost_pc=True),
            dict(same_call_cost_frame_bytes=52), dict(same_call_cost_frame_bytes=True),
            dict(span_protocol=span.PROTOCOL), dict(firmware_sha256=span.tail.DEFERRED_ELF_SHA)):
            with self.assertRaises(ValueError): span.checked_plan({**PLAN, **change})

    def test_cold_warm_padding_and_same_call_partitions(self):
        for warm in (False, True):
            for padding in (False, True):
                data = snapshots(warm, padding)
                result = tx.parse(self.execute(self.target(data)), PLAN, TOKEN)
                self.assertEqual(result['protocol'], PLAN['span_protocol'])
                self.assertEqual(result['independent_span_active_cycles'], 1700)
                self.assertEqual(result['outside_independent_span_active_cycles'], 750)
                self.assertEqual(result['before_SVC_to_Thread_active_cycles'], 2450)
                expected = (2048 if warm else 1728) if span.tail.has_publication(PLAN) else (2000 if warm else 1700)
                self.assertEqual(result['independent_maximum_after'], expected)
                self.assertEqual(result['frame']['padding_bytes'], 4 if padding else 0)
                self.assertFalse(result['exact_original_End_sample_available'])
                self.assertNotIn('original_sample', result)

    def test_stamps_publication_and_wrapper_r4_mutations_refused(self):
        changes = [(1,'registers','r0',0), (1,'registers','r4',83000),
            (1,'registers','r1',83500), (1,'registers','msp',span.tail.MSP_HIGH-52),
            (2,'registers','r4',0), (3,'registers','r4',0),
            (2,'window',7,1699<<16), (3,'window',7,1701<<16),
            (1,'window',7,(1700<<16)|0x97), (2,'svc',0,1)]
        if span.tail.has_publication(PLAN):
            changes = changes[:6]+[(2,'window',7,(1600<<16)|(26<<8)),
                (3,'window',7,(1600<<16)|(28<<8)), (1,'window',7,(1600<<16)|(27<<8)|0x97),
                (1,'window',7,(1701<<16)|0x97), (2,'svc',0,1)]
        for at, section, key, value in changes:
            data = snapshots(); data[at][section][key] = value
            with self.subTest(change=(at,section,key)), self.assertRaises(ValueError):
                span.validate(PLAN, data)

    def test_saturated_zero_and_missing_register_refused(self):
        for end in (83500, 83500+65535, 83500+65536):
            data = snapshots(); data[1]['registers']['r1'] = end
            with self.assertRaises(ValueError): span.validate(PLAN, data)
        data = snapshots(); del data[1]['registers']['r4']
        with self.assertRaises(ValueError): span.validate(PLAN, data)
        for location in (0,1):
            data = snapshots(); data[location]['svc'][603] = 30
            with self.assertRaises(ValueError): span.validate(PLAN, data)

    def test_publication_mode_rejects_legacy_register_contract_and_saturation(self):
        if not span.tail.has_publication(PLAN):
            return
        for register in (1, 0, PLAN['metrics']['window']['address']+4):
            data = snapshots(); data[1]['registers']['r0'] = register
            with self.assertRaises(ValueError): span.validate(PLAN, data)
        for site in range(4):
            data = snapshots(); data[site]['window'][7] |= 255<<8
            with self.assertRaises(ValueError): span.validate(PLAN, data)
        with self.assertRaises(ValueError): span.tail.prepare(ARGS.build_meta, ROOT)
        with self.assertRaises(ValueError): span.prepare(ARGS.build_meta, ROOT, observer_costs=False)
        for change in (dict(span_protocol=span.COST_PROTOCOL), dict(firmware_sha256=span.tail.OBSERVER_ELF_SHA)):
            with self.assertRaises(ValueError): span.checked_plan({**PLAN, **change})

    def test_publication_maxima_cover_preceding_and_selected_samples(self):
        if not span.tail.has_publication(PLAN):
            return
        for warm in (False, True):
            for inner in (0, 1):
                data = snapshots(warm)
                for value in data:
                    value['window'][7] = (value['window'][7] & 65535) | (inner<<16)
                with self.assertRaises(ValueError): span.validate(PLAN, data)
        data = snapshots(True)
        data[0]['window'][7] &= ~(255<<8)
        with self.assertRaises(ValueError): span.validate(PLAN, data)

    def test_native_cycle_rollover_preserves_the_same_call_partitions(self):
        data = snapshots()
        shift = 0xFFFFFFFF-84000
        for value in data:
            value['cycles'] = [(word+shift) & 0xFFFFFFFF for word in value['cycles']]
            value['window'][2] = (value['window'][2]+shift) & 0xFFFFFFFF
        for key in ('r4','r1'):
            data[1]['registers'][key] = (data[1]['registers'][key]+shift) & 0xFFFFFFFF
        result = span.validate(PLAN, data)
        self.assertEqual(result['independent_span_active_cycles'],1700)
        self.assertEqual(result['before_SVC_to_Thread_active_cycles'],2450)

    def test_all_four_timeouts_without_measurement_retry(self):
        for at in range(1,5):
            target = self.target(timeout=at)
            with self.assertRaises(ValueError): tx.parse(self.execute(target), PLAN, TOKEN)
            self.assertEqual(int(target[1].eval('set sim_waits')), at)
            self.assertEqual(int(target[1].eval('set sim_mem(3758157296)')) & 0x20000, 0)

    def test_each_mmio_failure_before_and_after_effect(self):
        target = self.target(); tx.parse(self.execute(target), PLAN, TOKEN)
        count = int(target[1].eval('set sim_write_count'))
        for at in range(1,count+1):
            for after in (0,1):
                target = self.target(failure=at, after=after)
                text = self.execute(target)
                with self.assertRaises(ValueError): tx.parse(text, PLAN, TOKEN)
                if 'SVC_TAIL_CLEANUP=restored-resumed' not in text:
                    self.assertIn('SVC_TAIL_CLEANUP=restored-resumed', self.execute(target, True))
        (RUN/'write-controls.json').write_text(json.dumps({'writes':count,'before_after_cases':2*count}),encoding='utf-8')

    def test_missing_duplicate_and_wrong_protocol_receipts_refused(self):
        text = self.execute(self.target())
        lines = text.splitlines()
        for at in range(len(lines)):
            with self.assertRaises(ValueError): tx.parse('\n'.join(lines[:at]+lines[at+1:]), PLAN, TOKEN)
        with self.assertRaises(ValueError): tx.parse(text+'\n'+text, PLAN, TOKEN)
        original = deepcopy(PLAN); original['span_protocol'] = span.PROTOCOL
        del original['same_call_cost_pc']; del original['same_call_cost_frame_bytes']
        with self.assertRaises(ValueError): tx.parse(text, original, TOKEN)

    def test_native_jim_has_no_interface_or_target(self):
        folder = RUN/self._testMethodName; folder.mkdir()
        script = 'noinit\ngdb_port disabled\ntelnet_port disabled\ntcl_port disabled\n'
        script += model.target_init(snapshots(True, True))
        script += tx.transaction_script(PLAN, TOKEN, folder/'svc-tail.owned')
        script += '\nputs NATIVE_BEGIN\nputs $st_output\nputs NATIVE_END\nshutdown\n'
        config = folder/'synthetic-only.tcl'; config.write_text(script, encoding='ascii')
        child = subprocess.run([str(ARGS.openocd),'-f',str(config)],capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
        (folder/'stdout.log').write_bytes(child.stdout); (folder/'stderr.log').write_bytes(child.stderr)
        self.assertEqual(child.returncode,0)
        raw = (child.stdout+b'\n'+child.stderr).decode('ascii').replace('\r\n','\n')
        tx.parse(raw.split('NATIVE_BEGIN\n',1)[1].split('NATIVE_END',1)[0], PLAN, TOKEN)

    def test_actual_backend_preflight_and_shadow_completion(self):
        folder = RUN/self._testMethodName; folder.mkdir()
        args = SimpleNamespace(**vars(ARGS), probe='0483:374b:02290191523200213638414B', port='COM6',
            observer_costs=True, clock_fixture=False, clock_reference=False, metrics=False,
            read_latency_diagnostic=False,normal_build_meta=None,budget_evidence=None,
            metrics_load='none',boundary='none',timing_protocol='full-v1')
        backend = hil.Backend(args, folder); backend.preflight(); backend.initial_debug_cr=0
        self.assertFalse(backend.hardware_access)
        self.assertEqual(backend.plan['fixture_protocol'], PLAN['span_protocol'])
        with patch.object(model,'snapshots',side_effect=snapshots):
            _, calls, invoke = backend_model.Tests().shadow(backend)
        with patch.object(backend,'invoke',side_effect=invoke): backend.reset()
        self.assertEqual(calls,['span-transaction'])
        self.assertTrue(backend.reference_epoch_resumed and backend.reference_observer_stopped)
        self.assertEqual(backend.observe()['independent_span_active_cycles'],1700)

    def test_formal_switch_is_explicit_and_forwarded_without_a_device(self):
        base = [str(ARGS.powershell),'-NoProfile','-ExecutionPolicy','RemoteSigned','-File',
            str(ROOT/'scripts/test/run_mpu_hil.ps1'),'-BuildMeta','unused','-Port','COM6','-Probe','offline-unused']
        fixture = ROOT/'scripts/test/fixtures/svc_cost_args.ps1'
        for enabled in (False, True):
            out = RUN/('forward-%s.json' % enabled)
            extra = ['-SvcSpanObservation','-SvcSpanRestoreBuildMeta','unused','-ConfirmF411','-MotionDisconnected',
                '-Python',str(fixture),'-OpenOcd','unused','-OpenOcdScripts','unused']
            if enabled: extra += ['-SvcSpanObserverCost']
            child = subprocess.run(base+extra,capture_output=True,timeout=15,
                env={**os.environ,'CORTEXOS_OFFLINE_ARGS_OUT':str(out)},creationflags=subprocess.CREATE_NO_WINDOW)
            self.assertEqual(child.returncode,0,(child.stdout+child.stderr).decode('utf-8',errors='replace'))
            forwarded = json.loads(out.read_text(encoding='utf-8-sig'))
            self.assertEqual('--observer-costs' in forwarded,enabled)
        child = subprocess.run(base+['-SvcSpanObserverCost'],capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
        self.assertNotEqual(child.returncode,0)


def main():
    global RUN, PLAN, ARGS
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ('build-meta','restore-build-meta','openocd','openocd-scripts','probe-rs','powershell'):
        parser.add_argument('--'+key,type=Path,required=True)
    ARGS = parser.parse_args()
    ARGS.build_meta, ARGS.restore_build_meta = ARGS.build_meta.resolve(), ARGS.restore_build_meta.resolve()
    RUN = ROOT/'runs/svc-observer-cost-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6]); RUN.mkdir(parents=True)
    result = dict(status='incomplete', hardware_access=False, synthetic_only=True, new_cpu_executions=0, complete_goal=False)
    output = io.StringIO()
    try:
        PLAN = span.prepare(ARGS.build_meta,ROOT,observer_costs=True); model.PLAN=PLAN
        (RUN/'plan.json').write_text(json.dumps(PLAN,indent=2),encoding='utf-8')
        tests = unittest.TextTestRunner(stream=output,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        result.update(status='passed' if tests.wasSuccessful() else 'failed',tests=tests.testsRun,
            failures=len(tests.failures),errors=len(tests.errors))
    except Exception as error:
        import traceback
        traceback.print_exc(file=output); result.update(status='failed',error=str(error))
    paths = {Path(__file__),ROOT/'scripts/test/run_mpu_hil.ps1',ROOT/'scripts/test/fixtures/svc_cost_args.ps1',
        ROOT/'scripts/test/fixtures/svc_tail_target.tcl',ROOT/span.FRAME_PATH}
    paths.update(Path(m.__file__) for m in tuple(sys.modules.values()) if getattr(m,'__file__',None)
        and Path(m.__file__).resolve().is_relative_to(ROOT/'scripts') and Path(m.__file__).suffix=='.py')
    inputs = {p.resolve().relative_to(ROOT).as_posix():sha(p.read_bytes()) for p in paths}
    for name in inputs:
        source = ROOT/name; target = RUN/'inputs'/name; target.parent.mkdir(parents=True,exist_ok=True); target.write_bytes(source.read_bytes())
    result.update(inputs=inputs,finished_utc=datetime.now(timezone.utc).isoformat())
    (RUN/'tests.log').write_text(output.getvalue(),encoding='utf-8')
    (RUN/'result.json').write_text(json.dumps(result,indent=2),encoding='utf-8')
    print(output.getvalue()); print('Artifacts:',RUN)
    return int(result['status']!='passed')


if __name__ == '__main__': raise SystemExit(main())
