"""Execute fixed CTS Tcl against synthetic registers, never a device."""
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import sys
import tkinter
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import reference_cts as c
import reference_cts_transaction as t

RUN = ROOT/'runs/reference-cts-transaction-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
BUILD = ROOT/'runs/build/20261103_183708_d6db81_f411-nucleo_release_protected-reference'
LAYOUT = c.geometry((BUILD/'CortexOS.elf').read_bytes())
TOKEN = '1'*32
ORIGINAL = dict(moder=0xa80000a0, pupdr=0x64000000, afrl=0x00007700, cr3=1,
    otyper=0, lckr=0, exti_imr=0, exti_emr=0, exti_rtsr=0, exti_ftsr=0,
    cr1=0x202c, cr2=0, sr=0xc0)


def channel(**changes):
    values = dict(depth=8, max_payload=512, head=0, len=0, high_water=0,
                  sent=0, received=0, dropped=0, saturated=0, mailbox=0)
    values.update(changes)
    data = bytearray(44)
    for name, value in values.items():
        at, width = c.FIELDS[name]
        data[at:at+width] = value.to_bytes(width, 'little')
    return struct.unpack('<11I', data)


class Target:
    def __init__(self, folder, site=t.IDLE_SITE):
        self.folder = folder
        self.owner = folder/'cts.owned'
        self.registers = ORIGINAL.copy()
        self.debug = dict(dhcsr=0, freeze=0, fpb=0x260, cfsr=0, hfsr=0)
        self.comparators = (0,)*6
        self.channels = {0x20000614: channel(), 0x20000640: channel()}
        self.borrow = 0
        self.xpsr = 1 << 24
        self.basepri = 0
        self.tick = 100000
        self.calls = []
        self.write_count = 0
        self.fail_write = None
        self.failed_once = False
        self.idr = 1
        self.pc = site
        self.comparator = (site & 0x1ffffffc) | 0x80000001
        self.timeout = False
        self.initial_fpb = self.debug['fpb']
        self.original = self.registers.copy()
        self.interpreter = tkinter.Tcl()
        for name, callback in (('read_memory', self.read), ('mww', self.write), ('halt', self.halt),
                ('resume', self.resume), ('wait_halt', self.wait_halt), ('get_reg', self.get_reg)):
            self.interpreter.createcommand(name, callback)

    def read(self, address, width, count):
        at, count = int(address, 0), int(count)
        if width != '32':
            raise tkinter.TclError('32-bit only')
        self.calls.append(('read', at, count))
        if at == 0xe0002008:
            if count != 6:
                raise tkinter.TclError('fixed FPB read only')
            return self.comparators
        if at in self.channels:
            if count != 11 or not self.debug['dhcsr'] & (1 << 17):
                raise tkinter.TclError('fixed halted channel read only')
            return self.channels[at]
        if count != 1:
            raise tkinter.TclError('fixed scalar only')
        for name, location in t.REGISTERS.items():
            if at == location:
                return (self.registers[name],)
        for name, location in t.DEBUG.items():
            if at == location:
                return (self.debug[name],)
        if at == 0x20000404:
            return (self.borrow,)
        if at == t.TICKS:
            return (self.tick,)
        if at == 0x40020010:
            return (self.idr,)
        raise tkinter.TclError('unapproved read address')

    def write(self, address, value):
        at, value = int(address, 0), int(value, 0)
        if not self.owner.is_file() or not self.owner.read_text(encoding='ascii').startswith('reference-cts-owned-v2|'+TOKEN+'|'):
            raise tkinter.TclError('durable ownership must precede every write')
        self.write_count += 1
        self.calls.append(('write', at, value))
        if self.write_count == self.fail_write and not self.failed_once:
            self.failed_once = True
            raise tkinter.TclError('one-shot synthetic write failure')
        if at == 0xe0042008 and value in (0, 0x1800):
            self.debug['freeze'] = value
            return ''
        if at == 0xe0002000 and value in (2, 3):
            self.debug['fpb'] = (self.debug['fpb'] & ~1) | (value & 1)
            return ''
        if at == 0xe0002008 and value in (0, self.comparator):
            if any(self.comparators[1:]):
                raise tkinter.TclError('foreign comparator slot')
            self.comparators = (value, 0, 0, 0, 0, 0)
            return ''
        if at == 0x40004400:
            if value != 0x160:
                raise tkinter.TclError('only CTS selective clear permitted')
            rc_w0 = 0x360
            self.registers['sr'] = (self.registers['sr'] & ~rc_w0) | (self.registers['sr'] & value & rc_w0)
            return ''
        for name in c.MASKS:
            if t.REGISTERS[name] == at:
                target = (self.original[name] & ~c.MASKS[name]) | c.BITS[name]
                if value not in (self.original[name], target):
                    raise tkinter.TclError('unowned field write')
                self.registers[name] = value
                return ''
        raise tkinter.TclError('unapproved write address')

    def halt(self):
        self.calls.append(('halt',))
        if self.debug['freeze'] != 0x1800:
            raise tkinter.TclError('freeze watchdog before owned halt')
        self.debug['dhcsr'] |= 1 << 17
        return ''

    def wait_halt(self, timeout):
        if timeout != '1000':
            raise tkinter.TclError('invalid halt wait')
        if not self.debug['dhcsr'] & (1 << 17):
            if self.timeout or self.comparators != (self.comparator, 0, 0, 0, 0, 0):
                raise tkinter.TclError('synthetic breakpoint timeout')
            self.debug['dhcsr'] |= 1 << 17
        return ''

    def resume(self):
        self.calls.append(('resume',))
        if self.debug['freeze'] != 0:
            raise tkinter.TclError('unfreeze before resume')
        if any(self.comparators) or self.debug['fpb'] != self.initial_fpb:
            raise tkinter.TclError('restore FPB before resume')
        self.debug['dhcsr'] &= ~(1 << 17)
        return ''

    def get_reg(self, *args):
        if args == ('-force', 'pc'):
            return ('pc', self.pc)
        if args != ('-force', 'xPSR primask basepri faultmask'):
            raise tkinter.TclError('fixed register read only')
        return ('xPSR', self.xpsr, 'primask', 0, 'basepri', self.basepri, 'faultmask', 0)

    def evaluate(self, name, script):
        with (self.folder/(name+'.tcl')).open('x', encoding='ascii') as stream:
            stream.write(script)
        try:
            result = self.interpreter.eval(script)
        except tkinter.TclError as error:
            (self.folder/(name+'.error.txt')).write_text(str(error), encoding='utf-8')
            raise
        else:
            (self.folder/(name+'.transcript.txt')).write_text(result, encoding='ascii')
            return result

    def query(self):
        self.initial_fpb = self.debug['fpb']
        self.original = self.registers.copy()
        return t.parse_query(self.evaluate('query', t.query_script()))

    def held(self):
        self.tick += 30000
        self.registers['sr'] = 0x240
        self.channels[0x20000640] = channel(len=8, high_water=8, sent=8, dropped=7)


