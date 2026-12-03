"""Execute the running-CTS transaction against synthetic registers only."""
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
import tkinter
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import timing_metrics_cts as live

RUN = ROOT/'runs/timing-cts-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
TOKEN = '1'*32
ORIGINAL = dict(moder=0xa80000a0, pupdr=0x64000000, afrl=0x7700, cr3=1,
    otyper=0, lckr=0, exti_imr=0, exti_emr=0, exti_rtsr=0, exti_ftsr=0,
    cr1=0x202c, cr2=0, sr=0xc0)


class Target:
    def __init__(self, folder, image=live.IMAGE):
        self.image = image
        self.folder, self.owner = folder, folder/'metrics-cts.owned'
        self.query = dict(registers=ORIGINAL.copy(), debug=dict(dhcsr=0, freeze=0, fpb=0x260, cfsr=0, hfsr=0), comparators=[0]*6)
        self.memory = {live.old.REGISTERS[n]: v for n, v in self.query['registers'].items()}
        self.memory.update({live.old.DEBUG[n]: v for n, v in self.query['debug'].items()})
        self.memory[0x40020010] = 1
        self.calls, self.fail_at, self.lose_ack, self.inject_after = [], None, False, None
        self.writes = 0
        self.interpreter = tkinter.Tcl()
        self.interpreter.createcommand('read_memory', self.read)
        self.interpreter.createcommand('mww', self.write)

    def read(self, address, width, count):
        address, count = int(address, 0), int(count)
        self.calls.append(('read', address, count))
        if width != '32': raise tkinter.TclError('fixed 32-bit reads only')
        if address == 0xe0002008 and count == 6:
            return tuple('0x%08X' % word for word in self.query['comparators'])
        if count != 1 or address not in self.memory: raise tkinter.TclError('unapproved read')
        return ('0x%08X' % self.memory[address],)

    def write(self, address, value):
        address, value = int(address, 0), int(value, 0)
        self.calls.append(('write', address, value))
        expected = live.owner_text(self.query, TOKEN, self.image)+'\n'
        if not self.owner.is_file() or self.owner.read_text(encoding='ascii') != expected:
            raise tkinter.TclError('missing durable owner')
        allowed = {live.old.REGISTERS[n] for n in ('moder', 'pupdr', 'afrl', 'cr3', 'sr')}
        if address not in allowed: raise tkinter.TclError('unapproved write')
        self.writes += 1
        fails = self.writes == self.fail_at
        if fails and not self.lose_ack: raise tkinter.TclError('synthetic write refused')
        if address == live.old.REGISTERS['sr']:
            if value != 0x160: raise tkinter.TclError('selective CTS clear only')
            self.memory[address] &= value | ~0x360
        else:
            self.memory[address] = value
        if self.inject_after is not None: self.inject_after(self)
        if fails: raise tkinter.TclError('synthetic write committed but ack lost')
        return ''

    def evaluate(self, name, script):
        (self.folder/(name+'.tcl')).write_text(script, encoding='ascii')
        try: result = self.interpreter.eval(script)
        except tkinter.TclError as error:
            (self.folder/(name+'.error.txt')).write_text(str(error), encoding='utf-8')
            raise
        (self.folder/(name+'.response.txt')).write_text(result, encoding='ascii')
        return result

    def arm(self): return self.evaluate('arm', live.arm_script(self.query, TOKEN, self.owner, self.image))
    def restore(self): return self.evaluate('restore', live.restore_script(self.query, TOKEN, self.owner, self.image))


