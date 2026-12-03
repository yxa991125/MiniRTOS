"""Offline native PendSV boundary ELF/observer controls; never opens a device."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
from pathlib import Path
import struct
import sys
from types import SimpleNamespace
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import context_probe as observe
import context_probe_image as image
import context_probe_hil as hil
import context_boundary as boundary
import timing_hil as common
from elftools.elf.elffile import ELFFile


def snapshot(plan):
    spec = plan['inspection']
    positive = spec['variant'] == 9
    psp = 0x20017FE0 if positive else boundary.FRAME
    pc = spec['resume_range'][1] if positive else spec['resume_range'][0]
    w = [0]*256
    w[:32] = [0x43585042,1,spec['variant'],0,1 if positive else 2,14,1,20,1,
        psp,psp-40,0xFFFFFFFD,3,2 if positive else 0,0,boundary.marker_hash(),int(positive),
        0x800,5,0x20010000,0x1308001D,0x20016000,0x10000009,pc,psp,0,0,0,40,32,2 if positive else 1,0]
    frame = [boundary.STATE,1,0,0,0,0,pc,1<<24]
    record = [0]*19 if positive else [2,0x4358464C,1,3,14,0,0,0xFFFFFFFD,psp,1,1,
        0x20010000,32768,0,0,0,0,0x2001FF00,psp]
    state = [2,1]+[0x44440004+i for i in range(8)]+[3,psp+32,3,0,0,0] if positive else [1]+[0]*11+[3,0,0,0]
    result = dict(proof=[2]+w,record=record,tick=[20],trace=[1,2,0,0,0,0,0,0,2],state0=state,
        marker=[boundary.SENTINEL+i for i in range(10)],hardware_frame=[0]*8 if positive else frame,
        mpu_type=[0x800,5],dhcsr=[0],icsr=[14],cfsr=[0,0],fault_address=[0,0],debug_cr=[0,0],
        optcr=[1<<5],rcc_csr=[0],cpacr=[0x500000],fpccr=[0x80000000],fpdscr=[0])
    if positive:
        result['stack'] = [0x44440004+i for i in range(8)]+[3,0xFFFFFFFD]+frame
    return result


def wire(value,plan):
    return ' '.join(hex(w) for name,_,_ in observe.spans(plan) for w in value[name]).encode()


def serial(plan):
    s = plan['inspection']
    v = s['vectors']
    result = (f"boot ok (F411)\r\nreset=software\r\nMSP=0x2001fe00 PSP=0x00000000 VTOR=0x00000000\r\n"
        f"VEC PendSV=0x{v['pendsv']:08x} SysTick=0x{v['systick']:08x}\r\ncpu=84000000Hz\r\n"
        f"PENDSV_NATIVE_ARMED variant={s['variant']} actors=1 watchdog=false trusted_injection=false\r\n"
        f"PENDSV_NATIVE_RESULT variant={s['variant']} result=0\r\n")
    if s['variant'] == 10:
        a,n,st,z = image.DOMAINS[0]
        result += (f'MPU_FAULT pid=Some(1) domain=Some(Protected(Domain {{ arena: Region {{ start: {a}, size: {n} }}, '
            f'stack: Region {{ start: {st}, size: {z} }}, permissions: 0 }})) exception=14 cfsr=0x0 hfsr=0x0 '
            'exc_return=0xfffffffd address=None bus_address=None pc=None\r\n')
    return result.encode()


class Time:
    def __init__(self): self.now = 0
    def clock(self): return self.now
    def sleep(self,s): self.now += round(s*1_000_000_000)


class Reader:
    def __init__(self,replies,timer,duration=10_000_000):
        self.replies,self.timer,self.duration = list(replies),timer,duration
        self.calls,self.failed,self.last_raw = [],False,b''
    def _exchange(self,request):
        self.calls.append(request)
        reply = self.replies.pop(0)
        self.timer.now += self.duration
        if isinstance(reply,Exception): raise reply
        self.last_raw = reply
        return reply


class Tests(unittest.TestCase):
    plans, images = [], []

    def test_actual_four_images_and_exact_snapshot_serial_protocol(self):
        self.assertEqual(len(self.plans),4)
        for plan in self.plans:
            good = snapshot(plan)
            observe.validate(observe.decode(wire(good,plan),plan),plan)
            self.assertTrue(observe.validate_serial(serial(plan),plan)['serial_verified'])
            self.assertFalse(plan['hardware_access'] or plan['complete_goal'])
            self.assertLessEqual(len(wire(good,plan))+1,16384)
            for raw in (wire(good,plan)+b' 0',wire(good,plan).rsplit(b' ',1)[0]):
                with self.assertRaises(ValueError): observe.decode(raw,plan)

    def test_old_successful_compile_without_mpu_define_is_rejected(self):
        for directory in ('20261103_182546_0109e0_f411-nucleo_release_context-probe',
                          '20261103_182624_960f01_f411-nucleo_debug_context-probe'):
            with self.assertRaisesRegex(ValueError,'gate|validate_outgoing'):
                image.audit((ROOT/'runs/build'/directory/'CortexOS.elf').read_bytes(),9)

    def test_elf_identity_island_vectors_gate_and_actor_mutations_are_refused(self):
        for data,variant,plan in self.images:
            elf = ELFFile(io.BytesIO(data))
            spec = plan['inspection']
            identity = elf.get_section_by_name('.cortexos.identity')['sh_addr']
            entry = spec['entry']&~1
            addresses = [0x08000038,0x0800003c,identity+20,spec['descriptor_address']+16,
                spec['descriptor_address']+80,spec['descriptor_address']+92,spec['descriptor_address']+108,
                entry+30,entry+40,entry+56,spec['save_gate']['pendsv']+32,spec['save_gate']['gate_call']]
            for at in addresses:
                raw = bytearray(data)
                segments = [s for s in elf.iter_segments() if s['p_type']=='PT_LOAD' and s['p_paddr']<=at<s['p_paddr']+s['p_filesz']]
                self.assertEqual(len(segments),1)
                offset = segments[0]['p_offset']+at-segments[0]['p_paddr']
                raw[offset] ^= 1
                with self.subTest(variant=variant,address=hex(at)),self.assertRaises(ValueError): image.audit(bytes(raw),variant)

    def test_no_missing_target_or_fabricated_fault_or_marker_receipt(self):
        for plan in self.plans:
            for index in (0,1,2,3,4,5,6,7,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32):
                bad = snapshot(plan)
                bad['proof'][index+1] ^= 1 if index!=7 else 128
                if index==13: bad['proof'][index+1] = 1
                with self.subTest(variant=plan['inspection']['variant'],word=index),self.assertRaises(ValueError): observe.validate(bad,plan)
            bad = snapshot(plan);bad['proof'][0] = 1
            with self.assertRaises(ValueError): observe.validate(bad,plan)
            for i in range(10):
                bad = snapshot(plan);bad['marker'][i] ^= 1
                with self.assertRaises(ValueError): observe.validate(bad,plan)

    def test_each_saved_and_resumed_integer_word_and_negative_record(self):
        for plan in self.plans:
            if plan['inspection']['variant']==9:
                for i in range(8):
                    bad = snapshot(plan);bad['state0'][i+2] ^= 1
                    with self.assertRaises(ValueError): observe.validate(bad,plan)
                for i in range(10):
                    bad = snapshot(plan);bad['stack'][i] ^= 1
                    with self.assertRaises(ValueError): observe.validate(bad,plan)
                bad = snapshot(plan)
                bad['proof'][10] -= 8;bad['proof'][11] -= 8;bad['proof'][25] -= 8
                bad['state0'][11] -= 8
                with self.assertRaises(ValueError): observe.validate(bad,plan)
            else:
                for i in (0,1,2,3,4,5,6,7,8,10,11,12,13,14,15,16,18):
                    bad = snapshot(plan);bad['record'][i] ^= 4
                    with self.subTest(record_word=i),self.assertRaises(ValueError): observe.validate(bad,plan)
            for name,mutated in (('mpu_type',[0,0]),('cfsr',[1,0]),('cpacr',[0xF00000]),('fpccr',[0xC0000000]),
                ('dhcsr',[2]),('debug_cr',[0,1]),('rcc_csr',[1<<29]),('icsr',[6]),('optcr',[0]),('fpdscr',[1])):
                bad = snapshot(plan);bad[name] = mutated
                with self.assertRaises(ValueError): observe.validate(bad,plan)

    def test_stable_nonhalting_window_and_first_failure_no_retry(self):
        for plan in self.plans:
            good = snapshot(plan);raw = wire(good,plan)
            clock = Time();reader = Reader([raw]*3,clock)
            result = observe.collect(reader,plan,lambda r:None,clock.clock,clock.sleep)
            self.assertGreaterEqual(result['conservative_pc_span_ns'],10_000_000_000)
            for change in ('reset','tick','trace','transport','late'):
                bad = deepcopy(good)
                if change=='reset': bad['dhcsr'][0] |= 1<<25
                if change in ('tick','trace'): bad[change][0] += 1
                clock = Time();reply = OSError('offline transport control') if change=='transport' else wire(bad,plan)
                reader = Reader([raw,reply],clock,1_000_000_000 if change=='late' else 10_000_000)
                with self.assertRaises((ValueError,OSError)): observe.collect(reader,plan,lambda r:None,clock.clock,clock.sleep)
                self.assertTrue(reader.failed);self.assertLessEqual(len(reader.calls),2)

    def test_serial_missing_duplicate_forged_and_trailing_progress_is_refused(self):
        for plan in self.plans:
            raw = serial(plan)
            for bad in (raw[:-1],raw+raw,raw+b'PENDSV_NATIVE_RESULT variant=9 result=0\r\n',
                raw.replace(b'reset=software',b'reset=iwdg'),raw.replace(b'trusted_injection=false',b'trusted_injection=true'),
                raw.replace(b'result=0',b'result=1'),raw.replace(b'cpu=84000000',b'cpu=42000000'),raw+b'\x00'):
                with self.assertRaises(ValueError): observe.validate_serial(bad,plan)
            self.assertEqual(observe.validate_serial(b'old partial'+raw,plan)['pre_admission_bytes'],11)

    def test_fixed_reader_and_debug_preflight_cannot_operate_devices(self):
        for plan,meta in zip(self.plans,self.metas):
            reader = hil.FixedReader(SimpleNamespace(getpeername=lambda:('127.0.0.1',6666)),plan)
            for request in ('halt','reset run','read_memory 0 32 1',reader.request+' '):
                with self.assertRaises(ValueError): reader._exchange(request)
            if plan['profile']=='debug':
                obj = object.__new__(hil.Backend)
                obj.args = SimpleNamespace(build_meta=meta)
                with self.assertRaisesRegex(ValueError,'release receipt'): obj.prepare_plan()
        from app_isolation_hil import Backend
        self.assertIs(hil.Backend.flash,Backend.flash)
        self.assertIs(hil.Backend.reset,Backend.reset)
        self.assertIs(hil.Backend.readback,Backend.readback)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-meta',type=Path,action='append',required=True)
    args = parser.parse_args()
    run = ROOT/'runs/context-boundary-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    error,inputs,test_count = None,{},0
    Tests.metas = args.build_meta
    try:
        for meta in args.build_meta:
            plan = image.prepare(meta,ROOT)
            Tests.plans.append(plan);inputs.update(plan['inputs'])
            Tests.images.append(((meta.parent/'CortexOS.elf').read_bytes(),plan['inspection']['variant'],plan))
            common.write_json(run/(plan['profile']+'-'+str(plan['inspection']['variant'])+'.plan.json'),plan)
        assert len(Tests.plans)==4 and {(p['profile'],p['inspection']['variant']) for p in Tests.plans}=={
            (p,v) for p in ('debug','release') for v in (9,10)}, 'exact native pair/profile matrix required'
        stream = io.StringIO()
        result = unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        test_count = result.testsRun
        (run/'tests.log').write_text(stream.getvalue(),encoding='utf-8');print(stream.getvalue())
        assert result.wasSuccessful(), 'observer controls failed'
    except Exception as failure: error = repr(failure)
    finally:
        for directory in ('20261103_182546_0109e0_f411-nucleo_release_context-probe',
                          '20261103_182624_960f01_f411-nucleo_debug_context-probe'):
            path = ROOT/'runs/build'/directory/'CortexOS.elf'
            inputs[path.relative_to(ROOT).as_posix()] = image.sha(path.read_bytes())
        for path in (Path(__file__),ROOT/'scripts/lib/context_probe_hil.py'):
            inputs[path.relative_to(ROOT).as_posix()] = image.sha(path.read_bytes())
        common.write_json(run/'result.json',dict(status='passed' if error is None else 'failed',error=error,
            actual_elfs=len(Tests.plans),unit_tests=test_count,inputs=inputs,
            hardware_access=False,cpu_boundary_accepted=False,complete_goal=False))
        print('Artifacts:',run)
    return 1 if error else 0


if __name__=='__main__': raise SystemExit(main())
