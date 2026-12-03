"""Offline formal-load handoff and serial-authorized frozen bank tests."""
import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_serial_hil as hil
import timing_lse_prepared_readout as readout
import timing_window_serial as serial
import timing_window_witness as wire
import timing_metrics_load as loads
import run_lse_prepared_readout_tests as old
import timing_metrics_load_cases as load_cases
import run_timing_metrics_tests as metric_cases

NONCE = '00000001000000020000000300000004'


def line(action, now=None, deadline=120000000):
    stage, phase, tick = {'START':(1,2,3000000),'END':(2,2,80000000),
                          'FROZEN':(3,4,120001500)}[action]
    tick = tick if now is None else now
    return (f'TIMING v=2 action={action} nonce={NONCE} stage={stage} phase={phase} '
        f'invalid=0 clock=1 now_lo={tick & 0xffffffff} now_hi={tick >> 32} '
        f'deadline_lo={deadline & 0xffffffff} deadline_hi={deadline >> 32}\r\n').encode()


def session():
    value = wire.Session(NONCE)
    for action in ('START','END','FROZEN'):
        value.accept(line(action),load_succeeded=True)
    return value


def payloads():
    data = original_payloads()
    data['prepared'] = struct.pack('<5I2Q',4,4,0,0x4000,0,1000,120001000)
    return data


class Legacy(old.Tests):
    def test_native_descriptor_and_byte_budget(self):
        self.assertEqual(old.PLAN['firmware_sha256'],hil.SerialIrqBackend.image_sha)
        self.assertEqual(old.PLAN['lse_prepared']['bytes'],36)
        self.assertEqual(old.PLAN['sampling']['measurement_bytes'],4008)

    def test_bad_bracket_and_missing_revolution_rejected(self):
        for end in (119999999,220001000):
            self.reader.data['prepared'] = struct.pack('<5I2Q',4,4,0,0,0,1000,end)
            with self.subTest(end=end), self.assertRaises(ValueError):
                self.snapshot()


class FrozenTests(unittest.TestCase):
    def setUp(self):
        self.clock = old.Clock()
        self.reader = old.Reader(self.clock)
        self.control = old.Control()
        self.events = []

    def take(self, value=None):
        return readout.snapshot(self.reader,old.PLAN,self.events.append,None,None,self.control,
            now=self.clock.read,serial_session=session() if value is None else value)

    def test_actual_abi_original_decoders_and_same_window(self):
        result = self.take()
        self.assertTrue(result['metrics_readout_verified'])
        self.assertTrue(result['serial_window']['same_capture_bracket'])
        self.assertFalse(result['timing_performance_accepted'])
        self.assertEqual(self.reader.count,18)
        self.assertEqual([x[0] for x in self.control.calls],
                         ['prepared-halt','prepared-release-state','prepared-resume'])

    def test_missing_receipt_never_halts(self):
        with self.assertRaises(ValueError): self.take(wire.Session(NONCE))
        self.assertEqual(self.control.calls,[])

    def test_fabricated_live_inputs_refused(self):
        with self.assertRaises(ValueError):
            readout.snapshot(self.reader,old.PLAN,self.events.append,self.reader.data['window'],
                old.clock_words(),self.control,serial_session=session())
        self.assertEqual(self.control.calls,[])

    def test_different_drain_bank_refused_and_resumed(self):
        value = session()
        value.rows[-1]['deadline'] += 1
        with self.assertRaisesRegex(ValueError,'differs from serial'): self.take(value)
        self.assertEqual(self.control.calls[-1][0],'prepared-resume')

    def test_clock_predating_receipt_refused(self):
        value = session()
        value.rows[-1]['now'] += 1000000
        with self.assertRaisesRegex(ValueError,'predates serial'): self.take(value)
        self.assertEqual(self.control.calls[-1][0],'prepared-resume')

    def test_frozen_copy_changed_refused(self):
        self.reader.mutate = lambda n,k,d: d[:-1]+bytes([d[-1]^1]) if n == 11 else d
        with self.assertRaisesRegex(ValueError,'banks changed'): self.take()

    def test_owned_lse_state_still_checked(self):
        self.control.q['irq_pending1'] = readout.tx.IRQ_BIT
        with self.assertRaisesRegex(ValueError,'pending/active'): self.take()


class Time:
    value = 0
    def now(self): return self.value
    def sleep(self,seconds): self.value += seconds


class Load:
    completed = None
    completed_in_capture = False
    fail = False
    def __init__(self,events): self.events = events
    def start_serial(self,raw): self.events.append('load-start')
    def check(self):
        if self.fail: raise ValueError('original load failed')
        self.completed = {'observed':True}
        self.events.append('load-valid')
    def finish(self):
        if not self.completed_in_capture: raise ValueError('not bracketed')
        self.events.append('load-finish')


