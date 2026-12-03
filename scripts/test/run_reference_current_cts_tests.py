"""Exact current CTS admission and transaction regression; no device transport."""
import argparse
from copy import deepcopy
from datetime import datetime, timezone
import json
from pathlib import Path
import shutil
import subprocess
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT/'scripts/lib'), str(ROOT/'scripts/test')]
import reference_cts as c
import reference_cts_transaction as t
import reference_cts_hil as h
import run_reference_cts_tests as policy
import run_reference_cts_transaction_tests as transaction
import run_reference_cts_hil_tests as legacy_hil

RUN = ROOT/'runs/reference-current-cts-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
BUILD = ROOT/'runs/build/20261111_152459_4edfb5_f411-nucleo_release_protected-reference'
DIGEST = 'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69'
ARGS = SimpleNamespace(**{**vars(legacy_hil.ARGS), 'build_meta': BUILD/'build_meta.json',
    'resource_budget': ROOT/'runs/mpu-coalesced-resource-pressure/20261111-v1/normal-budget.json',
    'resource_evidence': ROOT/'runs/mpu-release-resource-epoch-bootstrap/20261111-v1/final-epoch-evidence.json'})
PLAN = None
TOKEN = transaction.TOKEN
SITES = {
    DIGEST: (0x08013fe6, 0x88013fe5, 0x08018d04, '20261111_214246_d97b85_f411-nucleo'),
    'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303':
        (0x08014308, 0x48014309, 0x08019024, '20261113_172243_c8cc13_f411-nucleo'),
}
SITE, COMPARATOR, SHARED_WFI, COLD_SMOKE = SITES[DIGEST]


