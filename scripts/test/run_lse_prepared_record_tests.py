"""Offline native binding and frozen bracket rejection tests."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import struct
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_prepared as prepared


class Tests(unittest.TestCase):
    def test_completed_bracket_keeps_raw_ticks_without_claiming_time(self):
        result = prepared.evaluate(struct.pack('<8I',4,4,0,0x4000,100,1,200,1),LAYOUT)
        self.assertEqual(result['elapsed_ticks'],100)
        self.assertEqual(result['start_tick'],(1 << 32)+100)
        self.assertFalse(result['timing_performance_accepted'])
        self.assertIsNone(result['frequency_floor_hz'])

    def test_word_wrap_is_extended_not_subtracted_modulo_u32(self):
        result = prepared.evaluate(struct.pack('<8I',4,4,1 << 28,0x4100,0xfffffff0,1,10,2),LAYOUT)
        self.assertEqual(result['elapsed_ticks'],26)

    def test_unfinished_failed_or_inconsistent_state_refused(self):
        for publication,stage in [(0,0),(1,1),(2,3),(3,3),(4,3),(3,4),(0x80000001,4),(4,5)]:
            with self.subTest(publication=publication,stage=stage),self.assertRaises(ValueError):
                prepared.evaluate(struct.pack('<8I',publication,stage,0,0,100,0,200,0),LAYOUT)

    def test_bad_brackets_refused(self):
        for start,end in [(100,100),(200,100),((1 << 64)-1,0)]:
            with self.subTest(start=start,end=end),self.assertRaises(ValueError):
                prepared.evaluate(struct.pack('<4I2Q',4,4,0,0,start,end),LAYOUT)

    def test_payload_type_and_length_refused(self):
        for data in (b'',bytes(31),bytes(33),bytearray(32),None):
            with self.subTest(data=type(data)),self.assertRaises(ValueError):
                prepared.evaluate(data,LAYOUT)

    def test_invalid_saved_power_gate_refused(self):
        with self.assertRaises(ValueError):
            prepared.evaluate(struct.pack('<4I2Q',4,4,8,0,100,200),LAYOUT)

    def test_invalid_regions_and_field_offsets_refused(self):
        for key,value in [('symbol','CORTEXOS_LSE_REFERENCE'),('bytes',60),('bytes',True),
                          ('address',0x20010000-28),('address',0x20000001),('address',0x08000000)]:
            layout = copy.deepcopy(LAYOUT)
            layout[key] = value
            with self.subTest(key=key,value=value),self.assertRaises(ValueError):
                prepared.region(layout)
        for name in prepared.FIELDS:
            layout = copy.deepcopy(LAYOUT)
            layout['field_offsets'][name] += 4
            with self.subTest(name=name),self.assertRaises(ValueError):
                prepared.region(layout)

    def test_missing_elf_is_not_an_address_fallback(self):
        with self.assertRaises(ValueError):
            prepared.bind(b'not-an-ELF')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--elf',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    LAYOUT = prepared.bind(args.elf.read_bytes())
    with (args.output/'tests.log').open('x',encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    files = (args.elf,Path(__file__),Path(prepared.__file__),ROOT/'scripts/lib/timing_lse_irq.py',ROOT/'scripts/lib/timing_metrics_image.py')
    report = dict(status='PASS' if result.wasSuccessful() else 'FAIL',tests=result.testsRun,layout=LAYOUT,
                  hardware_access=False,resource_admitted=False,
                  inputs={p.resolve().relative_to(ROOT).as_posix():hashlib.sha256(p.read_bytes()).hexdigest().upper() for p in files})
    (args.output/'result.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
    print(json.dumps(dict(status=report['status'],tests=result.testsRun,layout=LAYOUT)))
    raise SystemExit(0 if result.wasSuccessful() else 1)
