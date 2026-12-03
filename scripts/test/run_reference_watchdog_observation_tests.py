"""Nonhalting loss/reset observer controls. Synthetic reads, no board/QEMU."""
from copy import deepcopy
from datetime import datetime,timezone
import hashlib
import json
from pathlib import Path
import struct
import sys
import time
import unittest
from uuid import uuid4

sys.dont_write_bytecode=True
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'));sys.path.insert(0,str(ROOT/'scripts/test'))
import reference_watchdog_observation as o
import reference_watchdog_capture as c
from run_reference_watchdog_transaction_tests import snapshot as halted_snapshot

BUILD=ROOT/'runs/build/20261103_183708_d6db81_f411-nucleo_release_protected-reference'
RUN=ROOT/'runs/reference-watchdog-observation-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])


def transaction(case):
    plan,s=halted_snapshot(case)
    return dict(snapshot=c.validate(plan,s,deepcopy(s)),debugger_transaction_complete=True)


def sample(case,tick,reason=3,feeds=None):
    pid=2 if case=='member-heartbeat-loss' else 4
    s={name:[0]*count for name,_,_,count in o.READS}
    s.update(reason_before=[reason,1],reason_after=[reason,1],tick_before=[tick],tick_after=[tick],
             dhcsr=[1],trace=[4,0,0,0,0,0,0,0,0])
    if feeds is None:
        feeds=max(1,tick//250) if reason==4 else (42 if pid==4 else 42+max(0,(min(tick,100900)-99900)//250))
    s['feeds_before']=[feeds];s['feeds_after']=[feeds]
    for member in range(1,5):
        last=tick
        if reason==3:
            if member==pid:last=99900
            elif member==4:last=99900+((tick-99900)//250)*250
        s['member%d'%member]=[100,1,1000,last]
    return s


def raw(s):return (' '.join(str(n) for name,_,_,_ in o.READS for n in s[name])).encode('ascii')
def decoded(case,tick,reason=3,feeds=None):return o.decode(raw(sample(case,tick,reason,feeds)))


def serial(plan):
    def boot(reason):return ['boot ok (F411)','reset='+reason,'MSP=0x2001fe30 PSP=0x00000000 VTOR=0x00000000',plan['boot_vectors_line'],'cpu=84000000Hz']
    boundary=plan.get('firmware_sha256') in o.STARTUP_BOUNDARY_IMAGES
    prefix=('\n'.join(boot('software')+([''] if boundary else [])+boot('iwdg'))+'\n').encode('ascii')
    if boundary:prefix=b'\n'+prefix
    lines=[]
    for tick in (5000,10000,15000,20000):
        lines += ['health: uptime=%dms reset=iwdg wd=true feeds=%d live=5 hb=4 stale=0 stack_warn=0 rx=0 tx=100 rxov=0 txov=0 rxerr=0 txerr=0 txrec=0 line_drop=0 cmd_drop=0 queue=0'%(tick,tick//250),
                  'health_sample: known=5 unknown=0 stale=0 oldest_age=1000ms steps=8 log_drop=0']
    return prefix+('\r\n'.join(lines)+'\r\n').encode('ascii')


class Clock:
    def __init__(self):self.value=0.0
    def now(self):return self.value
    def sleep(self,amount):self.value+=amount


class Reader:
    def __init__(self,clock,case,*,never_reset=False,broken=False):
        self.clock,self.case,self.never_reset,self.broken=clock,case,never_reset,broken
        self.reset_at=2.5 if case=='member-heartbeat-loss' else 1.5
        self.calls=0
    def read_observation(self):
        self.calls+=1
        if self.broken:raise ValueError('synthetic transport closed')
        at=self.clock.now()
        self.clock.sleep(.001)
        if not self.never_reset and at>=self.reset_at:return raw(sample(self.case,int((at-self.reset_at)*1000),4))
        return raw(sample(self.case,100000+int(at*1000)))


class Tests(unittest.TestCase):
    def test_actual_runtime_geometry_and_only_fixed_read_commands(self):
        plan=o.geometry((BUILD/'CortexOS.elf').read_bytes())
        self.assertEqual(plan['firmware_sha256'],o.w.ELF_SHA256)
        command=o.command()
        self.assertTrue(command.startswith('concat [read_memory '))
        for word in ('mww','reset','halt','resume','bp '):self.assertNotIn(word,command)

    def test_both_loss_paths_and_resumed_epoch(self):
        for case in o.w.SITES:
            trace=o.LossTrace(transaction(case))
            for tick in (100050,100400,100900,100950,101250,101550):trace.consume(decoded(case,tick))
            self.assertTrue(trace.loss_proved)
            self.assertEqual(trace.consume(decoded(case,500,4)),'iwdg-healthy')
            self.assertTrue(trace.reset_seen)

    def test_deadline_is_inclusive_and_not_an_early_loss_proof(self):
        trace=o.LossTrace(transaction('member-heartbeat-loss'))
        trace.consume(decoded('member-heartbeat-loss',100900))
        self.assertIsNone(trace.anchor)
        trace.consume(decoded('member-heartbeat-loss',100901))
        self.assertIsNotNone(trace.anchor)
        self.assertFalse(trace.loss_proved)

    def test_feed_after_stop_or_target_heartbeat_progress_refused(self):
        for case in o.w.SITES:
            trace=o.LossTrace(transaction(case))
            if trace.pid==2:trace.consume(decoded(case,100950))
            bad=sample(case,101300)
            bad['feeds_before'][0]+=1;bad['feeds_after'][0]+=1
            with self.assertRaises(ValueError):trace.consume(o.decode(raw(bad)))
            trace=o.LossTrace(transaction(case))
            bad=sample(case,100500);bad['member%d'%trace.pid][3]+=1
            with self.assertRaises(ValueError):trace.consume(o.decode(raw(bad)))

    def test_wrong_loss_reset_or_unselected_stale_refused(self):
        for case in o.w.SITES:
            trace=o.LossTrace(transaction(case))
            with self.assertRaises(ValueError):trace.consume(decoded(case,500,4))
            bad=sample(case,100500);bad['member1'][3]=98000
            with self.assertRaises(ValueError):trace.consume(o.decode(raw(bad)))

    def test_halt_freeze_fault_or_truncated_transport_not_accepted(self):
        s=sample('member-heartbeat-loss',100500)
        for key,value in (('dhcsr',1<<17),('dhcsr',1<<19),('debug',1),('fault',1),('record',1),('reason_before',2)):
            bad=deepcopy(s);bad[key][0]=value
            with self.subTest(key=key),self.assertRaises(ValueError):o.decode(raw(bad))
        for damaged in (raw(s)+b' 1',raw(s).rsplit(b' ',1)[0],b'Error: closed',b'\xff'):
            with self.assertRaises(ValueError):o.decode(damaged)

    def test_boot_crossing_is_recorded_but_not_loss_or_reset_proof(self):
        trace=o.LossTrace(transaction('member-heartbeat-loss'))
        s=sample('member-heartbeat-loss',100500);s['reason_after']=[4,0]
        self.assertEqual(trace.consume(o.decode(raw(s))),'startup-or-reset-boundary-unaccepted')
        self.assertFalse(trace.loss_proved or trace.reset_seen)

    def test_post_reset_regression_or_extra_epoch_refused(self):
        case='member-heartbeat-loss';trace=o.LossTrace(transaction(case))
        for tick in (100950,101250):trace.consume(decoded(case,tick))
        trace.consume(decoded(case,500,4))
        with self.assertRaises(ValueError):trace.consume(decoded(case,100,4))
        with self.assertRaises(ValueError):trace.consume(decoded(case,102000,3))

    def test_actual_collector_two_complete_synthetic_timelines(self):
        for case in o.w.SITES:
            clock=Clock();reader=Reader(clock,case);events=[]
            result=o.collect(reader,transaction(case),events.append,clock.now,clock.sleep)
            self.assertTrue(result['loss_stop_observed'] and result['IWDG_reset_reason_observed'])
            self.assertGreaterEqual(result['post_host_span_seconds'],10)
            self.assertEqual(len(result['post_samples']),3)
            self.assertFalse(result['watchdog_reset_verified'])
            folder=RUN/self._testMethodName/case;folder.mkdir(parents=True)
            (folder/'events.jsonl').write_text(''.join(json.dumps(e)+'\n' for e in events),encoding='utf-8')
            (folder/'result.json').write_text(json.dumps(result,indent=2),encoding='utf-8')

    def test_missing_reset_or_transport_failure_has_no_automatic_retry(self):
        for case in o.w.SITES:
            clock=Clock();reader=Reader(clock,case,never_reset=True)
            with self.assertRaises(ValueError):o.collect(reader,transaction(case),lambda x:None,clock.now,clock.sleep)
            self.assertLess(clock.now(),8.2)
        clock=Clock();reader=Reader(clock,'member-heartbeat-loss',broken=True)
        with self.assertRaises(ValueError):o.collect(reader,transaction(reader.case),lambda x:None,clock.now,clock.sleep)
        self.assertEqual(reader.calls,1)

    def test_serial_requires_two_exact_boots_and_post_warmup_samples(self):
        plan={'boot_vectors_line':'VEC PendSV=0x08018c39 SysTick=0x0800021b'}
        value=o.validate_serial(b'\0old-epoch-partial\r\n'+serial(plan),plan)
        self.assertEqual(value['post_warmup_samples'],2)
        self.assertFalse(value['watchdog_reset_verified'])

    def test_serial_corruption_duplicates_false_causes_and_faults_refused(self):
        plan={'boot_vectors_line':'VEC PendSV=0x08018c39 SysTick=0x0800021b'};wire=serial(plan)
        sample_line=b'health_sample: known=5 unknown=0 stale=0 oldest_age=1000ms steps=8 log_drop=0\r\n'
        for damaged in (wire[:-1],wire.replace(b'reset=iwdg',b'reset=software'),
            wire.replace(b'boot ok (F411)\n',b'boot ok (F411)\r\n'),
            wire.replace(b'log_drop=0\r\n',b'log_drop=0\n'),
            wire.replace(b'0x2001fe30',b'0x2001fe31'),wire+wire,
            wire+sample_line,wire+b'MPU_FAULT\r\n',wire+b'\0\r\n',
            wire.replace(b'feeds=80',b'feeds=60'),wire.replace(b'known=5',b'known=6')):
            with self.subTest(damaged=damaged[-100:]),self.assertRaises(ValueError):o.validate_serial(damaged,plan)


def main():
    RUN.mkdir(parents=True)
    paths={Path(__file__).resolve(),BUILD/'CortexOS.elf'}
    for module in tuple(sys.modules.values()):
        source=getattr(module,'__file__',None)
        if source:
            path=Path(source).resolve()
            if path.is_relative_to(ROOT/'scripts') and path.suffix=='.py':paths.add(path)
    inputs={}
    for path in paths:
        data=path.read_bytes();name=path.relative_to(ROOT).as_posix();inputs[name]=hashlib.sha256(data).hexdigest().upper()
        if path.is_relative_to(ROOT/'scripts'):
            dest=RUN/'inputs'/name;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_bytes(data)
    with (RUN/'tests.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    payload=dict(passed=result.wasSuccessful(),tests=result.testsRun,failures=len(result.failures),errors=len(result.errors),
        inputs=inputs,hardware_access=False,CPU_runs=0,synthetic_only=True,watchdog_reset_verified=False,
        host_clock={name:vars(time.get_clock_info(name)) for name in ('monotonic','perf_counter')},
        hardware_entry_ready=False,complete_goal=False,finished_utc=datetime.now(timezone.utc).isoformat())
    with (RUN/'result.json').open('x',encoding='utf-8') as stream:json.dump(payload,stream,indent=2)
    print(json.dumps({k:v for k,v in payload.items() if k!='inputs'},indent=2));print('Artifacts:',RUN)
    return 0 if result.wasSuccessful() else 1


if __name__=='__main__':raise SystemExit(main())
