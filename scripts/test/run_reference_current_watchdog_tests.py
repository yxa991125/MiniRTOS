"""Exact ordinary N13 admission and legacy transaction regression, without hardware."""
import argparse
from contextlib import nullcontext
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import shutil
import sys
import tempfile
import tkinter
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT/'scripts/lib'),str(ROOT/'scripts/test')]
import reference_watchdog as w
import reference_watchdog_capture as c
import reference_watchdog_transaction as t
import reference_watchdog_observation as o
import reference_watchdog_hil as h
import run_reference_watchdog_tests as policy
import run_reference_watchdog_transaction_tests as tx
import run_reference_watchdog_observation_tests as observed
import run_reference_watchdog_hil_tests as hil

RUN = ROOT/'runs/reference-current-watchdog-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
BUILD = ROOT/'runs/build/20261111_152459_4edfb5_f411-nucleo_release_protected-reference'
DIGEST = 'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69'
PLANS = {}
original_snapshot = tx.snapshot
original_native_init = tx.native_init


def native_init(folder,plan,snap,**options):
    selected=c.reads(plan['stimulus']['elf_sha256'])
    with patch.object(c,'READS',selected):
        script=original_native_init(folder,plan,snap,**options)
    for old,key in (('0x20006E31','watchdog_enabled'),('0x20003818','tasks')):
        assert script.count(old)==1
        script=script.replace(old,'0x%08X'%selected[key][0])
    return script


class CurrentTransactions(tx.Tests):
    def test_tcl_and_python_refuse_actual_metadata_mutations(self):
        with patch.object(c,'READS',c.reads(DIGEST)):
            super().test_tcl_and_python_refuse_actual_metadata_mutations()

    def setUp(self):
        # Reuse the complete existing fault/cleanup suite with current-image
        # synthetic frames. Production image admission is never monkeypatched.
        replacement = patch.object(tx,'snapshot',lambda case:original_snapshot(case,DIGEST))
        replacement.start()
        self.addCleanup(replacement.stop)

    def test_exact_native_tcb_dwarf_and_both_sites(self):
        data = (BUILD/'CortexOS.elf').read_bytes()
        for case in w.SITES:
            self.assertEqual(c.geometry(data,case),c.plan(case,DIGEST))


