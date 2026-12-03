"""Exact-image and CPU-step correlation checks; no probe access."""
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import queue_cost_admission as a
import queue_cost_clock_startup as c
import run_queue_cost_admission_tests as admission_tests
import queue_cost_hil as h


class Tests(unittest.TestCase):
    def rows(self,value=0xffffffff):
        rows=[dict(pc=pc,r0=0,demcr=0,xpsr=0x01000000,cfsr=0,hfsr=0)
              for pc in [c.LOAD,c.LOAD+2,c.LOAD+4,0x0801731c if value&(1<<25) else 0x080172e0]]
        rows[1]['r0']=value;rows[2]['r0']=(value<<6)&0xffffffff
        return rows

    def test_missing_and_present_paths(self):
        for value in [0xffffffff,0x02000000,0x40000000,0]:
            result=c.check_steps(*self.rows(value))
            self.assertEqual(result['nocyccnt'],bool(value&(1<<25)))
            self.assertFalse(result['performance_acceptance'])

    def test_wrong_sequence_or_cpu_results_refused(self):
        for index,key,value in [(0,'pc',0),(1,'pc',c.LOAD),(2,'r0',0),(3,'pc',0),
                                (0,'xpsr',0x100000b),(1,'cfsr',1),(2,'hfsr',1)]:
            rows=self.rows();rows[index][key]=value
            with self.subTest(index=index,key=key),self.assertRaises(ValueError):c.check_steps(*rows)

    def test_trace_change_reported_not_hidden(self):
        rows=self.rows();rows[1]['demcr']=1<<24
        self.assertFalse(c.check_steps(*rows)['demcr_unchanged'])

    def test_exact_native_contract_and_mode(self):
        # Replay the recorded native diagnostic contract, not a new device admission.
        saved=a.read_json(ROOT/'runs/queue-cost-hil/20261123-193513-fac6a2/device-plan.json')
        resource=saved['resource_admission']
        c.contract(resource)
        with self.assertRaises(ValueError):c.contract(dict(resource,variant='fine'))
        args=admission_tests.Admission.args(self);args.clock_startup=True;args.cases='0'
        with patch('subprocess.Popen',side_effect=AssertionError('no transport')):
            with self.assertRaises(ValueError):h.make_plan(args)
        args.cases='0,6'
        with self.assertRaises(ValueError):h.make_plan(args)


if __name__=='__main__':unittest.main()
