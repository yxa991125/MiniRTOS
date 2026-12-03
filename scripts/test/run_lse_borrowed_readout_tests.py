"""Run the original frozen-readout cases against the actual borrowed-LSE ABI."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import sys
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.dont_write_bytecode=True
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_borrowed_hil as hil
import run_lse_prepared_readout_tests as old

original_payloads=old.payloads


def payloads():
    rows=original_payloads()
    rows['prepared']=struct.pack('<5I2Q',4,4,0,0x4000,0,1000,120001000)
    return rows


class Tests(old.Tests):
    def test_native_descriptor_and_byte_budget(self):
        self.assertEqual(old.PLAN['firmware_sha256'],hil.BorrowedIrqBackend.image_sha)
        self.assertEqual(old.PLAN['lse_prepared']['bytes'],36)
        self.assertEqual(old.PLAN['sampling']['measurement_bytes'],4008)
        self.assertEqual(old.PLAN['metrics']['ready']['bytes'],712)

    def test_bad_bracket_and_missing_revolution_rejected(self):
        for end in [119999999,220001000]:
            self.reader.data['prepared']=struct.pack('<5I2Q',4,4,0,0,0,1000,end)
            with self.subTest(end=end),self.assertRaises(ValueError):self.snapshot()

    def test_borrowed_snapshot_keeps_lse_running(self):
        self.reader.data['prepared']=struct.pack('<5I2Q',4,4,0,0x4000,3,1000,120001000)
        self.control.q['bdcr']=3
        result=self.snapshot()
        self.assertEqual(result['lse_prepared']['raw']['backup'],3)
        self.assertTrue(result['prepared_release_verified'])
        self.assertFalse(result['timing_performance_accepted'])
        self.assertFalse(any('mww' in text for _,text in self.control.calls))

    def test_exact_new_candidate_selector(self):
        self.assertIs(hil.retained.irq_backend(ROOT/hil.BorrowedIrqBackend.meta_path),hil.BorrowedIrqBackend)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    kind=hil.BorrowedIrqBackend
    selected=argparse.Namespace(build_meta=ROOT/kind.meta_path,restore_meta=ROOT/kind.restore_path,
        budget_evidence=ROOT/kind.budget_path,probe='0483:374b:02290191523200213638414B',port='COM6',
        metrics=True,metrics_load='normal',metrics_cts=False,timing_protocol='full-v1',read_latency_diagnostic=False)
    backend=kind(selected,args.output)
    old.PLAN=backend.prepare_plan()
    backend.verify_archives()
    old.payloads=payloads
    with (args.output/'tests.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    (args.output/'plan.json').write_text(json.dumps(old.PLAN,indent=2),encoding='utf-8')
    files={Path(__file__).resolve(),Path(old.__file__).resolve()}
    for module in tuple(sys.modules.values()):
        source=getattr(module,'__file__',None)
        if source:
            path=Path(source).resolve()
            if path.is_relative_to(ROOT/'scripts') and path.suffix=='.py':files.add(path)
    report=dict(status='PASS' if result.wasSuccessful() else 'FAIL',tests=result.testsRun,
        firmware_sha256=kind.image_sha,hardware_access=False,timing_performance_accepted=False,
        inputs={f.relative_to(ROOT).as_posix():hashlib.sha256(f.read_bytes()).hexdigest().upper() for f in sorted(files)})
    (args.output/'result.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
    print(json.dumps(dict(status=report['status'],tests=result.testsRun)))
    raise SystemExit(0 if result.wasSuccessful() else 1)