class Current(unittest.TestCase):
    def test_closeout_single_element_reads_and_historical_commands(self):
        spans = [(0x20006E38,8,2),(0x20006E6C,32,1),(0x20006E70,32,1),
                 (0x20003918,32,4),(0x2000399C,32,4),
                 (0x20003A20,32,4),(0x20003AA4,32,4),
                 (0x200059EC,32,1),(0xE000EDF0,32,1),(0xE0042004,32,2),
                 (0xE000ED28,32,2),(0x20006EC8,32,9),
                 (0x20006E70,32,1),(0x20006E6C,32,1),(0x20006E38,8,2)]
        terms = ['[read_memory 0x%08X %d 1]'%(at+i*(width//8),width)
                 for at,width,count in spans for i in range(count)]
        self.assertEqual(len(terms),39)
        self.assertEqual(o.command(c.CLOSEOUT_IMAGE),'concat '+' '.join(terms))
        historical = 'concat '+' '.join('[read_memory 0x%08X %d %d]'%(at,width,count)
                                       for _,at,width,count in o.READS)
        self.assertEqual(o.command(),historical)
        for digest in w.IMAGE_SITES:
            if digest != c.CLOSEOUT_IMAGE:
                self.assertEqual(o.command(digest),historical)

    def setUp(self):
        self.folder = RUN/self._testMethodName
        self.folder.mkdir()

    def test_both_current_actual_elf_plans_and_original_limits(self):
        for case,p in PLANS.items():
            self.assertEqual(p['firmware_sha256'],DIGEST)
            self.assertEqual(p['native_plan'],c.plan(case,DIGEST))
            self.assertEqual(p['observation_plan']['firmware_sha256'],DIGEST)
            self.assertEqual((p['heartbeat_ms'],p['normal_watchdog_ms'],p['serial_hard_seconds']),(1000,1500,90))
            self.assertEqual((p['baseline_host_seconds'],p['loss_host_seconds'],p['post_warmup_host_seconds']),(5,8,20))
        expected_rx = {
            '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92': 0x08014192,
            'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69': 0x08014578,
            'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303': 0x0801489A,
            'DB745BF0D112CF386859E16C932BF43227C6C7AA7583916B72AB95ECD0FF9349': 0x080148DE,
            '43BA35DEE6C6FFFE0B84FE9F4CD1FB884373D89A6B37A2835BA0F80D0758B2E6': 0x08014960,
        }[DIGEST]
        self.assertEqual(PLANS['member-heartbeat-loss']['native_plan']['stimulus']['site']['pc'],expected_rx)
        self.assertEqual(PLANS['health-worker-stall']['native_plan']['stimulus']['site']['pc'],
                         0x08001b50 if DIGEST == c.CLOSEOUT_IMAGE else 0x08001b22)

    def test_old_rx_address_and_unknown_image_are_refused(self):
        data = (BUILD/'CortexOS.elf').read_bytes()
        for bad in (data+b'\0',bytearray(data),b''):
            with self.assertRaises(ValueError): w.geometry(bad,'member-heartbeat-loss')
        plan = c.plan('member-heartbeat-loss',DIGEST)
        bad = deepcopy(plan)
        bad['stimulus']['site'] = deepcopy(w.SITES['member-heartbeat-loss'])
        with self.assertRaises(ValueError): c.checked_plan(bad)
        bad = deepcopy(plan)
        bad['stimulus']['elf_sha256'] = w.ELF_SHA256
        with self.assertRaises(ValueError): c.checked_plan(bad)

    def test_another_sleep_prefix_cannot_replace_the_reviewed_site(self):
        plan = c.plan('member-heartbeat-loss',DIGEST)
        bad = deepcopy(plan)
        bad['stimulus']['site']['pc'] -= 36
        with self.assertRaises(ValueError): c.checked_plan(bad)
        if DIGEST != 'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69':
            bad = deepcopy(plan)
            bad['stimulus']['site'] = deepcopy(w.IMAGE_SITES[
                'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69']['member-heartbeat-loss'])
            with self.assertRaises(ValueError): c.checked_plan(bad)

    def test_owned_journal_includes_current_image_and_rejects_legacy_cleanup(self):
        for case in w.SITES:
            folder = self.folder/case
            folder.mkdir()
            plan,snap = original_snapshot(case,DIGEST)
            interp = tkinter.Tcl()
            interp.eval(tx.native_init(folder,plan,snap))
            script = t.transaction_script(plan,tx.TOKEN,folder/'watchdog.owned')
            (folder/'transaction.tcl').write_text(script,encoding='ascii')
            text = interp.eval(script)
            (folder/'transaction.txt').write_text(text,encoding='ascii')
            t.parse(text,plan,tx.TOKEN)
            self.assertIn('|'+DIGEST+'|',(folder/'watchdog.owned').read_text(encoding='ascii'))
            count = interp.eval('set sim_writes')
            with self.assertRaises(tkinter.TclError):
                interp.eval(t.cleanup_script(c.plan(case),tx.TOKEN,folder/'watchdog.owned'))
            self.assertEqual(interp.eval('set sim_writes'),count)

    def test_current_loss_and_IWDG_timelines_use_same_observer(self):
        for case in w.SITES:
            p,snap = original_snapshot(case,DIGEST)
            transaction = dict(snapshot=c.validate(p,snap,deepcopy(snap)),debugger_transaction_complete=True)
            clock = observed.Clock()
            reader = observed.Reader(clock,case)
            events = []
            result = o.collect(reader,transaction,events.append,clock.now,clock.sleep)
            self.assertTrue(result['loss_stop_observed'] and result['IWDG_reset_reason_observed'])
            o.validate_serial(observed.serial(PLANS[case]),PLANS[case])
            (self.folder/(case+'.json')).write_text(json.dumps(dict(synthetic_only=True,result=result,events=events)),encoding='utf-8')

    def test_current_warm_smoke_and_wrong_image(self):
        p = PLANS['member-heartbeat-loss']
        args = SimpleNamespace(powershell='not-started',port='not-opened',probe='not-opened',build_meta=BUILD/'build_meta.json')
        backend = h.Backend(args,self.folder)
        backend.plan = deepcopy(p)
        smoke_root = ROOT if DIGEST == 'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69' else self.folder/'smoke-root'
        if smoke_root != ROOT: (smoke_root/'runs/smoke').mkdir(parents=True)
        context = (nullcontext(ROOT/'runs/smoke/20261111_231021_791f26_f411-nucleo')
            if DIGEST == 'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69' else
            tempfile.TemporaryDirectory(prefix='watchdog-test-only-',dir=smoke_root/'runs/smoke'))
        with context as directory, patch.object(h,'ROOT',smoke_root):
            source = Path(directory)
            if DIGEST != 'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69':
                summary = dict(firmware_sha256=DIGEST,mode='protected-reference',protocol_passed=True,
                    commands_sent=5,commands_passed=5,commands_failed=0,flash_completed=False,test_only=True)
                meta = dict(reset_before_capture=False,flash=False,status='protocol-completed',test_only=True)
                for name,value in (('summary.json',summary),('smoke_meta.json',meta)):
                    text = json.dumps(value,indent=2)
                    (source/name).write_text(text,encoding='utf-8')
                    (self.folder/('synthetic-'+name)).write_text(text,encoding='utf-8')
            def invoke(name,command,limit):
                self.assertEqual((name,limit),('warm-smoke',60))
                self.assertNotIn('-Flash',command)
                self.assertNotIn('-ResetBeforeCapture',command)
                return 'smoke ok: '+str(source)+'\n',''
            backend.invoke = invoke
            backend.warm_smoke()
            backend.plan['firmware_sha256'] = w.ELF_SHA256
            with self.assertRaises(ValueError): backend.warm_smoke()

    def test_legacy_stale_compiled_manifest_remains_rejected(self):
        with self.assertRaisesRegex(ValueError,'source changed:'):
            h.prepare(policy.BUILD/'build_meta.json','member-heartbeat-loss')


def main():
    global BUILD,DIGEST,RUN
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-meta',type=Path)
    parser.add_argument('--output-dir',type=Path)
    parser.add_argument('--skip-openocd-jim',action='store_true')
    args = parser.parse_args()
    if args.output_dir is not None: RUN = args.output_dir.resolve()
    tx.native_init = native_init
    if args.build_meta is not None:
        if args.build_meta.name != 'build_meta.json': parser.error('formal build_meta.json required')
        BUILD = args.build_meta.resolve().parent
        DIGEST = json.loads(args.build_meta.read_text(encoding='utf-8-sig'))['firmware_sha256']
        if DIGEST not in w.IMAGE_SITES or DIGEST == w.ELF_SHA256:
            parser.error('exact reviewed nonlegacy ordinary Release required')
    RUN.mkdir(parents=True)
    # Legacy binary/layout tests retain the actual 43E ELF. HIL orchestration
    # uses the current receipt, except its old literal-image assertion below.
    hil.BUILD = BUILD
    for module,name in ((tx,'legacy-transactions'),(observed,'legacy-observer'),(hil,'current-hil')):
        module.RUN = RUN/name
        module.RUN.mkdir()
    for case in w.SITES:
        PLANS[case] = h.prepare(BUILD/'build_meta.json',case)
        h.common.write_json(RUN/(case+'.plan.json'),PLANS[case])
    paths = {Path(__file__).resolve(),tx.FIXTURE,tx.TOOL,ROOT/'scripts/test/fixtures/reference_watchdog_cli.ps1'}
    if args.skip_openocd_jim: paths.discard(tx.TOOL)
    paths.discard(ROOT/'scripts/test/fixtures/reference_watchdog_cli.ps1')
    paths.update((ROOT/'scripts/test/fixtures').glob('*watchdog*'))
    paths.update(BUILD/name for name in ('CortexOS.elf','CortexOS.map','build_meta.json','source_hashes.json'))
    paths.update(policy.BUILD/name for name in ('CortexOS.elf','build_meta.json','source_hashes.json'))
    old = ROOT/'runs/mpu-reference-watchdog-hil/20261110-144254-2d3821'
    paths.update(old/name for name in ('transaction.response.bin','serial.capture.bin'))
    smoke = ROOT/'runs/smoke/20261111_231021_791f26_f411-nucleo'
    paths.update(smoke/name for name in ('summary.json','smoke_meta.json'))
    for module in tuple(sys.modules.values()):
        filename = getattr(module,'__file__',None)
        if filename and Path(filename).resolve().is_relative_to(ROOT/'scripts'):
            paths.add(Path(filename).resolve())
    inputs = dict(PLANS['member-heartbeat-loss']['inputs'])
    tools = {}
    for path in paths:
        raw = path.read_bytes()
        digest = hashlib.sha256(raw).hexdigest().upper()
        if path.is_relative_to(ROOT):
            name = path.relative_to(ROOT).as_posix()
            inputs[name] = digest
            if path.is_relative_to(ROOT/'scripts'):
                destination = RUN/'source'/name
                destination.parent.mkdir(parents=True,exist_ok=True)
                shutil.copyfile(path,destination)
        else: tools[str(path)] = digest
    suite = unittest.TestSuite([unittest.defaultTestLoader.loadTestsFromTestCase(policy.Tests),
        unittest.defaultTestLoader.loadTestsFromTestCase(tx.Tests),
        unittest.defaultTestLoader.loadTestsFromTestCase(observed.Tests),
        unittest.TestSuite(hil.Tests(name) for name in unittest.defaultTestLoader.getTestCaseNames(hil.Tests)
            if name != 'test_actual_release_receipt_and_complete_compiled_inputs'),
        unittest.defaultTestLoader.loadTestsFromTestCase(CurrentTransactions),
        unittest.defaultTestLoader.loadTestsFromTestCase(Current)])
    # Keep the two transaction runs in different folders, including native Jim
    # noinit subprocesses. None configures an interface or touches the board.
    originals = tx.RUN
    current_run = RUN/'current-transactions'
    current_run.mkdir()
    before = CurrentTransactions.setUp
    def setup(self):
        tx.RUN = current_run
        self.addCleanup(setattr,tx,'RUN',originals)
        before(self)
    CurrentTransactions.setUp = setup
    with (RUN/'tests.log').open('x',encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream,verbosity=2).run(suite)
    for name,digest in {**inputs,**tools}.items():
        path = Path(name)
        if not path.is_absolute(): path = ROOT/path
        assert hashlib.sha256(path.read_bytes()).hexdigest().upper() == digest,name
    record = dict(passed=result.wasSuccessful(),tests=result.testsRun,errors=len(result.errors),failures=len(result.failures),
        inputs=inputs,external_tools=tools,synthetic_only=True,hardware_access=False,CPU_runs=0,
        hardware_entry_ready=False,complete_goal=False,finished_utc=datetime.now(timezone.utc).isoformat())
    h.common.write_json(RUN/'result.json',record)
    print(json.dumps({k:v for k,v in record.items() if k not in ('inputs','external_tools')},indent=2))
    print('Artifacts:',RUN)
    return int(not result.wasSuccessful())


if __name__ == '__main__':
    raise SystemExit(main())
