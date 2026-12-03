"""Offline checks for one owned debugger session across independent resets."""
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import queue_cost_transport as t
import queue_cost_hil as h
import queue_cost_deadline_admission as a
from run_queue_cost_transport_tests import SimulatedMI


class ResetMI(SimulatedMI):
    def __init__(self,resource,window):
        super().__init__(resource,window)
        self.p=Mock(pid=456);self.p.poll.return_value=None
        self.continues=0

    def console(self,command):
        if command=='monitor reset halt':
            self.events.append(command)
            self.pc=self.resource['entry']['reset']
            self.selector=0xffffffff;self.continues=0
            return ['~"Resetting and halting target\\n"','~"Target halted\\n"','5^done']
        return super().console(command)

    def command(self,command):
        self.events.append(command)
        if command=='-exec-continue':
            self.continues+=1
            if self.continues==1:
                self.pc=self.resource['entry']['main']
                return ['*stopped','42^running']
            return ['42^running']
        return ['*stopped'] if command=='-exec-interrupt' else []

    def close(self):
        self.events.append('close');self.p.poll.return_value=0


class Tests(unittest.TestCase):
    def backend(self,directory):
        b=object.__new__(t.PersistentBackend)
        b.out=Path(directory);b.resource={'entry':{'reset':0x8000198}}
        b.mi=Mock();b.mi.p.pid=456;b.mi.p.poll.return_value=None
        b.mi.command.return_value=['*stopped','2^done']
        b.mi.console.return_value=['~"Target halted\\n"','3^done']
        b.mi.value.side_effect=[0x8000198,0x1000000]
        b.server=Mock(pid=123);b.server.poll.return_value=None
        b.session_started=True;b.session_directory=Path(directory)/'previous'
        b.previous_capture=b.session_directory
        return b

    def test_initial_open_uses_original_attach_once(self):
        b=object.__new__(t.PersistentBackend)
        with patch.object(t.Backend,'open') as original:
            b.open(Path('first'))
        original.assert_called_once_with(Path('first'))
        self.assertTrue(b.session_started)
        self.assertIsNone(b.previous_capture)

    def test_reuse_reset_reply_cache_flush_and_fresh_cpu(self):
        with tempfile.TemporaryDirectory() as directory:
            b=self.backend(directory)
            b.open(Path(directory))
            self.assertEqual(b.mi.console.call_args_list[0].args,('monitor reset halt',))
            self.assertEqual(b.mi.console.call_args_list[1].args,('maintenance flush register-cache',))
            self.assertIsNone(b.previous_capture)
            receipt=json.loads((Path(directory)/'fresh-reset.json').read_text())
            self.assertEqual(receipt['pc'],0x8000198)
            b.server.terminate.assert_not_called()

    def test_done_without_halt_message_or_error_is_rejected(self):
        for reply in [['3^done'],['~"Target halted later\\n"','3^done'],
                      ['~"Error while halting target\\n"','3^done'],
                      ['~"Target halted\\nError: reset failed\\n"','3^done']]:
            with self.subTest(reply=reply),tempfile.TemporaryDirectory() as directory:
                b=self.backend(directory);b.mi.console.return_value=reply
                with self.assertRaisesRegex(ValueError,'confirm target halt'):b.open(Path(directory))
                b.mi.value.assert_not_called()
                self.assertTrue((Path(directory)/'reset-reply.json').is_file())

    def test_bad_pc_or_handler_after_reset_is_rejected(self):
        for state in [(0x8000200,0x1000000),(0x8000198,0x1000003)]:
            with self.subTest(state=state),tempfile.TemporaryDirectory() as directory:
                b=self.backend(directory);b.mi.value.side_effect=state
                with self.assertRaisesRegex(ValueError,'fresh Reset'):b.open(Path(directory))
                self.assertTrue((Path(directory)/'fresh-reset.json').is_file())

    def test_missing_previous_validation_refuses_reset(self):
        with tempfile.TemporaryDirectory() as directory:
            b=self.backend(directory);b.previous_capture=None
            with self.assertRaisesRegex(ValueError,'not validated'):b.open(Path(directory))
            b.mi.command.assert_not_called()

    def test_lost_owned_process_never_reopens(self):
        for owner in ['mi','server']:
            with self.subTest(owner=owner),tempfile.TemporaryDirectory() as directory:
                b=self.backend(directory)
                (b.mi.p if owner=='mi' else b.server).poll.return_value=1
                with patch.object(t.Backend,'open') as original:
                    with self.assertRaisesRegex(ValueError,'do not reconnect'):b.open(Path(directory))
                    original.assert_not_called()
                b.mi.command.assert_not_called()

    def test_interrupt_failure_does_not_attempt_reset(self):
        with tempfile.TemporaryDirectory() as directory:
            b=self.backend(directory);b.mi.command.side_effect=RuntimeError('interrupt lost')
            with self.assertRaisesRegex(RuntimeError,'interrupt lost'):b.open(Path(directory))
            b.mi.console.assert_not_called()

    def test_cache_flush_failure_does_not_read_stale_cpu(self):
        with tempfile.TemporaryDirectory() as directory:
            b=self.backend(directory)
            b.mi.console.side_effect=[['~"Target halted\\n"','3^done'],RuntimeError('flush failed')]
            with self.assertRaisesRegex(RuntimeError,'flush failed'):b.open(Path(directory))
            b.mi.value.assert_not_called()

    def test_finish_retains_owned_connection(self):
        with tempfile.TemporaryDirectory() as directory:
            b=self.backend(directory);b.previous_capture=None
            b.finish_capture(Path(directory))
            self.assertEqual(b.previous_capture,Path(directory))
            b.mi.close.assert_not_called();b.server.terminate.assert_not_called()
            self.assertTrue((Path(directory)/'session-retained.json').is_file())

    def test_finish_refuses_dead_connection(self):
        with tempfile.TemporaryDirectory() as directory:
            b=self.backend(directory);b.previous_capture=None;b.mi.p.poll.return_value=1
            with self.assertRaisesRegex(ValueError,'lost after capture'):b.finish_capture(Path(directory))
            self.assertIsNone(b.previous_capture)

    def test_two_complete_captures_one_attach_and_one_final_cleanup(self):
        resource=a.preflight(ROOT/'runs/build'/a.CASES['control'][1]/'build_meta.json')
        with tempfile.TemporaryDirectory() as directory:
            b=object.__new__(t.PersistentBackend);b.out=Path(directory);b.resource=resource
            window=bytearray(32);window[20]=4
            mi=ResetMI(resource,window)
            server=Mock(pid=123);server.poll.return_value=None
            server.terminate.side_effect=lambda:setattr(server.poll,'return_value',0)
            b.mi=b.server=b.server_log=None;b.transport_terminal=True
            b.flashed=b.hardware_access=True
            b.identify=Mock();b.flash=Mock();b.restore=Mock();b.unchanged=Mock()
            def attach(_):
                b.mi=mi;b.server=server;b.transport_terminal=False
            with patch.object(t.Backend,'open',side_effect=attach) as opened,patch.object(t.time,'sleep') as sleep:
                result=t.execute(b,[0,1])
            self.assertEqual(result['status'],'passed')
            self.assertEqual(len(result['reports']),2)
            opened.assert_called_once();b.restore.assert_called_once()
            server.terminate.assert_called_once();server.wait.assert_called_once_with(timeout=15)
            self.assertEqual([c.args for c in sleep.call_args_list],[(135,),(135,)])
            self.assertEqual(mi.events.count('monitor reset halt'),1)
            for case in [0,1]:
                self.assertTrue((b.out/f'case-{case:02d}/resume-after-capture.json').is_file())
                self.assertTrue((b.out/f'case-{case:02d}/session-retained.json').is_file())

    def test_plan_explicit_mode_and_diagnostic_exclusion(self):
        args=SimpleNamespace(offline_plan=True,probe=h.PROBE,port='COM6',
            confirmed_f411=True,motion_disconnected=True,cases='16,18',
            build_meta=ROOT/'runs/build'/a.CASES['control'][1]/'build_meta.json',
            restore_build_meta=h.RESTORE/'build_meta.json',persistent_session=True)
        with patch.object(a,'preflight',return_value={}):
            plan=h.make_plan(args)
            self.assertTrue(plan['persistent_session']);self.assertEqual(plan['target_calls'],16)
            for mode in ['first_stop','clock_startup']:
                setattr(args,mode,True)
                with self.assertRaisesRegex(ValueError,'exclusive'):h.make_plan(args)
                setattr(args,mode,False)


if __name__=='__main__':unittest.main()