class Tests(unittest.TestCase):
    def test_native_reference_image_has_separate_exact_ownership(self):
        folder=self.folder/'native-reference';folder.mkdir()
        target=Target(folder,live.IRQ_IMAGE)
        self.assertNotIn(live.IRQ_IMAGE,live.IMAGES)
        armed=target.arm()
        live.validate_receipt(armed,target.query,TOKEN,'armed',live.IRQ_IMAGE)
        for image in live.IMAGES:
            with self.assertRaises(ValueError):
                live.validate_receipt(armed,target.query,TOKEN,'armed',image)
            count=target.writes
            with self.assertRaises(tkinter.TclError):
                target.evaluate('wrong-'+image[:8],live.restore_script(target.query,TOKEN,target.owner,image))
            self.assertEqual(target.writes,count)
        live.validate_receipt(target.restore(),target.query,TOKEN,'restored',live.IRQ_IMAGE)
        self.restored(target)

    def test_startup_image_receipts_reject_both_older_images(self):
        folder = self.folder/'startup'
        folder.mkdir()
        target = Target(folder, live.STARTUP_IMAGE)
        armed = target.arm()
        live.validate_receipt(armed, target.query, TOKEN, 'armed', live.STARTUP_IMAGE)
        for image in (live.IMAGE, live.PUBLICATION_IMAGE):
            with self.assertRaises(ValueError): live.validate_receipt(armed, target.query, TOKEN, 'armed', image)
            count = target.writes
            with self.assertRaises(tkinter.TclError):
                target.evaluate('wrong-'+image[:8], live.restore_script(target.query, TOKEN, target.owner, image))
            self.assertEqual(target.writes, count)
        live.validate_receipt(target.restore(), target.query, TOKEN, 'restored', live.STARTUP_IMAGE)
        self.restored(target)
        elf = ROOT/'runs/build/20261115_191057_3996b0_f411-nucleo_release_protected-reference-timing/CortexOS.elf'
        self.assertEqual(hashlib.sha256(elf.read_bytes()).hexdigest().upper(), live.STARTUP_IMAGE)

    def test_publication_image_journal_and_receipts_are_not_interchangeable(self):
        folder = self.folder/'publication'
        folder.mkdir()
        target = Target(folder, live.PUBLICATION_IMAGE)
        armed = target.arm()
        live.validate_receipt(armed, target.query, TOKEN, 'armed', live.PUBLICATION_IMAGE)
        with self.assertRaises(ValueError): live.validate_receipt(armed, target.query, TOKEN, 'armed', live.IMAGE)
        count = target.writes
        with self.assertRaises(tkinter.TclError):
            target.evaluate('wrong-image', live.restore_script(target.query, TOKEN, target.owner, live.IMAGE))
        self.assertEqual(target.writes, count)
        live.validate_receipt(target.restore(), target.query, TOKEN, 'restored', live.PUBLICATION_IMAGE)
        self.restored(target)
        elf = ROOT/'runs/build/20261114_035306_d5a678_f411-nucleo_release_protected-reference-timing/CortexOS.elf'
        self.assertEqual(hashlib.sha256(elf.read_bytes()).hexdigest().upper(), live.PUBLICATION_IMAGE)

    def setUp(self):
        self.folder = RUN/self._testMethodName
        self.folder.mkdir()

    def target(self, name='case'):
        folder = self.folder/name
        folder.mkdir()
        return Target(folder)

    def restored(self, target):
        for name in live.c.MASKS:
            self.assertEqual(target.memory[live.old.REGISTERS[name]], target.query['registers'][name])
        for name, address in live.old.DEBUG.items():
            self.assertEqual(target.memory[address], target.query['debug'][name])
        self.assertTrue(target.owner.is_file())

    def test_query_and_both_transactions_with_no_core_access(self):
        target = self.target()
        self.assertEqual(live.parse_query(target.evaluate('query', live.query_script())), target.query)
        live.validate_receipt(target.arm(), target.query, TOKEN, 'armed')
        self.assertEqual(target.memory[0x40004414], 0x201)
        target.memory[0x40004400] |= 0x200
        live.validate_receipt(target.restore(), target.query, TOKEN, 'restored')
        self.restored(target)
        self.assertEqual([row[1] for row in target.calls if row[0] == 'write'],
                         [0x4002000c, 0x40020020, 0x40020000, 0x40004414,
                          0x40004414, 0x40004400, 0x40020000, 0x4002000c, 0x40020020])
        self.assertTrue(target.memory[0x40004400] & 0xc0 == 0xc0)

    def test_every_arm_write_failure_and_lost_ack_restores(self):
        for lost in (False, True):
            for at in range(1, 5):
                target = self.target('%s-%s' % (lost, at))
                target.fail_at, target.lose_ack = at, lost
                with self.assertRaisesRegex(tkinter.TclError, 'owned CTS fields restored'): target.arm()
                self.restored(target)

    def test_low_cts_is_rejected_and_owned_fields_restored(self):
        target = self.target()
        target.memory[0x40020010] = 0
        with self.assertRaisesRegex(tkinter.TclError, 'CTS pin is not high.*owned CTS fields restored'): target.arm()
        self.restored(target)

    def test_arm_cannot_reuse_a_journal(self):
        target = self.target()
        target.arm()
        count = target.writes
        with self.assertRaises(tkinter.TclError): target.arm()
        self.assertEqual(target.writes, count)
        target.restore()
        self.restored(target)

    def test_unowned_target_or_partial_configuration_cannot_be_claimed(self):
        for name, mask in live.c.MASKS.items():
            target = self.target(name)
            address = live.old.REGISTERS[name]
            target.memory[address] = (target.memory[address] & ~mask) | live.c.BITS[name]
            with self.assertRaisesRegex(tkinter.TclError, 'changed before arm'): target.arm()
            self.assertEqual(target.writes, 0)
            self.assertFalse(target.owner.exists())
        target = self.target('status')
        target.memory[0x40004400] |= 0x200
        with self.assertRaisesRegex(tkinter.TclError, 'status changed before arm'): target.arm()
        self.assertEqual(target.writes, 0)

    def test_unowned_configuration_is_never_overwritten_during_cleanup(self):
        target = self.target()
        def foreign(t):
            if t.writes == 2: t.memory[0x40004414] = 0x4001
        target.inject_after = foreign
        with self.assertRaisesRegex(tkinter.TclError, 'cleanup unverified'): target.arm()
        self.assertEqual(target.writes, 2)
        self.assertEqual(target.memory[0x40004414], 0x4001)
        self.assertTrue(target.owner.exists())

    def test_live_halt_fault_freeze_breakpoint_and_mode_change_refuse_before_writes(self):
        changes = [(0xe000edf0, 1 << bit) for bit in (17, 19, 25)]
        changes += [(0xe0042008, 0x1800), (0xe000ed28, 1), (0xe000ed2c, 1),
                    (0xe0002000, 0x261), (0x4000440c, 0x202d), (0x40004400, 0xc1),
                    (0x4002001c, 1), (0x40013c00, 1), (0x40020000, 0xa80000a4)]
        for index, (address, value) in enumerate(changes):
            target = self.target(str(index))
            target.memory[address] = value
            with self.assertRaises(tkinter.TclError): target.arm()
            self.assertEqual(target.writes, 0)
            self.assertFalse(target.owner.exists())
        target = self.target('comparator')
        target.query['comparators'][3] = 1
        with self.assertRaises(ValueError): target.arm()
        self.assertEqual(target.writes, 0)

    def test_restore_rejects_foreign_journal_and_configuration(self):
        for kind in ('journal', 'field', 'freeze'):
            target = self.target(kind)
            target.arm()
            if kind == 'journal': target.owner.write_text('foreign\n', encoding='ascii')
            elif kind == 'field': target.memory[0x40020000] ^= 4
            else: target.memory[0xe0042008] = 0x1800
            count = target.writes
            with self.assertRaises(tkinter.TclError): target.restore()
            self.assertEqual(target.writes, count)

    def test_each_restore_write_failure_is_not_reported_as_restored(self):
        for lost in (False, True):
            for at in range(1, 6):
                target = self.target('%s-%s' % (lost, at))
                target.arm()
                target.fail_at, target.lose_ack = target.writes+at, lost
                with self.assertRaises(tkinter.TclError): target.restore()
                self.assertEqual(target.writes, target.fail_at)
                self.assertTrue(target.owner.exists())
                # No success receipt or implicit retry follows the failure.
                self.assertFalse((target.folder/'restore.response.txt').exists())

    def test_static_query_modes_and_word_types_rejected(self):
        target = self.target()
        changes = [('moder', 3), ('pupdr', 1), ('afrl', 7), ('cr3', 0x201),
                   ('otyper', 1), ('lckr', 1), ('exti_imr', 1), ('exti_emr', 1),
                   ('exti_rtsr', 1), ('exti_ftsr', 1), ('cr1', 0x202d), ('cr2', 1), ('sr', 0x2c0)]
        for name, value in changes:
            query = deepcopy(target.query)
            query['registers'][name] = value
            with self.subTest(field=name), self.assertRaises(ValueError): live.validate_query(query)
        for value in (-1, 1 << 32, True, '0'):
            query = deepcopy(target.query)
            query['registers']['moder'] = value
            with self.assertRaises(ValueError): live.validate_query(query)
        query = deepcopy(target.query)
        del query['registers']['sr']
        with self.assertRaises(ValueError): live.validate_query(query)
        for comparators in ([False]*6, [0]*5, [0]*5+[1], ('0',)*6):
            query = deepcopy(target.query)
            query['comparators'] = comparators
            with self.assertRaises(ValueError): live.validate_query(query)

    def test_current_measurement_binding_and_frozen_goals(self):
        elf = ROOT/'runs/build/20261113_200910_710459_f411-nucleo_release_protected-reference-timing/CortexOS.elf'
        self.assertEqual(hashlib.sha256(elf.read_bytes()).hexdigest().upper(), live.IMAGE)
        for name, digest in (
            ('docs/dev/MPU_IMPLEMENTATION_TODO.md', 'AAC6FDF5AB667808B582E00A122D1A7C8C75138DE1B732078CDDF7A6A0AA8885'),
            ('docs/dev/MPU_NATIVE_ARCHITECTURE.md', '24F5FF02A0FCB9CA506AF9C344BC78F34AA05F304B32C2A1D4802B0BE62227AC')):
            self.assertEqual(hashlib.sha256((ROOT/name).read_bytes()).hexdigest().upper(), digest)

    def test_ordinary_debug_unknown_images_and_escaped_paths_rejected(self):
        target = self.target()
        for digest in (live.c.ELF_SHA256, 'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303',
                       'E583F7BA94DB0CB51C335FE1EC4F9E638D1408F95CA60B7E5E6579AE88AAD0A0',
                       '0091299B610C4250D6E8073E4DB1ACBE36C568D7C66CCAEAD258BFE79F9001EC', '0'*64):
            with self.assertRaises(ValueError): live.arm_script(target.query, TOKEN, target.owner, digest)
        for token in ('', '1'*31, 'A'*32, '1'*32+'\n'):
            with self.assertRaises(ValueError): live.arm_script(target.query, token, target.owner)
        for path in (ROOT/'metrics-cts.owned', self.folder/'foreign.owned', self.folder/'{unsafe}'/'metrics-cts.owned'):
            with self.assertRaises(ValueError): live.arm_script(target.query, TOKEN, path)

    def test_missing_duplicate_reordered_and_forged_receipts_rejected(self):
        target = self.target()
        query = target.evaluate('query', live.query_script())
        lines = query.splitlines()
        for text in ('', query+'\n'+query, '\n'.join(lines[:-1]),
                     '\n'.join([*lines[:1], lines[2], lines[1], *lines[3:]]), query.replace('CTS_QUERY_sr=', 'UNKNOWN=')):
            with self.assertRaises(ValueError): live.parse_query(text)
        armed = target.arm()
        for text in ('', armed+'\n'+armed, armed.replace(live.IMAGE, '0'*64), armed.replace(TOKEN, '2'*32)):
            with self.assertRaises(ValueError): live.validate_receipt(text, target.query, TOKEN, 'armed')
        with self.assertRaises(ValueError): live.validate_receipt(armed, target.query, TOKEN, 'restored')
        with self.assertRaises(ValueError): live.validate_receipt(armed, target.query, TOKEN, 'passed')
        target.restore()

    def test_alternate_txe_interrupt_and_error_interrupt_do_not_change_owned_bits(self):
        for eie in (0, 1):
            for fpb in (0x260, 0x261):
                target = self.target('%s-%s' % (eie, fpb))
                target.query['registers']['cr3'] = eie
                target.query['debug']['fpb'] = fpb
                target.memory[0x40004414] = eie
                target.memory[0xe0002000] = fpb
                target.memory[0x4000440c] |= 0x80
                target.arm()
                target.memory[0x4000440c] &= ~0x80
                target.restore()
                self.restored(target)

    def test_exact_tcl_on_openocd_without_any_interface_or_init(self):
        tool = Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe')
        self.assertEqual(hashlib.sha256(tool.read_bytes()).hexdigest().upper(),
                         '8E0EFE3B28FBFC20D0148A1FDB007838A097B19D208FBC3065EEA0B2700DD17F')
        target = self.target()
        fixture = r'''
proc read_memory {address width count} {
    global mem
    set address [expr {$address+0}]
    if {$width != 32} {error {Synthetic 32-bit reads only}}
    if {$address == 0xE0002008 && $count == 6} {return {0x0 0x00 0 0 0 0}}
    if {$count != 1 || ![info exists mem($address)]} {error {Unapproved synthetic read}}
    return [list [format {0x%08X} $mem($address)]]
}
proc mww {address value} {
    global mem
    live_journal
    set address [expr {$address+0}]
    if {$address == 0x40004400 && $value == 0x160} {
        set mem($address) [expr {$mem($address) & ($value | ~0x360)}]
    } elseif {$address == 0x40020000 || $address == 0x4002000C || $address == 0x40020020 || $address == 0x40004414} {
        set mem($address) $value
    } else {error {Unapproved synthetic write}}
}
'''
        script = 'noinit\ngdb_port disabled\ntelnet_port disabled\ntcl_port disabled\n'
        script += 'array set mem {'+' '.join('%d 0x%08X' % pair for pair in target.memory.items())+'}\n'+fixture
        script += live.arm_script(target.query, TOKEN, target.owner)+'\nputs $live_receipt\n'
        script += live.restore_script(target.query, TOKEN, target.owner)+'\nputs $live_receipt\nshutdown\n'
        config = target.folder/'no-interface.tcl'
        config.write_text(script, encoding='ascii')
        result = subprocess.run([str(tool), '-f', str(config)], capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
        (target.folder/'stdout.log').write_bytes(result.stdout)
        (target.folder/'stderr.log').write_bytes(result.stderr)
        text = (result.stdout+b'\n'+result.stderr).decode('ascii')
        self.assertEqual(result.returncode, 0, text)
        for phase in ('armed', 'restored'):
            lines = [line for line in text.splitlines() if line.startswith('METRICS_CTS_'+phase.upper()+'|')]
            self.assertEqual(len(lines), 1, text)
            live.validate_receipt(lines[0], target.query, TOKEN, phase)


def main():
    RUN.mkdir(parents=True)
    files = {Path(__file__)}
    for module in tuple(sys.modules.values()):
        source = getattr(module, '__file__', None)
        if source:
            path = Path(source).resolve()
            if path.is_relative_to(ROOT/'scripts') and path.suffix == '.py': files.add(path)
    files.update(ROOT/name for name in (
        'docs/dev/MPU_IMPLEMENTATION_TODO.md', 'docs/dev/MPU_NATIVE_ARCHITECTURE.md',
        'src/bsp/f411_nucleo.rs', 'src/health_worker.rs', 'src/task/channel.rs'))
    inputs = {}
    for path in files:
        name = path.resolve().relative_to(ROOT).as_posix()
        data = path.read_bytes()
        inputs[name] = hashlib.sha256(data).hexdigest().upper()
        destination = RUN/'inputs'/name
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
    output = io.StringIO()
    tests = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    (RUN/'tests.log').write_text(output.getvalue(), encoding='utf-8')
    print(output.getvalue(), end='')
    tool = Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe')
    elf = ROOT/'runs/build/20261113_200910_710459_f411-nucleo_release_protected-reference-timing/CortexOS.elf'
    result = dict(status='passed' if tests.wasSuccessful() else 'failed', tests=tests.testsRun,
                  failures=len(tests.failures), errors=len(tests.errors), inputs=inputs,
                  executable_sha256=hashlib.sha256(Path(sys.executable).read_bytes()).hexdigest().upper(),
                  openocd_sha256=hashlib.sha256(tool.read_bytes()).hexdigest().upper(),
                  measurement_elf=dict(path=elf.relative_to(ROOT).as_posix(), sha256=hashlib.sha256(elf.read_bytes()).hexdigest().upper()),
                  hardware_access=False, qemu_executions=0, hardware_entry_ready=False,
                  timing_performance_accepted=False, complete_goal=False,
                  finished_utc=datetime.now(timezone.utc).isoformat())
    (RUN/'result.json').write_text(json.dumps(result, indent=2)+'\n', encoding='utf-8')
    print(json.dumps({k: v for k, v in result.items() if k != 'inputs'}, indent=2))
    print('Artifacts:', RUN)
    return 0 if tests.wasSuccessful() else 1


if __name__ == '__main__':
    raise SystemExit(main())
