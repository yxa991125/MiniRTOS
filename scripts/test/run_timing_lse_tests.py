"""Focused offline controls for the native LSE packet and bounded transaction."""
import copy
from fractions import Fraction
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import timing_lse as lse
import timing_lse_hil as hil

def fixture():
    w = [0] * lse.WORDS
    w[:8] = [2, 1, 6, 0, 0, lse.COUNT, lse.WORDS, 0]
    before = [0x03000083, 654387720, 0x100A, 0, 1, 0, 0, 0]
    w[8:16] = before
    w[16:24] = before[:4] + [1 | (1 << 28) | 8, 0, 3, 256]
    w[24:32] = before
    w[32:40] = [1, 0, 13 << 8, 1 << 12, 0, 0xFFFFFFFF, 128, 0]
    end = 1000 + 128 * 20508 + 300
    w[40:50] = [100, 100 + end, 1000, 1000 + end // 84, 83, lse.COUNT, 8, 1024, 8_400_000, 4]
    w[55:57] = [0x40000001, 1 << 24]
    w[61], w[63] = 100, lse.ARM
    for i in range(lse.COUNT):
        ccr = 1000 + i * 20508
        w[64 + i * 7:71 + i * 7] = [ccr, 16, 0, 100 + ccr + 100, 100 + ccr + 150,
                                    1000 + ccr // 84, 1000 + ccr // 84 + 1]
    return w

def text(words):
    lines = ['FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED', 'LSE_CAPTURE_ARMED_ONCE']
    for i in range(2):
        for offset in range(0, lse.WORDS, 64):
            lines.append(f'LSE_{i}_{offset}=' + ' '.join(str(x) for x in words[offset:offset + 64]))
    lines.extend(f'LSE_LIVE_{name}={value:08X}' for name, value in
                 [('DHCSR', 0x01000001), ('CFSR', 0), ('HFSR', 0), ('BDCR', 0), ('FREEZE', 0)])
    return '\n'.join(lines + ['LSE_CAPTURE_COMPLETE', ''])

class Tests(unittest.TestCase):
    def test_success_ratio_does_not_certify_reference_or_historical_loads(self):
        result = lse.decode(fixture())
        self.assertEqual(result['counter_ticks'], 128 * 20508)
        self.assertEqual(result['reference_periods'], 1024)
        self.assertFalse(result['physical_calibration_verified'])
        self.assertFalse(result['historical_timing_samples_calibrated'])

    def test_packet_refuses_boundary_and_clock_mutations(self):
        for index, value in [(0, 1), (3, 5), (4, 1), (5, 128), (6, 1), (7, 1),
                             (10, 0x140A), (11, 1 << 24), (14, 3), (24, 0), (36, 1),
                             (38, 64), (44, 84), (47, 1023), (50, 1), (58, 1), (60, 8), (63, 0),
                             (65, 0), (66, 1 << 12), (71, 1000)]:
            with self.subTest(index=index):
                words = fixture(); words[index] = value
                with self.assertRaises(ValueError): lse.decode(words)
        for m, n, pbits in [(4, 84, 1), (24, 252, 0)]:
            words = fixture()
            for index in (9, 17, 25): words[index] = m | (n << 6) | (pbits << 16)
            with self.assertRaises(ValueError): lse.decode(words)

    def test_lse_missing_is_an_explicit_non_calibration_result(self):
        w = fixture(); w[:6] = [0x80000004, 1, 6, 4, 0, 0]
        w[16:24] = [0] * 8; w[32:45] = [0] * 13; w[49] = 1; w[64:] = [0] * (lse.WORDS - 64)
        self.assertFalse(lse.decode(w)['lse_available'])
        w[4] = 1
        with self.assertRaises(ValueError): lse.decode(w)

    def test_unknown_total_reference_error_never_becomes_zero(self):
        for error in [None, True, -1, 1_000_000, 20.0]:
            with self.subTest(error=error), self.assertRaises(ValueError):
                lse.ratio_band(2625000, 1024, endpoint_ticks=2, reference_error_ppm=error)

    def test_interval_arithmetic_retains_nonzero_endpoint_error(self):
        lo, hi = lse.ratio_band(2625000, 1024, endpoint_ticks=2, reference_error_ppm=20)
        self.assertLess(lo, 84_000_000); self.assertGreater(hi, 84_000_000)
        self.assertEqual(lo, Fraction(2624998 * 32768, 1024) * Fraction(999980, 1000000))

    def test_transcript_two_complete_copies(self):
        w, _ = hil.transcript(text(fixture()))
        self.assertEqual(w, fixture())

    def test_missing_duplicate_or_fabricated_progress_is_refused(self):
        raw = text(fixture())
        for marker in ['LSE_CAPTURE_ARMED_ONCE', 'LSE_CAPTURE_COMPLETE', 'FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED']:
            for modified in [raw.replace(marker, ''), raw + marker]:
                with self.subTest(marker=marker), self.assertRaises(ValueError): hil.transcript(modified)
        for line in ['LSE_LIVE_CFSR=00000000', 'LSE_0_0=' + ' '.join(str(x) for x in fixture()[:64])]:
            with self.assertRaises(ValueError): hil.transcript(raw + line)

    def test_fault_halt_freeze_or_unrestored_backup_is_refused(self):
        raw = text(fixture())
        for name, value in [('CFSR', 1), ('HFSR', 1), ('BDCR', 1), ('FREEZE', 8), ('DHCSR', 1 << 17)]:
            old = '01000001' if name == 'DHCSR' else '00000000'
            with self.subTest(name=name), self.assertRaises(ValueError):
                hil.transcript(raw.replace(f'LSE_LIVE_{name}={old}', f'LSE_LIVE_{name}={value:08X}'))

    def test_unstable_publication_is_refused(self):
        raw = text(fixture()).replace('LSE_1_0=2 ', 'LSE_1_0=1 ')
        with self.assertRaises(ValueError): hil.transcript(raw)

    def test_native_metadata_and_fixture_stack_preflight(self):
        import argparse
        args = argparse.Namespace(meta=Path(sys.argv_native_meta))
        plan = lse.prepare(args.meta, ROOT, expected_mode='timing-probe')
        audit = hil.Audit(Path(plan['image']).read_bytes())
        report = audit.run([{'name': n, 'symbol': n} for n in ('Reset', 'main', 'HardFault', 'DefaultHandler')])
        with (Path(sys.argv_output) / 'stack-extraction.json').open('x', encoding='utf-8') as stream:
            import json
            json.dump(report, stream, indent=2)
        self.assertEqual(len(report['roots']), 4)
        self.assertTrue(all(r['reachable_gap_sites'] == 0 for r in report['roots']))
        bound = max(r['ordinary_call_chain_upper_bytes'] for r in report['roots']) + 232
        self.assertLessEqual(bound, 8192)
        script = hil.script_for('0483:374b:02290191523200213638414B', Path(plan['image']).read_bytes(), plan['record'])
        self.assertEqual(script.count('LSE_CAPTURE_ARMED_ONCE'), 1)
        self.assertIn('sleep 9000', script)
        self.assertNotIn('mww 0x40023870 ', script)
        self.assertNotIn('HSITRIM', script)

if __name__ == '__main__':
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-meta', required=True)
    parser.add_argument('--output', required=True)
    args = parser.parse_args()
    sys.argv_native_meta, sys.argv_output = args.build_meta, args.output
    Path(args.output).mkdir(parents=True, exist_ok=False)
    unittest.main(argv=[sys.argv[0]], verbosity=2)