class Current(unittest.TestCase):
    def setUp(self):
        self.folder = RUN/self._testMethodName
        self.folder.mkdir()

    def target(self, name='target'):
        folder = self.folder/name
        folder.mkdir()
        return self.native_target(folder)

    def native_target(self, folder):
        target = transaction.Target(folder, site=SITE)
        target.comparator = COMPARATOR
        return target

    def backend(self):
        backend = h.Backend(ARGS, self.folder)
        backend.plan = deepcopy(PLAN)
        backend.token = TOKEN
        return backend

    def legacy_case(self, name):
        case = legacy_hil.Tests(name)
        case.folder = self.folder
        case.backend = self.backend
        return case

    def test_current_elf_admission_and_unmodified_limits(self):
        self.assertEqual(PLAN['firmware_sha256'], DIGEST)
        self.assertEqual(PLAN['cts_idle_site']['pc'], SITE)
        self.assertEqual(PLAN['cts_idle_site']['comparator'], COMPARATOR)
        self.assertEqual(PLAN['cts_idle_site']['shared_wfi_pc'], SHARED_WFI)
        self.assertEqual(PLAN['cts_layout']['slot_addresses'], {'8':0x20000614, '9':0x20000640})
        self.assertEqual((PLAN['cts_hold_seconds'], PLAN['cts_release_gate_seconds']), (50, 55))
        self.assertEqual(PLAN['tx_psp_static_bound'], 212)
        self.assertEqual(PLAN['evidence_protocol'], 'same-image-hour-with-independent-resource-epoch-v3')
        command = h.Load(self.backend()).command()
        for key, value in (('-DurationSec','60'), ('-RetryLimit','0'), ('-Baud','115200'), ('-ReadSliceMs','1800')):
            self.assertEqual(command[command.index(key)+1], value)
        self.assertEqual(h.Load(self.backend()).specification()['availability_injection']['reply_deadline_ms'], 3000)

    def test_exact_images_and_layout_refusals(self):
        data = (BUILD/'CortexOS.elf').read_bytes()
        for value in (data+b'\0', (ROOT/'runs/build/20261111_152438_304246_f411-nucleo_debug_protected-reference/CortexOS.elf').read_bytes()):
            for check in (c.geometry, t.idle_geometry):
                with self.assertRaises(ValueError): check(value)
        for field, value in (('elf_sha256', '0'*64), ('owner_address', 0x20000408), ('owner_bytes', 13272), ('stride', 48)):
            with self.subTest(field=field), self.assertRaises(ValueError):
                c.snapshot_script(dict(PLAN['cts_layout'], **{field:value}))
        old = c.geometry((transaction.BUILD/'CortexOS.elf').read_bytes())
        self.assertEqual({k:v for k,v in old.items() if k != 'elf_sha256'},
                         {k:v for k,v in PLAN['cts_layout'].items() if k != 'elf_sha256'})

    def test_only_image_bound_site_changes_in_generated_commands(self):
        target = self.target()
        query = target.query()
        old = c.geometry((transaction.BUILD/'CortexOS.elf').read_bytes())
        for generator in (t.arm_script, t.finish_script):
            before = generator(query, TOKEN, target.owner, old)
            after = generator(query, TOKEN, target.owner, PLAN['cts_layout'])
            self.assertEqual(after, before.replace('0x080140EE', '0x%08X' % SITE).replace('0x880140ED', '0x%08X' % COMPARATOR))
        before = t.cleanup_script(query, TOKEN, target.owner)
        after = t.cleanup_script(query, TOKEN, target.owner, DIGEST)
        self.assertEqual(after, before.replace('0x080140EE','0x%08X' % SITE).replace('0x880140ED','0x%08X' % COMPARATOR))

    def test_current_tcl_and_wrong_image_receipt(self):
        target = self.target()
        query = target.query()
        arm = target.evaluate('arm', t.arm_script(query, TOKEN, target.owner, PLAN['cts_layout']))
        a = t.parse_phase(arm, 'arm', DIGEST)
        with self.assertRaises(ValueError): t.parse_phase(arm, 'arm')
        for malformed in (arm+arm, arm.replace('CTS_CAPTURE_PC='+str(SITE), 'CTS_CAPTURE_PC='+str(SITE+2))):
            with self.assertRaises(ValueError): t.parse_phase(malformed, 'arm', DIGEST)
        target.held()
        finish = target.evaluate('finish', t.finish_script(query, TOKEN, target.owner, PLAN['cts_layout']))
        b = t.parse_phase(finish, 'finish', DIGEST)
        self.assertEqual(c.saturation_delta(a['channels'],b['channels'])['diagnostic_drop_delta'],7)
        self.assertEqual((target.debug['freeze'],target.debug['dhcsr'],target.comparators),(0,0,(0,)*6))

    def test_current_native_openocd_jim_and_fixed_halfword(self):
        case = transaction.Tests('test_native_openocd_jim_without_interface_or_init')
        case.folder = self.folder
        fixture_path = ROOT/'scripts/test/fixtures/reference_cts_target.tcl'
        original_read = Path.read_text
        parse = t.parse_phase

        def fixture_read(path, *args, **kwargs):
            text = original_read(path, *args, **kwargs)
            if path == fixture_path:
                return text.replace('0x080140EE', '0x%08X' % SITE).replace('0x880140ED', '0x%08X' % COMPARATOR)
            return text

        with patch.object(transaction, 'LAYOUT', PLAN['cts_layout']), \
             patch.object(t, 'parse_phase', lambda text,phase:parse(text,phase,DIGEST)), \
             patch.object(Path, 'read_text', fixture_read):
            case.test_native_openocd_jim_without_interface_or_init()

    def test_current_timeout_and_wrong_pc_restore_without_replay(self):
        for kind in ('timeout','old-pc'):
            target = self.target(kind)
            query = target.query()
            target.timeout = kind == 'timeout'
            if kind == 'old-pc': target.pc = t.IDLE_SITE
            text = target.evaluate('arm', t.arm_script(query, TOKEN, target.owner, PLAN['cts_layout']))
            self.assertIn('CTS_STATUS=failed',text)
            self.assertIn('CTS_CLEANUP=restored-resumed',text)
            self.assertEqual((target.debug['freeze'],target.debug['dhcsr'],target.comparators),(0,0,(0,)*6))

    def test_actual_capture_method_with_current_site(self):
        case = self.legacy_case('test_actual_capture_method_restores_before_publishing_gate')
        with patch.object(legacy_hil, 'Target', self.native_target):
            case.test_actual_capture_method_restores_before_publishing_gate()

    def test_current_cleanup_requires_stopped_observer_and_owner(self):
        case = self.legacy_case('test_external_cleanup_requires_stopped_observer_and_exact_owner')
        # The old helper parses its arm reply with the legacy default. Only this
        # helper parser is adapted; the production backend selects the exact image.
        parse = t.parse_phase
        with patch.object(legacy_hil, 'Target', self.native_target), \
             patch.object(legacy_hil, 'LAYOUT', PLAN['cts_layout']), \
             patch.object(t, 'parse_phase', lambda text,phase:parse(text,phase,DIGEST)):
            case.test_external_cleanup_requires_stopped_observer_and_exact_owner()

    def test_current_warm_smoke_requires_same_image(self):
        backend = self.backend()
        source = ROOT/'runs/smoke'/COLD_SMOKE
        calls = []
        def invoke(name,command,limit):
            self.assertEqual((name,limit),('cts-warm-smoke',60))
            self.assertNotIn('-Flash',command)
            self.assertNotIn('-ResetBeforeCapture',command)
            calls.append(command)
            return 'smoke ok: '+str(source)+'\n',''
        backend.invoke = invoke
        # The retained smoke is a cold restore, not warm evidence. It must
        # be rejected; a labelled metadata model tests the warm branch only.
        with self.assertRaises(ValueError): backend.warm_smoke()
        actual_read = h.read
        def model_read(path):
            value = actual_read(path)
            if path == source/'smoke_meta.json':
                value['reset_before_capture'] = False
                value['flash'] = False
            if path == source/'summary.json':
                value['flash_completed'] = False
            return value
        h.common.write_json(self.folder/'OFFLINE_WARM_METADATA_MODEL.json',
                            dict(source=str(source), changed={'reset_before_capture':False, 'flash':False,
                                 'flash_completed':False}, hardware_access=False))
        with patch.object(h,'read',model_read): backend.warm_smoke()
        self.assertEqual(len(calls),2)
        backend.plan['firmware_sha256'] = c.ELF_SHA256
        with self.assertRaises(ValueError): backend.warm_smoke()

    def test_legacy_formal_mode_guards_still_reject_mixed_options(self):
        self.legacy_case('test_formal_option_guards_stop_before_device_setup').test_formal_option_guards_stop_before_device_setup()

    def test_actual_powershell_soak_guard_before_any_port_open(self):
        result = subprocess.run([str(ARGS.powershell), '-NoProfile', '-NonInteractive', '-ExecutionPolicy','Bypass',
            '-File', str(ROOT/'scripts/test/test_reference_cts_receipt_guard.ps1'),
            '-ResultPath', str(self.folder/'guard.json')], capture_output=True, timeout=15,
            creationflags=subprocess.CREATE_NO_WINDOW)
        (self.folder/'guard.stdout.log').write_bytes(result.stdout)
        (self.folder/'guard.stderr.log').write_bytes(result.stderr)
        self.assertEqual(result.returncode,0,result.stderr)
        receipt = h.read(self.folder/'guard.json')
        self.assertTrue(receipt['passed'])
        self.assertEqual(receipt['combinations'],16)
        self.assertFalse(receipt['hardware_access'])


