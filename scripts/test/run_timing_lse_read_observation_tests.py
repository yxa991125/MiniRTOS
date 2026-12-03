"""Offline checks for the exact B2 read diagnostic; no device access."""
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_read_observation as d
from run_timing_lse_clock_fixed_tests import arguments

ADDRESSES=dict(boot=0x20003da8,epoch=0x20006e9c,source=0x20007410)


def packet(dhcsr, dbg=0):
    size=sum(n for _,_,n in d.clock.spans(ADDRESSES))
    return ' '.join(map(str,[dhcsr,dbg,0]+[0]*size)).encode('ascii')


class Tests(unittest.TestCase):
    def test_native_plan_is_diagnostic_only(self):
        args=arguments();args.irq_capture=True;args.read_observation=True
        plan=d.ReadObservationBackend(args,ROOT/'runs').prepare_plan()
        self.assertEqual(plan['read_observation']['performance_samples'],0)
        self.assertFalse(plan['read_observation']['load_executed'])
        self.assertEqual(plan['read_observation']['automatic_retries'],0)

    def test_wrong_load_or_combination_refused(self):
        for field,value in [('metrics_load','pressure'),('metrics_cts',True),('irq_capture',False)]:
            args=arguments();args.irq_capture=True;args.read_observation=True
            setattr(args,field,value)
            with self.assertRaises(ValueError):d.ReadObservationBackend(args,ROOT/'runs').prepare_plan()

    def test_invalid_clock_data_is_kept_not_accepted(self):
        decoded=d.decode(packet(0x50001),ADDRESSES)
        self.assertFalse(decoded['clock_record_valid'])
        self.assertEqual(decoded['words']['boot'],[0]*16)
        self.assertEqual(decoded['validation_error'],'clock startup not successful')

    def test_bad_packet_length_refused(self):
        for raw in [b'0',packet(0x50001)+b' 0',b'error']:
            with self.assertRaises(ValueError):d.decode(raw,ADDRESSES)

    def test_tcl_always_attempts_resume_and_has_no_configuration_writes(self):
        text=d.halted_command(ADDRESSES)
        self.assertEqual(text.count('wait_halt 500'),1)
        self.assertIn('catch {resume}',text)
        self.assertLess(text.index('catch {resume}'),text.index('if {$obs_code}'))
        for forbidden in ['write_memory','mww','reset','adapter speed','while ']:
            self.assertNotIn(forbidden,text)

    def test_capture_keeps_both_reads_and_zero_performance_samples(self):
        with tempfile.TemporaryDirectory() as temp:
            backend=object.__new__(d.ReadObservationBackend)
            backend.plan={'addresses':ADDRESSES};backend.run=Path(temp);backend.reset_confirmed=True
            reader=SimpleNamespace(connection=object())
            with patch.object(d.retained,'Control') as control:
                control.return_value.call.side_effect=[packet(0x50001),packet(0x30001)]
                _,result=backend.capture(reader,lambda event:None,False)
            self.assertEqual(result['performance_samples'],0)
            self.assertFalse(result['clock_read_valid_after_halt'])
            self.assertTrue((backend.run/'halted-read.json').exists())

    def test_preexisting_halt_prevents_another_halt(self):
        with tempfile.TemporaryDirectory() as temp:
            backend=object.__new__(d.ReadObservationBackend)
            backend.plan={'addresses':ADDRESSES};backend.run=Path(temp);backend.reset_confirmed=True
            with patch.object(d.retained,'Control') as control:
                control.return_value.call.return_value=packet(0x30001)
                with self.assertRaises(ValueError):backend.capture(SimpleNamespace(connection=object()),lambda _:None,False)
                self.assertEqual(control.return_value.call.call_count,1)


if __name__=='__main__':unittest.main()
