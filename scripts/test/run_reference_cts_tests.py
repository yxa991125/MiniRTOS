"""Offline fixed-image CTS policy; synthetic registers are not physical proof."""
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import sys
import struct
import tkinter
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import reference_cts as c

BUILD = ROOT/'runs/build/20261103_183708_d6db81_f411-nucleo_release_protected-reference'
TOKEN = '1234567890abcdef'*2
ELF = (BUILD/'CortexOS.elf').read_bytes()
ORIGINAL = dict(moder=0xa80000a0, pupdr=0x64000000, afrl=0x00007700, cr3=1,
    otyper=0, lckr=0, exti_imr=0, exti_emr=0, exti_rtsr=0, exti_ftsr=0,
    cr1=0x202c, cr2=0, sr=0xc0)
CORE = dict(dhcsr=1 << 17, xpsr=1 << 24, primask=0, basepri=0, faultmask=0)


def raw(**changes):
    values = dict(depth=8, max_payload=512, head=0, len=0, high_water=0,
                  sent=0, received=0, dropped=0, saturated=0, mailbox=0)
    values.update(changes)
    data = bytearray(44)
    for name, value in values.items():
        at, width = c.FIELDS[name]
        data[at:at+width] = value.to_bytes(width, 'little')
    return bytes(data)