def main():
    global PLAN, BUILD, DIGEST, ARGS, SITE, COMPARATOR, SHARED_WFI, COLD_SMOKE
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta', 'resource-budget', 'resource-evidence'):
        parser.add_argument('--'+name, type=Path)
    args = parser.parse_args()
    selected = (args.build_meta, args.resource_budget, args.resource_evidence)
    if any(selected):
        if not all(selected):
            parser.error('all three explicit source selectors are required')
        ARGS = SimpleNamespace(**{**vars(ARGS), 'build_meta':args.build_meta.resolve(),
            'resource_budget':args.resource_budget.resolve(), 'resource_evidence':args.resource_evidence.resolve()})
        BUILD = ARGS.build_meta.parent
        DIGEST = json.loads(ARGS.build_meta.read_text(encoding='utf-8-sig'))['firmware_sha256']
        if DIGEST not in SITES:
            parser.error('exact current ordinary Release test image required')
        SITE, COMPARATOR, SHARED_WFI, COLD_SMOKE = SITES[DIGEST]
    RUN.mkdir(parents=True)
    PLAN = h.prepare(ARGS)
    h.common.write_json(RUN/'plan.json', PLAN)
    transaction.RUN = RUN/'legacy-transaction'
    transaction.RUN.mkdir()
    legacy_hil.RUN = RUN/'legacy-hil'
    legacy_hil.RUN.mkdir()
    names = {Path(__file__).resolve(), ROOT/'scripts/test/run_mpu_hil.ps1',
        ROOT/'scripts/test/soak_default_app.ps1', ROOT/'scripts/test/test_reference_cts_receipt_guard.ps1',
        ROOT/'scripts/test/fixtures/reference_cts_target.tcl',
        ROOT/'runs/mpu-n22-cts-design/20261110-v1/layout.json'}
    names.update(legacy_hil.SOURCE/name for name in
        ('summary.json','soak_meta.json','pressure_bursts.jsonl','serial.jsonl','stat_frames.jsonl'))
    names.update(ROOT/'runs/smoke'/COLD_SMOKE/name for name in ('summary.json','smoke_meta.json'))
    for module in tuple(sys.modules.values()):
        source = getattr(module,'__file__',None)
        if source and Path(source).resolve().is_relative_to(ROOT/'scripts'):
            names.add(Path(source).resolve())
    pins = dict(PLAN['inputs'])
    for path in names:
        pins[path.relative_to(ROOT).as_posix()] = c.sha(path.read_bytes())
        destination = RUN/'source'/path.relative_to(ROOT)
        destination.parent.mkdir(parents=True,exist_ok=True)
        shutil.copyfile(path,destination)
    for directory in (BUILD,transaction.BUILD):
        path = directory/'CortexOS.elf'
        pins[path.relative_to(ROOT).as_posix()] = c.sha(path.read_bytes())
    suite = unittest.TestSuite([unittest.defaultTestLoader.loadTestsFromTestCase(policy.Tests),
        unittest.defaultTestLoader.loadTestsFromTestCase(transaction.Tests),
        unittest.defaultTestLoader.loadTestsFromTestCase(Current),
        unittest.TestSuite(legacy_hil.Tests(name) for name in (
            'test_synthetic_complete_phase_uses_actual_raw_structure',
            'test_phase_counts_deadlines_and_gate_token_cannot_be_weakened',
            'test_extra_submission_during_hold_and_duplicate_receipts_rejected',
            'test_short_after_frames_stale_heartbeat_and_missing_feed_progress_rejected',
            'test_reader_records_raw_framing_and_never_replays',
            'test_post_readback_waits_for_owned_observer_termination'))])
    with (RUN/'tests.log').open('x',encoding='utf-8') as out:
        result = unittest.TextTestRunner(stream=out,verbosity=2).run(suite)
    for name,digest in pins.items():
        assert c.sha((ROOT/name).read_bytes()) == digest,name
    record = dict(passed=result.wasSuccessful(), tests=result.testsRun, failures=len(result.failures),errors=len(result.errors),
        inputs=pins, synthetic_only=True, hardware_access=False, CPU_runs=0, complete_goal=False,
        finished_utc=datetime.now(timezone.utc).isoformat())
    h.common.write_json(RUN/'result.json',record)
    print(json.dumps({k:v for k,v in record.items() if k != 'inputs'},indent=2))
    print('Artifacts:',RUN)
    return int(not result.wasSuccessful())


if __name__ == '__main__':
    raise SystemExit(main())