class Tests(unittest.TestCase):
    def setUp(self):
        self.folder = RUN/self._testMethodName
        self.folder.mkdir()

    def target(self, name='case'):
        folder = self.folder/name
        folder.mkdir()
        return Target(folder)

    def assert_restored(self, target):
        self.assertEqual({n: target.registers[n] for n in c.MASKS}, {n: target.original[n] for n in c.MASKS})
        self.assertEqual(target.debug['fpb'], target.initial_fpb)
        self.assertEqual((target.debug['freeze'], target.debug['dhcsr']), (0, 0))
        self.assertEqual(target.comparators, (0,)*6)
        self.assertFalse(target.registers['sr'] & c.CTS_FLAG)

    def test_actual_tcl_query_arm_hold_finish_and_restore(self):
        target = self.target()
        query = target.query()
        armed = t.parse_phase(target.evaluate('arm', t.arm_script(query, TOKEN, target.owner, LAYOUT)), 'arm')
        self.assertEqual(armed['tick'], 100000)
        self.assertEqual(target.debug['dhcsr'], 0)
        self.assertEqual(target.debug['freeze'], 0)
        self.assertEqual(target.registers['cr3'], 0x201)
        target.held()
        finished = t.parse_phase(target.evaluate('finish', t.finish_script(query, TOKEN, target.owner, LAYOUT)), 'finish')
        self.assertEqual(finished['tick']-armed['tick'], 30000)
        self.assertEqual(c.saturation_delta(armed['channels'], finished['channels'])['diagnostic_drop_delta'], 7)
        self.assert_restored(target)
        writes = [(row[1], row[2]) for row in target.calls if row[0] == 'write']
        self.assertNotIn(0x40004404, [address for address, _ in writes])
        self.assertEqual([address for address, _ in writes[-6:]],
            [0x40004414, 0x40004400, 0x40020000, 0x4002000c, 0x40020020, 0xe0042008])

    def test_exact_idle_site_comes_from_actual_elf(self):
        data = (BUILD/'CortexOS.elf').read_bytes()
        site = t.idle_geometry(data)
        self.assertEqual((site['pc'], site['shared_wfi_pc'], site['comparator'], site['wait_ms']),
                         (0x080140ee, 0x08018e0c, 0x880140ed, 1000))
        with self.assertRaises(ValueError):
            t.idle_geometry(data+b'\0')

    def test_timeout_or_wrong_pc_fails_without_retry_and_cleans_owned_comparator(self):
        for kind in ('timeout', 'wrong-pc'):
            target = self.target(kind)
            query = target.query()
            target.timeout = kind == 'timeout'
            if kind == 'wrong-pc': target.pc += 2
            text = target.evaluate('missed', t.arm_script(query, TOKEN, target.owner, LAYOUT))
            self.assertIn('CTS_STATUS=failed', text)
            self.assertIn('CTS_CLEANUP=restored-resumed', text)
            self.assert_restored(target)
            self.assertEqual(sum(row[0] == 'write' and row[1:] == (0xe0002008, t.IDLE_COMPARATOR)
                                 for row in target.calls), 1)
            self.assertFalse(any(row[0] == 'write' and row[1] in (0x40020000, 0x4002000c, 0x40020020)
                                 and row[2] != target.original[{0x40020000:'moder', 0x4002000c:'pupdr', 0x40020020:'afrl'}[row[1]]]
                                 for row in target.calls))

    def test_original_fpb_enable_and_eie_are_restored_exactly(self):
        for enabled in (0, 1):
            for eie in (0, 1):
                target = self.target('%d-%d' % (enabled, eie))
                target.debug['fpb'] |= enabled
                target.registers['cr3'] = eie
                query = target.query()
                t.parse_phase(target.evaluate('arm', t.arm_script(query, TOKEN, target.owner, LAYOUT)), 'arm')
                target.held()
                t.parse_phase(target.evaluate('finish', t.finish_script(query, TOKEN, target.owner, LAYOUT)), 'finish')
                self.assert_restored(target)

    def test_foreign_fpb_enable_or_duplicate_owned_pattern_is_not_taken_over(self):
        for kind in ('enable-cleared', 'wrong-slot', 'duplicate'):
            target = self.target(kind)
            target.debug['fpb'] = 0x261
            query = target.query()
            t.parse_phase(target.evaluate('arm', t.arm_script(query, TOKEN, target.owner, LAYOUT)), 'arm')
            if kind == 'enable-cleared': target.debug['fpb'] &= ~1
            elif kind == 'wrong-slot': target.comparators = (0, t.IDLE_COMPARATOR, 0, 0, 0, 0)
            else: target.comparators = (t.IDLE_COMPARATOR, t.IDLE_COMPARATOR, 0, 0, 0, 0)
            count = target.write_count
            with self.assertRaises(tkinter.TclError):
                target.evaluate('cleanup-refused', t.cleanup_script(query, TOKEN, target.owner))
            self.assertEqual(target.write_count, count)

    def test_arm_write_failures_always_restore_or_reject_before_mutation(self):
        for index in range(1, 11):
            target = self.target(str(index))
            query = target.query()
            target.fail_write = index
            text = target.evaluate('arm-failed', t.arm_script(query, TOKEN, target.owner, LAYOUT))
            self.assertIn('CTS_STATUS=failed', text)
            self.assertIn('CTS_CLEANUP=restored-resumed', text)
            self.assert_restored(target)

    def test_finish_write_failure_has_bounded_external_cleanup_not_acceptance(self):
        for index in range(1, 14):
            target = self.target(str(index))
            query = target.query()
            t.parse_phase(target.evaluate('arm', t.arm_script(query, TOKEN, target.owner, LAYOUT)), 'arm')
            target.held()
            target.fail_write = target.write_count+index
            text = target.evaluate('finish-failed', t.finish_script(query, TOKEN, target.owner, LAYOUT))
            self.assertIn('CTS_STATUS=failed', text)
            with self.assertRaises(ValueError):
                t.parse_phase(text, 'finish')
            target.evaluate('external-cleanup', t.cleanup_script(query, TOKEN, target.owner))
            self.assert_restored(target)

    def test_noncritical_boundary_failure_cleans_up_without_gpio_install(self):
        for key, value in (('borrow', 0xffffffff), ('basepri', 32), ('xpsr', (1 << 24) | 15)):
            target = self.target(key)
            query = target.query()
            setattr(target, key, value)
            text = target.evaluate('arm-failed', t.arm_script(query, TOKEN, target.owner, LAYOUT))
            self.assertIn('CTS_STATUS=failed', text)
            self.assert_restored(target)
            self.assertFalse(any(row[0] == 'write' and row[1] in (0x40020000, 0x4002000c, 0x40020020)
                                 and row[2] != ORIGINAL[{0x40020000:'moder', 0x4002000c:'pupdr', 0x40020020:'afrl'}[row[1]]]
                                 for row in target.calls))

    def test_cts_low_rejects_and_restores(self):
        target = self.target()
        query = target.query()
        target.idr = 0
        text = target.evaluate('arm-failed', t.arm_script(query, TOKEN, target.owner, LAYOUT))
        self.assertIn('CTS_STATUS=failed', text)
        self.assert_restored(target)

    def test_foreign_receipt_or_register_refuses_before_cleanup_writes(self):
        for kind in ('token', 'gpio', 'cr3', 'freeze', 'fpb'):
            target = self.target(kind)
            query = target.query()
            t.parse_phase(target.evaluate('arm', t.arm_script(query, TOKEN, target.owner, LAYOUT)), 'arm')
            if kind == 'token':
                target.owner.write_text('foreign\n', encoding='ascii')
            elif kind in ('gpio', 'cr3'):
                target.registers['moder' if kind == 'gpio' else 'cr3'] ^= 1 << 20
            elif kind == 'freeze':
                target.debug['freeze'] = 1
            else:
                target.comparators = (1, 0, 0, 0, 0, 0)
            previous = target.write_count
            with self.assertRaises(tkinter.TclError):
                target.evaluate('cleanup-refused', t.cleanup_script(query, TOKEN, target.owner))
            self.assertEqual(target.write_count, previous)

    def test_sr_cleanup_preserves_arriving_rx_and_never_accesses_dr(self):
        target = self.target()
        query = target.query()
        t.parse_phase(target.evaluate('arm', t.arm_script(query, TOKEN, target.owner, LAYOUT)), 'arm')
        target.held()
        target.registers['sr'] |= 1 << 5
        t.parse_phase(target.evaluate('finish', t.finish_script(query, TOKEN, target.owner, LAYOUT)), 'finish')
        self.assertTrue(target.registers['sr'] & (1 << 5))
        self.assertFalse(target.registers['sr'] & c.CTS_FLAG)
        self.assertFalse(any(row[0] in ('read', 'write') and row[1] == 0x40004404 for row in target.calls))

    def test_query_rejects_existing_debug_or_mode_state_without_writes(self):
        for name, value in (('dhcsr', 1 << 17), ('freeze', 0x1800), ('cfsr', 1), ('hfsr', 1)):
            target = self.target(name)
            target.debug[name] = value
            with self.assertRaises(ValueError):
                target.query()
            self.assertEqual(target.write_count, 0)

    def test_phase_parser_refuses_missing_duplicate_and_false_success(self):
        target = self.target()
        query = target.query()
        text = target.evaluate('arm', t.arm_script(query, TOKEN, target.owner, LAYOUT))
        for damaged in (text+text, text.replace('CTS_STATUS=ok', 'CTS_STATUS=failed'),
                text.replace('CTS_CLEANUP=held-running', 'CTS_CLEANUP=restored-resumed'),
                text.replace('CTS_CAPTURE_PC='+str(t.IDLE_SITE), 'CTS_CAPTURE_PC='+str(t.IDLE_SITE+2)),
                text.replace('CTS_TICK=100000', 'CTS_TICK=0100000')):
            with self.assertRaises(ValueError):
                t.parse_phase(damaged, 'arm')
        for index in range(len(text.splitlines())):
            lines = text.splitlines()
            lines.pop(index)
            with self.assertRaises(ValueError):
                t.parse_phase('\n'.join(lines), 'arm')

    def test_native_openocd_jim_without_interface_or_init(self):
        tool = Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe')
        self.assertEqual(hashlib.sha256(tool.read_bytes()).hexdigest().upper(),
                         '8E0EFE3B28FBFC20D0148A1FDB007838A097B19D208FBC3065EEA0B2700DD17F')
        query = dict(registers=ORIGINAL.copy(), debug=dict(dhcsr=0, freeze=0, fpb=0x260, cfsr=0, hfsr=0), comparators=[0]*6)
        fixture = (ROOT/'scripts/test/fixtures/reference_cts_target.tcl').read_text(encoding='ascii')
        for name, failed_at in (('normal', 0), ('normal-eie-disabled-fpb-enabled', 0), ('arm-failure', 3)):
            folder = self.folder/name
            folder.mkdir()
            owner = folder/'cts.owned'
            selected = deepcopy(query)
            if name == 'normal-eie-disabled-fpb-enabled':
                selected['registers']['cr3'] = 0
                selected['debug']['fpb'] = 0x261
            memory = {t.REGISTERS[n]: value for n, value in selected['registers'].items()}
            memory.update({t.DEBUG[n]: value for n, value in selected['debug'].items()})
            memory.update({0x40020010: 1, 0x20000404: 0, t.TICKS: 100000})
            init = 'noinit\ngdb_port disabled\ntelnet_port disabled\ntcl_port disabled\n'
            init += 'array set sim_mem {'+' '.join('%d 0x%08X' % pair for pair in memory.items())+'}\n'
            init += 'array set sim_channels {536872468 {%s} 536872512 {%s}}\n' % (
                ' '.join(map(str, channel())), ' '.join(map(str, channel())))
            init += 'set sim_owner {%s}\nset sim_writes 0\nset sim_failure %d\nset sim_failed 0\n' % (owner.as_posix(), failed_at)
            script = init+fixture+'\nputs NATIVE_QUERY_BEGIN\n'+t.query_script()+'\nputs $cts_query\nputs NATIVE_QUERY_END\n'
            script += 'puts NATIVE_ARM_BEGIN\n'+t.arm_script(selected, TOKEN, owner, LAYOUT)+'\nputs $cts_result\nputs NATIVE_ARM_END\n'
            if not failed_at:
                script += 'set sim_mem(%d) 130000\nset sim_mem(%d) 0x240\n' % (t.TICKS, t.REGISTERS['sr'])
                script += 'set sim_channels(536872512) {%s}\n' % ' '.join(map(str, channel(len=8, high_water=8, sent=8, dropped=7)))
                script += 'puts NATIVE_FINISH_BEGIN\n'+t.finish_script(selected, TOKEN, owner, LAYOUT)+'\nputs $cts_result\nputs NATIVE_FINISH_END\n'
            script += 'puts NATIVE_RESTORED=[list $sim_mem(1073759252) $sim_mem(3758366728) $sim_mem(3758157296)]\nshutdown\n'
            config = folder/'synthetic-only.tcl'
            config.write_text(script, encoding='ascii')
            arguments = [str(tool), '-f', str(config)]
            (folder/'command.json').write_text(json.dumps(dict(arguments=arguments, timeout_seconds=15,
                hardware_access=False, noinit=True, interface_configured=False)), encoding='utf-8')
            result = subprocess.run(arguments, capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
            (folder/'stdout.log').write_bytes(result.stdout)
            (folder/'stderr.log').write_bytes(result.stderr)
            text = (result.stdout+b'\n'+result.stderr).decode('ascii', errors='strict').replace('\r\n', '\n')
            self.assertEqual(result.returncode, 0, text)
            def frame(label):
                block = text.split('NATIVE_'+label+'_BEGIN\n', 1)[1].split('NATIVE_'+label+'_END', 1)[0]
                self.assertTrue(block.endswith('\n\n'))
                return block[:-1]  # Only the extra newline added by fixture puts.
            self.assertEqual(t.parse_query(frame('QUERY')), selected)
            if failed_at:
                self.assertIn('CTS_STATUS=failed', frame('ARM'))
                self.assertIn('CTS_CLEANUP=restored-resumed', frame('ARM'))
            else:
                armed, finished = t.parse_phase(frame('ARM'), 'arm'), t.parse_phase(frame('FINISH'), 'finish')
                self.assertEqual(c.saturation_delta(armed['channels'], finished['channels'])['diagnostic_drop_delta'], 7)
            restored = text.split('NATIVE_RESTORED=', 1)[1].splitlines()[0].split(' ')
            self.assertEqual([t.number(v) for v in restored], [selected['registers']['cr3'], 0, 0])


def main():
    RUN.mkdir(parents=True)
    names = {Path(__file__).resolve(), ROOT/'scripts/lib/reference_cts.py', ROOT/'scripts/test/fixtures/reference_cts_target.tcl',
             ROOT/'scripts/lib/reference_cts_transaction.py'}
    for module in tuple(sys.modules.values()):
        source = getattr(module, '__file__', None)
        if source:
            path = Path(source).resolve()
            if path.is_relative_to(ROOT/'scripts') and path.suffix == '.py':
                names.add(path)
    inputs = {}
    for path in names:
        name = path.relative_to(ROOT).as_posix()
        data = path.read_bytes()
        inputs[name] = hashlib.sha256(data).hexdigest().upper()
        destination = RUN/'inputs'/name
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
    with (RUN/'tests.log').open('x', encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    payload = dict(passed=result.wasSuccessful(), tests=result.testsRun, errors=len(result.errors), failures=len(result.failures),
        inputs=inputs, elf_sha256=c.ELF_SHA256, synthetic_only=True, hardware_access=False, CPU_runs=0,
        hardware_entry_ready=False, complete_goal=False, finished_utc=datetime.now(timezone.utc).isoformat())
    with (RUN/'result.json').open('x', encoding='utf-8') as stream:
        json.dump(payload, stream, indent=2)
    print(json.dumps({k:v for k,v in payload.items() if k != 'inputs'}, indent=2))
    print('Artifacts:', RUN)
    return 0 if result.wasSuccessful() else 1


if __name__ == '__main__':
    raise SystemExit(main())
