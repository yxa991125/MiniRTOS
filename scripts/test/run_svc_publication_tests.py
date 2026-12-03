"""Actual metric DWARF and synthetic readout checks; no device or timing claims."""
import argparse
from copy import deepcopy
from datetime import datetime
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import sys
import unittest
from uuid import uuid4

ROOT=Path(__file__).resolve().parents[2]
sys.path[:0]=[str(ROOT/'scripts/lib'),str(ROOT/'scripts/test')]
import timing_metrics as m
import timing_metrics_image as image
import run_timing_metrics_tests as fixtures


class Tests(unittest.TestCase):
    def setUp(self):
        self.raw=fixtures.fixture(self.plan)
        self.set_units(16)

    def set_units(self,units):
        self.raw['window']['svc_published_cycles_64']['v']['value']=units

    def evaluate(self):
        return m.evaluate(self.plan,fixtures.pack(self.plan,self.raw))

    def test_actual_window_geometry_retains_every_original_field(self):
        fields=self.plan['metrics']['window']['layout']['fields']
        self.assertEqual(self.plan['metrics']['window']['bytes'],32)
        self.assertEqual(fields['svc_published_cycles_64']['offset'],29)
        self.assertEqual(fields['svc_observed_cycles']['offset'],30)
        self.assertEqual(fields['owners']['offset'],22)
        self.assertEqual(fields['owners']['type']['count'],7)
        self.assertEqual(sum(r['bytes'] for r in self.plan['metrics'].values()),4008)

    def test_original_statistic_retained_separate_from_new_upper_rounding(self):
        result=self.evaluate()
        self.assertEqual(result['svc_cost_observation']['maximum_cycles'],1000)
        outer=result['svc_publication_observation']
        self.assertEqual(outer['maximum_upper_cycles'],1024)
        self.assertEqual(outer['quantum_cycles'],64)
        self.assertTrue(outer['original_cost_publisher_included'])
        for field in ('own_publisher_and_exception_return_included','full_processing_cost_verified','physical_calibration_verified'):
            self.assertIs(outer[field],False)
        self.assertFalse(result['timing_performance_accepted'])

    def test_zero_saturated_and_shorter_outer_observations_refused(self):
        for units in (0,1,15,255):
            self.set_units(units)
            with self.subTest(units=units), self.assertRaises(m.c.Refusal):self.evaluate()

    def test_quantization_can_only_increase_recorded_cycles(self):
        for units in range(16,255):
            self.set_units(units)
            actual=self.evaluate()['svc_publication_observation']['maximum_upper_cycles']
            self.assertEqual(actual,units*64)
            self.assertGreaterEqual(actual,1000)

    def test_new_overrun_preserves_old_in_budget_histogram(self):
        self.set_units(132)
        result=self.evaluate()
        self.assertEqual(result['svc']['classes'][1]['histogram']['maximum'],10)
        self.assertFalse(result['nominal_budgets_within'])
        self.assertEqual(result['svc_publication_observation']['nominal_counter_span_us'],101)

    def test_invalid_or_owned_window_never_accepted_as_frozen(self):
        for key,value in (('invalid',1),('phase',3)):
            original=deepcopy(self.raw)
            self.raw['window'][key]['v']['value']=value
            with self.assertRaises(m.c.Refusal):self.evaluate()
            self.raw=original
        self.raw['window']['owners'][6]['v']['value']=0x97
        with self.assertRaises(m.c.Refusal):self.evaluate()


def check_receipts(run):
    # Execute the actual PowerShell guard body against changed progress receipts.
    source=(ROOT/'scripts/test/run_qemu_mpu.ps1').read_text(encoding='utf-8-sig')
    first=source.index('                $published=@(')
    last=source.index('                $workers=',first)
    body=source[first:last]
    valid='TIMING_SVC_PUBLISHED_LOCAL boundaries=7 invalid=5 maximum=true owner=true native_asm=true source=test-io target_timing=false\nTIMING_SVC_PUBLISHED_WINDOW maximum_upper_cycles=1024 quantum=64 frozen=true source=test-io target_timing=false\n'
    variants=[(valid,True),('',False),(valid+valid,False),
        (valid.replace('quantum=64','quantum=32'),False),
        (valid.replace('=1024','=0'),False),(valid.replace('=1024','=1000'),False),
        (valid.replace('=1024','=960'),False),(valid.replace('=1024','=16320'),False),
        (valid.replace('invalid=5','invalid=4'),False),
        (valid+valid.splitlines()[1]+'\n',False),
        (valid.replace('target_timing=false','target_timing=true'),False)]
    script=[]
    for index,(text,expected) in enumerate(variants):
        script.extend(["$output=@'\n"+text+"'@", "$pass=$true",
            "$cost=@([regex]::Matches('1000','(\\d+)'))",body,
            f"if($pass -ne ${str(expected).lower()}){{throw 'receipt {index}'}}"])
    path=run/'receipt-guards.ps1'
    path.write_text('\n'.join(script),encoding='utf-8')
    done=subprocess.run(['powershell','-NoProfile','-NonInteractive','-ExecutionPolicy','RemoteSigned','-File',str(path)],
        capture_output=True,timeout=30)
    (run/'receipt.stdout.log').write_bytes(done.stdout)
    (run/'receipt.stderr.log').write_bytes(done.stderr)
    if done.returncode:raise AssertionError('actual PS receipt guard failed')
    return len(variants)


def main():
    p=argparse.ArgumentParser()
    p.add_argument('--elf',type=Path,action='append',required=True)
    args=p.parse_args()
    run=ROOT/'runs/svc-publication-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    result=dict(status='incomplete',hardware_access=False,timing_performance_accepted=False)
    code=1
    try:
        suite=unittest.TestSuite()
        inputs={}
        for index,path in enumerate(args.elf):
            data=path.read_bytes()
            inputs[path.resolve().relative_to(ROOT).as_posix()]=hashlib.sha256(data).hexdigest().upper()
            plan=dict(metrics=image.metric_layout(data))
            (run/f'layout-{index}.json').write_text(json.dumps(plan,indent=2),encoding='ascii')
            cls=type('Tests_'+str(index),(Tests,),dict(plan=plan))
            suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(cls))
        stream=io.StringIO()
        tested=unittest.TextTestRunner(stream=stream,verbosity=2).run(suite)
        (run/'tests.log').write_text(stream.getvalue(),encoding='utf-8')
        print(stream.getvalue())
        result.update(tests=tested.testsRun,failures=len(tested.failures),errors=len(tested.errors),inputs=inputs,
            receipt_controls=check_receipts(run))
        result['status']='passed' if tested.wasSuccessful() else 'failed'
        code=0 if tested.wasSuccessful() else 1
    except Exception as error:
        result.update(status='failed',error=str(error))
    finally:
        for path in (Path(__file__),Path(m.__file__),Path(image.__file__),Path(fixtures.__file__),ROOT/'scripts/test/run_qemu_mpu.ps1'):
            name=path.relative_to(ROOT)
            dest=run/'inputs'/name
            dest.parent.mkdir(parents=True,exist_ok=True)
            dest.write_bytes(path.read_bytes())
        (run/'result.json').write_text(json.dumps(result,indent=2),encoding='ascii')
        print(json.dumps(result));print('Artifacts: '+str(run))
    return code

if __name__=='__main__':raise SystemExit(main())
