"""Host-only current-ELF and finite debugger models; no interface is configured."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tkinter
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT/'scripts/lib'), str(ROOT/'scripts/test')]
import svc_envelope_cost as cost
import svc_envelope_cost_hil as hil
import run_svc_tail_transaction_tests as legacy

RUN = PLAN = ARGS = PREPARED = SELECTED = None
TOKEN = '1'*32


def snapshots(padding=False):
    psp = 0x20019f00
    result = []
    before, after = PLAN['thread_sites']
    for site, pc, count in zip(cost.SITES, (before, PLAN['begin_pc'], PLAN['return_pc'], after), (83000, 86005, 86300, 86400)):
        handler = site in ('BEGIN', 'RETURN')
        sp = 0x20020000-(8 if site == 'BEGIN' else 0) if handler else psp+32+4*padding
        r = dict(zip(cost.NAMES, [0]*len(cost.NAMES)))
        r.update(pc=pc, sp=sp, msp=sp if handler else 0x20020000, psp=psp if handler else sp,
            lr=0xfffffffd if site == 'RETURN' else 0, xpsr=0x1000000+(11 if handler else 0),
            control=1 if handler else 3, r4=84000 if site == 'BEGIN' else 0)
        r.update(r0=cost.prior.frames.SELECTOR if site == 'BEFORE' else 86000 if site == 'BEGIN' else 0,
            r1=cost.prior.frames.HANDLE if site == 'BEFORE' else 0, r12=3 if site == 'BEFORE' else 0)
        svc = [0]*606
        if site != 'BEFORE':
            svc[23*20+3] = 1
            svc[23*20+16] = 10
            svc[600:604] = [9, 784, 10, 23]
        result.append(dict(registers=r, cycles=[count]*2, counter_gap_ns=20_000_000,
            faults=[0, 0, 2], window=[1000, 0, 84000, 120001000, 0, 2, 0,
                0 if site == 'BEFORE' else (800 << 16) | (16 << 8)], svc=svc,
            saved_lr=0xfffffffd if site == 'BEGIN' else 0, dhcsr=0x20001,
            dwtctrl=0x40000001, demcr=1 << 24, freeze=0x1800, priorities=list(cost.prior.tail.PRIORITIES),
            frame=[0, 0, 0, 0, 0, 0, after, 0x1000000 | (512 if padding else 0)] if handler else [0]*8,
            ccr=512, icsr=11 if handler else 0, span_word=1 << 24,
            handler_word=2000 if site in ('RETURN', 'AFTER') else 0,
            reference=[0x20000, 262208, 0, 0, 0, 0]))
    return result


def target_init(values, **options):
    tail_view = SimpleNamespace(PRIORITIES=cost.prior.tail.PRIORITIES, frame_bytes=lambda p: 8)
    init = cost.rebound(legacy.target_init, PLAN=PLAN, tail=tail_view)(values[1], values[2], **options)
    for phase, value in enumerate(values, 2):
        for name, word in value['registers'].items():
            init += 'set sim_regs(%d,%s) %d\n' % (phase, 'xPSR' if name == 'xpsr' else name, word)
        memory = {0xE0001004: value['cycles'][0], 0xE000ED04: value['icsr'], 0xE000ED14: value['ccr'],
            PLAN['svc_envelope']['address']: value['span_word'], PLAN['handler_word_address']: value['handler_word']}
        memory.update(zip((0x40023840, 0xE000E104, 0xE000E204, 0xE000E304, 0xE000E432,
            PLAN['lse_irq_reference']['address']), value['reference']))
        for name in ('window', 'svc'):
            memory.update({PLAN['metrics'][name]['address']+index*4: word for index, word in enumerate(value[name])})
        if phase in (3, 4):
            memory.update({value['registers']['psp']+index*4: word for index, word in enumerate(value['frame'])})
        if phase == 3: memory[value['registers']['msp']+4] = value['saved_lr']
        for address, word in memory.items(): init += 'set sim_snap(%d,%d) %d\n' % (phase, address, word)
    return init + r'''
proc resume {} {
    global sim_mem sim_phase sim_resumes sim_resume_error
    incr sim_resumes
    set sim_mem(3758157296) 1
    if {$sim_phase < 6} {incr sim_phase}
    if {$sim_resume_error && $sim_phase == 6} {error {Resume acknowledgement lost}}
}
'''


class Tests(unittest.TestCase):
    def target(self, values=None, **options):
        folder = RUN/self._testMethodName/uuid4().hex[:6]
        folder.mkdir(parents=True)
        init = target_init(values or snapshots(), **options)
        (folder/'fixture.tcl').write_text(init, encoding='ascii')
        interp = tkinter.Tcl(); interp.eval(init)
        return folder, interp, init

    def execute(self, target, cleanup=False):
        folder, interp, _ = target
        script = (cost.cleanup_script if cleanup else cost.transaction_script)(PLAN, TOKEN, folder/'svc-tail.owned')
        name = 'cleanup' if cleanup else 'transaction'
        (folder/(name+'.tcl')).write_text(script, encoding='ascii')
        raw = interp.eval(script)
        (folder/(name+'.txt')).write_text(raw, encoding='ascii')
        return raw

    def test_actual_preflight_and_exact_elf(self):
        self.assertFalse(PREPARED.hardware_access)
        self.assertEqual(PLAN['firmware_sha256'], SELECTED.image_sha)
        self.assertEqual(PLAN['normal_restore']['firmware_sha256'], SELECTED.normal_sha)
        self.assertEqual(PLAN['sampling']['waits'], 4)
        self.assertEqual(PLAN['sampling']['observation_retry_count'], 0)
        self.assertEqual(PLAN['timing_protocol'], cost.PROTOCOL)
        self.assertIn(str((ROOT/cost.prior.FRAME_PATH).resolve()), PREPARED.pins)

    def test_original_bindings_are_not_mutated(self):
        original = dict(cost.prior.frames.SITES)
        for _ in range(2): cost.validate(PLAN, snapshots())
        self.assertEqual(cost.prior.frames.SITES, original)
        self.assertIs(cost.staged.span, cost.prior)
        self.assertIs(cost.owned.tail, cost.prior.tail)
        self.assertNotIn(SELECTED.image_sha, cost.prior.tail.PROFILES)
        self.assertEqual(cost.current.IrqBackend.image_sha, cost.IMAGE)

    def test_old_hardware_receipt_still_decodes(self):
        folder = ROOT/'runs/mpu-svc-envelope-cost-hil/20261117-073007-4c5ad0'
        plan = json.loads((folder/'plan.json').read_text(encoding='utf-8'))
        owner = (folder/'svc-tail.owned').read_text(encoding='ascii').split('|')
        result = cost.parse((folder/'span-transaction.stdout.log').read_text(encoding='utf-8'), plan, owner[1])
        self.assertEqual(result['outside_handler_cycles'], 97)
        self.assertEqual(result['before_svc_to_thread_cycles'], 3179)
        hil.h.write_json(RUN/'old-receipt-replay.json', dict(
            source=folder.relative_to(ROOT).as_posix(), outside_handler_cycles=97,
            complete_cycles=3179, hardware_access=False, historical_replay=True))

    def test_exact_candidate_and_restore_pair(self):
        # Reject cross-image PCs and receipt mixing before any endpoint call.
        other = cost.IMAGE if SELECTED is cost.PublisherBackend else cost.PublisherBackend.image_sha
        with self.assertRaises(ValueError):
            cost.checked_plan({**PLAN, 'firmware_sha256': other})
        for values in (dict(build_meta=ROOT/'runs/build/unreviewed/build_meta.json'),
            dict(restore_build_meta=ROOT/cost.current.IrqBackend.restore_path
                if SELECTED is cost.PublisherBackend else ROOT/cost.PublisherBackend.restore_path)):
            with self.assertRaises(ValueError):
                cost.prepare(SimpleNamespace(**{**vars(ARGS), **values}))
        for sha in cost.PROFILES:
            if sha != SELECTED.image_sha:
                with self.assertRaises(ValueError):
                    cost.checked_plan({**PLAN, 'firmware_sha256': sha})
        for sha in ('0'*64, *{p.get('normal_sha', cost.NORMAL) for p in cost.PROFILES.values()}):
            if sha != SELECTED.normal_sha:
                invalid = deepcopy(PLAN)
                invalid['normal_restore']['firmware_sha256'] = sha
                with self.assertRaises(ValueError): cost.checked_plan(invalid)

    def test_cold_padded_and_cycle_partition(self):
        for padding in (False, True):
            target = self.target(snapshots(padding))
            result = cost.parse(self.execute(target), PLAN, TOKEN)
            self.assertEqual(result['handler_software_cycles'], 2000)
            self.assertEqual(result['outside_handler_cycles'], 1400)
            self.assertEqual(result['before_svc_to_thread_cycles'], 3400)
            self.assertEqual(result['frame']['padding_bytes'], 4*padding)
            self.assertFalse(result['cycle_cost_observed'])
            self.assertFalse(result['timing_performance_accepted'])
            self.assertEqual(int(target[1].eval('set sim_waits')), 4)

    def test_each_stop_timeout_has_no_retry(self):
        for stop in range(1, 5):
            target = self.target(timeout=stop)
            text = self.execute(target)
            self.assertIn('SVC_TAIL_STATUS=failed', text)
            self.assertIn('SVC_TAIL_CLEANUP=restored-resumed', text)
            self.assertEqual(int(target[1].eval('set sim_waits')), stop)
            with self.assertRaises(ValueError): cost.parse(text, PLAN, TOKEN)

    def test_every_owned_write_failure_before_and_after_effect(self):
        target = self.target(); self.execute(target)
        count = int(target[1].eval('set sim_write_count'))
        for at in range(1, count+1):
            for after in (0, 1):
                target = self.target(failure=at, after=after)
                text = self.execute(target)
                self.assertIn('SVC_TAIL_STATUS=failed', text)
                with self.assertRaises(ValueError): cost.parse(text, PLAN, TOKEN)
                if 'SVC_TAIL_CLEANUP=restored-resumed' not in text:
                    self.assertIn('SVC_TAIL_CLEANUP=restored-resumed', self.execute(target, cleanup=True))
                for address in (0xE0002008, 0xE000200C, 0xE0042008, 0xE0042004):
                    self.assertEqual(int(target[1].eval('set sim_mem(%d)' % address)), 0)
        hil.h.write_json(RUN/'write-controls.json', dict(write_sites=count, before_after_failures=2*count))

    def test_foreign_debug_and_wrong_reset_refuse_takeover(self):
        for options in (dict(memory={0xE0002008: 1}), dict(memory={0xE0002010: 1}),
            dict(memory={0xE0042008: 1}), dict(reset_sp=0x20012000)):
            target = self.target(**options)
            self.assertIn('SVC_TAIL_STATUS=failed', self.execute(target))
            self.assertEqual(int(target[1].eval('set sim_waits')), 0)

    def test_exact_plan_and_privilege_ranges(self):
        for key, value in (('firmware_sha256', '0'*64), ('span_protocol', cost.prior.PROTOCOL),
            ('thread_sites', [PLAN['thread_sites'][0]+2, PLAN['thread_sites'][1]]), ('begin_pc', PLAN['begin_pc']+2),
            ('return_pc', PLAN['return_pc']+2), ('handler_word_address', PLAN['handler_word_address']+4),
            ('registered_command_stack', [cost.LOW+4, cost.HIGH]), ('handler_control', 3),
            ('msp_bounds', [0x2001e000, 0x2001fffc])):
            with self.subTest(key=key), self.assertRaises(ValueError): cost.checked_plan({**PLAN, key: value})

    def test_missing_duplicate_unordered_and_foreign_receipts(self):
        raw = self.execute(self.target()); rows = raw.splitlines()
        for bad in ('\n'.join(rows[:-1]), raw+'\n'+rows[1], raw.replace(TOKEN, '2'*32),
            '\n'.join([rows[0], rows[2], rows[1], *rows[3:]]), raw+'\nSVC_SPAN_EXTRA=0'):
            with self.assertRaises(ValueError): cost.parse(bad, PLAN, TOKEN)

    def test_snapshot_shapes_and_native_words(self):
        for key in cost.SIZES:
            data = snapshots(); del data[1][key]
            with self.assertRaises(ValueError): cost.validate(PLAN, data)
        for word in (True, -1, 1 << 32, '0', 0.0):
            data = snapshots(); data[1]['registers']['r4'] = word
            with self.assertRaises(ValueError): cost.validate(PLAN, data)

    def test_cold_service_and_original_witness(self):
        for index in (0, 23*20+3, 23*20+16, 600, 601, 602, 603, 604, 605):
            data = snapshots()
            for at in (1, 2, 3):
                data[at]['svc'][index] = 0 if index == 601 else data[at]['svc'][index]+1
            with self.subTest(index=index), self.assertRaises(ValueError): cost.validate(PLAN, data)
        data = snapshots(); data[0]['svc'][0] = 1
        self.assertIn('Envelope bank is not cold', self.execute(self.target(data)))

    def test_frame_outcome_stack_and_mask_mismatch(self):
        for at, field, bad in ((0, 'r12', 0), (1, 'control', 3), (1, 'psp', cost.LOW-8),
            (1, 'primask', 1), (2, 'lr', 0xfffffff9), (3, 'r4', 4), (3, 'r12', 3)):
            data = snapshots(); data[at]['registers'][field] = bad
            with self.subTest(at=at, field=field), self.assertRaises(ValueError): cost.validate(PLAN, data)
        for index in (4, 5, 6, 7):
            data = snapshots()
            for at in (1, 2): data[at]['frame'][index] ^= 1
            with self.assertRaises(ValueError): cost.validate(PLAN, data)

    def test_publication_and_reference_state(self):
        for at, field, value in ((0, 'span_word', 0), (1, 'handler_word', 2000), (2, 'handler_word', 1999),
            (3, 'handler_word', 2001)):
            data = snapshots(); data[at][field] = value
            with self.assertRaises(ValueError): cost.validate(PLAN, data)
        for index, value in ((0, 8), (1, 64), (2, 262144), (3, 262144), (4, 16), (5, 1)):
            data = snapshots(); data[1]['reference'][index] = value
            with self.assertRaises(ValueError): cost.validate(PLAN, data)
            self.assertIn('Envelope IRQ or inactive reference differs', self.execute(self.target(data)))

    def test_counter_wrap_and_ambiguity(self):
        data = snapshots(); offset = 0xffff0000
        for value in data: value['cycles'] = [(word+offset) & 0xffffffff for word in value['cycles']]
        for key in ('r0', 'r4'): data[1]['registers'][key] = (data[1]['registers'][key]+offset) & 0xffffffff
        self.assertEqual(cost.validate(PLAN, data)['outside_handler_cycles'], 1400)
        for count in (83000, 82999):
            data = snapshots(); data[3]['cycles'] = [count]*2
            with self.assertRaises(ValueError): cost.validate(PLAN, data)

    def test_native_jim_without_interface(self):
        folder = RUN/self._testMethodName; folder.mkdir()
        script = 'noinit\ngdb_port disabled\ntelnet_port disabled\ntcl_port disabled\n'+target_init(snapshots(True))
        script += cost.transaction_script(PLAN, TOKEN, folder/'svc-tail.owned')
        script += '\nputs MODEL_BEGIN\nputs $st_output\nputs MODEL_END\nshutdown\n'
        path = folder/'synthetic-only.tcl'; path.write_text(script, encoding='ascii')
        child = subprocess.run([str(ARGS.openocd), '-f', str(path)], capture_output=True,
            timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
        (folder/'stdout.log').write_bytes(child.stdout); (folder/'stderr.log').write_bytes(child.stderr)
        self.assertEqual(child.returncode, 0)
        raw = (child.stdout+b'\n'+child.stderr).decode('ascii').replace('\r\n', '\n')
        cost.parse(raw.split('MODEL_BEGIN\n', 1)[1].split('MODEL_END', 1)[0], PLAN, TOKEN)

    def test_backend_driver_and_owned_terminal_cleanup(self):
        folder = RUN/self._testMethodName; folder.mkdir()
        backend = hil.Backend(ARGS, folder)
        backend.plan, backend.pins = deepcopy(PLAN), deepcopy(PREPARED.pins)
        backend.initial_debug_cr = 0
        interp = tkinter.Tcl(); interp.eval(target_init(snapshots()))
        calls = []
        def invoke(name, command, timeout):
            calls.append(name)
            self.assertEqual(name, 'span-transaction')
            self.assertEqual(timeout, 45)
            body = Path(command[-1]).read_text(encoding='ascii').split('set st_owner ', 1)[1].split('\nputs $st_output', 1)[0]
            raw = interp.eval('set st_owner '+body)
            (folder/(name+'.stdout.log')).write_text(raw, encoding='ascii')
            (folder/(name+'.stderr.log')).write_text('', encoding='ascii')
            hil.h.write_json(folder/(name+'.result.json'), dict(started=True, pid=12345,
                exit_code=0, parent_live=False, process_tree_unknown=False, host_shadow_only=True))
            return raw, ''
        with patch.object(backend, 'invoke', side_effect=invoke): backend.reset()
        self.assertEqual(calls, ['span-transaction'])
        self.assertTrue(backend.reference_epoch_resumed and backend.reference_observer_stopped)
        self.assertFalse(backend.observe()['cycle_cost_observed'])
        self.assertEqual(backend.observe()['outside_handler_cycles'], 1400)
        with patch.object(backend, 'restore_normal', return_value={'ordinary': True}) as restore:
            self.assertTrue(backend.restore_failed_capture()['normal_app_restored'])
            self.assertEqual(restore.call_count, 1)

    def test_unknown_process_blocks_cleanup_and_restore(self):
        folder = RUN/self._testMethodName; folder.mkdir()
        backend = hil.Backend(ARGS, folder)
        backend.plan, backend.pins = deepcopy(PLAN), deepcopy(PREPARED.pins)
        backend.initial_debug_cr = 0
        def unknown(*_):
            backend.process_tree_unknown = True
            raise ValueError('unknown owned process')
        with patch.object(backend, 'invoke', side_effect=unknown) as invoke, self.assertRaises(ValueError): backend.reset()
        self.assertEqual(invoke.call_count, 1)
        self.assertFalse(backend.restore_failed_capture()['attempted'])

    def test_exact_restore_receipt_without_changing_old_allowlist(self):
        folder = RUN/self._testMethodName; folder.mkdir()
        normal = SELECTED.normal_sha
        summary = dict(mode='protected-reference', firmware_sha256=normal, commands_sent=5,
            commands_passed=5, commands_failed=0, boot_seen=True, protocol_passed=True)
        hil.h.write_json(folder/'summary.json', summary)
        # Reuse the parser with a private test root, not an unvalidated device path.
        root = RUN/self._testMethodName/'root'
        target = root/'runs/smoke/model'; target.mkdir(parents=True)
        hil.h.write_json(target/'summary.json', summary)
        text = 'smoke ok: '+str(target)+'\n'
        self.assertEqual(hil.smoke_summary(text, root, expected_sha=normal)['summary'], summary)
        self.assertNotIn(normal, hil.parent.restore.RESTORE_PROFILES)
        with self.assertRaises(ValueError): hil.parent.restore.smoke_summary(text, root, expected_sha=normal)
        for index, change in enumerate((dict(firmware_sha256='0'*64), dict(protocol_passed=False),
            dict(boot_seen=False), dict(commands_passed=4), dict(commands_failed=1), dict(mode='app'))):
            invalid = root/'runs/smoke'/('invalid-%d' % index); invalid.mkdir()
            hil.h.write_json(invalid/'summary.json', {**summary, **change})
            with self.assertRaises(ValueError): hil.smoke_summary('smoke ok: '+str(invalid)+'\n', root, expected_sha=normal)
        with self.assertRaises(ValueError): hil.smoke_summary(text+text, root, expected_sha=normal)
        with self.assertRaises(ValueError): hil.smoke_summary(text, root, expected_sha='0'*64)

    def test_restore_driver_is_once_only_and_bound_to_current_pair(self):
        folder = RUN/self._testMethodName; folder.mkdir()
        backend = hil.Backend(ARGS, folder)
        backend.plan = deepcopy(PLAN)
        backend.board = {'name': 'f411-nucleo'}
        backend.reference_epoch_resumed = backend.reference_observer_stopped = True
        expected = dict(directory='host-model-only', summary={'firmware_sha256': SELECTED.normal_sha})
        with patch.object(backend, 'invoke', return_value=('host receipt', '')) as invoke, \
            patch.object(backend, 'readback_image') as readback, \
            patch.object(hil, 'smoke_summary', return_value=expected) as parser:
            # The rebound closure intentionally captures a fixed validator. Its
            # private namespace must be injected explicitly for this driver model.
            method = cost.rebound(hil.h.ReferenceFixtureBackend.restore_normal,
                reference_capture=SimpleNamespace(smoke_summary=parser))
            self.assertEqual(method(backend), expected)
            self.assertEqual(invoke.call_count, 2)
            self.assertEqual(readback.call_count, 1)
            self.assertEqual(parser.call_args.kwargs['expected_sha'], SELECTED.normal_sha)
            with self.assertRaises(ValueError): backend.restore_normal()

    def test_formal_entry_exclusive_and_offline_forwarding(self):
        base = [str(ARGS.powershell), '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'RemoteSigned',
            '-File', str(ROOT/'scripts/test/run_mpu_hil.ps1'), '-BuildMeta', 'unused', '-Probe', 'unused', '-Port', 'COM6']
        for extra in (['-SvcEnvelopeCostOfflinePlan'], ['-SvcEnvelopeCostRestoreBuildMeta', 'unused'],
            ['-SvcEnvelopeCostObservation'], ['-TimingLseIrqLoad', '-SvcEnvelopeCostObservation']):
            child = subprocess.run(base+extra, capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
            self.assertNotEqual(child.returncode, 0)
        out = RUN/'forwarded.json'
        extra = ['-SvcEnvelopeCostObservation', '-SvcEnvelopeCostOfflinePlan', '-SvcEnvelopeCostRestoreBuildMeta', 'unused',
            '-ConfirmF411', '-MotionDisconnected', '-Python', str(ROOT/'scripts/test/fixtures/svc_cost_args.ps1'),
            '-OpenOcd', 'unused', '-OpenOcdScripts', 'unused']
        child = subprocess.run(base+extra, capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW,
            env={**os.environ, 'CORTEXOS_OFFLINE_ARGS_OUT': str(out)})
        self.assertEqual(child.returncode, 0, child.stderr)
        self.assertIn('--offline-plan', json.loads(out.read_text(encoding='utf-8-sig')))


def main():
    global RUN, PLAN, ARGS, PREPARED, SELECTED
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('openocd', 'openocd-scripts', 'probe-rs', 'powershell'):
        parser.add_argument('--'+name, type=Path, required=True)
    profiles = parser.add_mutually_exclusive_group()
    profiles.add_argument('--publisher-leaf', action='store_true')
    profiles.add_argument('--frame-lookup', action='store_true')
    ARGS = parser.parse_args()
    SELECTED = cost.FrameLookupBackend if ARGS.frame_lookup else cost.PublisherBackend if ARGS.publisher_leaf else cost.current.IrqBackend
    ARGS.build_meta, ARGS.restore_build_meta = ROOT/SELECTED.meta_path, ROOT/SELECTED.restore_path
    ARGS.probe, ARGS.port = '0483:374b:02290191523200213638414B', 'COM6'
    ARGS.clock_fixture = ARGS.clock_reference = ARGS.metrics = ARGS.read_latency_diagnostic = False
    ARGS.normal_build_meta = ARGS.budget_evidence = None
    ARGS.metrics_load = ARGS.boundary = 'none'; ARGS.timing_protocol = 'full-v1'
    RUN = ROOT/'runs/svc-envelope-cost-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    RUN.mkdir(parents=True)
    output = io.StringIO(); result = dict(status='incomplete', hardware_access=False, synthetic_only=True)
    try:
        folder = RUN/'actual-preflight'; folder.mkdir()
        PREPARED = hil.Backend(ARGS, folder); PREPARED.preflight(); PLAN = PREPARED.plan
        tested = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        result.update(status='passed' if tested.wasSuccessful() else 'failed', tests=tested.testsRun,
            failures=len(tested.failures), errors=len(tested.errors))
    except Exception as error: result.update(status='failed', error=str(error))
    paths = {Path(__file__), legacy.FIXTURE}
    paths.update(Path(m.__file__).resolve() for m in tuple(sys.modules.values())
        if getattr(m, '__file__', None) and Path(m.__file__).resolve().is_relative_to(ROOT/'scripts') and Path(m.__file__).suffix == '.py')
    for path in paths:
        dest = RUN/'inputs'/path.relative_to(ROOT); dest.parent.mkdir(parents=True, exist_ok=True); dest.write_bytes(path.read_bytes())
    (RUN/'tests.log').write_text(output.getvalue(), encoding='utf-8')
    hil.h.write_json(RUN/'result.json', result)
    print(output.getvalue()); print(json.dumps(result)); print('Artifacts:', RUN)
    return int(result['status'] != 'passed')


if __name__ == '__main__': raise SystemExit(main())