class Tests(unittest.TestCase):
    def test_actual_elf_and_dwarf(self):
        layout = c.geometry(ELF)
        self.assertEqual(layout['owner_bytes'], 13268)
        self.assertEqual(layout['slot_addresses'], {'8': 0x20000614, '9': 0x20000640})
        self.assertEqual(layout['stride'], 44)
        with self.assertRaises(ValueError):
            c.geometry(ELF+b'\0')

    def test_preexisting_layout_matches_exact_elf(self):
        old = json.loads((ROOT/'runs/mpu-n22-cts-design/20261110-v1/layout.json').read_text())
        layout = c.geometry(ELF)
        self.assertEqual(old['elf_sha256'], layout['elf_sha256'])
        self.assertEqual(old['owner']['address'], layout['owner_address'])
        self.assertEqual({s: r['address'] for s, r in old['slots'].items()}, layout['slot_addresses'])
        self.assertEqual({k: tuple(v) for k, v in old['fields'].items()}, c.FIELDS)

    def test_clear_cts_exhausts_all_ten_status_bits_and_arrival_races(self):
        rc_w0 = (1 << 9) | (1 << 8) | (1 << 6) | (1 << 5)
        # Model only the documented rc_w0/readonly semantics, not a peripheral.
        def write_sr(status, value):
            return (status & ~rc_w0) | (status & value & rc_w0)
        self.assertEqual(c.SR_CLEAR_CTS, 0x160)
        self.assertEqual(c.SR_CLEAR_CTS & ~0x3ff, 0)
        for status in range(1024):
            self.assertEqual(write_sr(status, c.SR_CLEAR_CTS), status & ~c.CTS_FLAG)
            for arriving in (1 << 5, 1 << 6, 1 << 8):
                # A flag arriving after a hypothetical read is still preserved.
                self.assertEqual(write_sr(status | arriving, c.SR_CLEAR_CTS),
                                 (status | arriving) & ~c.CTS_FLAG)
        self.assertEqual(write_sr(0xc0 | (1 << 5), 0xc0 & ~c.CTS_FLAG), 0xc0)

    def test_exact_async_mode_with_either_dynamic_txeie(self):
        for txeie in (0, 1 << 7):
            original = dict(ORIGINAL, cr1=ORIGINAL['cr1'] | txeie)
            receipt = c.register_receipt(original, TOKEN, c.ELF_SHA256)
            self.assertEqual(receipt['target']['cr3'], 0x201)
            self.assertEqual(receipt['target']['moder'] & 3, 2)
            self.assertEqual(set(receipt['target']), {'moder', 'pupdr', 'afrl', 'cr3'})
            self.assertEqual(original, dict(ORIGINAL, cr1=ORIGINAL['cr1'] | txeie))

    def test_all_partial_arm_prefixes_restore_ctse_before_pin(self):
        receipt = c.register_receipt(ORIGINAL, TOKEN, c.ELF_SHA256)
        for n in range(5):
            current = {k: ORIGINAL[k] for k in c.MASKS}
            for name in ('afrl', 'pupdr', 'moder', 'cr3')[:n]:
                current[name] = receipt['target'][name]
            steps = c.restore_steps(receipt, current, TOKEN)
            self.assertEqual([k for k, _ in steps], ['cr3', 'sr', 'moder', 'pupdr', 'afrl'])
            self.assertEqual(steps[0][1], ORIGINAL['cr3'])
            self.assertEqual(steps[1][1], 0x160)
            self.assertFalse(any(name in ('dr', 'cr1', 'cr2', 'rcc', 'irq') for name, _ in steps))

    def test_bad_token_or_image(self):
        for token in ('', 'A'*32, TOKEN+'\n', 'x'*32, True):
            with self.subTest(token=token), self.assertRaises(ValueError):
                c.register_receipt(ORIGINAL, token, c.ELF_SHA256)
        with self.assertRaises(ValueError):
            c.register_receipt(ORIGINAL, TOKEN, '0'*64)

    def test_missing_or_extra_register_and_nonword_values(self):
        for key in ORIGINAL:
            missing = ORIGINAL.copy()
            missing.pop(key)
            with self.subTest(key=key), self.assertRaises(ValueError):
                c.register_receipt(missing, TOKEN, c.ELF_SHA256)
        for value in (True, -1, 1 << 32, 1.0, '0'):
            with self.subTest(value=value), self.assertRaises(ValueError):
                c.register_receipt(dict(ORIGINAL, sr=value), TOKEN, c.ELF_SHA256)
        with self.assertRaises(ValueError):
            c.register_receipt(dict(ORIGINAL, dr=0), TOKEN, c.ELF_SHA256)

    def test_pin_lock_exti_and_uart_modes_rejected(self):
        for name, bits in (('moder', 1), ('pupdr', 1), ('afrl', 1), ('otyper', 1),
                ('lckr', 0x10001), ('exti_imr', 1), ('exti_emr', 1), ('exti_rtsr', 1),
                ('exti_ftsr', 1), ('cr1', 1), ('cr1', 1 << 1), ('cr1', 1 << 12),
                ('cr2', 1 << 14), ('sr', 1 << 9), ('sr', 1), ('sr', 2), ('sr', 4), ('sr', 8)):
            with self.subTest(name=name, bits=bits), self.assertRaises(ValueError):
                c.register_receipt(dict(ORIGINAL, **{name: ORIGINAL[name] | bits}), TOKEN, c.ELF_SHA256)
        for bit in range(1, 32):
            with self.subTest(cr3_bit=bit), self.assertRaises(ValueError):
                c.register_receipt(dict(ORIGINAL, cr3=1 | (1 << bit)), TOKEN, c.ELF_SHA256)

    def test_restore_rejects_wrong_owner_and_forged_receipt(self):
        receipt = c.register_receipt(ORIGINAL, TOKEN, c.ELF_SHA256)
        with self.assertRaises(ValueError):
            c.restore_steps(receipt, receipt['target'], '0'*32)
        for key in ('protocol', 'elf_sha256', 'target'):
            bad = deepcopy(receipt)
            bad[key] = 'forged' if key != 'target' else dict(receipt['target'], cr3=0)
            with self.subTest(key=key), self.assertRaises(ValueError):
                c.restore_steps(bad, receipt['target'], TOKEN)
        for key in c.MASKS:
            with self.subTest(key=key), self.assertRaises(ValueError):
                c.restore_steps(receipt, dict(receipt['target'], **{key: receipt['target'][key] ^ (1 << 20)}), TOKEN)

    def observe(self, **changes):
        first = {'8': raw(), '9': raw(len=8, high_water=8, sent=12, received=4, dropped=1)}
        args = dict(first=first, second=first.copy(), core_before=CORE.copy(), core_after=CORE.copy(),
                    borrow_before=b'\0'*4, borrow_after=b'\0'*4)
        args.update(changes)
        return c.halted_channels(**args)

    def test_double_halted_unborrowed_snapshot(self):
        result = self.observe()
        self.assertEqual((result['9']['len'], result['9']['dropped']), (8, 1))

    def test_running_handler_reset_lockup_critical_snapshots_rejected(self):
        for side in ('core_before', 'core_after'):
            for key, value in (('dhcsr', 0), ('dhcsr', (1 << 17) | (1 << 25)),
                    ('dhcsr', (1 << 17) | (1 << 19)), ('xpsr', (1 << 24) | 15),
                    ('xpsr', 0), ('primask', 1), ('basepri', 32), ('faultmask', 1)):
                with self.subTest(side=side, key=key, value=value), self.assertRaises(ValueError):
                    self.observe(**{side: dict(CORE, **{key: value})})
        with self.assertRaises(ValueError):
            self.observe(core_after=dict(CORE, xpsr=(1 << 24) | (1 << 30)))

    def test_borrowed_short_or_changed_owner_rejected(self):
        for side in ('borrow_before', 'borrow_after'):
            for value in (b'', b'\0'*3, b'\xff'*4, bytearray(4)):
                with self.subTest(side=side, value=value), self.assertRaises(ValueError):
                    self.observe(**{side: value})

    def test_torn_missing_unconfigured_or_saturated_channel_rejected(self):
        for value in ({'8': raw()}, {'8': raw(), '9': raw()}, {'8': raw(), '9': raw(mailbox=2)}):
            with self.subTest(value=value), self.assertRaises(ValueError):
                self.observe(second=value)
        for name, value in (('depth', 9), ('max_payload', 513), ('head', 8), ('len', 9),
                ('high_water', 9), ('sent', 1), ('received', 1), ('saturated', 1),
                ('mailbox', 1), ('sent', 0xffffffff), ('dropped', 0xffffffff)):
            with self.subTest(name=name), self.assertRaises(ValueError):
                c.channel(raw(**{name: value}))
        for value in (raw()[:-1], raw()+b'\0', bytearray(raw())):
            with self.subTest(value=value), self.assertRaises(ValueError):
                c.channel(value)

    def test_real_drop_delta_requires_full_queue_and_reliable_conservation(self):
        before = {'8': c.channel(raw()), '9': c.channel(raw())}
        blocked = self.observe()
        self.assertEqual(c.saturation_delta(before, blocked)['diagnostic_drop_delta'], 1)
        self.assertFalse(c.saturation_delta(before, blocked)['hardware_verified'])
        for slot, key, value in (('8', 'dropped', 1), ('9', 'dropped', 0), ('9', 'dropped', 0.5),
                                ('9', 'len', 7), ('9', 'sent', 0xffffffff)):
            bad = deepcopy(blocked)
            bad[slot][key] = value
            with self.subTest(slot=slot, key=key), self.assertRaises(ValueError):
                c.saturation_delta(before, bad)
        before['9'] = c.channel(raw(sent=20, received=20, high_water=8, dropped=2))
        with self.assertRaises(ValueError):
            c.saturation_delta(before, blocked)

    def tcl_snapshot(self, *, borrowed=0, core=None, corrupt=False, short=False):
        interpreter = tkinter.Tcl()
        calls = []
        memory = {0x20000614: raw(), 0x20000640: raw(len=8, high_water=8, sent=8, dropped=1)}
        core = core or CORE
        seen = {}
        def read(address, width, count):
            at, count = int(address, 0), int(count)
            self.assertEqual(width, '32')
            calls.append((at, count))
            if at == 0xe000edf0:
                self.assertEqual(count, 1)
                return (core['dhcsr'],)
            if at == 0x20000404:
                self.assertEqual(count, 1)
                return (borrowed,)
            self.assertEqual(count, 11)
            self.assertIn(at, memory)
            seen[at] = seen.get(at, 0)+1
            data = memory[at]
            if corrupt and at == 0x20000640 and seen[at] == 2:
                data = raw(len=8, high_water=8, sent=8, dropped=2)
            words = struct.unpack('<11I', data)
            return words[:-1] if short else words
        def registers(*args):
            self.assertEqual(args, ('-force', 'xPSR primask basepri faultmask'))
            return ('xPSR', core['xpsr'], 'primask', core['primask'],
                    'basepri', core['basepri'], 'faultmask', core['faultmask'])
        interpreter.createcommand('read_memory', read)
        interpreter.createcommand('get_reg', registers)
        text = interpreter.eval(c.snapshot_script(c.geometry(ELF)))
        return text, calls

    def test_real_tcl_fixed_reads_and_python_decode_agree(self):
        text, calls = self.tcl_snapshot()
        self.assertEqual(c.parse_snapshot(text)['9']['dropped'], 1)
        self.assertEqual(calls, [(0xe000edf0, 1), (0x20000404, 1), (0x20000614, 11),
            (0x20000640, 11), (0x20000614, 11), (0x20000640, 11), (0x20000404, 1), (0xe000edf0, 1)])
        # No DR/SR/MMIO writes, halt/resume or following a runtime pointer.
        self.assertNotIn(0x40004404, [address for address, _ in calls])

    def test_real_tcl_refuses_running_borrowed_or_short_data(self):
        for options in (dict(borrowed=0xffffffff), dict(short=True),
                dict(core=dict(CORE, dhcsr=0)), dict(core=dict(CORE, basepri=32)),
                dict(core=dict(CORE, xpsr=(1 << 24) | 15))):
            with self.subTest(options=options), self.assertRaises(tkinter.TclError):
                self.tcl_snapshot(**options)

    def test_real_tcl_torn_data_not_accepted(self):
        text, _ = self.tcl_snapshot(corrupt=True)
        with self.assertRaises(ValueError):
            c.parse_snapshot(text)

    def test_fixed_command_rejects_layout_substitution(self):
        layout = c.geometry(ELF)
        for key, value in (('borrow_address', 0x40004404), ('stride', 48), ('elf_sha256', '0'*64),
                           ('slot_addresses', {'8': 0x20000614, '9': 0x40004404})):
            with self.subTest(key=key), self.assertRaises(ValueError):
                c.snapshot_script(dict(layout, **{key: value}))

    def test_transcript_missing_duplicate_forged_or_reordered_receipts(self):
        text, _ = self.tcl_snapshot()
        lines = text.splitlines()
        mutations = [lines[:-1], lines+lines, lines[:2]+[lines[1]]+lines[3:],
                     lines[:3]+[lines[4], lines[3]]+lines[5:]]
        for index in range(1, 9):
            mutations.append(lines[:index]+lines[index+1:])
        for damaged in mutations:
            with self.subTest(damaged=damaged), self.assertRaises(ValueError):
                c.parse_snapshot('\n'.join(damaged))
        for value in ('-1', '4294967296', '00', 'true', '1.0', '[exec anything]', '0x100000000'):
            damaged = text.replace('CTS_BORROW_AFTER=0', 'CTS_BORROW_AFTER='+value)
            with self.subTest(value=value), self.assertRaises(ValueError):
                c.parse_snapshot(damaged)


