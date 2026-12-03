"""Offline explicit Release epoch qualification and collector compatibility tests."""
import argparse
import copy
from datetime import datetime
import hashlib
import json
from pathlib import Path
import shutil
import sys
from types import SimpleNamespace
import unittest
from unittest import mock
from uuid import uuid4

sys.dont_write_bytecode=True
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import reference_resources as r
import reference_resource_hil as resource_hil
import reference_backpressure_hil as backpressure

read=lambda p:json.loads(p.read_text(encoding='utf-8-sig'))
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest().upper()
META=ROOT/'runs/build/20261103_183708_d6db81_f411-nucleo_release_protected-reference/build_meta.json'
BUDGET=ROOT/'runs/mpu-n03-resource-admission/20261110-v1/normal-budget.json'
EVIDENCE=ROOT/'runs/mpu-n03-release-epoch/20261110-v1/historical-v3-evidence.json'
PARENT=ROOT/'runs/mpu-n03-resource-admission/20261110-v1/release-historical-evidence.json'
RUN=None
BASE=None
OLD=None
NEW=None
CASES=[]


def write(path,value):
    with path.open('x',encoding='utf-8') as stream:json.dump(value,stream,indent=2)


class Tests(unittest.TestCase):
    def folder(self,label):
        path=RUN/label;path.mkdir();return path

    def admit(self,path,*,cached_parent=False):
        original=r.prepare
        def dispatch(meta,budget,evidence,root):
            if Path(evidence).resolve()==PARENT and cached_parent:
                return copy.deepcopy(OLD)
            return original(meta,budget,evidence,root)
        with mock.patch.object(r,'prepare',side_effect=dispatch):
            return original(META,BUDGET,path,ROOT)

    def test_actual_legacy_hour_and_new_plan_preserve_distinct_counters(self):
        self.assertEqual(OLD['endurance_tick'],NEW['endurance_tick'])
        self.assertEqual(NEW['endurance_qualification']['observed_ms'],read(PARENT)['observed_ms'])
        self.assertIs(NEW['endurance_qualification']['same_epoch_claimed'],False)
        self.assertNotEqual(r.epoch_reference(NEW)[0],NEW['endurance_tick'])
        self.assertEqual(r.epoch_reference(NEW)[0],read(ROOT/BASE['load_directory']/'health_summary.json')['last_stat']['uptime'])
        self.assertEqual(r.epoch_reference(OLD),(OLD['endurance_tick'],OLD['endurance_reset']))
        for flag in ('hardware_access','hardware_authorized','runtime_margin_accepted','full_resource_accepted','timing_performance_accepted'):
            self.assertIs(NEW[flag],False)

    def test_missing_short_cross_profile_and_unbound_baselines_are_refused(self):
        folder=self.folder('top-level')
        mutations=[('short',lambda e:e.__setitem__('observed_ms',59999)),
            ('bool-time',lambda e:e.__setitem__('observed_ms',True)),
            ('wrong-image',lambda e:e.__setitem__('elf_sha256','0'*64)),
            ('wrong-profile',lambda e:e.__setitem__('profile','debug')),
            ('missing-parent',lambda e:e.pop('endurance_evidence')),
            ('absolute-parent',lambda e:e.__setitem__('endurance_evidence',str(PARENT))),
            ('escape-load',lambda e:e.__setitem__('load_directory','runs/../outside')),
            ('unbound-parent',lambda e:e['inputs'].pop(BASE['endurance_evidence'])),
            ('unbound-meta',lambda e:e['inputs'].pop(META.relative_to(ROOT).as_posix())),
            ('unbound-health',lambda e:e['inputs'].pop(BASE['load_directory']+'/health_summary.json')),
            ('unbound-journal',lambda e:e['inputs'].pop(BASE['load_directory']+'/serial.jsonl')),
            ('changed-hash',lambda e:e['inputs'].__setitem__(BASE['load_directory']+'/summary.json','0'*64))]
        for label,change in mutations:
            value=copy.deepcopy(BASE);change(value);path=folder/(label+'.json');write(path,value)
            with self.subTest(label=label),self.assertRaises((ValueError,KeyError)):
                self.admit(path,cached_parent=True)
            CASES.append('top:'+label)

    def test_original_hour_requirement_is_not_replaced_by_sixty_seconds(self):
        folder=self.folder('parent')
        for label,change in (
            ('short-hour',lambda e:e.__setitem__('observed_ms',3599999)),
            ('bool-hour',lambda e:e.__setitem__('observed_ms',True)),
            ('nested-v3',lambda e:e.__setitem__('status',r.RELEASE_EPOCH_EVIDENCE)),
            ('debug-parent',lambda e:e.__setitem__('status',r.DEBUG_EVIDENCE))):
            parent=read(PARENT);change(parent);source=folder/(label+'-parent.json');write(source,parent)
            value=copy.deepcopy(BASE);name=source.relative_to(ROOT).as_posix()
            value['endurance_evidence']=name;value['inputs'][name]=sha(source)
            path=folder/(label+'.json');write(path,value)
            with self.subTest(label=label),self.assertRaises(ValueError):self.admit(path)
            CASES.append('parent:'+label)
        value=copy.deepcopy(BASE);path=folder/'self.json'
        value['endurance_evidence']=path.relative_to(ROOT).as_posix();write(path,value)
        with self.assertRaises(ValueError):self.admit(path)

    def cloned_load(self,label,change):
        folder=ROOT/'runs/soak'/('epoch-offline-'+RUN.name+'-'+label)
        folder.mkdir()
        source=ROOT/BASE['load_directory']
        for name in ('summary.json','health_summary.json','soak_meta.json','image_preflight.json','serial.jsonl',
                     'session.log','stat_frames.jsonl','pressure_summary.json','pressure_bursts.jsonl'):
            shutil.copyfile(source/name,folder/name)
        change(folder)
        value=copy.deepcopy(BASE);value['load_directory']=folder.relative_to(ROOT).as_posix()
        for path in folder.iterdir():value['inputs'][path.relative_to(ROOT).as_posix()]=sha(path)
        path=RUN/(label+'-evidence.json');write(path,value)
        return path

    def test_baseline_health_reset_ticks_and_raw_accounting_are_checked(self):
        def field(name,key,value):
            def change(folder):
                path=folder/name;data=read(path);data[key]=value
                path.write_text(json.dumps(data),encoding='utf-8')
            return change
        def frame(key,value):
            def change(folder):
                path=folder/'stat_frames.jsonl';rows=[json.loads(s) for s in path.read_text(encoding='utf-8-sig').splitlines()]
                rows[1]['Header'][key]=value
                path.write_text(''.join(json.dumps(row)+'\n' for row in rows),encoding='utf-8')
            return change
        def journal(folder):
            path=folder/'serial.jsonl';text=path.read_text(encoding='utf-8-sig')
            rows=[json.loads(line) for line in text.splitlines()]
            i=next(i for i,row in enumerate(rows) if row['phase']=='pressure-tx-written')
            del rows[i];path.write_text(''.join(json.dumps(row)+'\n' for row in rows),encoding='utf-8')
        for label,change in (
            ('reset',frame('reset','watchdog')),('backward',frame('uptime',0)),
            ('ambiguous',frame('uptime',0x80000000)),('health-error',frame('rxerr',1)),
            ('wd',frame('wd',False)),('feed-backward',frame('feeds',0)),
            ('wrong-duration',field('summary.json','duration_sec',3600)),
            ('reset-command',field('summary.json','reset',True)),
            ('meta-reset',field('soak_meta.json','reset_requested',True)),
            ('incomplete-health',field('health_summary.json','completed',False)),
            ('raw-write-missing',journal)):
            path=self.cloned_load(label,change)
            with self.subTest(label=label),self.assertRaises(ValueError):self.admit(path,cached_parent=True)
            CASES.append('baseline:'+label)

    def test_epoch_selector_never_silently_changes_legacy_interpretation(self):
        for label,change in (
            ('no-version',lambda p:p.pop('evidence_protocol')),
            ('debug',lambda p:p.__setitem__('profile','debug')),
            ('same-epoch-claim',lambda p:p['endurance_qualification'].__setitem__('same_epoch_claimed',True)),
            ('bad-tick',lambda p:p['resource_epoch'].__setitem__('tick',True))):
            plan=copy.deepcopy(NEW);change(plan)
            with self.subTest(label=label),self.assertRaises(ValueError):r.epoch_reference(plan)

    def test_both_collectors_use_the_explicit_resource_epoch_not_old_hour_tick(self):
        folder=self.folder('collectors');load=ROOT/BASE['load_directory']
        health=read(load/'health_summary.json');plan=copy.deepcopy(NEW)
        plan['endurance_tick']=health['last_stat']['uptime']+1000
        plan['resource_epoch']['tick']=health['first_stat']['uptime']-1
        plan.update(debug_tx_pause=False,debug_backpressure_stimulus=False)
        class Pressure(backpressure.Load):
            @property
            def directory(self):return load
        self.assertGreater(Pressure(SimpleNamespace(plan=plan)).validate()['commands'],0)
        args=SimpleNamespace(powershell='not-executed',port='not-opened',probe='not-opened',build_meta=META)
        class Resource(resource_hil.Backend):
            def invoke(self,*args):return 'summaryj: '+str(load/'summary.json'),' '
        backend=Resource(args,folder);backend.plan=plan
        backend.load();self.assertFalse(backend.hardware_access)
        legacy=copy.deepcopy(plan);legacy.pop('resource_epoch');legacy.pop('evidence_protocol')
        with self.assertRaises(ValueError):Pressure(SimpleNamespace(plan=legacy)).validate()


