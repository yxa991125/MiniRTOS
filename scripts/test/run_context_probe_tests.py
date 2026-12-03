"""Actual native FP ELF bindings and fail-closed observer/entry controls, no hardware."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import context_probe as observe
import context_probe_image as image
import context_probe_hil as hil
import timing_hil as common
from elftools.elf.elffile import ELFFile


def snapshot(plan):
    spec = plan['inspection']
    variant, count = spec['variant'], spec['count']
    states = []
    for i in range(count):
        s = [0]*75
        s[72] = i+1
        if variant == 1:
            s[66] = 64
            s[68:70] = [7,7] if i < 2 else [3,3]
            s[71] = 1
            if i < 2: s[33:66] = observe.pattern(i+1)
            if i == 1: s[73:75] = [1,1]
        elif i == 0 and variant == 3: s[68:72] = [7,7,0,1]
        elif i == (0 if variant == 2 else 1):
            s[68] = 3
            if i == 1: s[73:75] = [1,1]
        states.append(s)
    w = [0]*256
    w[:16] = [0x43584650,1,variant,0,100,15 if variant == 1 else 6,0,
              0x500000,0x80000000,int(variant != 2),2 if variant != 2 else 0,70,count+1,1,0,count]
    if spec.get('trusted_mixed'): w[12] += 1
    w[43:48] = [15 if variant != 2 else 0,0 if variant == 2 else 0xF00000 if variant == 1 else 0x500000,
                0 if variant == 1 else 1<<19,0,0]
    for i,s in enumerate(states):
        w[16+9*i:25+9*i] = s[66:75]
        w[48+66*i:114+66*i] = s[:66]
    record = [0]*19
    if variant != 1:
        pid = 1 if variant == 2 else 2
        a,n,s,z = image.DOMAINS[pid-1]
        record = [2,0x4358464C,1,19,6,1<<19,0,0xFFFFFFFD,s+z-32,1,pid,a,n,0,0,0,
                  spec['fault_pc'],0x2001FF00,s+z-32]
    result = dict(proof=[2]+w,record=record,tick=[100],trace=[count,100,100,0,0,0,0,0,0],
                  mpu_type=[0x800,5],dhcsr=[0],icsr=[15 if variant == 1 else 6],cfsr=[w[45],0],
                  fault_address=[0xDEADBEEF,0xDEADBEEF],debug_cr=[0,0],optcr=[1<<5],rcc_csr=[0],
                  cpacr=[0x500000],fpccr=[0x80000000],fpdscr=[0])
    result.update({'state'+str(i):s for i,s in enumerate(states)})
    if spec.get('trusted_mixed'):
        result['trace'][0] += 1
        result['mixed'] = [2,6,64,64,64,0xFFFFFFFD,0xFFFFFFED,64,1,64,63,1] + \
            [0x77000000+i*0x10101 for i in range(8)] + [0x66000000+i*0x10101 for i in range(32)]+[0x00C00002]
        result['mixed_stack'] = [0]*512
    return result


def wire(value, plan):
    return ' '.join(hex(word) for name,_,_ in observe.spans(plan) for word in value[name]).encode()


def serial(plan):
    spec = plan['inspection']
    v = spec['vectors']
    trusted = ' trusted=1' if spec.get('trusted_mixed') else ''
    header = (f"boot ok (F411)\r\nreset=software\r\nMSP=0x2001fe00 PSP=0x00000000 VTOR=0x00000000\r\n"
              f"VEC PendSV=0x{v['pendsv']:08x} SysTick=0x{v['systick']:08x}\r\ncpu=84000000Hz\r\n"
              f"FP_NATIVE_ARMED variant={spec['variant']} actors={spec['count']}{trusted} watchdog=false\r\n")
    if spec['variant'] == 1: return (header+'FP_NATIVE_RESULT 0\r\n').encode()
    pid = 1 if spec['variant'] == 2 else 2
    a,n,s,z = image.DOMAINS[pid-1]
    return (header+f'MPU_FAULT pid=Some({pid}) domain=Some(Protected(Domain {{ arena: Region {{ start: {a}, size: {n} }}, '
            f'stack: Region {{ start: {s}, size: {z} }}, permissions: 0 }})) exception=6 cfsr=0x80000 hfsr=0x0 '
            f"exc_return=0xfffffffd address=None bus_address=None pc=Some({spec['fault_pc']})\r\n").encode()


class Time:
    def __init__(self): self.now = 0
    def clock(self): return self.now
    def sleep(self, seconds): self.now += round(seconds*1_000_000_000)


class Reader:
    def __init__(self, replies, timer, duration=10_000_000):
        self.replies,self.timer,self.duration = list(replies),timer,duration
        self.failed,self.calls,self.last_raw = False,[],b''
    def _exchange(self, request):
        self.calls.append(request)
        reply = self.replies.pop(0)
        self.timer.now += self.duration
        if isinstance(reply,Exception): raise reply
        self.last_raw = reply
        return reply


class Tests(unittest.TestCase):
    plans = []
    images = []
    def test_actual_both_profile_bindings_and_snapshot_serial_agree(self):
        self.assertEqual(len(self.plans),6)
        for plan in self.plans:
            good = snapshot(plan)
            observe.validate(observe.decode(wire(good,plan),plan),plan)
            self.assertTrue(observe.validate_serial(serial(plan),plan)['serial_verified'])
            self.assertFalse(plan['hardware_access'] or plan['complete_goal'])
            with self.assertRaises(ValueError): observe.decode(wire(good,plan)+b' 0',plan)

    def test_elf_refuses_identity_descriptor_pointer_entries_and_full_bank_mutations(self):
        for data,variant in self.images:
            elf = ELFFile(io.BytesIO(data))
            plan = image.audit(data,variant)
            def corrupt(at):
                raw = bytearray(data)
                matches = [s for s in elf.iter_segments() if s['p_type'] == 'PT_LOAD' and s['p_paddr'] <= at < s['p_paddr']+s['p_filesz']]
                self.assertEqual(len(matches),1)
                raw[matches[0]['p_offset']+at-matches[0]['p_paddr']] ^= 1
                return bytes(raw)
            identity = elf.get_section_by_name('.cortexos.identity')['sh_addr']
            spec = plan['descriptor_address']
            for at in (0x0800003C,identity+16,identity+20,spec+16,spec+32,spec+80,spec+92,spec+96,spec+100,
                       plan['shared_assembly_base']+54):
                with self.subTest(variant=variant,address=at),self.assertRaises(ValueError): image.audit(corrupt(at),variant)

    def test_each_full_initial_and_pattern_register_is_independently_checked(self):
        plan = self.plans[0]
        self.assertEqual(plan['inspection']['variant'],1)
        for role in range(2):
            for register in range(66):
                bad = snapshot(plan)
                bad['state'+str(role)][register] ^= 1
                bad['proof'][1+48+role*66+register] ^= 1
                with self.assertRaises(ValueError): observe.validate(bad,plan)
        for word in (1,3,4,5,12,13,14,15,43,44,45,46,47,246):
            bad = snapshot(plan);bad['proof'][word+1] ^= (0x100000 if word == 44 else 1)
            with self.subTest(word=word),self.assertRaises(ValueError): observe.validate(bad,plan)

    def test_denied_and_revoked_require_real_nocp_basic_frame_and_removed_authority(self):
        for plan in (p for p in self.plans if p['inspection']['variant'] != 1):
            for word in range(19):
                if word == 17: continue
                bad = snapshot(plan);bad['record'][word] ^= 4
                # An aligned SP can vary within its real stack, but PSP must match it.
                with self.subTest(variant=plan['inspection']['variant'],word=word),self.assertRaises(ValueError): observe.validate(bad,plan)
            for name,value in (('cpacr',[0xF00000]),('cfsr',[0,0]),('record',[0]*19)):
                bad = snapshot(plan);bad[name] = value
                with self.assertRaises(ValueError): observe.validate(bad,plan)

    def test_live_registers_busy_proof_and_source_mismatches_are_rejected(self):
        for plan in self.plans:
            for name,value in (('dhcsr',[2]),('icsr',[0]),('debug_cr',[0,1]),('optcr',[0]),
                               ('mpu_type',[0,0]),('fpccr',[0xC0000000]),('fpdscr',[1]),('rcc_csr',[1<<29])):
                bad = snapshot(plan);bad[name] = value
                with self.assertRaises(ValueError): observe.validate(bad,plan)
            bad = snapshot(plan);bad['proof'][0] = 1
            timer = Time();reader = Reader([wire(bad,plan)],timer)
            with self.assertRaises(ValueError): observe.collect(reader,plan,lambda r:None,timer.clock,timer.sleep)
            self.assertTrue(reader.failed);self.assertEqual(len(reader.calls),1)

    def test_complete_nonhalting_window_and_failures_have_no_success_poll_or_replay(self):
        for plan in self.plans:
            good = snapshot(plan);raw = wire(good,plan)
            timer = Time();reader = Reader([raw]*3,timer)
            self.assertGreaterEqual(observe.collect(reader,plan,lambda r:None,timer.clock,timer.sleep)['conservative_pc_span_ns'],10_000_000_000)
            for change in ('tick','trace','reset','transport','late'):
                bad = deepcopy(good)
                if change in ('tick','trace'): bad[change][0] += 1
                if change == 'reset': bad['dhcsr'][0] |= 1<<25
                timer = Time()
                replies = [raw,OSError('injected')] if change == 'transport' else [raw,wire(bad,plan)]
                reader = Reader(replies,timer,1_000_000_000 if change == 'late' else 10_000_000)
                with self.subTest(change=change),self.assertRaises((ValueError,OSError)):
                    observe.collect(reader,plan,lambda r:None,timer.clock,timer.sleep)
                self.assertTrue(reader.failed);self.assertLessEqual(len(reader.calls),2)

    def test_serial_requires_exact_reset_entry_terminal_and_no_trailing_execution(self):
        for plan in self.plans:
            raw = serial(plan)
            for bad in (raw[:-1],raw+b'FP_NATIVE_RESULT 0\r\n',raw.replace(b'reset=software',b'reset=iwdg'),
                        raw.replace(b'watchdog=false',b'watchdog=true'),raw.replace(b'cpu=84000000Hz',b'cpu=42000000Hz'),raw+b'\x00'):
                with self.assertRaises(ValueError): observe.validate_serial(bad,plan)
            self.assertEqual(observe.validate_serial(b'old partial'+raw,plan)['pre_admission_bytes'],11)

    def test_transport_refuses_every_nonbound_command_and_backends_reuse_reviewed_operations(self):
        endpoint = SimpleNamespace(getpeername=lambda:('127.0.0.1',6666))
        reader = hil.FixedReader(endpoint,self.plans[0])
        for request in ('halt','reset run','read_memory 0 32 1',reader.request+' '):
            with self.assertRaises(ValueError): reader._exchange(request)
        from app_isolation_hil import Backend
        self.assertIs(hil.Backend.flash,Backend.flash)
        self.assertIs(hil.Backend.reset,Backend.reset)
        self.assertIs(hil.Backend.readback,Backend.readback)

    def test_actual_backend_preflight_is_offline_and_rejects_debug_before_devices(self):
        tools = SimpleNamespace(powershell=Path(shutil.which('powershell')),probe_rs=Path(shutil.which('probe-rs')),
            openocd=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe'),
            openocd_scripts=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts'),
            probe='0483:374b:02290191523200213638414B',port='COM6')
        for row in self.rows:
            if row['context_case'] != 'fp-context': continue
            tools.build_meta = ROOT/'runs/build'/row['directory']/'build_meta.json'
            with tempfile.TemporaryDirectory(dir=self.artifacts) as temporary:
                backend = hil.Backend(tools,Path(temporary))
                if row['profile'] == 'release':
                    backend.preflight()
                    self.assertFalse(backend.hardware_access)
                    self.assertEqual(backend.plan['fixture_protocol'],
                        'f411-fp-context-mixed-v2' if backend.plan['inspection'].get('trusted_mixed') else 'f411-fp-context-v1')
                else:
                    with self.assertRaisesRegex(ValueError,'release receipt'): backend.prepare_plan()
                    self.assertFalse(backend.hardware_access)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-matrix',type=Path,required=True)
    args = parser.parse_args()
    run = ROOT/'runs/context-probe-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    error,inputs,checks = None,{},[]
    try:
        matrix = json.loads(args.build_matrix.read_text(encoding='utf-8-sig'))
        selected = [r for r in matrix if r['mode'] == 'context-probe' and r['context_case'] in image.CASES[:3]]
        Tests.rows, Tests.artifacts = selected, run
        assert {(r['profile'],r['context_case']) for r in selected} == {(p,c) for p in ('debug','release') for c in image.CASES[:3]}
        for row in selected:
            meta = ROOT/'runs/build'/row['directory']/'build_meta.json'
            plan = image.prepare(meta,ROOT)
            assert plan['firmware_sha256'] == row['elf']
            inputs.update(plan['inputs']);Tests.plans.append(plan)
            Tests.images.append(((meta.parent/'CortexOS.elf').read_bytes(),image.variant_for(row['context_case'])))
        stream = io.StringIO()
        tested = unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (run/'tests.log').write_text(stream.getvalue(),encoding='utf-8');print(stream.getvalue())
        assert tested.wasSuccessful()
        ps = shutil.which('powershell')
        for name,entry,arguments,message in (
            ('missing-case','scripts/build/build_board.ps1','-Board f411-nucleo -Mode context-probe','requires an explicit ContextCase'),
            ('wrong-mode','scripts/build/build_board.ps1','-Board f411-nucleo -Mode app -ContextCase fp-context','other modes reject ContextCase'),
            ('unsupported-board','scripts/build/build_board.ps1','-Board f103c8-bluepill -Mode context-probe -ContextCase fp-context','requires the supported F411'),
            ('exclusive-hil','scripts/test/run_mpu_hil.ps1','-BuildMeta NO_IMAGE -Port OFFLINE_FORBIDDEN -Probe OFFLINE_FORBIDDEN -ConfirmF411 -MotionDisconnected -ContextProbe -ReferenceFaultProbe','ContextProbe cannot be combined')):
            code = "function global:cargo {throw 'UNEXPECTED_CARGO'}; & '"+str(ROOT/entry)+"' "+arguments
            process = subprocess.run([ps,'-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-Command',code],capture_output=True,timeout=20,creationflags=subprocess.CREATE_NO_WINDOW)
            (run/(name+'.stdout.log')).write_bytes(process.stdout);(run/(name+'.stderr.log')).write_bytes(process.stderr)
            text = (process.stdout+process.stderr).decode('utf-8-sig',errors='replace')
            assert process.returncode != 0 and message in text and 'UNEXPECTED_' not in text,(name,text)
            checks.append(name)
        for p in (Path(__file__),args.build_matrix,ROOT/'scripts/lib/context_probe_hil.py',ROOT/'scripts/test/run_mpu_hil.ps1'):
            inputs[p.resolve().relative_to(ROOT).as_posix()] = image.sha(p.read_bytes())
    except Exception as failure: error = repr(failure)
    finally:
        output = dict(status='passed' if error is None else 'failed',error=error,actual_elfs=len(Tests.plans),
                      unit_tests=9,checks=checks,inputs=inputs,hardware_access=False,context_accepted=False,complete_goal=False)
        common.write_json(run/'result.json',output)
        print(json.dumps({k:v for k,v in output.items() if k != 'inputs'}));print('Artifacts:',run)
    return 1 if error else 0


if __name__ == '__main__': raise SystemExit(main())
