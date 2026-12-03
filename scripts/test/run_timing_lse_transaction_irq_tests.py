"""Offline TIM5 IRQ transaction and real-interpreter model checks, without a target."""
import argparse
from copy import deepcopy
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import timing_lse_transaction as tx
import run_timing_lse_load_tests as legacy


def before(power=False):
    q = legacy.before(power)
    q.update({name: 0 for name in tx.IRQ_REGISTERS})
    q.update(irq_enable0=64, irq_enable1=64 | tx.IRQ_BIT, irq_priority6=0x200000,
        irq_aircr=0xfa050000, irq_shpr2=0x10000000, irq_shpr3=0xf0f00000)
    return q


def mock_source(q, plan, scenario):
    text = legacy.mock_source({k: q[k] for k in tx.KEYS}, hexadecimal=scenario != 'decimal')
    text += '\nset stop_failure 0\n'
    for name, address in tx.IRQ_REGISTERS.items():
        text += f'dict set mem {address} {q[name]}\n'
    text += f'dict set mem {0x40000c10} 0\n'
    window = plan['metrics']['window']['address'] + 20
    publication = plan['lse_irq_reference']['address']
    text += f'set window_address {window}\nset publication_address {publication}\nset phase 2\nset invalid 0\n'
    text += f'dict set mem {publication} 0\nset scenario {scenario}\n'
    text += r'''
rename read_memory model_read_memory
proc read_memory {address width count} {
    global mem phase invalid window_address scenario
    if {$width == 8 && $count == 2 && $address == $window_address} {return [list $phase $invalid]}
    return [model_read_memory $address $width $count]
}
rename mww model_mww
proc mww {address value} {
    global mem writes phase scenario
    if {$address == 0x40000c20 && $value == 4096 && [dict get $mem 1073744908] != 16} {error MOCK_CHANNEL_BEFORE_IRQ}
    if {$scenario eq "stop-dier-failed" && $address == 0x40000c0c && $value == 0 && [dict get $mem 1073744908] == 16} {
        lappend writes [list [format %u $address] $value]; return
    }
    model_mww $address $value
    if {$scenario eq "window-ended-after-dier" && $address == 0x40000c0c && $value == 16} {set phase 3}
}
'''
    return text


