"""Offline sampling-layout, observer, transport and formal-entry controls."""
from copy import deepcopy
import argparse
from datetime import datetime,timezone
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import sys
from types import SimpleNamespace
import unittest
from uuid import uuid4

sys.dont_write_bytecode=True
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import reference_sampling as s
import reference_sampling_hil as h

BUILD=ROOT/'runs/build/20261111_010550_a5b5fd_f411-nucleo_release_protected-reference'
RUN=ROOT/'runs/reference-sampling-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])


def sample(tick):
    groups={name:[0]*n for name,_,_,n in s.READS}
    groups.update(reason_before=[3,1],reason_after=[3,1],tick_before=[tick],tick_after=[tick],
        feeds_before=[max(1,tick//250)],feeds_after=[max(1,tick//250)],dhcsr=[1],trace=[4,0,0,0,0,0,0,0,0])
    for pid in range(1,5):groups['member%d'%pid]=[100,1,1000,tick]
    bank=bytearray(196)
    for pid,total in enumerate(s.SIZES):
        struct.pack_into('<5I2B',bank,4+pid*24,total,total-16,(tick%2500//250)*8,tick//2500+1,tick//2500*2500,1,0)
    groups['bank_before']=list(struct.unpack('<49I',bank));groups['bank_after']=groups['bank_before'].copy()
    return groups


def raw(groups):return ' '.join(str(n) for name,_,_,_ in s.READS for n in groups[name]).encode('ascii')
def decoded(tick):return s.decode(raw(sample(tick)))


def serial(plan):
    boot=['boot ok (F411)','reset=software','MSP=0x2001fe30 PSP=0x00000000 VTOR=0x00000000',plan['boot_vectors_line'],'cpu=84000000Hz']
    lines=[]
    for tick in (5000,10000,15000,20000,25000):
        lines+=['health: uptime=%dms reset=software wd=true feeds=%d live=5 hb=4 stale=0 stack_warn=0 rx=0 tx=100 rxov=0 txov=0 rxerr=0 txerr=0 txrec=0 line_drop=0 cmd_drop=0 queue=0'%(tick,tick//250),
            'health_sample: known=5 unknown=0 stale=0 oldest_age=2000ms steps=8 log_drop=0']
    return ('\n'.join(boot)+'\n'+'\r\n'.join(lines)+'\r\n').encode('ascii')


class Clock:
    def __init__(self):self.value=0.
    def now(self):return self.value
    def sleep(self,amount):self.value+=amount


class Process:
    def __init__(self,code=None):self.code=code
    def poll(self):return self.code


class Socket:
    def __init__(self,replies,peer='127.0.0.1'):self.replies=iter(replies);self.peer=peer;self.sent=[]
    def getpeername(self):return self.peer,12345
    def settimeout(self,value):pass
    def sendall(self,data):self.sent.append(data)
    def recv(self,count):
        value=next(self.replies,b'')
        if isinstance(value,Exception):raise value
        return value


class Sequence:
    def __init__(self,fail=None,good=True):
        self.events=[];self.fail=fail;self.pins={}
        self.serial=SimpleNamespace(close=lambda:self.step('serial-close') or dict(serial_verified=good))
    def step(self,name):
        self.events.append(name)
        if name==self.fail:raise ValueError('synthetic '+name)
    def preflight(self):self.step('preflight')
    def identify(self):self.step('identify')
    def precondition(self,name):self.step(name)
    def readback_stage(self,name):self.step(name)
    def reset(self):self.step('reset')
    def observe(self):self.step('observe');return dict(status='ordinary-five-task-sampling-rounds-observed')
    def warm_smoke(self):self.step('warm-smoke')


class Tests(unittest.TestCase):
    def folder(self):
        path=RUN/uuid4().hex[:8];path.mkdir(parents=True);return path
    def test_actual_receipt_and_fixed_native_geometry_without_hardware(self):
        plan=h.prepare(BUILD/'build_meta.json')
        self.assertEqual(plan['observation_plan']['bank_address'],
                         0x20005cc4 if plan['firmware_sha256'] == s.ordinary.capture.CLOSEOUT_IMAGE else 0x20005cbc)
        self.assertEqual(plan['observation_plan']['usable_words'],list(s.SIZES))
        self.assertNotIn('native_plan',plan);self.assertFalse(plan['flashed'])
        (RUN/'actual-plan.json').write_text(json.dumps(plan,indent=2),encoding='utf-8')
    def test_preflight_only_uses_local_inputs(self):
        args=SimpleNamespace(build_meta=BUILD/'build_meta.json',
            openocd=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe'),
            openocd_scripts=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts'),
            probe_rs=Path('C:/Users/XueAng/.cargo/bin/probe-rs.exe'),
            powershell=Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'),
            probe='0483:374b:02290191523200213638414B',port='COM6')
        b=h.Backend(args,self.folder());b.preflight()
        self.assertFalse(b.hardware_access);self.assertEqual(b.data,(BUILD/'CortexOS.elf').read_bytes())
    def test_wrong_image_rejected_and_flash_forbidden(self):
        with self.assertRaises(ValueError):s.geometry(b'not the exact ELF')
        with self.assertRaises(ValueError):h.Backend(SimpleNamespace(),self.folder()).flash()
    def test_command_is_fixed_reads_only(self):
        command=s.command();self.assertTrue(command.startswith('concat [read_memory '))
        for token in ('mww','halt','reset','resume','bp ','0x40004404'):self.assertNotIn(token,command)
        self.assertEqual(command.count('[read_memory 0x20005CBC 32 49]'),2)
    def test_closeout_single_element_reads_and_historical_commands(self):
        bank=['[read_memory 0x%08X 32 1]'%(0x20005CC4+i*4) for i in range(49)]
        core=s.ordinary.command(s.ordinary.capture.CLOSEOUT_IMAGE).removeprefix('concat ')
        command=s.command(s.ordinary.capture.CLOSEOUT_IMAGE)
        self.assertEqual(command,'concat '+' '.join([*bank,core,*bank]))
        self.assertEqual(command.count('[read_memory '),137)
        self.assertTrue(all(term.endswith(' 1') for term in command[:-1].split(']') if term.strip()))
        historical='concat '+' '.join('[read_memory 0x%08X %d %d]'%(at,width,count)
                                     for _,at,width,count in s.READS)
        self.assertEqual(s.command(),historical)
        for digest in s.ordinary.w.IMAGE_SITES:
            if digest != s.ordinary.capture.CLOSEOUT_IMAGE:
                self.assertEqual(s.command(digest),historical)
    def test_coherent_record_and_no_extra_missing_or_wide_words(self):
        good=raw(sample(15000));value=s.decode(good)
        self.assertEqual(value['phase'],'coherent');self.assertEqual(len(value['samples']),5)
        for bad in (good+b' 0',b' '.join(good.split()[:-1]),good.replace(b'3 ',b'4294967296 ',1)):
            with self.subTest(value=bad[:20]),self.assertRaises(ValueError):s.decode(bad)
    def test_bank_borrow_or_change_is_retained_not_coherent(self):
        for field,value in ((0,0xffffffff),(2,123)):
            groups=sample(15000);groups['bank_before'][field]=value
            self.assertEqual(s.decode(raw(groups))['phase'],'changing-bank-unaccepted')
        groups=sample(15000);groups['bank_before'][0]=groups['bank_after'][0]=0xffffffff
        self.assertEqual(s.decode(raw(groups))['phase'],'changing-bank-unaccepted')
    def test_invalid_native_boolean_capacity_counter_and_unused_slot_rejected(self):
        for index,value in ((1,0),(2,129),(4,0),(6,2),(6,257),(31,1)):
            groups=sample(15000)
            groups['bank_before'][index]=groups['bank_after'][index]=value
            with self.subTest(index=index,value=value),self.assertRaises(ValueError):s.decode(raw(groups))
    def test_halt_fault_foreign_freeze_and_IWDG_rejected(self):
        for key,value in (('dhcsr',[1<<17]),('fault',[1,0]),('debug',[0,0x1800]),('reason_after',[4,1])):
            groups=sample(15000);groups[key]=value
            with self.subTest(key=key),self.assertRaises(ValueError):s.decode(raw(groups))
    def test_startup_is_not_a_healthy_sample(self):
        groups=sample(100);groups['trace'][0]=0
        self.assertEqual(s.decode(raw(groups))['phase'],'startup-unaccepted')
    def test_full_trace_keeps_consecutive_intervals_and_cursor_progress(self):
        trace=s.Trace()
        for tick in range(15000,25251,250):done=trace.consume(decoded(tick))
        self.assertTrue(done);result=trace.result()
        self.assertTrue(all(r['complete_round_interval_ticks']==[2500,2500] for r in result['per_task']))
        self.assertTrue(all(r['cursor_advances_observed']>0 for r in result['per_task']))
        self.assertFalse(result['physical_timing_accepted'])
    def test_incomplete_trace_and_skipped_passes_are_not_individual_intervals(self):
        trace=s.Trace();trace.consume(decoded(15000));trace.consume(decoded(25000))
        self.assertEqual(trace.skipped_passes,[3]*5)
        with self.assertRaises(ValueError):trace.result()
    def test_partial_and_completed_transition_integrity(self):
        a=decoded(15500);b=decoded(15750)
        for key,value in (('free',a['samples'][0]['free']+1),('cursor',0),('tick',a['samples'][0]['tick']+1),('passes',0)):
            trace=s.Trace();trace.consume(deepcopy(a));bad=deepcopy(b);bad['samples'][0][key]=value
            with self.subTest(key=key),self.assertRaises(ValueError):trace.consume(bad)
    def test_stale_round_not_promoted_after_warmup(self):
        trace=s.Trace();bad=decoded(15000);bad['samples'][0]['age']=10001
        with self.assertRaises(ValueError):trace.consume(bad)
    def test_bounded_collector_uses_raw_receipts_and_no_retry_after_transport_error(self):
        clock=Clock();events=[]
        class Reader:
            def read_observation(self):
                result=raw(sample(int(clock.now()*1000)));clock.sleep(.001);return result
        result=s.collect(Reader(),events.append,clock.now,clock.sleep)
        self.assertGreater(result['coherent_observations'],100)
        self.assertTrue(any('raw_hex' in r for r in events))
        class Broken:
            calls=0
            def read_observation(self):self.calls+=1;raise ValueError('synthetic closed')
        reader=Broken()
        with self.assertRaises(ValueError):s.collect(reader,events.append,clock.now,clock.sleep)
        self.assertEqual(reader.calls,1)
    def test_host_bound_stops_a_nonprogressing_counter(self):
        clock=Clock()
        reader=SimpleNamespace(read_observation=lambda:raw(sample(15000)))
        with self.assertRaisesRegex(ValueError,'bounded sampling'):s.collect(reader,lambda r:None,clock.now,clock.sleep)
    def test_serial_requires_one_boot_health_and_complete_samples(self):
        plan=dict(boot_vectors_line='VEC PendSV=0x08018c39 SysTick=0x0800021b')
        good=serial(plan);self.assertTrue(s.validate_serial(good,plan)['serial_verified'])
        for bad in (good[:-1],good.replace(b'reset=software',b'reset=iwdg',1),good.replace(b'steps=8',b'steps=9',1),
                    good.replace(b'known=5',b'known=4',1),good.replace(b'health_sample:',b'bad:',1),good+good):
            with self.subTest(tail=bad[-30:]),self.assertRaises(ValueError):s.validate_serial(bad,plan)
    def test_sequence_order_failure_stops_and_no_flash_or_loss(self):
        good=Sequence();h.sequence(good,True,True)
        self.assertEqual(good.events,['preflight','identify','before-precondition','before-readback','reset','observe',
            'serial-close','after-precondition','after-readback','warm-smoke'])
        for step in good.events:
            b=Sequence(fail=step)
            with self.subTest(stage=step),self.assertRaises(ValueError):h.sequence(b,True,True)
            self.assertEqual(b.events,good.events[:good.events.index(step)+1])
        for flags in ((False,True),(True,False),(1,True)):
            b=Sequence()
            with self.assertRaises(ValueError):h.sequence(b,*flags)
            self.assertEqual(b.events,[])
    def test_reader_exact_request_process_liveness_and_no_transport_replay(self):
        b=SimpleNamespace(observer_process=Process(),serial=SimpleNamespace(process=Process()))
        sock=Socket([b'1 2\x1a']);reader=h.Reader(sock,b)
        with self.assertRaises(ValueError):reader._exchange('read_memory 0 32 1')
        self.assertEqual(sock.sent,[]);self.assertEqual(reader.read_observation(),b'1 2')
        b.observer_process.code=0
        with self.assertRaises(ValueError):reader.read_observation()
        self.assertEqual(len(sock.sent),1)
        with self.assertRaises(ValueError):h.Reader(Socket([],peer='192.0.2.1'),b)
        b.observer_process.code=None;sock=Socket([b'partial',TimeoutError()]);reader=h.Reader(sock,b)
        for _ in range(2):
            with self.assertRaises((ValueError,OSError)):reader.read_observation()
        self.assertEqual(len(sock.sent),1)
    def test_formal_exclusivity_and_argument_forwarding_without_devices(self):
        folder=self.folder();launcher=folder/'wrapper.ps1'
        launcher.write_text('''param([string]$Entry,[string]$Receipt,[string]$Record,[int]$Variant)
function Record-Args { $args | ConvertTo-Json | Set-Content -LiteralPath $Record -Encoding UTF8; $global:LASTEXITCODE=0 }
$p=@{BuildMeta=$Receipt;Port='COM6';Probe='0483:374b:02290191523200213638414B';ConfirmF411=$true;MotionDisconnected=$true;
ReferenceSamplingObservation=$true;Python='Record-Args';OpenOcd='not-opened';OpenOcdScripts='not-opened'}
switch($Variant) {1 {$p.ReferenceWatchdogObservation=$true} 2 {$p.TimingProtocol='full-v1'} 3 {$p.ResourceEvidence='unused'}
4 {$p.Remove('OpenOcd')} 5 {$p.RpcRestoreBuildMeta='unused'}}
& $Entry @p
''',encoding='ascii')
        for variant in range(6):
            record=folder/f'args-{variant}.json'
            args=['powershell','-NoProfile','-NonInteractive','-ExecutionPolicy','RemoteSigned','-File',str(launcher),
                '-Entry',str(ROOT/'scripts/test/run_mpu_hil.ps1'),'-Receipt',str(BUILD/'build_meta.json'),
                '-Record',str(record),'-Variant',str(variant)]
            result=subprocess.run(args,capture_output=True,timeout=30,creationflags=subprocess.CREATE_NO_WINDOW)
            (folder/f'wrapper-{variant}.stdout.log').write_bytes(result.stdout)
            (folder/f'wrapper-{variant}.stderr.log').write_bytes(result.stderr)
            self.assertEqual(result.returncode==0,variant==0);self.assertEqual(record.exists(),variant==0)
            if record.exists():
                forwarded=json.loads(record.read_text(encoding='utf-8-sig'))
                self.assertEqual(forwarded[:2],['-B',str(ROOT/'scripts/lib/reference_sampling_hil.py')])
                self.assertNotIn('--watchdog-loss',forwarded);self.assertNotIn('--flash',forwarded)


def main():
    global BUILD,RUN
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-meta',type=Path)
    parser.add_argument('--output-dir',type=Path)
    args=parser.parse_args()
    if args.output_dir is not None: RUN=args.output_dir.resolve()
    if args.build_meta is not None:
        BUILD=args.build_meta.resolve().parent
        if args.build_meta.name!='build_meta.json':parser.error('formal build_meta.json required')
    RUN.mkdir(parents=True);paths={Path(__file__).resolve(),ROOT/'scripts/test/run_mpu_hil.ps1'}
    paths.update(BUILD/name for name in ('build_meta.json','source_hashes.json','CortexOS.elf','CortexOS.map'))
    for module in tuple(sys.modules.values()):
        name=getattr(module,'__file__',None)
        if name and Path(name).resolve().is_relative_to(ROOT/'scripts') and Path(name).suffix=='.py':paths.add(Path(name).resolve())
    inputs={}
    for path in paths:
        data=path.read_bytes();name=path.relative_to(ROOT).as_posix();inputs[name]=hashlib.sha256(data).hexdigest().upper()
        dest=RUN/'inputs'/name;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_bytes(data)
    with (RUN/'tests.log').open('x',encoding='utf-8') as out:
        result=unittest.TextTestRunner(stream=out,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    for name,digest in inputs.items():
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest().upper()==digest,'input changed: '+name
    payload=dict(passed=result.wasSuccessful(),tests=result.testsRun,failures=len(result.failures),errors=len(result.errors),
        build_meta=(BUILD/'build_meta.json').relative_to(ROOT).as_posix(),
        inputs=inputs,hardware_access=False,CPU_runs=0,N13_accepted=False,finished_utc=datetime.now(timezone.utc).isoformat())
    (RUN/'result.json').write_text(json.dumps(payload,indent=2),encoding='utf-8')
    print(json.dumps({k:v for k,v in payload.items() if k!='inputs'},indent=2));print('Artifacts:',RUN)
    return 0 if result.wasSuccessful() else 1


if __name__=='__main__':raise SystemExit(main())
