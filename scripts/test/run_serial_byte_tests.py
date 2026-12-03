"""Offline byte replay, diagnostic separation and fixed formal-entry guards."""
import base64
import copy
from datetime import datetime
from hashlib import sha256
import io
import json
from pathlib import Path
import subprocess
import sys
import unittest
from types import SimpleNamespace
from uuid import uuid4

ROOT=Path(__file__).resolve().parents[2]
sys.dont_write_bytecode=True
sys.path.insert(0,str(ROOT/'scripts/lib'))
import serial_byte_replay as replay
import reference_serial_bytes_hil as hil
import reference_resources

OUT=ROOT/'runs/serial-byte-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
META=ROOT/'runs/build/20261111_152459_4edfb5_f411-nucleo_release_protected-reference/build_meta.json'
BUDGET=ROOT/'runs/mpu-coalesced-resource-pressure/20261111-v1/normal-budget.json'
EVIDENCE=ROOT/'runs/mpu-current-release-endurance/20261111-v1/release-evidence.json'


def put(path,value):
    path.write_text(json.dumps(value,indent=2),encoding='utf-8')


def fixture(rows,summary,name):
    folder=OUT/name;folder.mkdir()
    put(folder/'byte-capture.json',summary)
    (folder/'serial.jsonl').write_text(''.join(json.dumps(r)+'\n' for r in rows),encoding='utf-8')
    return folder


def chunk(data,offset):
    return dict(phase='rx-bytes',endpoint='app',encoding='base64',text=base64.b64encode(data).decode(),offset=offset,count=len(data))