class CollectTests(unittest.TestCase):
    def setUp(self):
        self.clock = Time()
        self.events = []
        self.load = Load(self.events)
        def exchange(action,nonce):
            self.events.append(action)
            self.assertEqual(nonce,NONCE)
            return line(action)
        self.exchange = Mock(side_effect=exchange)
        self.snapshot = Mock(side_effect=lambda s:self.events.append('snapshot') or s.bracket())

    def run_collect(self):
        return serial.collect(self.load,self.exchange,self.snapshot,lambda e:None,
            now=self.clock.now,sleep=self.clock.sleep,nonce=NONCE)

    def test_original_load_between_closed_port_receipts(self):
        value = self.run_collect()
        self.assertEqual(self.events,['START','load-start','load-valid','END','load-finish','FROZEN','snapshot'])
        self.assertTrue(value['same_capture_bracket'])
        self.assertEqual(self.clock.value,125)

    def test_load_failure_no_end_no_halt(self):
        self.load.fail = True
        with self.assertRaisesRegex(ValueError,'original load failed'): self.run_collect()
        self.assertEqual(self.exchange.call_count,1)
        self.snapshot.assert_not_called()

    def test_missing_frozen_no_halt_no_retry(self):
        self.exchange.side_effect = lambda a,n: line(a) if a != 'FROZEN' else b'ERR timing_order\r\n'
        with self.assertRaises(ValueError): self.run_collect()
        self.assertEqual(self.exchange.call_count,3)
        self.snapshot.assert_not_called()

    def test_end_after_cutoff_no_halt(self):
        self.exchange.side_effect = lambda a,n: line(a,120000000) if a == 'END' else line(a)
        with self.assertRaises(ValueError): self.run_collect()
        self.assertEqual(self.exchange.call_count,2)
        self.snapshot.assert_not_called()

    def test_reset_lost_session_no_halt(self):
        self.exchange.side_effect = lambda a,n: line(a) if a == 'START' else b'ERR timing_session\r\n'
        with self.assertRaises(ValueError): self.run_collect()
        self.snapshot.assert_not_called()

    def test_host_deadline_is_not_a_freeze_attestation(self):
        def late(seconds): self.clock.value += seconds+7
        with patch.object(self.clock,'sleep',late), self.assertRaisesRegex(ValueError,'deadline'):
            self.run_collect()
        self.assertEqual(self.exchange.call_count,2)
        self.snapshot.assert_not_called()

    def test_no_restart_for_existing_load(self):
        with tempfile.TemporaryDirectory() as folder:
            b = Mock(run=Path(folder),pins={},root=ROOT)
            obj = loads.NormalLoad(b)
            obj.started = 1
            with self.assertRaisesRegex(ValueError,'restart'): obj.start_serial(line('START'))

    def test_invalid_start_does_not_spawn(self):
        b = Mock()
        obj = loads.NormalLoad(b)
        with patch.object(loads.subprocess,'Popen') as spawn:
            for raw in (line('END'),line('START',30000001),b'bad'):
                with self.assertRaises(ValueError): obj.start_serial(raw)
            spawn.assert_not_called()

    def test_original_command_and_launch_preserved(self):
        with tempfile.TemporaryDirectory() as folder:
            b = Mock(run=Path(folder),pins={},root=ROOT)
            obj = loads.NormalLoad(b)
            obj.command = Mock(return_value=['original-load','original-arguments'])
            with patch.object(loads.subprocess,'Popen') as spawn:
                obj.start_serial(line('START'))
                self.assertEqual(spawn.call_args.args[0],['original-load','original-arguments'])
                self.assertEqual(spawn.call_args.kwargs['creationflags'],loads.subprocess.CREATE_NO_WINDOW)
            obj.stdout.close()
            obj.stderr.close()
            meta = json.loads(obj.path('command.json').read_text())
            self.assertEqual(meta['specification'],loads.specification())
            self.assertEqual(meta['nominal_room_us'],117000000)


class WireTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.path = Path(self.tmp.name)
        self.addCleanup(self.tmp.cleanup)
        self.meta = dict(status='received',failure=None,port_closed=True,port='COM6',action='START',
            nonce=NONCE,baud=115200,dtr=False,rts=False,retries=0,reset=False,elapsed_ms=200)
        (self.path/'pre.bin').write_bytes(b'boot ok (F411)\n')
        (self.path/'request.bin').write_bytes(wire.request('START',NONCE))
        self.save(line('START'))

    def save(self,raw):
        (self.path/'result.json').write_text(json.dumps(self.meta))
        (self.path/'rx.bin').write_bytes(raw)
        (self.path/'chunks.jsonl').write_text(json.dumps(dict(offset=0,count=len(raw),elapsed_ms=150))+'\n')

    def take(self): return serial.reply(self.path,'START',NONCE)

    def test_complete_raw_receipt(self): self.assertEqual(self.take(),line('START'))

    def test_duplicate_control_fault_and_reboot_rejected(self):
        for raw in (line('START')*2,b'\0'+line('START'),line('START')+b'boot ok (F411)\r\n',
                    b'ERR timing_order\r\n',line('START')+b'FAULT broken\r\n',line('START')[:-1]):
            with self.subTest(raw=raw):
                self.save(raw)
                with self.assertRaises(ValueError): self.take()

    def test_unclosed_port_refused(self):
        self.meta['port_closed'] = False
        self.save(line('START'))
        with self.assertRaises(ValueError): self.take()

    def test_raw_coverage_required(self):
        (self.path/'chunks.jsonl').write_text(json.dumps(dict(offset=1,count=1,elapsed_ms=150)))
        with self.assertRaises(ValueError): self.take()


class ExistingLoad(load_cases.Tests):
    def test_collect_starts_load_once_and_requires_completion_during_capture(self):
        class NativeReader(metric_cases.Reader):
            def __init__(self,*args,**kwargs):
                super().__init__(*args,**kwargs)
                self.payloads.update(payloads())
        with patch.object(metric_cases,'Reader',NativeReader):
            super().test_collect_starts_load_once_and_requires_completion_during_capture()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    kind = hil.SerialIrqBackend
    selected = argparse.Namespace(build_meta=ROOT/kind.meta_path,restore_meta=ROOT/kind.restore_path,
        budget_evidence=ROOT/kind.budget_path,probe='0483:374b:02290191523200213638414B',port='COM6',
        powershell=Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'),
        metrics=True,metrics_load='normal',metrics_cts=False,timing_protocol='full-v1',read_latency_diagnostic=False)
    backend = kind(selected,args.output)
    old.PLAN = backend.prepare_plan()
    backend.verify_archives()
    original_payloads = old.payloads
    old.payloads = payloads
    suite = unittest.TestSuite(unittest.defaultTestLoader.loadTestsFromTestCase(cls)
                               for cls in (Legacy,FrozenTests,CollectTests,WireTests))
    lifecycle = type('ExistingLoadLifecycle',(ExistingLoad,),
                     dict(plan=old.PLAN,tools=selected,root=ROOT,artifacts=args.output))
    for name in (
        'test_normal_command_is_existing_soak_without_flash_reset_or_retries',
        'test_nominal_room_rejects_old_windows_invalid_anchor_or_ended_capture',
        'test_load_result_requires_exact_candidate_and_zero_errors',
        'test_missing_raw_load_artifacts_not_accepted',
        'test_child_is_owned_terminal_and_cannot_restart',
        'test_late_completion_first_seen_after_frozen_is_rejected',
        'test_failed_worker_stops_without_another_process',
        'test_live_worker_cleanup_uses_owned_tree_then_handle',
        'test_kill_timeout_preserves_partial_output_and_unknown_tree',
        'test_start_failure_preserves_empty_raw_logs_and_terminal_receipt',
        'test_worker_deadline_does_not_retry_or_accept_late_exit',
        'test_source_drift_refused_before_start',
        'test_metrics_backend_cleans_load_on_capture_error_and_keeps_first_failure',
        'test_collect_starts_load_once_and_requires_completion_during_capture'):
        suite.addTest(lifecycle(name))
    with (args.output/'tests.log').open('x',encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream,verbosity=2).run(suite)
    (args.output/'plan.json').write_text(json.dumps(old.PLAN,indent=2),encoding='utf-8')
    files = {Path(__file__).resolve(),ROOT/'scripts/lib/timing_window_exchange.ps1'}
    for module in tuple(sys.modules.values()):
        source = getattr(module,'__file__',None)
        if source:
            path = Path(source).resolve()
            if path.is_relative_to(ROOT/'scripts') and path.suffix == '.py': files.add(path)
    report = dict(status='PASS' if result.wasSuccessful() else 'FAIL',tests=result.testsRun,
        firmware_sha256=kind.image_sha,hardware_access=False,timing_performance_accepted=False,
        inputs={str(f.relative_to(ROOT)).replace('\\','/'):hashlib.sha256(f.read_bytes()).hexdigest().upper()
                for f in sorted(files)})
    (args.output/'result.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
    print(json.dumps(dict(status=report['status'],tests=result.testsRun)))
    raise SystemExit(0 if result.wasSuccessful() else 1)
