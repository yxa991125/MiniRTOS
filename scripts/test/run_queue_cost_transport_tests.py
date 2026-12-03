"""Transport control-flow tests with simulated processes and banks, never a device."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import queue_cost_transport as t
import queue_cost_deadline_admission as a
from run_queue_cost_report_tests import bank


class FakeBackend:
    def __init__(self,fail=None):
        self.fail=fail;self.events=[]
        self.flashed=self.hardware_access=False
        self.transport_terminal=True

    def event(self,name):
        self.events.append(name)
        if name==self.fail:raise RuntimeError(name)

    def identify(self):self.event('identify')
    def flash(self):
        self.hardware_access=True
        self.event('flash');self.flashed=True
    def capture(self,index):
        self.event(index)
        return dict(case=index,calls=8)
    def close(self):self.event('close')
    def restore(self):self.event('restore')


class SimulatedMI:
    def __init__(self,resource,window):
        self.resource=resource;self.pc=resource['entry']['reset']
        self.selector=0xffffffff;self.window=window;self.events=[]
    def value(self,expression):
        self.events.append(expression)
        if expression=='$pc':return self.pc
        if expression=='$xpsr':return 0x1000000
        address=int(expression.removeprefix('*(unsigned int*)'),0)
        if address==0xe0002000:return 0x62
        if address==self.resource['bank']['address']:return self.selector
        if address==0xe000e100:return 64
        if address==0xe000e104:return 262208
        return 0
    def console(self,command):
        self.events.append(command)
        if command.startswith('set {unsigned int}') and '0xe0002000' not in command:
            self.selector=int(command.split(' = ')[1])
    def command(self,command):
        self.events.append(command)
        if command=='-exec-continue':
            if self.events.count(command)>1:return ['42^running']
            self.pc=self.resource['entry']['main']
        return ['*stopped'] if command in ('-exec-continue','-exec-interrupt') else []
    def stopped(self):raise AssertionError('stop was already in command result')
    def memory(self,address,size):
        if address==self.resource['bank']['address']:return bank(self.selector)
        if size==32:return self.window
        return bytes(size)


class Tests(unittest.TestCase):
    def test_completed_capture_resume_receipt(self):
        with tempfile.TemporaryDirectory() as directory:
            mi=Mock();mi.command.return_value=['42^running','*running,thread-id="all"']
            t.resume_completed_capture(mi,Path(directory))
            mi.command.assert_called_once_with('-exec-continue')
            receipt=json.loads((Path(directory)/'resume-after-capture.json').read_text())
            self.assertTrue(receipt['resume_request_acknowledged'])
            self.assertFalse(receipt['cpu_running_independently_verified'])

    def test_resume_refuses_missing_ack_or_immediate_stop(self):
        for reply in [[],['42^done'],['*running,thread-id="all"'],
                      ['42^running-extra'],['42^running','*stopped,reason="signal-received"']]:
            with self.subTest(reply=reply),tempfile.TemporaryDirectory() as directory:
                mi=Mock();mi.command.return_value=reply
                with self.assertRaisesRegex(ValueError,'resume'):
                    t.resume_completed_capture(mi,Path(directory))
                self.assertEqual(json.loads((Path(directory)/'resume-after-capture.json').read_text())['reply'],reply)

    def test_resume_command_error_is_not_suppressed(self):
        with tempfile.TemporaryDirectory() as directory:
            mi=Mock();mi.command.side_effect=RuntimeError('transport lost')
            with self.assertRaisesRegex(RuntimeError,'transport lost'):
                t.resume_completed_capture(mi,Path(directory))
            self.assertFalse((Path(directory)/'resume-after-capture.json').exists())

    def test_manual_map_covers_all_explicit_transport_accesses(self):
        mi=Mock();t.configure_regions(mi)
        regions=[tuple(int(p,0) for p in call.args[0].split()[1:3]) for call in mi.console.call_args_list]
        for address,size in [(0x08000198,2),(0x20000000,1100),(0xe0002000,32),
                             (0xe000e100,12),(0xe000ed28,8),(0xe0042008,4)]:
            self.assertTrue(any(lo<=address and address+size<=hi for lo,hi in regions))
        for i,(lo,hi) in enumerate(regions):
            self.assertLess(lo,hi)
            self.assertTrue(all(hi<=other_lo or other_hi<=lo for other_lo,other_hi in regions[i+1:]))

    def test_success_order(self):
        b=FakeBackend();r=t.execute(b,[0,6])
        self.assertEqual(b.events,['identify','flash',0,6,'close','restore'])
        self.assertEqual(r['status'],'passed');self.assertTrue(r['normal_app_restored'])
        self.assertFalse(r['performance_acceptance'])

    def test_first_failure_stops_and_restores(self):
        b=FakeBackend(6);r=t.execute(b,[0,6,17])
        self.assertEqual(b.events,['identify','flash',0,6,'close','restore'])
        self.assertEqual(r['status'],'failed');self.assertTrue(r['normal_app_restored'])
        self.assertEqual(len(r['reports']),1)

    def test_early_failure_does_not_flash_or_restore_again(self):
        for fail,events in [('identify',['identify','close']),('flash',['identify','flash','close'])]:
            b=FakeBackend(fail);r=t.execute(b,[0])
            self.assertEqual(b.events,events);self.assertFalse(r['normal_app_restored'])
            self.assertEqual(r['status'],'failed')

    def test_restore_failure_preserves_samples(self):
        b=FakeBackend('restore');r=t.execute(b,[0])
        self.assertEqual(len(r['reports']),1);self.assertFalse(r['normal_app_restored'])
        self.assertEqual(r['status'],'failed')

    def test_unknown_live_transport_prevents_restore(self):
        b=FakeBackend();b.transport_terminal=False
        r=t.execute(b,[0]);self.assertNotIn('restore',b.events)
        self.assertEqual(r['status'],'failed')

    def test_cleanup_error_is_not_erased_by_restore(self):
        b=FakeBackend('close');r=t.execute(b,[0])
        self.assertTrue(r['normal_app_restored']);self.assertEqual(r['status'],'failed')

    def test_capture_identity_and_stage_refusals(self):
        self.assertEqual(len(t.decode_capture(bank(0),None,'control',0)['records']),8)
        for raw,stage,variant,index in [(bank(0),None,'control',1),(bank(0),b'','control',0),
                                       (bank(0,'coarse'),None,'coarse',0)]:
            with self.assertRaises(ValueError):t.decode_capture(raw,stage,variant,index)

    def test_window_and_fault_refusals(self):
        state=dict(cfsr=0,hfsr=0,iser=[64,262208,0])
        window=bytearray(32);window[20]=4
        t.check_capture_state(state,window)
        for offset,value in [(20,2),(21,1)]:
            changed=bytearray(window);changed[offset]=value
            with self.assertRaises(ValueError):t.check_capture_state(state,changed)
        for key,value in [('cfsr',1),('hfsr',1),('iser',[64,64,0])]:
            with self.assertRaises(ValueError):t.check_capture_state(dict(state,**{key:value}),window)
        with self.assertRaises(ValueError):t.check_capture_state(state,window[:-1])

    def test_changed_input_refused_before_command(self):
        b=object.__new__(t.Backend);b.inputs={'missing':'0'*64}
        with patch.object(t.a,'sha',return_value='1'*64),patch.object(t.subprocess,'run') as run:
            with self.assertRaises(ValueError):b.run('unused',['unused'])
            run.assert_not_called()

    def test_timeout_prevents_competing_restore(self):
        with tempfile.TemporaryDirectory() as directory:
            b=object.__new__(t.Backend);b.out=Path(directory);b.inputs={}
            b.mi=b.server=b.server_log=None;b.transport_terminal=True
            with patch.object(t.subprocess,'run',side_effect=subprocess.TimeoutExpired('wrapper',1)):
                with self.assertRaises(subprocess.TimeoutExpired):b.run('timeout',[Path('wrapper')],1)
            b.close();self.assertFalse(b.transport_terminal)
            with self.assertRaises(ValueError):b.restore()
            self.assertTrue(json.loads((b.out/'timeout.exit.json').read_text())['child_termination_unknown'])

    def test_lock_rejects_concurrent_owner_and_can_reacquire(self):
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/'endpoint.lock'
            with t.endpoint_lock(path):
                with self.assertRaises(OSError):
                    with t.endpoint_lock(path):pass
            with t.endpoint_lock(path):pass

    def test_owned_cleanup_only(self):
        b=object.__new__(t.Backend);b.mi=None;b.server=Mock();b.server_log=Mock()
        b.server.poll.side_effect=[None,0];server=b.server
        b.close();server.terminate.assert_called_once();server.wait.assert_called_once_with(timeout=15)
        self.assertTrue(b.transport_terminal);self.assertIsNone(b.server)

    def test_unfinished_gdb_prevents_server_takeover(self):
        b=object.__new__(t.Backend);b.mi=Mock();b.mi.p.poll.return_value=None
        b.server=Mock();b.transport_terminal=False
        with self.assertRaises(RuntimeError):b.close()
        b.server.terminate.assert_not_called();self.assertFalse(b.transport_terminal)

    def test_native_capture_order_and_raw_failure_preservation(self):
        resource=a.preflight(ROOT/'runs/build'/a.CASES['control'][1]/'build_meta.json')
        for invalid in [False,True]:
            with self.subTest(invalid=invalid),tempfile.TemporaryDirectory() as directory:
                b=object.__new__(t.Backend);b.out=Path(directory);b.resource=resource
                window=bytearray(32);window[20]=4;window[21]=int(invalid)
                b.mi=SimulatedMI(resource,window);b.server=SimpleNamespace(pid=123)
                b.open=Mock();b.close=Mock();b.unchanged=Mock()
                with patch.object(t.time,'sleep') as sleep,patch.object(t.subprocess,'Popen',side_effect=AssertionError('no device')):
                    if invalid:
                        with self.assertRaisesRegex(ValueError,'window'):b.capture(0)
                    else:
                        self.assertEqual(b.capture(0)['calls'],8)
                    sleep.assert_called_once_with(135)
                self.assertTrue((b.out/'case-00/CORTEXOS_QUEUE_COST.bin').is_file())
                self.assertTrue((b.out/'case-00/stopped.json').is_file())
                self.assertEqual((b.out/'case-00/report.json').exists(),not invalid)
                self.assertEqual((b.out/'case-00/resume-after-capture.json').exists(),not invalid)
                events=b.mi.events
                self.assertEqual(events.count('-exec-continue'),2 if invalid else 3)
                if invalid:
                    b.close.assert_not_called()
                else:
                    self.assertEqual(events[-1],'-exec-continue')
                    b.close.assert_called_once()
                self.assertLess(events.index('delete breakpoints'),events.index('-exec-interrupt'))
                self.assertIn('set {unsigned int}0xe0002000 = 2',events)


if __name__=='__main__':unittest.main()
