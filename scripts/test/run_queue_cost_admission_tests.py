"""Offline exact-image and formal-entry checks. Never opens a probe or serial port."""
import copy
import json
from pathlib import Path
import subprocess
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import queue_cost_deadline_admission as a
import queue_cost_clock_fixed_admission as preceding
import queue_cost_admission as historical
import queue_cost_hil as h


class Admission(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.records = {v:a.preflight(ROOT/'runs/build'/c[1]/'build_meta.json') for v,c in a.CASES.items()}
        cls.composition = a.read_json(ROOT/next(iter(a.PROOFS)))
        cls.irq = a.read_json(ROOT/(a.BASE+'irq-lifetime.json'))

    def test_historical_source_is_stale(self):
        for checker in (historical, preceding):
            for _, directory, _ in checker.CASES.values():
                with self.assertRaisesRegex(ValueError, 'source changed'):
                    checker.preflight(ROOT/'runs/build'/directory/'build_meta.json')

    def test_three_real_images(self):
        self.assertEqual([r['resources']['msp']['upper'] for r in self.records.values()],[7868,7868,7764])
        for v,r in self.records.items():
            self.assertEqual(r['status'],'diagnostic-resource-admitted')
            self.assertFalse(r['hardware_access'])
            self.assertFalse(r['device_execution_authorized'])
            self.assertEqual(bool(r['stage_bank']),v!='control')

    def test_metadata_rejections(self):
        v = 'control'; _,directory,digest = a.CASES[v]
        meta = a.read_json(ROOT/'runs/build'/directory/'build_meta.json')
        for field,value in [('board','f103c8-bluepill'),('profile','debug'),('mode','protected-reference'),
                            ('queue_cost_variant','fine'),('firmware_sha256','0'*64),('status','failed'),
                            ('svc_stages',True),('svc_envelope',False),('lse_reference',False),
                            ('flash_allowed',False),('timing_verified',True),('fault_case','guard')]:
            with self.subTest(field=field):
                changed = dict(meta); changed[field] = value
                with self.assertRaises(ValueError): a.check_meta(changed,v,digest)

    def test_resource_rejections(self):
        row = self.composition['candidates'][2]; irq = self.irq['candidates'][2]
        mutations = [lambda x:x.update(elf_sha256='0'*64),lambda x:x.update(kernel_bytes=65537),
            lambda x:x['msp'].update(hardware_frame_count=10),lambda x:x['msp'].update(capacity=16384),
            lambda x:x['msp'].update(upper=8193),lambda x:x['msp'].update(margin=1000),
            lambda x:x['tasks'].pop(),lambda x:x['tasks'][0].update(context_reserve=76),
            lambda x:x['idle'].update(capacity=128)]
        for index,change in enumerate(mutations):
            with self.subTest(mutation=index):
                changed = copy.deepcopy(row); change(changed)
                with self.assertRaises(ValueError): a.check_resources(changed,irq,'B1',a.CASES['control'][2])

    def test_irq_rejections(self):
        row = self.composition['candidates'][2]; irq = self.irq['candidates'][2]
        for field,value in [('enabled_irqs',[6,28,38,50]),('iser',[64,64,0])]:
            changed = dict(irq); changed[field] = value
            with self.assertRaises(ValueError): a.check_resources(row,changed,'B1',a.CASES['control'][2])

    def test_proof_hash_change_rejected(self):
        path = ROOT/'runs/build'/a.CASES['control'][1]/'build_meta.json'
        original = a.sha
        with patch.object(a,'sha',side_effect=lambda p:'0'*64 if Path(p).name=='composition-result.json' else original(p)):
            with self.assertRaisesRegex(ValueError,'proof changed'): a.preflight(path)

    def test_source_change_rejected(self):
        original = a.sha
        with patch.object(a,'sha',side_effect=lambda p:'0'*64 if Path(p).name=='startup.rs' else original(p)):
            with self.assertRaisesRegex(ValueError,'source changed'):
                a.preflight(ROOT/'runs/build'/a.CASES['control'][1]/'build_meta.json')

    def test_restore_real_identity(self):
        plan = h.restore_plan(h.RESTORE/'build_meta.json')
        self.assertEqual(plan['elf_sha256'],h.RESTORE_SHA)
        self.assertFalse(plan['current_source_match_claimed'])

    def test_case_selection(self):
        self.assertEqual(h.cases('0,6,17,28'),[0,6,17,28])
        self.assertEqual(len(h.cases(','.join(map(str,range(32))))),32)
        for value in ('','0,0','-1','32','0,','0;1','0, 1'):
            with self.subTest(value=value),self.assertRaises(ValueError): h.cases(value)

    def args(self):
        return SimpleNamespace(offline_plan=True,probe=h.PROBE,port='COM6',confirmed_f411=True,
            motion_disconnected=True,cases='0,6,17,28',
            build_meta=ROOT/'runs/build'/a.CASES['control'][1]/'build_meta.json',
            restore_build_meta=h.RESTORE/'build_meta.json')

    def test_plan_no_transport(self):
        with patch('subprocess.Popen',side_effect=AssertionError('transport forbidden')):
            result = h.make_plan(self.args())
        self.assertEqual(result['target_calls'],32)
        self.assertFalse(result['experiment_executed'])

    def test_runtime_and_endpoint_gates(self):
        for field,value in [('offline_plan',False),('probe','another-probe'),('port','COM1'),
                            ('confirmed_f411',False),('motion_disconnected',False)]:
            args = self.args(); setattr(args,field,value)
            with self.subTest(field=field), self.assertRaises(ValueError): h.make_plan(args)

    def test_powershell_rejects_incomplete_or_mixed_mode_before_tools(self):
        base = ['powershell.exe','-NoProfile','-ExecutionPolicy','RemoteSigned','-File',
            str(ROOT/'scripts/test/run_mpu_hil.ps1'),'-BuildMeta','not-read.json','-Port','COM6','-Probe',h.PROBE]
        for extra in [ ['-QueueCostOfflinePlan'], ['-QueueCostProbe'],
            ['-QueueCostProbe','-QueueCostOfflinePlan','-QueueCostCases','0',
             '-QueueCostRestoreBuildMeta','not-read.json','-Python','must-not-launch',
             '-ConfirmF411','-MotionDisconnected','-TimingMetrics'] ]:
            with self.subTest(extra=extra):
                result = subprocess.run(base+extra,cwd=ROOT,capture_output=True,text=True,timeout=20)
                self.assertNotEqual(result.returncode,0)
                self.assertIn('Queue',result.stdout+result.stderr)
                self.assertNotIn('must-not-launch :',result.stdout+result.stderr)


if __name__ == '__main__':
    unittest.main()
