"""Offline CTS handoff on the exact serial-witness candidate; no device access."""
import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch

ROOT=Path(__file__).resolve().parents[2]
sys.dont_write_bytecode=True
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_serial_hil as hil
import timing_metrics_serial_cts as controller
import timing_metrics_cts_load as live
import run_timing_cts_hil_tests as old
from run_timing_window_serial_tests import line


class Tests(unittest.TestCase):
    cli=old.Tests.cli
    root=ROOT
    @property
    def tools(self): return ARGS
    @property
    def artifacts(self): return self.folder

    def setUp(self):
        self.folder=OUT/self._testMethodName
        self.folder.mkdir()
        self.instances=[]
        self.plan=PLAN

    tearDown=old.Tests.tearDown
    arm=old.Tests.arm

    def build(self,name='case'):
        folder=self.folder/name
        folder.mkdir()
        target=old.Target(folder,PLAN['firmware_sha256'])
        backend=hil.SerialIrqBackend(deepcopy(ARGS),folder)
        backend.plan,backend.pins=deepcopy(PLAN),{}
        reader,events,clock,child=old.Reader(target,backend.plan),[],SimpleNamespace(now=10.0),old.Child()
        load=controller.Load(backend,reader,events.append,now=lambda:clock.now)
        target.owner=load.owner
        load.token='1'*32
        with patch.object(live.loads.subprocess,'Popen',return_value=child):
            load.start_serial(line('START'))
        self.instances.append((load,child))
        backend.cts_load=load
        return SimpleNamespace(target=target,backend=backend,reader=reader,events=events,
                               clock=clock,child=child,load=load)

    test_owned_continuous_cpu_hold_and_restoration_are_inside_capture=old.Tests.test_owned_continuous_cpu_hold_and_restoration_are_inside_capture
    test_no_transaction_until_one_owned_ready_gate=old.Tests.test_no_transaction_until_one_owned_ready_gate
    test_capture_end_before_arm_refuses_without_writes=old.Tests.test_capture_end_before_arm_refuses_without_writes
    test_capture_end_after_arm_stops_and_cleans_without_releasing_gate=old.Tests.test_capture_end_after_arm_stops_and_cleans_without_releasing_gate
    test_capture_end_before_restore_does_not_publish_completion=old.Tests.test_capture_end_before_restore_does_not_publish_completion
    test_worker_failure_still_restores_owned_fields=old.Tests.test_worker_failure_still_restores_owned_fields
    test_lost_reply_requires_terminated_observer_before_external_cleanup=old.Tests.test_lost_reply_requires_terminated_observer_before_external_cleanup
    test_changed_clock_refuses_before_arm=old.Tests.test_changed_clock_refuses_before_arm
    test_complete_soak_reaches_only_the_guarded_serial_constructor=old.Tests.test_complete_soak_reaches_only_the_guarded_serial_constructor

    def test_exact_pair_budget_and_original_limits(self):
        self.assertEqual(PLAN['firmware_sha256'],controller.live.transaction.SERIAL_WINDOW_IRQ_IMAGE)
        self.assertEqual(PLAN['cts_load'],live.specification(hil.SerialIrqBackend.image_sha))
        self.assertEqual(PLAN['cts_load']['hold_seconds'],50)
        self.assertEqual(PLAN['cts_load']['release_gate_seconds'],55)
        self.assertEqual(PLAN['normal_restore']['firmware_sha256'],hil.SerialIrqBackend.normal_sha)
        self.assertEqual(PLAN['serial_cts']['original_live_guards'],4)
        self.assertEqual(PLAN['sampling']['measurement_bytes'],4008)
        self.assertEqual(PLAN['load'],live.loads.pressure.specification())

    def test_other_restore_rejected_before_tools(self):
        args=deepcopy(ARGS)
        args.normal_build_meta=ROOT/'missing/build_meta.json'
        with self.assertRaises(ValueError): hil.SerialIrqBackend(args,self.folder).prepare_plan()

    def test_retained_plan_pins_physical_sources_and_current_tools(self):
        if not getattr(ARGS,'retained_serial_sources',False):
            self.skipTest('Explicit retained-source mode not selected')
        sources=hil.retained.retained_sources
        binding=PLAN['firmware_source_binding']
        self.assertFalse(binding['working_tree_rebuilt'])
        for name,sha in sources.SOURCES.items():
            row=binding['replacements'][name]
            self.assertNotIn(name,PLAN['inputs'])
            self.assertEqual(row['sha256'],sha)
            self.assertEqual(PLAN['inputs'][row['path']],sha)
        for name,sha in sources.ARCHIVAL_TOOLS.items():
            row=binding['historical_resource_tools'][name]
            self.assertEqual(PLAN['inputs'][row['path']],sha)
            self.assertEqual(PLAN['inputs'][name],sources.digest(ROOT/name))
        for name,sha in PLAN['inputs'].items():
            self.assertEqual(sources.digest(ROOT/name),sha,name)

    def test_default_source_check_still_rejects_changed_worktree(self):
        if not getattr(ARGS,'retained_serial_sources',False):
            self.skipTest('Explicit retained-source mode not selected')
        args=deepcopy(ARGS)
        args.retained_serial_sources=False
        with self.assertRaisesRegex(ValueError,'source drift:'):
            hil.SerialIrqBackend(args,self.folder).prepare_plan()

    def test_retained_selection_rejects_wrong_declared_or_actual_image(self):
        sources=hil.retained.retained_sources
        meta=ROOT/sources.META
        with patch.object(sources,'digest',return_value='0'*64):
            with self.assertRaisesRegex(ValueError,'image mismatch'):
                sources.validate_selection(ROOT,meta)
        record={'firmware_sha256':'0'*64}
        with patch.object(sources.json,'loads',return_value=record):
            with self.assertRaisesRegex(ValueError,'image mismatch'):
                sources.validate_selection(ROOT,meta)

    def test_serial_start_does_not_supply_register_words(self):
        case=self.build()
        self.assertIsNone(case.load.initial_words)
        self.assertEqual(case.reader.window_reads,0)
        self.assertEqual(case.reader.connection.calls,0)
        self.arm(case)
        self.assertEqual(case.reader.window_reads,2)
        self.assertEqual(case.load.initial_words,case.reader.words)

    def test_failed_initial_audit_never_queries_or_writes_gpio(self):
        case=self.build()
        case.reader.words['boot'][0]=0
        with self.assertRaisesRegex(ValueError,'startup not successful'): self.arm(case)
        self.assertEqual(case.reader.connection.calls,0)
        self.assertEqual(case.target.writes,0)
        self.assertFalse(case.load.owner.exists())
        self.assertIsNone(case.load.initial_words)

    def test_live_window_must_match_serial_deadline(self):
        case=self.build()
        case.load.serial_start['deadline']+=1
        with self.assertRaisesRegex(ValueError,'differs from serial'): self.arm(case)
        self.assertEqual(case.target.writes,0)

    def test_live_counter_cannot_precede_serial_start(self):
        case=self.build()
        case.load.serial_start['now']=4000000
        with self.assertRaisesRegex(ValueError,'differs from serial'): self.arm(case)
        self.assertEqual(case.target.writes,0)

    def test_original_late_restore_gate_not_relaxed(self):
        case=self.build()
        self.arm(case)
        case.clock.now=65.001
        with self.assertRaisesRegex(ValueError,'finite gate'): case.load.check()
        self.assertTrue(case.load.restored)
        self.assertFalse(case.load.gate.exists())

    def test_first_guard_cannot_be_relabelled(self):
        case=self.build()
        with self.assertRaisesRegex(ValueError,'precede arm'): case.load.guard('after-arm')
        self.assertEqual(case.target.writes,0)

    def test_bad_serial_request_never_spawns_another_worker(self):
        case=self.build()
        with patch.object(live.loads.subprocess,'Popen') as spawn:
            with self.assertRaises(ValueError): case.load.start_serial(line('END'))
            spawn.assert_not_called()


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--retained-serial-sources',action='store_true')
    selected=parser.parse_args()
    OUT=selected.output.resolve()
    OUT.mkdir(parents=True,exist_ok=False)
    kind=hil.SerialIrqBackend
    ARGS=SimpleNamespace(build_meta=ROOT/kind.meta_path,restore_meta=ROOT/kind.restore_path,
        normal_build_meta=ROOT/kind.restore_path,budget_evidence=ROOT/kind.budget_path,
        probe='0483:374b:02290191523200213638414B',port='COM6',metrics=True,metrics_load='pressure',
        metrics_cts=True,timing_protocol='full-v1',read_latency_diagnostic=False,
        powershell=Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'),
        openocd=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe'),
        openocd_scripts=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts'),
        probe_rs=Path('C:/Users/XueAng/.cargo/bin/probe-rs.exe'))
    ARGS.retained_serial_sources=selected.retained_serial_sources
    backend=kind(ARGS,OUT)
    PLAN=backend.prepare_plan()
    backend.verify_archives()
    with (OUT/'tests.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    (OUT/'plan.json').write_text(json.dumps(PLAN,indent=2),encoding='utf-8')
    files={Path(__file__).resolve()}
    for module in tuple(sys.modules.values()):
        source=getattr(module,'__file__',None)
        if source:
            path=Path(source).resolve()
            if path.is_relative_to(ROOT/'scripts') and path.suffix=='.py': files.add(path)
    report=dict(status='PASS' if result.wasSuccessful() else 'FAIL',tests=result.testsRun,
        hardware_access=False,timing_performance_accepted=False,
        inputs={p.relative_to(ROOT).as_posix():hashlib.sha256(p.read_bytes()).hexdigest().upper() for p in sorted(files)})
    (OUT/'result.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
    print(json.dumps(dict(status=report['status'],tests=result.testsRun)))
    raise SystemExit(0 if result.wasSuccessful() else 1)