class Tests(unittest.TestCase):
    def test_query_modes_are_explicit_and_not_interchangeable(self):
        q = before()
        raw = ' '.join(hex(q[n]) for n in tx.query_keys(True)).encode()
        self.assertEqual(tx.parse_query(raw, irq_capture=True), q)
        with self.assertRaises(ValueError):
            tx.parse_query(raw)
        with self.assertRaises(ValueError):
            tx.parse_query(' '.join(str(q[n]) for n in tx.KEYS).encode(), irq_capture=True)
        for value in (1, None, 'true'):
            with self.assertRaises(ValueError):
                tx.query_script(irq_capture=value)

    def test_exact_source_and_irq_policy_are_required_before_acquisition(self):
        q = before()
        words = dict(boot=[2, 84_000_000, 84_000_000, q['cfgr'], q['dck'], q['pll'], q['cr']])
        tx.validate_before(q, words, irq_capture=True)
        cases = [('irq_enable0', 0), ('irq_enable1', 64), ('irq_enable2', 1),
            ('irq_priority6', 0), ('irq_priority38', 0x100000), ('irq_priority50', 0x100000),
            ('irq_aircr', 0x300), ('irq_shpr2', 0), ('irq_shpr3', 0),
            ('irq_pending1', tx.IRQ_BIT), ('irq_active1', tx.IRQ_BIT)]
        for key, value in cases:
            changed = dict(q)
            changed[key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                tx.validate_before(changed, words, irq_capture=True)

    def test_owned_configuration_distinguishes_armed_and_stopped(self):
        q, initial = before(), before()
        q.update(enable=q['enable'] | tx.PWR | tx.TIMER, pwr=0x8100, bdcr=3)
        q.update({'t_' + n: v for n, v in tx.IRQ_CONFIG.items()})
        tx.validate_owned(q, initial, 0x8000, timer=True, irq_capture=True)
        q.update(t_dier=16, t_ccer=4096)
        tx.validate_owned(q, initial, 0x8000, timer=True, irq_capture=True, capture_state='armed')
        for state in ('configured', 'stopped'):
            with self.assertRaises(ValueError):
                tx.validate_owned(q, initial, 0x8000, timer=True, irq_capture=True, capture_state=state)
        q.update(t_dier=0, t_ccer=0)
        tx.validate_owned(q, initial, 0x8000, timer=True, irq_capture=True, capture_state='stopped')
        with self.assertRaises(ValueError):
            tx.validate_owned(q, initial, 0x8000, timer=True, capture_state='armed')

    def test_default_protocol_commands_are_byte_identical(self):
        spec = importlib.util.spec_from_file_location('retained_polling_transaction', self.retained)
        prior = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(prior)
        q = legacy.before()
        self.assertEqual(tx.query_script(), prior.query_script())
        self.assertEqual(tx.power_script(q), prior.power_script(q))
        self.assertEqual(tx.enable_script(q, 0x8000, q['tick']), prior.enable_script(q, 0x8000, q['tick']))
        self.assertEqual(tx.configure_script(q, 0x8000, q['tick']), prior.configure_script(q, 0x8000, q['tick']))
        for lse, timer in ((False, False), (True, False), (True, True)):
            flags = dict(power_attempted=True, lse_attempted=lse, timer_attempted=timer)
            self.assertEqual(tx.cleanup_script(q, 0x8000, q['tick'], **flags), prior.cleanup_script(q, 0x8000, q['tick'], **flags))

    def test_irq_unused_channels_are_inputs_not_reset_value_comparators(self):
        self.assertEqual(tx.CONFIG['ccmr1'], 0)
        self.assertEqual(tx.CONFIG['ccmr2'], 13 << 8)
        self.assertEqual(tx.configuration(True), tx.IRQ_CONFIG)
        self.assertEqual(tx.configuration(False), tx.CONFIG)
        def selections(config):
            return [(config['ccmr1'] >> shift) & 3 for shift in (0, 8)] + \
                   [(config['ccmr2'] >> shift) & 3 for shift in (0, 8)]
        self.assertEqual(selections(tx.CONFIG), [0, 0, 0, 1])
        self.assertEqual(selections(tx.IRQ_CONFIG), [1, 1, 1, 1])
        # RM0383: output channels set CCxIF at CNT==CCR even when their
        # output is disabled. Reset CCR1..3==0 then matches at wrap.
        def rollover_status(config):
            return 0x11 | sum(1 << (index + 1) for index, selection in
                enumerate(selections(config)[:3]) if selection == 0)
        self.assertEqual(rollover_status(tx.CONFIG), 0x1f)
        self.assertEqual(rollover_status(tx.IRQ_CONFIG), 0x11)
        text = tx.configure_script(before(), 0x8000, 123456, irq_capture=True)
        self.assertIn('mww 0x40000c18 257\nmww 0x40000c1c 3329', text)
        # Only channel four can ever be enabled by the arm transaction.
        arm = tx.arm_script(before(), 0x8000, 123456, self.plan)
        self.assertIn('mww 0x40000c20 4096', arm)

    def test_scripts_do_not_read_acknowledging_capture_or_write_irq_cpu_state(self):
        q = before()
        scripts = [tx.query_script(irq_capture=True), tx.power_script(q, irq_capture=True),
            tx.enable_script(q, 0x8000, q['tick'], irq_capture=True),
            tx.configure_script(q, 0x8000, q['tick'], irq_capture=True),
            tx.arm_script(q, 0x8000, q['tick'], self.plan),
            tx.cleanup_script(q, 0x8000, q['tick'], power_attempted=True, lse_attempted=True,
                timer_attempted=True, irq_capture=True)]
        for text in scripts:
            self.assertNotIn('0x40000c40', text)
            self.assertFalse(any(line.strip().startswith(('halt', 'resume', 'reset ', 'mwb', 'mwh')) for line in text.splitlines()))
            for line in text.splitlines():
                parts = line.strip().split()
                if parts and parts[0] == 'mww':
                    address = int(parts[1], 0)
                    self.assertIn(address, {tx.REGISTERS[n] for n in ('enable', 'reset', 'bdcr')}
                        | set(tx.TIM5.values()) | {0x40007000, 0x40000c14, 0x40000c10, 0x40000c24})

    def test_real_interpreter_interleavings_and_restoration(self):
        cases = ('normal', 'decimal', 'native-stopped', 'partial-dier', 'power-only', 'lse-only',
            'window-before-arm', 'window-ended-after-dier', 'publication-before-arm', 'pending-before-arm',
            'status-before-arm', 'foreign-priority', 'foreign-gate', 'foreign-dier',
            'stop-dier-failed', 'pending-after-stop')
        for scenario in cases:
            with self.subTest(scenario=scenario):
                q = before()
                text = mock_source(q, self.plan, scenario)
                text += tx.power_script(q, irq_capture=True) + '\n'
                lse, timer = scenario != 'power-only', scenario not in ('power-only', 'lse-only')
                if lse:
                    text += tx.enable_script(q, 0x8000, q['tick'], irq_capture=True) + '\n'
                if timer:
                    text += tx.configure_script(q, 0x8000, q['tick'], irq_capture=True) + '\n'
                mutations = {
                    'window-before-arm': 'set phase 3',
                    'publication-before-arm': f'dict set mem {self.plan["lse_irq_reference"]["address"]} 1',
                    'pending-before-arm': f'dict set mem {tx.IRQ_REGISTERS["irq_pending1"]} {tx.IRQ_BIT}',
                    'status-before-arm': f'dict set mem {0x40000c10} 16',
                }
                if scenario in mutations:
                    text += mutations[scenario] + '\n'
                arm = timer and scenario != 'partial-dier'
                text += 'set arm_code 0\nset arm_message SKIPPED\nset before_arm [llength $writes]\n'
                if arm:
                    text += 'set arm_code [catch {\n' + tx.arm_script(q, 0x8000, q['tick'], self.plan) + '\n} arm_message]\n'
                if scenario == 'partial-dier':
                    text += 'mww 0x40000c0c 16\n'
                text += 'echo ARM_CODE=$arm_code\necho ARM_MESSAGE=$arm_message\necho ARM_WRITES=[expr {[llength $writes]-$before_arm}]\n'
                after = {
                    'native-stopped': 'dict set mem 1073744908 0\ndict set mem 1073744928 0',
                    'foreign-priority': f'dict set mem {tx.IRQ_REGISTERS["irq_priority50"]} 1048576',
                    'foreign-gate': f'dict set mem {tx.REGISTERS["enable"]} {q["enable"]|tx.PWR|8|0x40000}',
                    'foreign-dier': 'dict set mem 1073744908 1',
                    'pending-after-stop': f'dict set mem {tx.IRQ_REGISTERS["irq_pending1"]} {tx.IRQ_BIT}',
                }
                # Clear deliberately injected arm failures before the separately
                # checked owned recovery, except the explicit quiet-check case.
                if scenario == 'pending-before-arm':
                    text += f'dict set mem {tx.IRQ_REGISTERS["irq_pending1"]} 0\n'
                if scenario in after:
                    text += after[scenario] + '\n'
                text += 'set before_cleanup [llength $writes]\nset cleanup_code [catch {\n'
                text += tx.cleanup_script(q, 0x8000, q['tick'], power_attempted=True,
                    lse_attempted=lse, timer_attempted=timer, irq_capture=True)
                text += '} cleanup_message]\necho CLEANUP_CODE=$cleanup_code\necho CLEANUP_MESSAGE=$cleanup_message\necho CLEANUP_WRITES=[expr {[llength $writes]-$before_cleanup}]\necho TRACE=$writes\nshutdown\n'
                prefix = self.output / (self.plan['profile'] + '-' + scenario)
                path = prefix.with_suffix('.tcl')
                path.write_text(text, encoding='ascii')
                command = [str(self.openocd), '-c', 'gdb_port disabled', '-c', 'tcl_port disabled', '-c', 'telnet_port disabled', '-f', str(path)]
                with prefix.with_suffix('.stdout.log').open('xb') as out, prefix.with_suffix('.stderr.log').open('xb') as err:
                    child = subprocess.run(command, stdout=out, stderr=err, timeout=10, cwd=ROOT)
                raw = prefix.with_suffix('.stdout.log').read_text() + prefix.with_suffix('.stderr.log').read_text()
                self.assertEqual(child.returncode, 0, raw)
                arm_failed = scenario in ('window-before-arm', 'window-ended-after-dier', 'publication-before-arm', 'pending-before-arm', 'status-before-arm')
                self.assertIn('ARM_CODE=' + str(int(arm_failed)), raw)
                if arm_failed and scenario != 'window-ended-after-dier':
                    self.assertIn('ARM_WRITES=0', raw)
                if scenario == 'window-ended-after-dier':
                    self.assertIn('ARM_WRITES=1', raw)
                failed = scenario in ('foreign-priority', 'foreign-gate', 'foreign-dier', 'stop-dier-failed', 'pending-after-stop')
                self.assertIn('CLEANUP_CODE=' + str(int(failed)), raw)
                self.assertEqual(raw.count('LSE_FIELDS_RESTORED'), int(not failed), raw)
                if scenario in ('foreign-priority', 'foreign-gate', 'foreign-dier'):
                    self.assertIn('CLEANUP_WRITES=0', raw)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--plan', type=Path, action='append', required=True)
    parser.add_argument('--retained-source', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--openocd', type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    output.relative_to(ROOT / 'runs')
    output.mkdir(parents=True, exist_ok=False)
    assert hashlib.sha256(args.openocd.read_bytes()).hexdigest().upper() == '8E0EFE3B28FBFC20D0148A1FDB007838A097B19D208FBC3065EEA0B2700DD17F'
    suite = unittest.TestSuite()
    for path in args.plan:
        plan = json.loads(path.read_text(encoding='utf-8-sig'))
        cls = type('IRQTransaction_' + plan['profile'], (Tests,), dict(plan=plan,
            retained=args.retained_source, output=output, openocd=args.openocd))
        suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(cls))
    with (output / 'tests.log').open('x', encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream, verbosity=2).run(suite)
    sources = [Path(__file__), Path(tx.__file__), Path(legacy.__file__), args.retained_source, *args.plan]
    inputs = {p.resolve().relative_to(ROOT).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest().upper() for p in sources}
    value = dict(passed=result.wasSuccessful(), tests=result.testsRun, failures=len(result.failures), errors=len(result.errors),
        modeled_interleavings=16 * len(args.plan), inputs=inputs, hardware_access=False, cpu_executions=0,
        physical_calibration_verified=False, formal_hil_ready=False)
    (output / 'result.json').write_text(json.dumps(value, indent=2), encoding='utf-8')
    print(json.dumps({k: v for k, v in value.items() if k != 'inputs'}))
    return 0 if result.wasSuccessful() else 1


if __name__ == '__main__':
    raise SystemExit(main())
