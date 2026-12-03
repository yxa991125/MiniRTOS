"""Native UART observation/input refusal controls. Synthetic samples are not HIL."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import uart_deadline_probe_image as image
import uart_deadline_probe_observation as observe
import timing_hil as common


def snapshot(plan, registered=100):
    want = observe.expected(plan)
    value = {name: [0] * n for name, _, n in observe.spans(plan)}
    d = (registered + 20) & 0xFFFFFFFF
    w = [0] * 64
    w[:18] = [0x43585552, 1, want['variant'], want['operation'], want['edge'] & 0xFFFFFFFF, 20,
              registered, d, (d + want['edge']) & 0xFFFFFFFF,
              (d - int(want['success'])) & 0xFFFFFFFF, (d + 5) & 0xFFFFFFFF,
              1, want['status'], want['value'], 0x20019E00, 3, 0x20019F00, want['delivery_ipsr']]
    w[18:35] = [1, int(want['success']), int(not want['success']), 0, 0, 0, want['rx_bytes'],
                want['tx_bytes'], 0, 0, 0x80, 0x202C, 0, 0, 0, 0, want['recovered']]
    value.update(proof=[2] + w, state=[2, 1, want['status'], want['value'], want['recovered'], 3, w[16]] +
                 ([0x5A5A5A5A] * 128 if want['tx'] else [0xD3] + [0] * 127),
                 mpu_type=[0x800, 5], icsr=[11], optcr=[32], systick=[0, 83999], uart_sr=[0xC0], uart_cr1=[0x202C])
    indices = plan['inspection']['runtime']['trace']['indices']
    value['trace'][indices['task_creates']] = value['trace'][indices['task_unblocks']] = 2
    scalars = dict(tick=(d + 5) & 0xFFFFFFFF, feeds=0, enabled=0,
                   reset_reason=plan['inspection']['runtime']['reset_reason']['software_value'])
    aliases = {}
    for name, number in scalars.items():
        obj = plan['inspection']['runtime'][name]
        at, shift = obj['address'] & ~3, (obj['address'] & 3) * 8
        mask = 255 if obj['bytes'] == 1 else 0xFFFFFFFF
        aliases[at] = (aliases.get(at, 0) & ~(mask << shift)) | (number << shift)
    for name in scalars:
        value[name] = [aliases[plan['inspection']['runtime'][name]['address'] & ~3]]
    return value


def wire(value, plan):
    return ' '.join(hex(w) for name, _, _ in observe.spans(plan) for w in value[name]).encode('ascii')


def serial(plan, result):
    want, v = observe.expected(plan), plan['inspection']['vectors']
    head = (f"boot ok (F411)\nreset=software\nMSP=0x2001fe00 PSP=0x00000000 VTOR=0x00000000\n"
            f"VEC PendSV=0x{v['pendsv']:08x} SysTick=0x{v['systick']:08x}\ncpu=84000000Hz\n"
            f"UART_DEADLINE_ARMED variant={want['variant']} operation={want['operation']} "
            f"rx_input={0 if want['tx'] else 211} watchdog=false\r\n").encode('ascii')
    payload = b'Z' * 1024 + (b'EDGE' if want['tx_bytes'] == 1028 else b'') if want['tx'] else b''
    fields = ('variant', 'status', 'value', 'registered', 'deadline', 'event', 'delivered', 'selected', 'tx_bytes', 'rx_bytes')
    tail = ('UART_DEADLINE_RESULT ' + ' '.join(f'{n}={result[n]}' for n in fields) + ' valid=true\r\n').encode('ascii')
    return head + payload + tail


class Time:
    def __init__(self): self.now = 0
    def clock(self): return self.now
    def sleep(self, seconds): self.now += round(seconds * 1e9)


class Reader:
    def __init__(self, raws, timer, read_ns=1_000_000):
        self.raws, self.timer, self.read_ns = iter(raws), timer, read_ns
        self.failed, self.calls, self.last_raw = False, [], b''
    def _exchange(self, request):
        self.calls.append(request)
        self.timer.now += self.read_ns
        self.last_raw = next(self.raws)
        return self.last_raw


class Tests(unittest.TestCase):
    plans = []
    artifacts = None

    def test_actual_elfs_bind_all_case_profile_pairs_and_only_fixed_reads(self):
        self.assertEqual(len(self.plans), 24)
        for plan in self.plans:
            with self.subTest(case=plan['inspection']['case'], profile=plan['profile']):
                result = observe.validate(observe.decode(wire(snapshot(plan), plan), plan), plan)
                self.assertTrue(result['ram_verified'])
                self.assertFalse(result['physical_verified'])
                self.assertNotIn('0x40004404', observe.command(plan))  # Never consume the UART DR.
                self.assertTrue(observe.command(plan).startswith('list {*}[read_memory '))

    def test_completion_edge_result_and_private_bytes_cannot_be_forged(self):
        for plan in self.plans:
            good = snapshot(plan)
            offsets = list(range(28)) + list(range(29, 35)) + [35, 63]
            for offset in offsets:
                bad = deepcopy(good)
                bad['proof'][1 + offset] ^= 1
                with self.subTest(offset=offset, variant=plan['inspection']['variant']), self.assertRaises(ValueError):
                    observe.validate(bad, plan)
            for offset in (0, 1, 2, 3, 4, 5, 6, 7, 134):
                bad = deepcopy(good)
                bad['state'][offset] ^= 1
                with self.assertRaises(ValueError): observe.validate(bad, plan)

    def test_live_fault_reset_irq_watchdog_and_aliases_are_not_ignored(self):
        for plan in self.plans:
            good = snapshot(plan)
            controls = [('proof', 0, 1), ('record', 0, 1), ('cfsr', 0, 1), ('cfsr', 1, 1),
                        ('mpu_type', 0, 256), ('mpu_type', 1, 1), ('dhcsr', 0, 2),
                        ('debug_cr', 1, 1), ('optcr', 0, 32), ('rcc_csr', 0, 1 << 29),
                        ('icsr', 0, 1), ('systick', 0, 1), ('systick', 1, 1), ('nvic_enable', 1, 64),
                        ('nvic_active', 0, 64), ('uart_sr', 0, 1), ('uart_sr', 0, 32), ('uart_cr1', 0, 128)]
            for name in ('feeds', 'enabled', 'reset_reason'):
                obj = plan['inspection']['runtime'][name]
                controls.append((name, 0, 1 << ((obj['address'] & 3) * 8)))
            for name, offset, mask in controls:
                bad = deepcopy(good)
                bad[name][offset] ^= mask
                with self.subTest(name=name), self.assertRaises(ValueError): observe.validate(bad, plan)
            for name, offset in (('task_creates', 0), ('task_deletes', 1), ('priority_updates', 1)):
                bad = deepcopy(good)
                bad['trace'][plan['inspection']['runtime']['trace']['indices'][name]] = offset
                with self.assertRaises(ValueError): observe.validate(bad, plan)

    def test_wrap_arithmetic_and_legitimate_tc_transition_are_not_false_faults(self):
        for plan in self.plans:
            good = snapshot(plan, 0xFFFFFFF0)
            self.assertTrue(observe.validate(good, plan)['ram_verified'])
            good['uart_sr'][0] ^= 64
            self.assertTrue(observe.validate(good, plan)['ram_verified'])
            # This is decoder arithmetic only, not physical tick-wrap coverage.

    def test_oversize_unaligned_overlapping_or_extra_read_plan_is_refused(self):
        for plan in self.plans:
            for name, value in (('proof_address', 0x20010000 - 256), ('proof_address', 0x20000001),
                                ('proof_bytes', 264), ('state_address', 0x20000000), ('state_bytes', 544)):
                bad = deepcopy(plan)
                bad['inspection'][name] = value
                with self.assertRaises(ValueError): observe.command(bad)
            for raw in (wire(snapshot(plan), plan) + b' 0', wire(snapshot(plan), plan)[:-4], b'error', b'\xff'):
                with self.assertRaises(ValueError): observe.decode(raw, plan)

    def test_complete_stable_window_and_failed_first_sample_never_retry(self):
        for plan in self.plans:
            raw = wire(snapshot(plan), plan)
            timer = Time()
            reader = Reader([raw] * 3, timer)
            result = observe.collect(reader, plan, lambda row: None, timer.clock, timer.sleep)
            self.assertGreaterEqual(result['conservative_pc_span_ns'], 10_000_000_000)
            self.assertEqual(len(reader.calls), 3)
            for raws, read_ns, calls in (([b'0', raw, raw], 1_000_000, 1), ([raw] * 3, 1_000_000_000, 1),
                                        ([raw, wire(snapshot(plan, 101), plan), raw], 1_000_000, 2)):
                timer = Time()
                reader = Reader(raws, timer, read_ns)
                with self.assertRaises(ValueError): observe.collect(reader, plan, lambda row: None, timer.clock, timer.sleep)
                self.assertTrue(reader.failed)
                self.assertEqual(len(reader.calls), calls)

    def test_exact_wire_payload_result_and_ram_cross_check_are_required(self):
        for plan in self.plans:
            result = observe.validate(snapshot(plan), plan)
            raw = serial(plan, result)
            self.assertTrue(observe.validate_serial(raw, plan, result)['ram_cross_checked'])
            bads = [raw + b'\r\n', b'garbage\r\n' + raw, raw.replace(b'valid=true', b'valid=false'),
                    raw.replace(b'reset=software', b'reset=pin'), raw.replace(b'cpu=84000000', b'cpu=16000000'),
                    raw.replace(b'selected=125', b'selected=126'), raw.replace(b'registered=100', b'registered=0100'),
                    raw.replace(b'watchdog=false', b'watchdog=true'), raw[:-1], raw + b'\0',
                    raw.replace(b'boot ok (F411)\n', b'boot ok (F411)\r\n')]
            if observe.expected(plan)['tx']:
                bads.extend([raw.replace(b'ZZZZ', b'ZZZY', 1), raw.replace(b'ZZZZ', b'ZZZ', 1)])
            for bad in bads:
                with self.assertRaises(ValueError): observe.validate_serial(bad, plan, result)

    def test_powershell_prefix_and_owned_input_transport_fail_closed(self):
        powershell = shutil.which('powershell')
        self.assertIsNotNone(powershell)
        cases = []
        for plan in self.plans[:12]:
            raw = serial(plan, observe.validate(snapshot(plan), plan))
            prefix = raw[:raw.index(b'watchdog=false\r\n') + len(b'watchdog=false\r\n')].decode('ascii')
            cases.append(dict(variant=plan['inspection']['variant'], prefix=prefix))
        common.write_json(self.artifacts / 'input-prefix-cases.json', cases)
        for stem in ('input', 'write'):
            script = ROOT / f'scripts/test/uart_deadline_{stem}_cases.ps1'
            argv = [powershell, '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', str(script),
                    '-Cases', str(self.artifacts / 'input-prefix-cases.json')]
            result = subprocess.run(argv, cwd=ROOT, capture_output=True, timeout=30)
            common.write_json(self.artifacts / f'{stem}-test.command.json', dict(arguments=argv, timeout_seconds=30))
            (self.artifacts / f'{stem}-test.stdout.log').write_bytes(result.stdout)
            (self.artifacts / f'{stem}-test.stderr.log').write_bytes(result.stderr)
            self.assertEqual(result.returncode, 0, result.stderr.decode(errors='replace'))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-matrix', type=Path, required=True)
    args = parser.parse_args()
    run = ROOT / 'runs/uart-deadline-observation-tests' / (datetime.now().strftime('%Y%m%d-%H%M%S-') + uuid4().hex[:6])
    run.mkdir(parents=True)
    Tests.artifacts = run
    inputs, error, result = {}, None, None
    sources = ('scripts/lib/uart_deadline_probe_image.py', 'scripts/lib/uart_deadline_probe_observation.py',
               'scripts/lib/uart_deadline_input.ps1', 'scripts/test/run_uart_deadline_observation_tests.py',
               'scripts/test/uart_deadline_input_cases.ps1', 'scripts/test/uart_deadline_write_cases.ps1',
               'scripts/lib/app_isolation_serial.ps1', 'scripts/lib/app_isolation_image.py',
               'scripts/lib/app_isolation_observation.py', 'scripts/lib/timing_calibration.py',
               'scripts/lib/timing_calibration_image.py', 'scripts/lib/timing_hil.py')
    for name in sources:
        target = run / 'source' / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / name, target)
        inputs[name] = image.sha(target.read_bytes())
    try:
        rows = json.loads(args.build_matrix.read_text(encoding='utf-8-sig'))
        selected = [r for r in rows if r['mode'] == 'uart-deadline-probe']
        assert len(selected) == 24 and {(r['uart_deadline_case'], r['profile']) for r in selected} == {
            (c, p) for c in image.CASES for p in ('debug', 'release')}
        inputs[args.build_matrix.resolve().relative_to(ROOT).as_posix()] = image.sha(args.build_matrix.read_bytes())
        for row in selected:
            plan = image.prepare(ROOT / 'runs/build' / row['directory'] / 'build_meta.json', ROOT)
            assert plan['firmware_sha256'] == row['elf']
            Tests.plans.append(plan)
            inputs.update(plan['inputs'])
        stream = io.StringIO()
        result = unittest.TextTestRunner(stream=stream, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (run / 'tests.log').write_text(stream.getvalue(), encoding='utf-8')
        print(stream.getvalue())
        assert result.wasSuccessful(), 'offline observation tests failed'
        assert all(image.sha((ROOT / name).read_bytes()) == digest for name, digest in inputs.items()), 'input changed'
    except Exception as failure:
        error = repr(failure)
    common.write_json(run / 'result.json', dict(status='passed' if error is None else 'failed', error=error,
        unit_tests=result.testsRun if result else 0, actual_elfs=len(Tests.plans), inputs=inputs,
        samples='synthetic-not-physical', hardware_access=False, physical_verified=False, complete_goal=False))
    print('Artifacts:', run)
    return int(error is not None)


if __name__ == '__main__': raise SystemExit(main())