def main():
    global RUN,BASE,OLD,NEW,META,BUDGET,EVIDENCE,PARENT
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','budget','evidence','parent'):
        parser.add_argument('--'+name,type=Path)
    args=parser.parse_args()
    selected=(args.build_meta,args.budget,args.evidence,args.parent)
    if any(value is not None for value in selected):
        if not all(value is not None for value in selected):parser.error('select all four candidate/budget/epoch/parent paths together')
        META,BUDGET,EVIDENCE,PARENT=(value.resolve() for value in selected)
    RUN=ROOT/'runs/reference-resource-epoch-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    RUN.mkdir(parents=True)
    BASE=read(EVIDENCE)
    sources=('scripts/lib/reference_resources.py','scripts/lib/reference_resource_hil.py',
             'scripts/lib/reference_backpressure_hil.py','scripts/lib/timing_metrics_pressure.py',
             'scripts/test/run_reference_release_epoch_tests.py')
    inputs={name:sha(ROOT/name) for name in sources}
    for name in sources:
        target=RUN/'source'/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(ROOT/name,target)
    for path in (META,BUDGET,EVIDENCE,PARENT):inputs[path.relative_to(ROOT).as_posix()]=sha(path)
    OLD=r.prepare(META,BUDGET,PARENT,ROOT)
    NEW=r.prepare(META,BUDGET,EVIDENCE,ROOT)
    write(RUN/'legacy-plan.json',OLD);write(RUN/'epoch-plan.json',NEW)
    with (RUN/'stdout.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    for name,digest in inputs.items():assert sha(ROOT/name)==digest,name
    write(RUN/'result.json',dict(passed=result.wasSuccessful(),tests=result.testsRun,failures=len(result.failures),
        errors=len(result.errors),skipped=len(result.skipped),negative_cases=CASES,inputs=inputs,
        cached_parent_only_in_isolated_mutations=True,historical_fixture_not_current_epoch=True,
        hardware_access=False,new_CPU_executions=0,full_resource_accepted=False,complete_goal=False))
    print(json.dumps(dict(passed=result.wasSuccessful(),tests=result.testsRun,artifacts=str(RUN))))
    return int(not result.wasSuccessful())


if __name__=='__main__':raise SystemExit(main())
