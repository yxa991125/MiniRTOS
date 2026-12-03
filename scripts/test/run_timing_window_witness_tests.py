"""Offline parser and serial session regression; never opens a port."""
import argparse
import hashlib
import json
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT/'scripts/lib'))
import timing_window_witness as w

NONCE = '00000001000000020000000300000004'
def line(action='START', now=1000, deadline=120_000_100, nonce=NONCE):
    stage, phase = {'START':(1,2),'END':(2,2),'FROZEN':(3,4)}[action]
    return (f'TIMING v=2 action={action} nonce={nonce} stage={stage} phase={phase} '
            f'invalid=0 clock=1 now_lo={now & 0xffffffff} now_hi={now >> 32} '
            f'deadline_lo={deadline & 0xffffffff} deadline_hi={deadline >> 32}\r\n').encode('ascii')

class Tests(unittest.TestCase):
    def test_matches_rust_dispatch_wire(self):
        self.assertEqual(w.parse(line())['now'], 1000)
        self.assertEqual(w.request('START', NONCE), b'TIMING START 00000001000000020000000300000004\r\n')

    def test_complete_bracket_is_not_physical_acceptance(self):
        s = w.Session(NONCE)
        s.accept(line())
        s.accept(line('END',80_000_000), load_succeeded=True)
        s.accept(line('FROZEN',120_001_000,120_000_200), load_succeeded=True)
        result = s.bracket()
        self.assertTrue(result['same_capture_bracket'])
        self.assertFalse(result['physical_frequency_proven'])
        self.assertFalse(result['timing_performance_accepted'])
        self.assertEqual(result['deadline_tick'],120_000_100)
        self.assertEqual(result['drain_tick'],120_000_200)

    def test_raw_bytes_no_cleaning_or_missing_crlf(self):
        for raw in [line().decode(), b'\0'+line(), b' '+line(), line().replace(b'\r\n',b'\n'),
                    line().rstrip(), line()+line(), b'ERR timing_session\r\n']:
            with self.subTest(raw=raw), self.assertRaises(w.Refusal): w.parse(raw)

    def test_unknown_or_repeated_fields_refused(self):
        for raw in [line().replace(b'v=2',b'v=1'),line().replace(b'clock=1',b'clock=1 clock=1'),
                    line().replace(b'invalid=0',b'invalid=1'),line().replace(b'clock=1',b'clock=0'),
                    line().replace(b'stage=1',b'stage=2'),line().replace(b'phase=2',b'phase=4')]:
            with self.subTest(raw=raw), self.assertRaises(w.Refusal): w.parse(raw)

    def test_width_origin_and_expired_phase_two(self):
        for raw in [line(now=2**64),line(deadline=2**64),line(now=99),line(deadline=119_999_999),
                    line('END',120_000_100),line().replace(b'now_lo=1000',b'now_lo=01000'),
                    line().replace(b'now_lo=1000',b'now_lo=-1'),
                    line().replace(b'now_lo=1000',b'now_lo=4294967296')]:
            with self.subTest(raw=raw), self.assertRaises(w.Refusal): w.parse(raw)

    def test_exact_room_boundary(self):
        w.parse(line(now=30_000_100))
        with self.assertRaises(w.Refusal): w.parse(line(now=30_000_101))

    def test_reset_error_and_wrong_nonce_do_not_advance(self):
        s = w.Session(NONCE); s.accept(line())
        for raw in [b'ERR timing_session\r\n',line('END',2000,nonce='1'*32)]:
            with self.assertRaises(w.Refusal): s.accept(raw, load_succeeded=True)
            self.assertEqual(len(s.rows),1)

    def test_duplicate_and_skipped_actions(self):
        s = w.Session(NONCE); s.accept(line())
        for raw in [line(),line('FROZEN',120_001_000)]:
            with self.assertRaises(w.Refusal): s.accept(raw, load_succeeded=True)
            self.assertEqual(len(s.rows),1)

    def test_failed_or_missing_worker_is_not_a_completed_load(self):
        for success in [False,None,1,'true']:
            s = w.Session(NONCE); s.accept(line())
            with self.assertRaises(w.Refusal): s.accept(line('END',2000),load_succeeded=success)
            self.assertEqual(len(s.rows),1)

    def test_changed_deadline_or_backwards_time(self):
        for raw in [line('END',999),line('END',2000,120_000_101)]:
            s = w.Session(NONCE); s.accept(line())
            with self.assertRaises(w.Refusal): s.accept(raw,load_succeeded=True)

    def test_missing_final_receipt(self):
        s = w.Session(NONCE); s.accept(line())
        with self.assertRaises(w.Refusal): s.bracket()
        s.accept(line('END',2000), load_succeeded=True)
        with self.assertRaises(w.Refusal): s.bracket()

    def test_nonce_canonical_nonzero(self):
        for nonce in ['0'*32, 'ABCDEF01'*4, 'g'*32, '', NONCE+'0', None]:
            with self.assertRaises(w.Refusal): w.Session(nonce)

    def test_high_words_and_low_word_rollover(self):
        for origin in [0xffffffff-10, w.MAX-w.SPAN]:
            s = w.Session(NONCE)
            self.assertEqual(s.accept(line(now=origin,deadline=origin+w.SPAN))['now'],origin)
            self.assertEqual(s.accept(line('END',origin+20,origin+w.SPAN),load_succeeded=True)['now'],origin+20)

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=False)
    with (args.output/'tests.log').open('x',encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    paths = [Path(__file__),Path(w.__file__)]
    receipt = dict(status='PASS' if result.wasSuccessful() else 'FAIL',tests=result.testsRun,
        failures=len(result.failures),errors=len(result.errors),hardware_access=False,
        inputs={p.relative_to(ROOT).as_posix():hashlib.sha256(p.read_bytes()).hexdigest().upper() for p in paths})
    (args.output/'result.json').write_text(json.dumps(receipt,indent=2),encoding='utf-8')
    print(json.dumps(receipt))
    sys.exit(0 if result.wasSuccessful() else 1)
