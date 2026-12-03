"""Offline prepared-LSE native binding, readout and lifecycle refusal tests."""
import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import Mock

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_prepared_readout as r
import timing_lse_prepared_hil as hil
from run_timing_calibration_tests import Clock, sample
from run_timing_metrics_tests import fixture, pack


def payloads():
    result = pack(PLAN,fixture(PLAN))
    result.update(span=struct.pack('<I',1500),
        span_witness=struct.pack('<8I',0,0,0,0,1500,18,0,0),
        svc_deferred=struct.pack('<9I',0,0,0,0,0,0,0,0,1300),
        prepared=struct.pack('<4I2Q',4,4,0,0x4000,1000,120001000),
        lse=struct.pack('<15I',2,491521,3840,0,0,1,2625000,2625000,20507,20509,1,2625001,0,0,0))
    return result


def clock_words(halted=False):
    words = sample(raw_start=120002000 if halted else 3000000)['words']
    words['dhcsr'] = [1 << 17 if halted else 0]
    words['enable'] = [1 if halted else 1|r.tx.PWR|r.tx.TIMER]
    words['sleep_enable'] = [9]
    return words


def query():
    q = dict.fromkeys(r.tx.query_keys(True),0)
    words = clock_words(True)
    q.update(dict(zip(('cfgr','dck','pll','cr'),words['boot'][3:7])))
    q.update(dhcsr=1 << 17,enable=1,sleep=9,
        irq_enable0=64,irq_enable1=64|r.tx.IRQ_BIT,irq_priority6=0x200000,
        irq_shpr2=0x10000000,irq_shpr3=0xf0f00000)
    return q


class Reader:
    failed = False
    last_raw = b'offline-fixture'
    last_chunks = []
    def __init__(self,clock):
        self.clock=clock
        self.data=payloads()
        self.count=0
        self.mutate=None
        self.delay=1_000_000

    def read_metric(self,name):
        self.clock.now += self.delay
        self.count += 1
        data = self.data[name]
        return self.mutate(self.count,name,data) if self.mutate else data

    def read(self,addresses):
        self.clock.now += self.delay
        return clock_words(True)


class Control:
    failed = False
    def __init__(self):
        self.calls=[]
        self.q=query()
        self.halt=b'PREPARED_HALTED'
    def call(self,label,text):
        self.calls.append((label,text))
        if label=='prepared-halt':return self.halt
        if label=='prepared-resume':return b'PREPARED_RESUMED'
        return ' '.join(str(self.q[k]) for k in r.tx.query_keys(True)).encode()