def main():
    run = ROOT/'runs/reference-cts-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(Tests)
    with (run/'tests.log').open('x', encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream, verbosity=2).run(suite)
    names = {'scripts/lib/reference_cts.py', 'scripts/test/run_reference_cts_tests.py',
             'scripts/lib/app_isolation_image.py', 'scripts/lib/app_isolation_observation.py',
             'scripts/lib/reference_backpressure.py', 'scripts/lib/reference_backpressure_event.py',
             'scripts/lib/timing_calibration.py', 'scripts/lib/timing_calibration_image.py',
             'runs/mpu-n22-cts-design/20261110-v1/layout.json'}
    for module in tuple(sys.modules.values()):
        source = getattr(module, '__file__', None)
        if source:
            path = Path(source).resolve()
            if path.is_relative_to(ROOT/'scripts') and path.suffix == '.py':
                names.add(path.relative_to(ROOT).as_posix())
    inputs = {name: hashlib.sha256((ROOT/name).read_bytes()).hexdigest().upper() for name in sorted(names)}
    inputs[(BUILD/'CortexOS.elf').relative_to(ROOT).as_posix()] = c.ELF_SHA256
    payload = dict(passed=result.wasSuccessful(), tests=result.testsRun, errors=len(result.errors),
        failures=len(result.failures), status_combinations=1024, arrival_combinations=3072,
        python=sys.version, imported_local_sources=len(names),
        inputs=inputs, hardware_access=False, CPU_runs=0, synthetic_only=True,
        hardware_entry_ready=False, complete_goal=False, finished_utc=datetime.now(timezone.utc).isoformat())
    with (run/'result.json').open('x', encoding='utf-8') as stream:
        json.dump(payload, stream, indent=2)
    print(json.dumps({k: v for k, v in payload.items() if k != 'inputs'}, indent=2))
    print('Artifacts:', run)
    return 0 if result.wasSuccessful() else 1


if __name__ == '__main__':
    raise SystemExit(main())
