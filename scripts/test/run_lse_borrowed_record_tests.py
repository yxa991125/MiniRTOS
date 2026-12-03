"""Bind both native LSE record versions and check borrowed-reference decoding."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import struct
import sys
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.dont_write_bytecode=True
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_prepared as p
import timing_lse_prepared_readout as r
from run_lse_prepared_readout_tests import query, clock_words


class Tests(unittest.TestCase):
    def test_native_versions_are_distinct(self):
        self.assertEqual(OLD['bytes'],32)
        self.assertEqual(NEW['bytes'],36)
        self.assertNotIn('backup',OLD['field_offsets'])
        self.assertEqual(NEW['field_offsets']['backup'],16)
        self.assertEqual(NEW['field_offsets']['start_lo'],20)

    def test_owned_and_borrowed_reference_decoding(self):
        for backup in (0,3):
            result=p.evaluate(struct.pack('<5I2Q',4,4,0,0x4000,backup,100,200),NEW)
            self.assertEqual(result['raw']['backup'],backup)
            self.assertEqual(result['elapsed_ticks'],100)
            self.assertFalse(result['timing_performance_accepted'])
            q=query()
            q['bdcr']=backup
            r.released(q,result,clock_words(True))
            q['bdcr']=3-backup
            with self.assertRaises(ValueError):r.released(q,result,clock_words(True))

    def test_old_record_retains_old_idle_release_rule(self):
        result=p.evaluate(struct.pack('<4I2Q',4,4,0,0,100,200),OLD)
        self.assertNotIn('backup',result['raw'])
        r.released(query(),result,clock_words(True))

    def test_invalid_saved_backup_is_rejected(self):
        for backup in (1,2,7,0x103,0x8003,0xffffffff):
            with self.subTest(backup=backup),self.assertRaises(ValueError):
                p.evaluate(struct.pack('<5I2Q',4,4,0,0,backup,100,200),NEW)

    def test_cross_version_payload_is_rejected(self):
        for layout,data in [(OLD,struct.pack('<5I2Q',4,4,0,0,3,100,200)),
                            (NEW,struct.pack('<4I2Q',4,4,0,0,100,200))]:
            with self.assertRaises(ValueError):p.evaluate(data,layout)

    def test_mixed_or_overlapping_layout_is_rejected(self):
        for key,value in [('bytes',32),('bytes',40),('address',0x20010000-32)]:
            row=copy.deepcopy(NEW)
            row[key]=value
            with self.assertRaises(ValueError):p.region(row)
        row=copy.deepcopy(NEW)
        row['field_offsets']['backup']=12
        with self.assertRaises(ValueError):p.region(row)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--elf',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    old=ROOT/'runs/build/20261124_201447_6ca479_f411-nucleo_release_protected-reference-timing/CortexOS.elf'
    OLD,NEW=p.bind(old.read_bytes()),p.bind(args.elf.read_bytes())
    with (args.output/'tests.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    files=(Path(__file__),Path(p.__file__),Path(r.__file__),old,args.elf)
    report=dict(status='PASS' if result.wasSuccessful() else 'FAIL',tests=result.testsRun,
        old_layout=OLD,new_layout=NEW,hardware_access=False,
        inputs={f.resolve().relative_to(ROOT).as_posix():hashlib.sha256(f.read_bytes()).hexdigest().upper() for f in files})
    (args.output/'result.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
    print(json.dumps(dict(status=report['status'],tests=result.testsRun)))
    raise SystemExit(0 if result.wasSuccessful() else 1)
