"""Offline ordinary-entry plans, real Tcl cleanup and formal-mode refusal tests."""
import argparse
import copy
from datetime import datetime
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tkinter
from types import SimpleNamespace
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import reference_entry as entry
import reference_entry_hil as hil

PLANS, RUN, ARGS = {}, None, None
BUILDS = ('20261101_141339_ccbebe_f411-nucleo_debug_protected-reference',
          '20261101_141431_88f126_f411-nucleo_release_protected-reference')


class Target:
    def __init__(self, plan, failure=None, initial=None, hexadecimal=False, corrupt=None):
        self.plan, self.failure, self.failed = plan, failure, False
        self.freeze, self.debug, self.fpb, self.halted = 0, 0, 0x260, False
        self.comps, self.breakpoints = [0]*6, {}
        self.index, self.calls, self.echoes, self.hexadecimal = -1, [], [], hexadecimal
        self.corrupt = corrupt
        self.memory, self.initialized = {}, False
        if initial:
            for key, value in initial.items():
                setattr(self, key, value)
        self.tcl = tkinter.Tcl()
        for name, method in (('read_memory', self.read), ('get_reg', self.regs), ('mww', self.write),
                             ('reset', self.reset), ('wait_halt', self.wait), ('resume', self.resume),
                             ('bp', self.bp), ('rbp', self.rbp), ('echo', self.echo), ('shutdown', lambda: '')):
            self.tcl.createcommand(name, method)

    def inject(self, stage):
        if stage == self.failure and not self.failed:
            self.failed = True
            raise tkinter.TclError('injected '+stage)

    def echo(self, text):
        self.echoes.append(text)
        return ''

    def read(self, address, width, count):
        address, count = int(address, 0), int(count)
        assert width == '32'
        self.calls.append(('read', address, count))
        if address == 0xe0042008:
            return (self.freeze,)
        if address == 0xe0042004:
            return (self.debug,)
        if address == 0xe0002000:
            return (self.fpb,)
        if address == 0xe0002008 and count == 6:
            return tuple(map(hex, self.comps)) if self.hexadecimal else tuple(self.comps)
        if address == 0xe000edf0:
            return (0x10001 | (0x20000 if self.halted else 0),)
        if address == 0xe000ed30:
            return (2,)
        if address == 0xe000ed04:
            return (0,)
        if address == 0xe000ed28 and count == 2:
            return (0, 0)
        if address == 0xe000ed90 and count == 2:
            return (0x800, 5)
        if self.index >= 0:
            row = self.plan['entries'][self.index]
            if address == row['arena'] and count == 2:
                return (row['entry'], row['state'])
        rows = [r for r in self.plan['entries'] if
                r['state'] <= address < address+4*count <= r['state']+r['state_bytes'] or
                (address == r['guard'] and count == 8)]
        assert len(rows) == 1 and 0 < count <= 64
        row = rows[0]
        self.inject('seed-read' if self.index < 0 else
                    ('guard-read' if address == row['guard'] else 'snapshot'))
        return tuple(self.memory[address+4*i] for i in range(count))

    def write(self, address, value, count='1'):
        address, value = int(address, 0), int(value, 0)
        count = int(count, 0)
        self.calls.append(('write', address, value))
        self.inject('write')
        if 0x20000000 <= address < 0x20020000:
            assert self.halted and self.index == -1 and 0 < count <= 64
            rows = [r for r in self.plan['entries'] if
                    (r['state'] <= address < address+4*count <= r['state']+r['state_bytes'] and value == entry.STATE_SEED) or
                    (address == r['guard'] and count == 8 and value == entry.GUARD_SEED)]
            assert len(rows) == 1
            self.inject('seed-write')
            for i in range(count):
                self.memory[address+4*i] = value
            return ''
        assert count == 1
        if address == 0xe0042008:
            self.freeze = value
        elif address == 0xe0042004:
            self.debug = value
        elif address == 0xe0002000:
            self.fpb = (self.fpb & ~1) | (value & 1)
        elif 0xe0002008 <= address < 0xe0002020 and address % 4 == 0:
            self.comps[(address-0xe0002008)//4] = value
        else:
            raise tkinter.TclError('unapproved write')
        return ''

    def regs(self, force, names):
        assert force == '-force'
        names = self.tcl.splitlist(names)
        if set(names) == {'pc', 'msp'}:
            self.inject('vectors')
            values = dict(pc=self.plan['reset_pc'] & ~1, msp=self.plan['reset_sp'])
        else:
            assert set(names) == set(entry.REGISTERS)
            row = self.plan['entries'][self.index]
            values = dict(pc=row['breakpoint_pc'], msp=0x20020000, psp=row['stack_end'], control=3,
                          xPSR=0x1000000, basepri=0, primask=0, faultmask=0, r0=row['state'], lr=0x08000201)
            if self.corrupt == 'control':
                values['control'] = 0
            if self.corrupt == 'psp':
                values['psp'] = row['stack_start']
        return tuple(v for name in names for v in (name, hex(values[name])))

    def reset(self, mode):
        assert mode == 'halt'
        self.calls.append(('reset',))
        self.inject('reset')
        self.halted, self.debug = True, 7
        return ''

    def wait(self, milliseconds):
        assert milliseconds in ('1000', '10000')
        self.calls.append(('wait', int(milliseconds)))
        if milliseconds == '10000':
            self.index += 1
            self.inject('wait'+str(self.index+1))
            self.halted = True
        return ''

    def resume(self):
        assert self.halted
        self.calls.append(('resume',))
        self.halted = False
        if self.index == -1 and not self.initialized:
            self.initialized = True
            for row in self.plan['entries']:
                for offset in range(0, row['state_bytes'], 4):
                    self.memory[row['state']+offset] = 0
            if self.corrupt == 'state':
                self.memory[self.plan['entries'][0]['state']] = 1
            if self.corrupt == 'guard':
                self.memory[self.plan['entries'][0]['guard']] = 0
        return ''

    def bp(self, address, size, mode):
        pc = int(address, 0)
        assert self.halted and size == '2' and mode == 'hw'
        slot = self.comps.index(0)
        self.breakpoints[pc] = slot
        self.comps[slot] = (pc & 0x1ffffffc) | 1 | (0x80000000 if pc & 2 else 0x40000000)
        self.fpb |= 1
        self.calls.append(('bp', pc))
        self.inject('bp'+str(slot+1))
        return ''

    def rbp(self, address):
        pc = int(address, 0)
        self.calls.append(('rbp', pc))
        self.inject('rbp')
        if pc in self.breakpoints:
            self.comps[self.breakpoints.pop(pc)] = 0
        else:
            # OpenOCD logs an Error even when Jim Tcl catch sees no exception.
            self.echoes.append('Error: no breakpoint at address 0x%08x found' % pc)
        return ''

    def execute(self):
        try:
            self.tcl.eval(entry.command(self.plan))
        except tkinter.TclError:
            pass
        return '\n'.join(self.echoes)+'\n'


class Tests(unittest.TestCase):
    def test_real_two_ordinary_plans(self):
        for profile, plan in PLANS.items():
            with self.subTest(profile=profile):
                entry.validate_plan(plan)
                self.assertEqual(len(plan['entries']), 4)
                self.assertEqual([r['state_bytes'] for r in plan['entries']], list(entry.SIZES))
                self.assertEqual({n for n in plan['inputs'] if n.startswith(('apps/', 'crates/'))},
                                 {p.relative_to(ROOT).as_posix() for directory in ('apps', 'crates') for p in (ROOT/directory).rglob('*') if p.is_file()})
                self.assertFalse(plan['complete_goal'])

    def test_real_tcl_success_both_profiles_and_hex_fpb(self):
        for profile, plan in PLANS.items():
            for hexadecimal in (False, True):
                target = Target(plan, hexadecimal=hexadecimal)
                text = target.execute()
                (RUN/(profile+('-hex' if hexadecimal else '')+'-success.txt')).write_text(text, encoding='ascii')
                result = entry.parse(text, plan)
                self.assertTrue(result['debug_state_restored'])
                self.assertFalse(result['performance_sample'])
                self.assertEqual((target.freeze, target.debug, target.halted, target.comps, target.fpb),
                                 (0, 0, False, [0]*6, 0x260))
                self.assertEqual(sum(c[0] == 'reset' for c in target.calls), 1)
                self.assertEqual(sum(c[0] == 'bp' for c in target.calls), 4)

    def test_partial_failures_cleanup_without_retry(self):
        plan = PLANS['release']
        for stage in ('write', 'reset', 'vectors', 'bp1', 'bp2', 'bp3', 'bp4',
                      'seed-write', 'seed-read', 'wait1', 'wait2', 'wait3', 'wait4', 'guard-read', 'snapshot', 'rbp'):
            with self.subTest(stage=stage):
                target = Target(plan, failure=stage)
                text = target.execute()
                self.assertIn('N02_ERROR=', text)
                self.assertIn('N02_CLEANUP=restored-resumed', text)
                self.assertNotIn('N02_COMPLETE=1', text)
                self.assertEqual((target.freeze, target.debug, target.halted, target.comps, target.fpb),
                                 (0, 0, False, [0]*6, 0x260))
                self.assertLessEqual(sum(c[0] == 'reset' for c in target.calls), 1)
                with self.assertRaises(ValueError):
                    entry.parse(text, plan)
                (RUN/('failure-'+stage+'.txt')).write_text(text, encoding='ascii')

    def test_preexisting_debug_not_owned_or_written(self):
        for initial in (dict(freeze=0x1800), dict(debug=7), dict(halted=True), dict(comps=[1, 0, 0, 0, 0, 0])):
            with self.subTest(initial=initial):
                target = Target(PLANS['release'], initial=initial)
                text = target.execute()
                self.assertNotIn('N02_OWNED=1', text)
                self.assertIn('N02_CLEANUP=unverified', text)
                self.assertFalse(any(c[0] in ('write', 'reset', 'bp', 'resume', 'rbp') for c in target.calls))

    def test_first_invalid_entry_stops_before_later_tasks(self):
        for corrupt in ('state', 'control', 'psp', 'guard'):
            target = Target(PLANS['release'], corrupt=corrupt)
            text = target.execute()
            self.assertEqual(target.index, 0)
            self.assertIn('N02_ERROR=', text)
            self.assertNotIn('N02_REG_rx=', text)
            self.assertIn('N02_CLEANUP=restored-resumed', text)
            self.assertEqual((target.freeze, target.halted, target.comps), (0, False, [0]*6))

    def test_invalid_state_permissions_stacks_and_records_rejected(self):
        plan = PLANS['release']
        good = Target(plan).execute()
        role = plan['entries'][0]
        mutations = (
            ('control 0x3', 'control 0x0'), ('primask 0x0', 'primask 0x1'),
            ('basepri 0x0', 'basepri 0xf0'), ('faultmask 0x0', 'faultmask 0x1'),
            ('xPSR 0x1000000', 'xPSR 0x1000004'),
            ('psp 0x%x' % role['stack_end'], 'psp 0x%x' % role['stack_start']),
            ('psp 0x%x' % role['stack_end'], 'psp 0x%x' % (role['stack_end']+8)),
            ('r0 0x%x' % role['state'], 'r0 0x2001c008'),
            ('N02_HEADER_command=%d' % role['entry'], 'N02_HEADER_command=0'),
            ('N02_STATE_command_%08X=0' % role['state'], 'N02_STATE_command_%08X=1' % role['state']),
            ('N02_COMPLETE=1', 'N02_COMPLETE=0'), ('N02_CLEANUP=restored-resumed', 'N02_CLEANUP=unverified'),
        )
        for old, new in mutations:
            with self.subTest(old=old):
                self.assertIn(old, good)
                with self.assertRaises(ValueError):
                    entry.parse(good.replace(old, new), plan)
        for text in (good+'N02_COMPLETE=1\n', good+'N02_EXTRA=1\n', good.replace('N02_HEADER_rx=', 'N02_MISSING=')):
            with self.assertRaises(ValueError):
                entry.parse(text, plan)

    def test_mutated_plan_cannot_expand_reads_or_choose_instructions(self):
        for key, value in (('state', 0x20000000), ('state_bytes', 0x10000), ('stack_end', 0x20020000),
                           ('entry', 0x08000199), ('breakpoint_pc', 0x08000198),
                           ('guard', 0x20000000), ('guard_bytes', 64)):
            plan = copy.deepcopy(PLANS['release'])
            plan['entries'][0][key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                entry.command(plan)

    def test_seeded_ranges_are_fixed_and_precede_first_resume(self):
        for plan in PLANS.values():
            target = Target(plan)
            text = target.execute()
            result = entry.parse(text, plan)
            self.assertTrue(result['initialization_challenge_verified'])
            first_resume = next(i for i, call in enumerate(target.calls) if call[0] == 'resume')
            ram_writes = [(i, call) for i, call in enumerate(target.calls)
                          if call[0] == 'write' and 0x20000000 <= call[1] < 0x20020000]
            self.assertTrue(ram_writes)
            self.assertTrue(all(i < first_resume for i, _ in ram_writes))
            self.assertEqual(sum(call[2] == entry.GUARD_SEED for _, call in ram_writes), 4)
            self.assertTrue(all(row['private_nonzero_seed_verified'] and row['guard_seed_preserved']
                                for row in result['entries']))

    def test_missing_or_changed_seed_and_guard_records_rejected(self):
        plan = PLANS['release']
        good = Target(plan).execute()
        for prefix in ('N02_SEED_GUARD_command=', 'N02_SEED_STATE_command_20018008=', 'N02_GUARD_command='):
            line = next(line for line in good.splitlines() if line.startswith(prefix))
            for changed in ('', prefix+'0', line+' 1'):
                with self.subTest(prefix=prefix, changed=changed), self.assertRaises(ValueError):
                    entry.parse(good.replace(line, changed), plan)
        plan = copy.deepcopy(plan)
        plan['initialization_challenge']['guard_word'] = 0
        with self.assertRaises(ValueError):
            entry.command(plan)

    def test_seed_transcript_cannot_be_reordered_after_task_entry(self):
        plan = PLANS['release']
        good = Target(plan).execute()
        line = next(line for line in good.splitlines() if line.startswith('N02_SEED_GUARD_command='))
        for changed in (good.replace(line+'\n', '')+line+'\n', line+'\n'+good.replace(line+'\n', '')):
            with self.assertRaises(ValueError):
                entry.parse(changed, plan)

    def test_actual_preflight_archives_without_hardware(self):
        for index, folder in enumerate(BUILDS):
            args = SimpleNamespace(build_meta=ROOT/'runs/build'/folder/'build_meta.json',
                openocd=ARGS.openocd, openocd_scripts=ARGS.openocd_scripts,
                powershell=ARGS.powershell, probe_rs=Path(shutil.which('probe-rs')),
                probe='0483:374b:02290191523200213638414B', port='COM6')
            run = RUN/('preflight-'+str(index))
            run.mkdir()
            backend = hil.Backend(args, run)
            backend.preflight()
            self.assertFalse(backend.hardware_access)
            self.assertEqual(backend.plan['profile'], ('debug', 'release')[index])

    def test_stale_or_incomplete_sources_and_fixture_receipts_rejected(self):
        mirror = RUN/'mutations'
        shutil.copytree(RUN/'inputs', mirror)
        folder = mirror/'runs/build'/BUILDS[1]
        meta_path, manifest_path = folder/'build_meta.json', folder/'source_hashes.json'
        meta = json.loads(meta_path.read_text(encoding='utf-8-sig'))
        meta.update(output_dir=str(folder), snapshot=str(folder/'CortexOS.elf'))
        original_manifest = json.loads(manifest_path.read_text(encoding='utf-8-sig'))
        for key, value in (('mode', 'reference-fault-probe'), ('runnable', False), ('flash_allowed', False),
                           ('timing_verified', True), ('app_actor', 'command'), ('profile', 'debug')):
            changed = dict(meta)
            changed[key] = value
            meta_path.write_text(json.dumps(changed), encoding='utf-8')
            with self.subTest(key=key), self.assertRaises(ValueError):
                entry.prepare(meta_path, mirror)
        meta_path.write_text(json.dumps(meta), encoding='utf-8')
        for name, manifest in (('missing', original_manifest[:-1]),
                               ('duplicate', original_manifest+[original_manifest[0]]),
                               ('escape', original_manifest+[dict(path='../outside', sha256='0'*64)])):
            manifest_path.write_text(json.dumps(manifest), encoding='utf-8')
            with self.subTest(manifest=name), self.assertRaises(ValueError):
                entry.prepare(meta_path, mirror)
        manifest_path.write_text(json.dumps(original_manifest), encoding='utf-8')
        source = mirror/'apps/app-protected-ref/src/reference_app.rs'
        source.write_bytes(source.read_bytes()+b'\n')
        with self.assertRaisesRegex(ValueError, 'input changed'):
            entry.prepare(meta_path, mirror)

    def test_emergency_cleanup_only_releases_owned_comparators(self):
        plan = PLANS['release']
        expected = [(r['breakpoint_pc'] & 0x1ffffffc) | 1 |
                    (0x80000000 if r['breakpoint_pc'] & 2 else 0x40000000) for r in plan['entries']]
        for unowned in (False, True):
            target = Target(plan, hexadecimal=True, initial=dict(freeze=0x1800, halted=True, fpb=0x261,
                comps=([123] if unowned else expected[:1])+expected[1:]+[0, 0]))
            run = RUN/('emergency-unowned' if unowned else 'emergency-owned')
            run.mkdir()
            args = SimpleNamespace(probe='0483:374b:02290191523200213638414B',
                                   openocd=ARGS.openocd, openocd_scripts=ARGS.openocd_scripts)
            backend = hil.Backend(args, run)
            backend.plan = plan

            def invoke(name, arguments, timeout):
                script = Path(arguments[-1]).read_text(encoding='ascii')
                prefix = hil.common.observer_config(args.probe)
                self.assertTrue(script.startswith(prefix))
                target.tcl.eval(script[len(prefix):])
                return '\n'.join(target.echoes), ''

            backend.invoke = invoke
            if unowned:
                with self.assertRaises(tkinter.TclError):
                    backend.cleanup('N02_FPB_ORIGINAL=00000260\n')
                self.assertFalse(any(c[0] == 'write' for c in target.calls))
            else:
                backend.cleanup('N02_FPB_ORIGINAL=00000260\n')
                self.assertEqual((target.freeze, target.debug, target.halted, target.comps, target.fpb),
                                 (0, 0, False, [0]*6, 0x260))

    def test_formal_entry_rejects_mode_mixes_and_default_ordinary(self):
        base = [str(ARGS.powershell), '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File',
                str(ROOT/'scripts/test/run_mpu_hil.ps1'), '-BuildMeta',
                str(ROOT/'runs/build'/BUILDS[1]/'build_meta.json'), '-Probe',
                '0483:374b:02290191523200213638414B', '-Port', 'COM6', '-ConfirmF411', '-MotionDisconnected']
        for index, switches in enumerate(([], ['-ReferenceEntryObservation', '-TimingMetrics'],
                                          ['-ReferenceEntryObservation', '-ReferenceResourceObservation'],
                                          ['-ReferenceEntryObservation', '-ReferenceFaultProbe'],
                                          ['-ReferenceEntryObservation', '-DebugBackpressureStimulus'])):
            result = subprocess.run(base+switches, capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
            (RUN/('formal-refusal-'+str(index)+'.stdout.log')).write_bytes(result.stdout)
            (RUN/('formal-refusal-'+str(index)+'.stderr.log')).write_bytes(result.stderr)
            self.assertNotEqual(result.returncode, 0)
            expected = b'Only dedicated F411 MPU fixtures' if not switches else b'ReferenceEntryObservation cannot be combined'
            self.assertIn(expected, result.stderr)


def main():
    global RUN, ARGS, PLANS
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('openocd', 'openocd-scripts', 'powershell'):
        parser.add_argument('--'+name, type=Path, required=True)
    ARGS = parser.parse_args()
    RUN = ROOT/'runs/reference-entry-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    RUN.mkdir(parents=True)
    inputs = {}
    for profile, folder in zip(('debug', 'release'), BUILDS):
        PLANS[profile] = entry.prepare(ROOT/'runs/build'/folder/'build_meta.json', ROOT)
        hil.common.write_json(RUN/(profile+'-plan.json'), PLANS[profile])
        inputs.update(PLANS[profile]['inputs'])
    for name in ('scripts/test/run_reference_entry_tests.py', 'scripts/test/run_mpu_hil.ps1'):
        inputs[name] = hil.common.image.sha((ROOT/name).read_bytes())
    for name, digest in inputs.items():
        source = ROOT/name
        assert hil.common.image.sha(source.read_bytes()) == digest
        target = RUN/'inputs'/name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
    with (RUN/'stdout.log').open('x', encoding='utf-8') as output:
        result = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    summary = dict(passed=result.wasSuccessful(), tests=result.testsRun, failures=len(result.failures), errors=len(result.errors),
                   inputs=inputs, hardware_access=False, complete_goal=False)
    hil.common.write_json(RUN/'result.json', summary)
    print(json.dumps({k:v for k, v in summary.items() if k != 'inputs'}, indent=2))
    print('Artifacts:', RUN)
    return int(not result.wasSuccessful())


if __name__ == '__main__':
    raise SystemExit(main())
