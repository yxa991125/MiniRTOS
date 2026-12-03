"""Offline exact-packet checks for the finite post-window diagnostic."""
import argparse
import json
from pathlib import Path
import sys
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.dont_write_bytecode=True
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_borrowed_observation as o
import timing_lse_prepared_readout as r
from run_timing_calibration_tests import sample, replies, ADDRESSES


class Tests(unittest.TestCase):
    def test_halted_clock_is_explicitly_distinct_from_running(self):
        words=sample()['words']
        words['dhcsr'][0]=1<<17
        raw=b'0x20000 0 0 '+replies(words)
        self.assertTrue(o.decode_clock(raw,ADDRESSES,halted=True)['clock_record_valid'])
        self.assertFalse(o.decode_clock(raw,ADDRESSES,halted=False)['clock_record_valid'])

    def test_invalid_running_clock_is_preserved_not_repaired(self):
        words=sample()['words']
        words['boot'][0]=0
        result=o.decode_clock(b'0 0 0 '+replies(words),ADDRESSES,halted=False)
        self.assertFalse(result['clock_record_valid'])
        self.assertEqual(result['words']['boot'][0],0)

    def test_packet_reads_both_exact_bank_copies_without_configuration_writes(self):
        script,rows=o.packet(PLAN)
        self.assertEqual([name for name,_ in rows],['window','prepared','lse'])
        for _,row in rows:
            command=f'read_memory 0x{row["address"]:08x} 32 {row["bytes"]//4}'
            self.assertEqual(script.count(command),2)
        self.assertLess(script.index('BORROWED_OBSERVER_FOREIGN_STATE'),script.index('halt;'))
        self.assertEqual(script.count('halt;'),1)
        self.assertEqual(script.count('catch {resume}'),1)
        self.assertFalse(any(word in script for word in ('mww','write_memory','reset halt','0x40023870')))
        self.assertEqual(o.WAIT_SECONDS,135)

    def test_truncated_packet_rejected(self):
        with self.assertRaises(ValueError):o.decode_clock(b'0 0 0',ADDRESSES,halted=True)


if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument('--output',type=Path,required=True)
    args=p.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    PLAN=json.loads((ROOT/'runs/queue-cost/20261124-b2-borrowed/resource/admission/abi-plan.json').read_text())
    elf=ROOT/o.BorrowedIrqBackend.meta_path
    r.bind(PLAN,(elf.parent/'CortexOS.elf').read_bytes())
    with (args.output/'tests.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    report=dict(status='PASS' if result.wasSuccessful() else 'FAIL',tests=result.testsRun,hardware_access=False)
    (args.output/'result.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
    print(json.dumps(report))
    raise SystemExit(0 if result.wasSuccessful() else 1)
