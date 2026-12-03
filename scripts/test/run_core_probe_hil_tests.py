"""Offline controls for the existing core HIL route. Never opens a device."""
import argparse
from copy import deepcopy
from datetime import datetime
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import core_probe_hil as core
import timing_hil as common

CORE_META = ROOT/'runs/build/20261110_213709_ec5a0e_f411-nucleo_release_mpu-probe/build_meta.json'
NORMAL_META = ROOT/'runs/build/20261110_161138_4f845f_f411-nucleo_release_protected-reference/build_meta.json'
OPENOCD = Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe')
CONFIG = Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts')
PROBE = '0483:374b:02290191523200213638414B'


def arguments():
    return SimpleNamespace(build_meta=CORE_META, restore_build_meta=NORMAL_META,
        probe=PROBE, port='COM6', openocd=OPENOCD, openocd_scripts=CONFIG,
        probe_rs=Path('C:/Users/XueAng/.cargo/bin/probe-rs.exe'),
        powershell=Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'))


class Controls(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.plan = core.prepare(CORE_META, NORMAL_META)
        cls.raw = ('CortexOS isolated diagnostic\r\n' + cls.plan['boot_vectors_line'] + '\r\n'
            'MPU_BOOT_TRANSACTION rejected=10 published=5 traces_after_commit=5\r\n' +
            ''.join('MPU_IMAGE domain={domain} state={state} data_capacity={data_capacity} stack={stack}\r\n'.format(**row)
                    for row in cls.plan['layout']['image_records']) + 'MPU_PROBE_RESULT 0\r\n').encode()

    def test_current_ELF_geometry_source_manifest_and_restore_binding(self):
        p = self.plan
        self.assertEqual(p['firmware_sha256'], core.CORE_SHA)
        self.assertEqual(p['compiled_sources'], 156)
        self.assertEqual(p['layout']['flash_loaded_bytes'], 144160)
        self.assertEqual(p['layout']['msp_bytes'], 8192)
        self.assertFalse(p['full_resource_accepted'])
        self.assertEqual(p['normal_restore']['firmware_sha256'], core.restore.NORMAL_SHA)

    def test_byte_changed_ELF_refused_before_geometry(self):
        data = bytearray((CORE_META.parent/'CortexOS.elf').read_bytes())
        data[-1] ^= 1
        with self.assertRaises(ValueError): core.geometry(data)

    def test_ordinary_image_is_not_a_core_fixture(self):
        with self.assertRaises(ValueError): core.prepare(NORMAL_META, NORMAL_META)

    def test_actual_preflight_stops_at_missing_MSP_review_before_device_action(self):
        with tempfile.TemporaryDirectory() as folder:
            b = core.Backend(arguments(), Path(folder))
            with patch.object(core, 'RESOURCE_REVIEW', str(Path(folder)/'missing-resource-review.json')), \
                 patch('subprocess.Popen', side_effect=AssertionError('No subprocess during preflight')):
                with self.assertRaisesRegex(ValueError,'core MSP resource review is not ready'):
                    b.preflight()
            self.assertFalse(b.hardware_access)
            self.assertEqual(b.board_state, 'untouched')
            self.assertFalse((Path(folder)/'plan.json').exists())

    def test_actual_review_admits_preflight_without_device_or_subprocess(self):
        review = core.resources(self.plan)
        self.assertEqual(review['composed_MSP_bytes'], 7744)
        self.assertEqual([row['composed_bytes'] for row in review['psp']], [2152,428,292,624,276])
        with tempfile.TemporaryDirectory() as folder:
            b = core.Backend(arguments(), Path(folder))
            with patch('subprocess.Popen', side_effect=AssertionError('No subprocess during preflight')):
                b.preflight()
            self.assertFalse(b.hardware_access)
            self.assertEqual(b.board_state, 'untouched')
            self.assertTrue((Path(folder)/'plan.json').is_file())
            self.assertTrue((Path(folder)/'CortexOS.elf').is_file())

    def test_resource_review_contract_boundaries_and_stale_inputs(self):
        valid = dict(status='dedicated-core-resource-bounds-reviewed',elf_sha256=core.CORE_SHA,
            unresolved_sites=[],complete_call_chain_review=True,composed_MSP_bytes=8192,
            psp=[dict(role=role,composed_bytes=1) for role in ('sender','command','health','rx','tx')],
            inputs={'proof.json':sha256(b'model').hexdigest().upper()})
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path = root/core.RESOURCE_REVIEW
            path.parent.mkdir(parents=True)
            (root/'proof.json').write_bytes(b'model')
            def save(value): path.write_text(json.dumps(value),encoding='utf-8')
            save(valid)
            self.assertEqual(core.resources(self.plan,root)['composed_MSP_bytes'],8192)
            for key,value in (('composed_MSP_bytes',8193),('composed_MSP_bytes',0),('composed_MSP_bytes',True),
                              ('elf_sha256','0'*64),('unresolved_sites',['unknown']),
                              ('complete_call_chain_review',False),('psp',valid['psp'][:-1]),('inputs',{})):
                changed = deepcopy(valid)
                changed[key]=value
                save(changed)
                with self.subTest(key=key,value=value),self.assertRaises(ValueError): core.resources(self.plan,root)
            save(valid)
            (root/'proof.json').write_bytes(b'changed')
            with self.assertRaises(ValueError): core.resources(self.plan,root)

    def test_current_sources_and_tools_are_pinned(self):
        for name in ('src/task/probe.rs','src/task/protection.rs','src/arch/cortex_m/pendsv.S',
                     'scripts/test/run_mpu_hil.ps1','scripts/lib/core_probe_hil.py',
                     'scripts/lib/app_isolation_serial.ps1','scripts/test/run_app_smoke.ps1'):
            self.assertEqual(self.plan['inputs'][name], sha256((ROOT/name).read_bytes()).hexdigest().upper())

    def test_unique_complete_model_receipt(self):
        self.assertEqual(core.validate_serial(self.raw, self.plan)['core_result'], 0)

    def test_serial_corruption_missing_duplicate_failure_and_capacity_refused(self):
        mutations = [b'', self.raw+b'\xff', self.raw.replace(b'MPU_PROBE_RESULT 0', b'MPU_PROBE_RESULT 7'),
            self.raw+b'MPU_PROBE_RESULT 0\r\n', self.raw+b'MPU_FAULT\r\n', self.raw+b'panic: fail\r\n',
            self.raw+b'FAIL corrupted\r\n', self.raw.replace(self.plan['boot_vectors_line'].encode(), b'bad vectors'),
            self.raw.replace(b'published=5', b'published=4'), self.raw.replace(b'domain=4', b'domain=3'),
            self.raw.replace(b'stack=8160', b'stack=8192'), self.raw.replace(b'state=8940', b'state=8941'),
            self.raw.replace(b'data_capacity=24576', b'data_capacity=24577'),
            b'MPU_PROBE_RESULT 0\r\n'+self.raw.replace(b'MPU_PROBE_RESULT 0\r\n', b''),
            self.raw.replace(b'MPU_IMAGE domain=4', b'MPU_IMAGE domain=9'),
            self.raw.replace(b'MPU_IMAGE domain=4 state=516 data_capacity=2048 stack=2016\r\n', b'')]
        for raw in mutations:
            with self.subTest(raw=raw[-60:]), self.assertRaises(ValueError): core.validate_serial(raw, self.plan)

    def test_restore_requires_owned_stopped_collector_and_verified_epoch(self):
        with tempfile.TemporaryDirectory() as folder:
            for epoch, closed, unknown, attempted in ((False,True,False,False),(True,False,False,False),
                                                     (True,True,True,False),(True,True,False,True)):
                b = core.Backend(arguments(), Path(folder))
                b.epoch_verified, b.process_tree_unknown = epoch, unknown
                b.serial = SimpleNamespace(closed=closed)
                b.normal_restore_attempted = attempted
                b.invoke = lambda *a: self.fail('Rejected restoration launched a process')
                with self.assertRaises(ValueError): b.restore_normal()

    def test_restore_uses_formal_flash_full_readback_and_new_epoch_smoke_once(self):
        with tempfile.TemporaryDirectory() as folder:
            b = core.Backend(arguments(), Path(folder))
            b.epoch_verified, b.serial = True, SimpleNamespace(closed=True)
            b.plan, b.board = self.plan, {'name':'f411-nucleo'}
            calls = []
            b.invoke = lambda name,args,timeout: (calls.append((name,[str(v) for v in args],timeout)) or ('model',''))
            b.readback_image = lambda data,prefix: calls.append(('readback',prefix,len(data)))
            with patch.object(core.restore, 'smoke_summary', return_value={'status':'passed','model':True}):
                result = b.restore_normal()
            self.assertTrue(result['model'])
            self.assertEqual([x[0] for x in calls], ['normal-restore-flash','readback','normal-restore-smoke'])
            self.assertIn('-ResetAfter', calls[0][1])
            self.assertEqual(calls[1][1], 'normal-')
            self.assertIn('-ResetBeforeCapture', calls[2][1])
            self.assertIn('-RequireBootBanner', calls[2][1])
            with self.assertRaises(ValueError): b.restore_normal()

    def test_existing_core_route_reuses_owned_flash_reset_and_readback(self):
        self.assertIs(core.Backend.flash, core.shared.Backend.flash)
        self.assertIs(core.Backend.readback_image, common.Backend.readback_image)
        self.assertIs(core.Backend.make_serial_collector, core.shared.Backend.make_serial_collector)

    def test_formal_entry_rejects_conflicting_modes_before_tools_or_hardware(self):
        for extra in ('-TimingProbe','-ContextProbe','-ReferenceWatchdogObservation','-TimingProtocol endpoint-v2'):
            args = [str(arguments().powershell),'-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File',
                    str(ROOT/'scripts/test/run_mpu_hil.ps1'),'-BuildMeta','missing','-CoreRestoreBuildMeta','missing',
                    '-Port','COM6','-Probe',PROBE,*extra.split()]
            result = subprocess.run(args,capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b'CoreRestoreBuildMeta is exclusive', result.stdout+result.stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.parse_args()
    run = ROOT/'runs/core-probe-hil-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    files = [Path(__file__), ROOT/'scripts/lib/core_probe_hil.py', ROOT/'scripts/test/run_mpu_hil.ps1',
             ROOT/'scripts/lib/timing_hil.py',ROOT/'scripts/lib/app_isolation_hil.py',
             ROOT/'scripts/lib/app_isolation_serial.ps1',ROOT/'scripts/lib/timing_reference_capture.py']
    pins = {p.relative_to(ROOT).as_posix():sha256(p.read_bytes()).hexdigest().upper() for p in files}
    for name in pins:
        path = run/'inputs'/name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes((ROOT/name).read_bytes())
    with (run/'tests.log').open('w',encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Controls))
    changed = [name for name,digest in pins.items() if sha256((ROOT/name).read_bytes()).hexdigest().upper()!=digest]
    receipt = dict(status='passed' if result.wasSuccessful() and not changed else 'failed',
        tests=result.testsRun, failures=len(result.failures),errors=len(result.errors),sources=pins,
        changed_sources=changed,hardware_access=False,new_CPU_executions=0,synthetic_serial=True)
    (run/'result.json').write_text(json.dumps(receipt,indent=2)+'\n',encoding='utf-8')
    print(json.dumps(receipt,indent=2))
    print('Artifacts:',run)
    return 0 if receipt['status']=='passed' else 1


if __name__ == '__main__':
    raise SystemExit(main())
