"""Eight native IRQ ELFs and independent frame/padding/stop refusal controls."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
from pathlib import Path
import sys
import unittest
from uuid import uuid4

sys.dont_write_bytecode=True
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'));sys.path.insert(0,str(ROOT/'scripts/test'))
import context_probe as observe
import context_probe_image as image
import timing_hil as common
import run_context_probe_tests as fp

def snapshot(plan):
    spec=plan['inspection'];index=spec['variant']-5;pad=(index&1)*4;floating=bool(index&2);size=104 if floating else 32
    value={name:[0]*count for name,_,count in observe.spans(plan)}
    w=[0]*512
    w[:32]=[0x43584952,1,spec['variant'],0,130,15,0,1,0,0,2,3,64,64,64,64,1,0,1,index,
            0,0,0x500000,0x80000000,0x20019F00,0x2001F000,0,0x1000000,0x200,1,6,4]
    frame=[0]*26;frame[:8]=[spec['runtime']['packet']['address'],index,0,0,0,0,spec['resume_range'][0],0x100000F|(0x200 if pad else 0)]
    if floating:frame[8:25]=[0x71000000+i*0x10101 for i in range(16)]+[0x00C00002]
    before=0x2001F100+pad
    packet=[before,before,before-size-pad,0xFFFFFFE1 if floating else 0xFFFFFFF1,frame[7],64,22,130,0]+(
        frame[8:25] if floating else [0]*17)+[1,2,260,130]
    first=list(packet);first[7]=first[29]=1;first[27]=1;first[28]=2
    w[32:62]=packet;w[62:92]=first;w[328:354]=frame;w[354:380]=frame
    value['packet']=packet
    for role in range(2):
        state=[0]*90;control=7 if role==0 else 3
        state[41:49]=[(0x41000000 if role==0 else 0x52000000)+i*0x10101 for i in range(8)]
        if role==0:state[49:82]=[0x3F100000+i*0x10101 for i in range(32)]+[0x00400001]
        state[82:]=[64,64,control,0,0xffffffff,0x80000000|pad,control,image.DOMAINS[role][0]]
        value['state'+str(role)]=state;w[92+90*role:182+90*role]=state
        size_psp=104 if role==0 else 32;stack,n=image.DOMAINS[role][2:]
        row=[stack+n-size_psp-2*pad,size_psp,0x1000000|(0x200 if pad else 0),pad,1,role+1,0xF00000 if role==0 else 0x500000,1]
        w[304+8*role:312+8*role]=row
    stack,n=image.DOMAINS[0][2:];w[320:328]=[stack+n-104,104,0x1000000,0,0,1,0xF00000,1]
    value['guard']=[0x1A2B3C4D]*32;w[272:304]=value['guard'];value['proof']=[2]+w
    value.update(tick=[130],trace=[2,130,130,0,0,0,0,0,130],mpu_type=[0x800,5],optcr=[32],icsr=[15],
        cpacr=[0x500000],fpccr=[0x80000000],nvic_enable=[64,64,0],core_priorities=[0,0x10000000,0xF0F00000],
        ccr=[0x200],irq6_priority=[0x200000])
    return value

class Tests(unittest.TestCase):
    plans=[]
    def test_handler_npriv_is_not_thread_privilege_or_a_bypass(self):
        for plan in self.plans:
            for control in (0,1,4,5):
                good=snapshot(plan);good['proof'][7]=control
                good['proof'][1+32+8]=control;good['packet'][8]=control
                self.assertTrue(observe.validate(good,plan)['real_nested_irq'])
                for field,bad_value in ((5,0),(6,2),(6,3),(6,6),(6,7),(6,8)):
                    bad=deepcopy(good);bad['proof'][1+field]=bad_value
                    with self.assertRaises(ValueError):observe.validate(bad,plan)
            bad=snapshot(plan);bad['proof'][7]=1
            with self.assertRaises(ValueError):observe.validate(bad,plan)
    def test_all_four_cases_bind_actual_debug_release_elfs(self):
        self.assertEqual(len(self.plans),8)
        for plan in self.plans:
            value=snapshot(plan)
            result=observe.validate(observe.decode(fp.wire(value,plan),plan),plan)
            self.assertTrue(result['real_nested_irq']);self.assertFalse(result['full_stack_budget_accepted'])
            self.assertEqual(result['handler_frame_bytes'],104 if plan['inspection']['variant']>=7 else 32)
    def test_frame_geometry_core_fp_and_initial_boundary_cannot_be_forged(self):
        for plan in self.plans:
            good=snapshot(plan)
            for offset in (0,1,2,3,4,5,7,8,9,10,11,12,13,14,15,16,18,19,20,21,29,30,31,32,33,34,35,36,37,38,
                           60,61,62,63,64,65,66,67,68,69,89,90,91,272,304,305,306,307,308,309,310,311,320,321,322,323,324,325,
                           328,329,334,335,354,355,360,361,380,511):
                bad=deepcopy(good);bad['proof'][1+offset]^=1
                with self.subTest(variant=plan['inspection']['variant'],offset=offset),self.assertRaises(ValueError):observe.validate(bad,plan)
            for at in (336,337,351,352,362,363,377,378):
                bad=deepcopy(good);bad['proof'][1+at]^=1
                with self.assertRaises(ValueError):observe.validate(bad,plan)
    def test_private_patterns_and_runtime_oracle_must_agree(self):
        for plan in self.plans:
            good=snapshot(plan)
            for role in range(2):
                for at in (0,8,41,48,49,80,81,82,83,84,85,86,87,88,89):
                    bad=deepcopy(good);bad['state'+str(role)][at]^=1
                    bad['proof'][1+92+role*90+at]^=1
                    with self.subTest(role=role,at=at),self.assertRaises(ValueError):observe.validate(bad,plan)
    def test_native_policy_faults_or_halting_cannot_pass(self):
        for plan in self.plans:
            good=snapshot(plan)
            for name,at,bit in [('record',0,1),('cfsr',0,1),('mpu_type',1,1),('dhcsr',0,2),('debug_cr',0,1),
                    ('rcc_csr',0,1<<29),('nvic_enable',2,1),('nvic_active',0,1),('core_priorities',0,32),
                    ('demcr',0,1<<16),('ccr',0,1<<9),('irq6_priority',0,1<<21),('fpccr',0,1),('guard',0,1)]:
                bad=deepcopy(good);bad[name][at]^=bit
                with self.subTest(field=name),self.assertRaises(ValueError):observe.validate(bad,plan)
    def test_stable_stop_and_exact_serial_then_fail_fast_on_progress(self):
        for plan in self.plans:
            good=snapshot(plan);timer=fp.Time();raw=fp.wire(good,plan)
            result=observe.collect(fp.Reader([raw]*3,timer),plan,lambda row:None,timer.clock,timer.sleep)
            self.assertGreaterEqual(result['conservative_pc_span_ns'],10_000_000_000)
            legacy=deepcopy(plan);legacy['inspection']['variant']=1
            wire=fp.serial(legacy).replace(b'FP_NATIVE',b'IRQ_NATIVE').replace(b'variant=1',f"variant={plan['inspection']['variant']}".encode())
            self.assertTrue(observe.validate_serial(wire,plan)['serial_verified'])
            with self.assertRaises(ValueError):observe.validate_serial(wire.replace(b'RESULT 0',b'RESULT 1'),plan)
            bad=deepcopy(good);bad['packet'][0]^=1
            timer=fp.Time();reader=fp.Reader([raw,fp.wire(bad,plan)],timer)
            with self.assertRaises(ValueError):observe.collect(reader,plan,lambda row:None,timer.clock,timer.sleep)
            self.assertEqual(len(reader.calls),2);self.assertTrue(reader.failed)

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--build-matrix',type=Path,required=True);args=parser.parse_args()
    run=ROOT/'runs/context-irq-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6]);run.mkdir(parents=True)
    inputs,error={},None
    try:
        rows=json.loads(args.build_matrix.read_text(encoding='utf-8-sig'))
        selected=[r for r in rows if r['mode']=='context-probe' and r['context_case'] in image.CASES[4:8]]
        assert {(r['context_case'],r['profile']) for r in selected}=={(c,p) for c in image.CASES[4:8] for p in ('debug','release')} and len(selected)==8
        for row in selected:
            plan=image.prepare(ROOT/'runs/build'/row['directory']/'build_meta.json',ROOT)
            assert plan['firmware_sha256']==row['elf'];Tests.plans.append(plan);inputs.update(plan['inputs'])
        stream=io.StringIO();result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (run/'tests.log').write_text(stream.getvalue(),encoding='utf-8');print(stream.getvalue());assert result.wasSuccessful()
        for path in (Path(__file__),Path(fp.__file__),args.build_matrix):inputs[path.resolve().relative_to(ROOT).as_posix()]=image.sha(path.read_bytes())
    except Exception as failure:error=repr(failure)
    common.write_json(run/'result.json',dict(status='passed' if error is None else 'failed',error=error,
        unit_tests=6,actual_elfs=len(Tests.plans),inputs=inputs,hardware_access=False,goal_complete=False))
    print('Artifacts:',run);return int(error is not None)

if __name__=='__main__':raise SystemExit(main())