class Tests(unittest.TestCase):
    def setUp(self):
        self.clock=Clock()
        self.reader=Reader(self.clock)
        self.control=Control()
        self.events=[]

    def snapshot(self):
        return r.snapshot(self.reader,PLAN,self.events.append,self.reader.data['window'],
                          clock_words(),self.control,now=self.clock.read)

    def test_native_descriptor_and_byte_budget(self):
        self.assertEqual(PLAN['firmware_sha256'],hil.PreparedIrqBackend.image_sha)
        self.assertEqual(PLAN['lse_prepared']['bytes'],32)
        self.assertEqual(PLAN['sampling']['measurement_bytes'],4004)
        self.assertEqual(PLAN['metrics']['ready']['bytes'],712)

    def test_full_double_copy_uses_original_decoders(self):
        value=self.snapshot()
        self.assertTrue(value['metrics_readout_verified'])
        self.assertTrue(value['halted_double_copy_verified'])
        self.assertTrue(value['lse_counter_bracket']['counter_alias_excluded'])
        self.assertFalse(value['timing_performance_accepted'])
        self.assertIsNone(value['lse_counter_bracket']['frequency_floor_hz'])
        self.assertEqual(value['svc_envelope_observation']['maximum_upper_cycles'],1500)
        self.assertEqual([c[0] for c in self.control.calls],
                         ['prepared-halt','prepared-release-state','prepared-resume'])
        self.assertFalse(any('mww' in text or 'write_memory' in text for _,text in self.control.calls))

    def test_default_clock_still_refuses_halt(self):
        with self.assertRaises(ValueError):r.c.validate_words(clock_words(True))
        r.c.validate_words(clock_words(True),halted=True)
        with self.assertRaises(ValueError):r.c.validate_words(clock_words(),halted=True)

    def test_halted_clock_refuses_reset_lockup_stale_epoch_and_freeze(self):
        for name,mask in [('dhcsr',1<<25),('dhcsr',1<<19),('freeze',1)]:
            words=clock_words(True)
            words[name][0]|=mask
            with self.subTest(name=name,mask=mask),self.assertRaises(ValueError):
                r.c.validate_words(words,halted=True)
        words=clock_words(True)
        words['epoch'][2]-=1 << 20
        with self.assertRaises(ValueError):r.c.validate_words(words,halted=True)

    def test_no_halt_before_frozen_or_on_invalid_window(self):
        for phase,invalid in [(2,0),(3,0),(4,1)]:
            raw=fixture(PLAN)
            raw['window']['phase']['v']['value']=phase
            raw['window']['invalid']['v']['value']=invalid
            self.reader.data['window']=pack(PLAN,raw)['window']
            with self.assertRaises(ValueError):self.snapshot()
        self.assertEqual(self.control.calls,[])

    def test_changed_copy_rejected_and_owned_core_resumed(self):
        self.reader.mutate=lambda n,k,d: bytes([d[0]^1])+d[1:] if n==11 else d
        with self.assertRaisesRegex(ValueError,'banks changed'):self.snapshot()
        self.assertEqual(self.control.calls[-1][0],'prepared-resume')

    def test_missing_halt_receipt_never_assumes_ownership(self):
        self.control.halt=b'error'
        with self.assertRaises(ValueError):self.snapshot()
        self.assertEqual(len(self.control.calls),1)
        self.assertEqual(self.reader.count,0)

    def test_transport_failure_does_not_issue_commands_on_unsynchronized_stream(self):
        def fail(n,k,d):
            self.reader.failed=True
            raise OSError('read failed')
        self.reader.mutate=fail
        with self.assertRaisesRegex(ValueError,'failed readout transport'):self.snapshot()
        self.assertEqual(len(self.control.calls),1)

    def test_slow_readout_resumes_without_acceptance(self):
        self.reader.delay=100_000_000
        with self.assertRaisesRegex(ValueError,'deadline'):self.snapshot()
        self.assertEqual(self.control.calls[-1][0],'prepared-resume')

    def test_unreleased_hardware_refused(self):
        for key,value in [('bdcr',3),('enable',9),('reset',8),('sleep',1),
                          ('irq_pending1',r.tx.IRQ_BIT),('cfsr',1),('freeze',8)]:
            self.control.q=query()
            self.control.q[key]=value
            with self.subTest(key=key),self.assertRaises(ValueError):self.snapshot()
            self.assertEqual(self.control.calls[-1][0],'prepared-resume')

    def test_gate_restoration_and_saved_power_control(self):
        bracket=r.prepared.evaluate(self.reader.data['prepared'],PLAN['lse_prepared'])
        q=query()
        q['enable'] |= r.tx.PWR
        with self.assertRaises(ValueError):r.released(q,bracket,clock_words(True))
        bracket['raw']['power_gate']=r.tx.PWR
        q['pwr']=bracket['raw']['power_cr']
        r.released(q,bracket,clock_words(True))
        q['pwr'] ^= r.tx.DBP
        with self.assertRaises(ValueError):r.released(q,bracket,clock_words(True))

    def test_bad_bracket_and_missing_revolution_rejected(self):
        for end in [119999999,220001000]:
            self.reader.data['prepared']=struct.pack('<4I2Q',4,4,0,0,1000,end)
            with self.subTest(end=end),self.assertRaises(ValueError):self.snapshot()

    def test_original_polling_finishes_load_before_halt_callback(self):
        reader=Mock()
        reader.read.return_value=clock_words()
        live=fixture(PLAN)
        live['window']['phase']['v']['value']=2
        reader.read_metric.side_effect=[pack(PLAN,live)['window'],self.reader.data['window']]
        reader.last_raw=b''
        reader.last_chunks=[]
        load=Mock()
        load.observe_window.return_value=False
        def frozen(*args):
            load.start.assert_called_once()
            load.finish.assert_called_once()
            self.assertEqual(reader.read_metric.call_count,2)
            return 'finished'
        value=r.metrics.collect(reader,PLAN,self.events.append,now=self.clock.read,
            sleep=self.clock.sleep,load=load,frozen_snapshot=frozen)
        self.assertEqual(value,'finished')

    def test_bad_live_clock_does_not_start_load_or_halt(self):
        reader=Mock()
        reader.read.return_value=clock_words(True)
        reader.last_raw=b''
        load=Mock()
        callback=Mock()
        with self.assertRaises(ValueError):
            r.metrics.collect(reader,PLAN,self.events.append,now=self.clock.read,
                sleep=self.clock.sleep,load=load,frozen_snapshot=callback)
        load.start.assert_not_called()
        callback.assert_not_called()

    def test_exact_selector(self):
        self.assertIs(hil.retained.irq_backend(ROOT/hil.PreparedIrqBackend.meta_path),hil.PreparedIrqBackend)

    def test_default_running_collector_still_uses_original_snapshot(self):
        self.reader.read=lambda addresses: clock_words()
        result=r.metrics.collect(self.reader,PLAN,self.events.append,now=self.clock.read,sleep=self.clock.sleep)
        self.assertTrue(result['metrics_readout_verified'])
        self.assertNotIn('halted_double_copy_verified',result)
        self.assertEqual(self.control.calls,[])

    def test_load_completion_refusal_prevents_halt_callback(self):
        reader=Mock()
        reader.read.return_value=clock_words()
        live=fixture(PLAN)
        live['window']['phase']['v']['value']=2
        reader.read_metric.side_effect=[pack(PLAN,live)['window'],self.reader.data['window']]
        reader.last_raw=b''
        reader.last_chunks=[]
        load=Mock()
        load.observe_window.return_value=False
        load.finish.side_effect=ValueError('load not completed during CAPTURE')
        callback=Mock()
        with self.assertRaisesRegex(ValueError,'not completed'):
            r.metrics.collect(reader,PLAN,self.events.append,now=self.clock.read,
                sleep=self.clock.sleep,load=load,frozen_snapshot=callback)
        callback.assert_not_called()

    def test_cts_not_admitted_by_silently_reusing_old_image(self):
        args=argparse.Namespace(metrics_cts=True)
        backend=hil.PreparedIrqBackend(args,ROOT/'runs/queue-cost/20261124-b2-readout')
        backend.invoke=Mock()
        with self.assertRaisesRegex(ValueError,'CTS native binding'):
            backend.prepare_plan()
        backend.invoke.assert_not_called()

    def test_startup_failure_diagnostic_only_reads_and_preserves_failure(self):
        with tempfile.TemporaryDirectory() as folder:
            backend=hil.PreparedIrqBackend(argparse.Namespace(),Path(folder))
            backend.control=self.control
            backend.save_startup_failure(self.reader,self.events.append,ValueError('clock startup not successful'))
            result=json.loads((Path(folder)/'prepared-startup-failure.json').read_text())
            self.assertEqual(result['original_error'],'clock startup not successful')
            self.assertTrue(result['stable'])
            self.assertFalse(result['timing_performance_accepted'])
            self.assertEqual(self.reader.count,2)
            self.assertEqual([x[0] for x in self.control.calls],['prepared-startup-failure-registers'])
            self.assertFalse(any('mww' in text or 'halt' in text for _,text in self.control.calls))


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output',type=Path,required=True)
    args=p.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    PLAN=json.loads((ROOT/'runs/queue-cost/20261124-b2-prepared/resource-v2/abi-plan.json').read_text())
    elf=ROOT/hil.PreparedIrqBackend.meta_path
    r.bind(PLAN,(elf.parent/'CortexOS.elf').read_bytes())
    with (args.output/'tests.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    files=[Path(__file__),Path(r.__file__),Path(hil.__file__),Path(r.c.__file__),Path(r.metrics.__file__),
           elf,elf.parent/'CortexOS.elf']
    report=dict(status='PASS' if result.wasSuccessful() else 'FAIL',tests=result.testsRun,
        hardware_access=False,timing_performance_accepted=False,
        inputs={p.resolve().relative_to(ROOT).as_posix():hashlib.sha256(p.read_bytes()).hexdigest().upper() for p in files})
    (args.output/'result.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
    print(json.dumps(dict(status=report['status'],tests=result.testsRun)))
    raise SystemExit(0 if result.wasSuccessful() else 1)
