"""Actual native startup ELFs and commit/phase/pending/alias refusal controls."""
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
ROOT=Path(__file__).resolve().parents[2];sys.path.insert(0,str(ROOT/'scripts/lib'));sys.path.insert(0,str(ROOT/'scripts/test'))
import startup_probe as observe
import startup_probe_image as image
import timing_hil as common
import run_context_probe_tests as clock

def snapshot(plan):
    spec=plan['inspection'];v=spec['variant'];neg=v!=1;reason=spec['reason']
    value={name:[0]*n for name,_,n in observe.spans(plan)}
    before=[0,0,0xF0,4,83999,0,0,0x10000000,0xF0F00000,0x70000,0x200,0,64,64,0,0,0,0,0,0,0,
            (1<<28)|(1<<26),0x20,0,0,0,0,0,4,0,0xF00000,0]
    mutated=list(before);changes={2:(0,1),3:(1,1),4:(2,0x80),5:(7,0x80000000),6:(3,5),7:(3,6),8:(4,83998),9:(3,0),10:(13,320)}
    if neg:at,new=changes[v];mutated[at]=new
    after=list(mutated);after[0]=1
    if not neg:after[2]=0;after[3]=7;after[25]=15;after[26]=64;after[27]=4;after[31]=0x20006000
    w=[0]*320
    w[:32]=[0x43585352,1,v,0,int(neg),reason,reason,int(neg),0 if neg else 15,0,1,int(v==3),
        0x80 if v==4 else 0xF0 if neg else 0,0 if neg else 64,1 if neg else 0,5,0,1500,0,0,1,4,
        0 if neg else 4,4,0 if neg else 1,0x2001F000,0 if neg else 0x20006000,0,0,mutated[3] if neg else 7,1,2 if neg else 3]
    w[32:64]=before;w[64:96]=mutated;w[96:128]=after
    for i,row in enumerate(spec['rows']):
        head=[spec['entries'][i],row[4]];frame=[0]*8+[3,0xFFFFFFFD,row[0],0,0,0,0,0x08001001,0x08002001+4*i,0x01000000]
        w[128+2*i:130+2*i]=head;w[136+2*i:138+2*i]=head
        w[144+18*i:162+18*i]=frame;w[216+18*i:234+18*i]=frame
        value['head'+str(i)]=head;value['frame'+str(i)]=frame
    value.update(proof=[2]+w,trace=[4]+[0]*8 if neg else [4,4,1,3,0,0,0,0,4],mpu_type=[0x800,5],optcr=[32],
        icsr=[(1<<28)|(1<<26)] if neg else [15],systick=[mutated[3] if neg else 7,mutated[4]],
        nvic_enable=mutated[12:15],priorities=mutated[6:9],irq6=[0x200000])
    scalars={'tick':w[13],'feeds':0,'enabled':0,'reset_reason':spec['runtime']['reset_reason']['software_value'],
             'phase':1 if neg else 3,'armed':0 if neg else 1,'boot_pending':0,'pid':w[14]}
    words={}
    for name,number in scalars.items():
        obj=spec['runtime'][name];at=obj['address']&~3;shift=(obj['address']&3)*8;mask=255 if obj['bytes']==1 else 0xFFFFFFFF
        words[at]=(words.get(at,0)&~(mask<<shift))|(number<<shift)
    for name in scalars:value[name]=[words[spec['runtime'][name]['address']&~3]]
    return value
def wire(value,plan):return ' '.join(hex(w) for name,_,_ in observe.spans(plan) for w in value[name]).encode()

