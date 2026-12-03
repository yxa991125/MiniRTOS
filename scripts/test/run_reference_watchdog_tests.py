"""Offline native sleep-site/argument controls; no F411/QEMU execution."""
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import struct
import sys
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import reference_watchdog as w

BUILD = ROOT/'runs/build/20261103_183708_d6db81_f411-nucleo_release_protected-reference'
ELF = (BUILD/'CortexOS.elf').read_bytes()


def snapshot(case='member-heartbeat-loss', psp=None):
    plan = w._plan(case)
    s = plan['site']
    if psp is None: psp = s['stack_end']-256
    registers = dict(pc=s['pc'], msp=0x20020000, psp=psp, sp=psp,
        control=3, xpsr=0x61000000, basepri=0, primask=0, faultmask=0,
        r0=w.CLOCK_SLEEP, r1=w.CLOCK_HANDLE, r2=psp+s['request_offset'], r3=4)
    debug = dict(dhcsr=(1 << 17) | 1, dfsr=2, freeze=0x1800,
        cfsr=0, hfsr=0, current_pid=s['pid'], watchdog_enabled=1, feeds=42)
    return plan, registers, debug, struct.pack('<I', s['original_ms'])


class Tests(unittest.TestCase):
    def test_actual_ordinary_worker_instruction_boundaries(self):
        for case in w.SITES:
            self.assertEqual(w.geometry(ELF, case), w._plan(case))

    def test_entire_image_and_case_binding(self):
        for data in (ELF+b'\0', ELF[:-1], bytearray(ELF), b''):
            with self.subTest(kind=type(data)), self.assertRaises(ValueError):
                w.geometry(data, 'member-heartbeat-loss')
        for case in ('rx', 'tx', 'command', '', True, None):
            with self.subTest(case=case), self.assertRaises(ValueError):
                w.geometry(ELF, case)

    def test_both_existing_requests_derive_only_one_private_word(self):
        for case in w.SITES:
            plan, r, d, request = snapshot(case)
            result = w.validate_hit(plan, r, d, request)
            self.assertEqual((result['address'], result['bytes']), (r['r2'], 4))
            self.assertEqual(result['replacement_hex'], struct.pack('<I', 10000).hex())
            self.assertEqual(result['original_hex'], request.hex())
            self.assertFalse(result['hardware_entry_ready'] or result['hardware_access'])

    def test_inputs_not_changed(self):
        args = snapshot()
        before = deepcopy(args)
        w.validate_hit(*args)
        self.assertEqual(args, before)

    def test_fixed_plan_not_caller_substitutable(self):
        plan, r, d, request = snapshot()
        for key, value in (('protocol', 'other'), ('elf_sha256', '0'*64),
                           ('sleep_ms', 20000), ('hardware_entry_ready', True), ('profile', 'debug')):
            with self.subTest(key=key), self.assertRaises(ValueError):
                w.validate_hit(dict(plan, **{key:value}), r, d, request)
        for key in plan['site']:
            damaged = deepcopy(plan)
            damaged['site'].pop(key)
            with self.subTest(site=key), self.assertRaises(ValueError):
                w.validate_hit(damaged, r, d, request)

    def test_missing_or_extra_snapshot_fields(self):
        plan, r, d, request = snapshot()
        for values, at in ((r, 1), (d, 2)):
            for key in [*values, 'extra']:
                changed = dict(values)
                if key == 'extra': changed[key] = 0
                else: del changed[key]
                args = [plan, r, d, request]
                args[at] = changed
                with self.subTest(at=at, key=key), self.assertRaises(ValueError):
                    w.validate_hit(*args)

    def test_equal_numeric_plan_values_cannot_change_native_types(self):
        plan, r, d, request = snapshot()
        for key in ('sleep_ms', 'hardware_access', 'hardware_entry_ready'):
            damaged = deepcopy(plan)
            damaged[key] = int(plan[key]) if type(plan[key]) is bool else float(plan[key])
            with self.subTest(key=key), self.assertRaises(ValueError):
                w.validate_hit(damaged, r, d, request)
        for key, value in plan['site'].items():
            if type(value) is int:
                damaged = deepcopy(plan)
                damaged['site'][key] = float(value)
                with self.subTest(site=key), self.assertRaises(ValueError):
                    w.validate_hit(damaged, r, d, request)

    def test_non_integer_or_out_of_range_snapshot_words(self):
        for at in (1, 2):
            for key in snapshot()[at]:
                for value in (True, -1, 2**32, 1.0, '0'):
                    args = list(snapshot())
                    args[at][key] = value
                    with self.subTest(at=at, key=key, value=value), self.assertRaises(ValueError):
                        w.validate_hit(*args)

    def test_thread_privilege_fp_it_and_interrupt_masks(self):
        plan, r, d, request = snapshot()
        for key, values in dict(control=[0, 1, 2, 7], xpsr=[0, 1 << 24 | 15, 1 << 24 | 0x400,
                              1 << 24 | 1 << 25], basepri=[16], primask=[1], faultmask=[1]).items():
            for value in values:
                with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                    w.validate_hit(plan, dict(r, **{key:value}), d, request)

    def test_exact_basic_save_and_argument_stack_edges(self):
        for case, s in w.SITES.items():
            low = s['stack_start']+72
            high = (s['stack_end']-s['request_offset']-4) & ~7
            for psp in (low, high): w.validate_hit(*snapshot(case, psp))
            for psp in (low-8, high+8, low+4, 0, 0xfffffff8):
                with self.subTest(case=case, psp=psp), self.assertRaises(ValueError):
                    w.validate_hit(*snapshot(case, psp))

    def test_no_msp_or_foreign_buffer_substitution(self):
        plan, r, d, request = snapshot()
        for key, values in dict(sp=[r['sp']+8, r['msp']],
                                msp=[0x2001e000, 0x20020008, 0x2001fff4],
                                r2=[r['r2']-4, r['r2']+4, 0x20000000, 0x2001b100, 0x40004404]).items():
            for value in values:
                with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                    w.validate_hit(plan, dict(r, **{key:value}), d, request)

    def test_original_clock_sleep_call_required(self):
        plan, r, d, request = snapshot()
        for key, values in dict(pc=[r['pc']-2, r['pc']+2, 0x08018dd0],
                                r0=[0x43580117, 2, 0], r1=[0, 0xc0010504], r3=[0, 8]).items():
            for value in values:
                with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                    w.validate_hit(plan, dict(r, **{key:value}), d, request)
        for value in (b'', b'\x14', b'\x14\0\0\0\0', bytearray(request), struct.pack('<I', 10000)):
            with self.subTest(request=value), self.assertRaises(ValueError):
                w.validate_hit(plan, r, d, value)

    def test_watchdog_halt_reset_and_fault_states_refused(self):
        plan, r, d, request = snapshot()
        values = dict(dhcsr=[0, 1, d['dhcsr'] | 1 << 19, d['dhcsr'] | 1 << 25],
            dfsr=[0, 1, 3], freeze=[0, 0x1000, 0x1801], cfsr=[1, 0x82], hfsr=[1 << 30],
            current_pid=[0, 1, 4], watchdog_enabled=[0, 2], feeds=[0])
        for key, options in values.items():
            for value in options:
                with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                    w.validate_hit(plan, r, dict(d, **{key:value}), request)