class Tests(unittest.TestCase):
    def test_fragmented_CRLF_empty_line_tail_and_pending_bytes(self):
        rows=[chunk(b'A\r',0),chunk(b'\n\nold',2),dict(phase='rx-line',text='A\r'),
              dict(phase='rx-line',text=''),dict(phase='startup-tail',text='old'),chunk(b'partial',7)]
        summary=dict(protocol='serial-byte-diagnostic-v1',diagnostic_only=True,bytes=14,chunks=3,pending_bytes=7)
        result=replay.replay(fixture(rows,summary,'valid'))
        self.assertEqual((result['bytes'],result['lines'],result['startup_tails'],result['pending_bytes']),(14,2,1,7))
        self.assertFalse(result['full_resource_accepted'])

    def test_damaged_counts_offsets_missing_bytes_and_line_forgery_refused(self):
        original=[chunk(b'PONG\r\n',0),dict(phase='rx-line',text='PONG\r')]
        summary=dict(protocol='serial-byte-diagnostic-v1',diagnostic_only=True,bytes=6,chunks=1,pending_bytes=0)
        for name,change in (
            ('offset',lambda r:r[0].__setitem__('offset',1)),('count',lambda r:r[0].__setitem__('count',True)),
            ('payload',lambda r:r[0].__setitem__('text','!')),('line',lambda r:r[1].__setitem__('text','PONG')),
            ('duplicate',lambda r:r.append(copy.deepcopy(r[1]))),('missing',lambda r:r.pop(0))):
            with self.subTest(name=name):
                rows=copy.deepcopy(original);change(rows)
                with self.assertRaises(ValueError):replay.replay(fixture(rows,summary,name))

    def test_actual_fixed_candidate_prepare_is_offline_and_binds_reader(self):
        folder=OUT/'prepare';folder.mkdir()
        args=SimpleNamespace(build_meta=META,resource_budget=BUDGET,resource_evidence=EVIDENCE)
        backend=hil.Backend(args,folder)
        plan=backend.prepare_plan()
        self.assertEqual(plan['firmware_sha256'],hil.ELF_SHA)
        self.assertTrue(plan['diagnostic_only'])
        self.assertIn('scripts/lib/app_serial_bytes.cs',plan['inputs'])
        self.assertEqual(backend.load_arguments(),['-CaptureSerialBytes','-RunId','prepare-bytes'])
        for method in ('flash','reset','read_resources'):
            with self.subTest(method=method),self.assertRaises(ValueError):getattr(backend,method)()

    def test_byte_diagnostic_cannot_qualify_as_original_resource_evidence(self):
        original=json.loads(EVIDENCE.read_text(encoding='utf-8-sig'))
        folder=OUT/'resource-refusal';destination=folder/'soak/session';destination.mkdir(parents=True)
        for name in ('summary.json','health_summary.json'):
            data=json.loads((EVIDENCE.parent/'soak/session'/name).read_text(encoding='utf-8-sig'))
            if name=='summary.json':data.update(serial_byte_diagnostic=True,protocol_passed=False,diagnostic_protocol_observed=True)
            path=destination/name;put(path,data)
            original['inputs'][path.relative_to(ROOT).as_posix()]=sha256(path.read_bytes()).hexdigest().upper()
        evidence=folder/'evidence.json';put(evidence,original)
        with self.assertRaisesRegex(ValueError,'load identity/configuration'):
            reference_resources.prepare(META,BUDGET,evidence,ROOT)

    def test_formal_entry_refuses_other_modes_before_any_device(self):
        base=['powershell','-NoProfile','-ExecutionPolicy','Bypass','-File',str(ROOT/'scripts/test/run_mpu_hil.ps1'),
              '-BuildMeta','offline-missing-meta','-Port','COM6','-Probe','0483:374b:02290191523200213638414B',
              '-ConfirmF411','-MotionDisconnected','-ReferenceSerialByteDiagnostic',
              '-ResourceBudgetEvidence','offline-budget','-ResourceEvidence','offline-evidence',
              '-OpenOcd','offline-openocd','-OpenOcdScripts','offline-scripts','-Python','offline-missing-python.exe']
        for index,extra in enumerate((['-ReferenceResourceObservation'],['-TimingMetrics'],['-CtsLogSaturation'])):
            with self.subTest(extra=extra):
                result=subprocess.run(base+extra,cwd=ROOT,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=30)
                (OUT/f'entry-{index}.stdout.log').write_bytes(result.stdout)
                (OUT/f'entry-{index}.stderr.log').write_bytes(result.stderr)
                self.assertNotEqual(result.returncode,0)
                self.assertIn(b'ReferenceSerialByteDiagnostic requires',result.stdout+result.stderr)


def main():
    OUT.mkdir(parents=True)
    names=('scripts/lib/app_serial.ps1','scripts/lib/app_serial_bytes.cs','scripts/lib/serial_byte_replay.py',
           'scripts/lib/reference_serial_bytes_hil.py','scripts/lib/reference_resource_hil.py',
           'scripts/lib/reference_resources.py','scripts/test/run_mpu_hil.ps1','scripts/test/soak_default_app.ps1',
           'scripts/test/run_serial_byte_tests.py')
    inputs={name:sha256((ROOT/name).read_bytes()).hexdigest().upper() for name in names}
    for name in names:
        saved=OUT/'inputs'/name;saved.parent.mkdir(parents=True,exist_ok=True);saved.write_bytes((ROOT/name).read_bytes())
    stream=io.StringIO()
    tests=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    log=stream.getvalue();(OUT/'tests.log').write_text(log,encoding='utf-8');print(log)
    unchanged=all(sha256((ROOT/name).read_bytes()).hexdigest().upper()==value for name,value in inputs.items())
    result=dict(status='passed' if tests.wasSuccessful() and unchanged else 'failed',tests=tests.testsRun,
                failures=len(tests.failures),errors=len(tests.errors),source_unchanged=unchanged,hardware_access=False,inputs=inputs)
    put(OUT/'result.json',result);print(json.dumps(result,indent=2));print('Artifacts:',OUT)
    return 0 if result['status']=='passed' else 1


if __name__=='__main__':raise SystemExit(main())