class Tests(unittest.TestCase):
    plans=[]
    def test_twenty_actual_elfs_have_typed_workers_and_real_commit_targets(self):
        self.assertEqual(len(self.plans),20)
        for plan in self.plans:
            value=observe.decode(wire(snapshot(plan),plan),plan);result=observe.validate(value,plan)
            self.assertEqual(result['late_arm_rejected'],plan['inspection']['variant']!=1)
            self.assertEqual(result['actual_roles'],4)
    def test_injected_policy_pending_and_initial_frames_are_not_optional(self):
        for plan in self.plans:
            good=snapshot(plan)
            for offset in (0,1,2,3,4,5,6,7,10,15,16,17,18,19,20,21,23,25,27,28,29,30,31,32,34,35,36,39,44,45,53,64,66,67,68,71,76,77,85,128,129,136,137,144,152,153,154,160,161,288,319):
                bad=deepcopy(good);bad['proof'][1+offset]^=1
                with self.subTest(variant=plan['inspection']['variant'],offset=offset),self.assertRaises(ValueError):observe.validate(bad,plan)
    def test_phase_flags_or_fake_live_state_cannot_replace_real_arm_rejection(self):
        for plan in self.plans:
            good=snapshot(plan)
            for name,at,bit in [('proof',0,1),('phase',0,1),('armed',0,1),('boot_pending',0,1),('tick',0,1),('feeds',0,1),
                    ('record',0,1),('cfsr',0,1),('mpu_type',1,1),('nvic_enable',0,1),('nvic_active',0,1),
                    ('priorities',0,32),('irq6',0,1<<21),('debug_cr',0,1),('dhcsr',0,2),('rcc_csr',0,1<<29),('frame0',0,1)]:
                if name in plan['inspection']['runtime'] and plan['inspection']['runtime'][name]['bytes']==1:
                    bit<<=(plan['inspection']['runtime'][name]['address']&3)*8
                bad=deepcopy(good);bad[name][at]^=bit
                with self.subTest(name=name),self.assertRaises(ValueError):observe.validate(bad,plan)
    def test_complete_stop_observation_and_failure_never_retries(self):
        for plan in self.plans:
            good=snapshot(plan);timer=clock.Time();raw=wire(good,plan)
            result=observe.collect(clock.Reader([raw]*3,timer),plan,lambda row:None,timer.clock,timer.sleep)
            self.assertGreaterEqual(result['conservative_pc_span_ns'],10_000_000_000)
            bad=deepcopy(good);bad['proof'][0]=1;timer=clock.Time();reader=clock.Reader([raw,wire(bad,plan)],timer)
            with self.assertRaises(ValueError):observe.collect(reader,plan,lambda row:None,timer.clock,timer.sleep)
            self.assertTrue(reader.failed);self.assertEqual(len(reader.calls),2)
    def test_exact_terminal_serial_is_separate_from_ram_success(self):
        for plan in self.plans:
            spec=plan['inspection'];v=spec['vectors']
            raw=(f"boot ok (F411)\r\nreset=software\r\nMSP=0x2001fe00 PSP=0x00000000 VTOR=0x00000000\r\n"
                 f"VEC PendSV=0x{v['pendsv']:08x} SysTick=0x{v['systick']:08x}\r\ncpu=84000000Hz\r\n"
                 f"STARTUP_NATIVE_ARMED variant={spec['variant']} actors=4 watchdog=false\r\n"
                 f"STARTUP_NATIVE_RESULT 0 reason={spec['reason']}\r\n").encode()
            self.assertTrue(observe.validate_serial(raw,plan)['serial_verified'])
            for bad in (raw.replace(b'RESULT 0',b'RESULT 1'),raw+b'extra\r\n',raw.replace(b'actors=4',b'actors=5'),b'\0'+raw):
                with self.assertRaises(ValueError):observe.validate_serial(bad,plan)

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--build-matrix',type=Path,required=True);args=parser.parse_args()
    run=ROOT/'runs/startup-probe-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6]);run.mkdir(parents=True)
    inputs,error={},None
    try:
        rows=json.loads(args.build_matrix.read_text(encoding='utf-8-sig'));selected=[r for r in rows if r['mode']=='startup-probe']
        assert len(selected)==20 and {(r['startup_case'],r['profile']) for r in selected}=={(c,p) for c in image.CASES for p in ('debug','release')}
        for row in selected:
            plan=image.prepare(ROOT/'runs/build'/row['directory']/'build_meta.json',ROOT);assert plan['firmware_sha256']==row['elf']
            Tests.plans.append(plan);inputs.update(plan['inputs'])
        stream=io.StringIO();result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (run/'tests.log').write_text(stream.getvalue(),encoding='utf-8');print(stream.getvalue());assert result.wasSuccessful()
        for p in (Path(__file__),Path(clock.__file__),args.build_matrix):inputs[p.resolve().relative_to(ROOT).as_posix()]=image.sha(p.read_bytes())
    except Exception as failure:error=repr(failure)
    common.write_json(run/'result.json',dict(status='passed' if error is None else 'failed',error=error,unit_tests=5,
        actual_elfs=len(Tests.plans),inputs=inputs,hardware_access=False,native_arm_accepted=False,goal_complete=False))
    print('Artifacts:',run);return int(error is not None)
if __name__=='__main__':raise SystemExit(main())