def main():
    run = ROOT/'runs/reference-watchdog-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(Tests)
    with (run/'tests.log').open('x', encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream, verbosity=2).run(suite)
    plans = [w.geometry(ELF, case) for case in w.SITES] if result.wasSuccessful() else []
    with (run/'plans.json').open('x', encoding='utf-8') as stream: json.dump(plans, stream, indent=2)
    paths = {Path(__file__).resolve(), BUILD/'CortexOS.elf'}
    for module in tuple(sys.modules.values()):
        source = getattr(module, '__file__', None)
        if source:
            path = Path(source).resolve()
            if path.is_relative_to(ROOT/'scripts') and path.suffix == '.py': paths.add(path)
    inputs = {p.relative_to(ROOT).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest().upper()
              for p in sorted(paths)}
    payload = dict(passed=result.wasSuccessful(), tests=result.testsRun, failures=len(result.failures),
        errors=len(result.errors), python=sys.version, inputs=inputs, hardware_access=False,
        CPU_runs=0, synthetic_snapshot_only=True, native_ELF_geometry_checked=True,
        hardware_entry_ready=False, watchdog_reset_verified=False, complete_goal=False,
        finished_utc=datetime.now(timezone.utc).isoformat())
    with (run/'result.json').open('x', encoding='utf-8') as stream: json.dump(payload, stream, indent=2)
    print(json.dumps({k:v for k,v in payload.items() if k != 'inputs'}, indent=2))
    print('Artifacts:', run)
    return 0 if result.wasSuccessful() else 1


if __name__ == '__main__': raise SystemExit(main())
