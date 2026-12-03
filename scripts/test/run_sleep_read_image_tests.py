"""Offline identity, one-instruction and exact source-delta checks."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_sleep_read_image as image
import timing_sleep_read_resource as resource

BASE = ROOT/'runs/queue-cost/20261125-sleep-read-diagnostic'
WFI = ROOT/'runs/build/20261125_013713_9685e0_f411-nucleo_release_protected-reference-timing'
AWAKE = ROOT/'runs/build/20261125_013750_1cfb12_f411-nucleo_release_protected-reference-timing'


class Tests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.wfi = (WFI/'CortexOS.elf').read_bytes()
        cls.awake = (AWAKE/'CortexOS.elf').read_bytes()

    def test_pair(self):
        self.assertEqual(image.pair(self.wfi,self.awake)['changed_loaded_bytes'],1)

    def test_identical_images_rejected(self):
        with self.assertRaises(ValueError): image.pair(self.wfi,self.wfi)

    def test_swapped_images_rejected(self):
        with self.assertRaises(ValueError): image.pair(self.awake,self.wfi)

    def test_other_loaded_change_rejected(self):
        e = image.elf(self.awake)
        segment = next(s for s in e.iter_segments() if s['p_type']=='PT_LOAD')
        data = bytearray(self.awake)
        data[segment['p_offset']+8] ^= 1
        with self.assertRaises(ValueError): image.pair(self.wfi,bytes(data))

    def test_return_instruction_change_rejected(self):
        data = bytearray(self.awake)
        e = image.elf(data)
        at = image.functions(self.awake)['cortexos_idle_read_wait'][0]
        segment = next(s for s in e.iter_segments() if s['p_type']=='PT_LOAD'
                       and s['p_vaddr'] <= at < s['p_vaddr']+s['p_filesz'])
        data[segment['p_offset']+at-segment['p_vaddr']+2] ^= 1
        with self.assertRaises(ValueError): image.pair(self.wfi,bytes(data))

    def test_source_delta(self):
        self.assertIn('fn idle_task', resource.reviewed_scheduler())

    def test_unrelated_scheduler_change_rejected(self):
        original = Path.read_text
        def changed(path,*args,**kwargs):
            data = original(path,*args,**kwargs)
            return data+'\n// unexpected change\n' if path == ROOT/'src/task/scheduler.rs' else data
        with patch.object(Path,'read_text',changed):
            with self.assertRaises(AssertionError): resource.reviewed_scheduler()

    def test_receipts(self):
        for folder,mode,raw in ((WFI,'wfi',self.wfi),(AWAKE,'awake',self.awake)):
            meta = json.loads((folder/'build_meta.json').read_text('utf-8-sig'))
            self.assertEqual(meta['status'],'passed')
            self.assertEqual(meta['idle_read_diagnostic'],mode)
            self.assertEqual(meta['firmware_sha256'],hashlib.sha256(raw).hexdigest().upper())
            self.assertFalse(meta['timing_verified'])

    def test_incompatible_build_options_rejected(self):
        for options in (['-Mode','app'],['-Mode','protected-reference-timing','-Profile','debug'],
                        ['-Mode','protected-reference-timing','-Profile','release','-SvcEnvelope','-LseReference']):
            proc = subprocess.run(['powershell','-NoProfile','-ExecutionPolicy','Bypass','-File',
                str(ROOT/'scripts/build/build_board.ps1'),'-Board','f411-nucleo',
                '-IdleReadDiagnostic','awake',*options],cwd=ROOT,capture_output=True,timeout=30)
            self.assertNotEqual(proc.returncode,0)
            self.assertIn(b'IdleReadDiagnostic requires',proc.stdout+proc.stderr)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    with (args.output/'tests.log').open('x',encoding='utf-8') as stream:
        outcome = unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    report = dict(passed=outcome.wasSuccessful(),tests=outcome.testsRun,
                  failures=len(outcome.failures),errors=len(outcome.errors),hardware_access=False,
                  pair=image.pair(Tests.wfi,Tests.awake))
    paths = [Path(__file__).resolve(),Path(image.__file__),Path(resource.__file__),resource.BASELINE,
             ROOT/'src/task/scheduler.rs',ROOT/'scripts/build/build_board.ps1',ROOT/'build.rs',ROOT/'Cargo.toml']
    paths += [folder/name for folder in (WFI,AWAKE) for name in ('CortexOS.elf','CortexOS.map','build_meta.json','source_hashes.json')]
    report['inputs'] = {p.relative_to(ROOT).as_posix():hashlib.sha256(p.read_bytes()).hexdigest().upper() for p in paths}
    with (args.output/'result.json').open('x',encoding='utf-8') as stream: json.dump(report,stream,indent=2)
    print(json.dumps({k:v for k,v in report.items() if k!='inputs'},indent=2))
    sys.exit(0 if outcome.wasSuccessful() else 1)
