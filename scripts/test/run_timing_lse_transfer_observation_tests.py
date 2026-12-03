"""Offline tests for the fixed non-halting B2 transfer comparison."""
from pathlib import Path
import struct
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import timing_lse_transfer_observation as d
from run_timing_lse_clock_fixed_tests import arguments
from run_timing_lse_read_observation_tests import ADDRESSES, packet


def args():
    value = arguments()
    value.irq_capture = True
    value.transfer_observation = True
    value.read_observation = False
    return value


def raw(words, mode, status=0x50001):
    values = list(struct.pack('<'+'I'*len(words), *words)) if mode == 'byte-block' else words
    return ' '.join(map(str, [status]+values+[status])).encode('ascii')


class Tests(unittest.TestCase):
    def test_native_plan_has_exact_three_ranges_and_no_writes(self):
        plan = d.TransferObservationBackend(args(), ROOT/'runs').prepare_plan()['transfer_observation']
        self.assertEqual(len(plan['ranges'])*len(plan['modes']), 9)
        self.assertEqual(plan['halt_commands'], 0)
        self.assertEqual(plan['configuration_writes'], 0)
        self.assertEqual(plan['performance_samples'], 0)
        self.assertNotEqual(plan['vector_bytes_hex'], '00'*16)

    def test_wrong_modes_refused(self):
        for key, value in [('read_observation', True), ('irq_capture', False),
                           ('metrics_load', 'errors'), ('metrics_cts', True)]:
            a = args();setattr(a, key, value)
            with self.assertRaises(ValueError):
                d.TransferObservationBackend(a, ROOT/'runs').prepare_plan()

    def test_commands_are_read_only_and_fixed(self):
        for mode in d.MODES:
            cmd = d.command(0x20003da8, 64, mode)
            for forbidden in ('halt', 'resume', 'reset', 'write', 'mww', 'while', 'sleep'):
                self.assertNotIn(forbidden, cmd)
            self.assertEqual(cmd.count('read_memory'), 18 if mode == 'word-single' else 3)
        for address, size, mode in [(1, 4, 'word-block'), (0, 512, 'byte-block'), (0, 4, 'bad')]:
            with self.assertRaises(ValueError):d.command(address, size, mode)

    def test_all_modes_preserve_little_endian_words(self):
        expected = [0x20020000, 0x08001235, 0, 0xffffffff]
        for mode in d.MODES:
            got = d.parse(raw(expected, mode), 16, mode)
            self.assertEqual(got['words'], expected)
            self.assertFalse(got['sampled_halt'])

    def test_bad_lengths_widths_and_modes_refused(self):
        for data, mode in [(b'1', 'word-block'), (b'1 4294967296 1', 'word-block'),
                           (b'1 256 0 0 0 1', 'byte-block'), (b'1 2 1', 'bad')]:
            with self.assertRaises(ValueError):d.parse(data, 4, mode)

    def test_zero_data_retained_and_never_accepted_as_performance(self):
        with tempfile.TemporaryDirectory() as tmp:
            backend = object.__new__(d.TransferObservationBackend)
            backend.run = Path(tmp)
            backend.plan = dict(addresses=ADDRESSES, transfer_observation=dict(
                ranges=[dict(name='vectors', address=0x08000000, size=16)], vector_bytes_hex='11'*16))
            with patch.object(d.retained, 'Control') as control:
                control.return_value.call.side_effect = [packet(0x50001)]+[
                    raw([0]*4, mode) for mode in d.MODES]+[packet(0x50001)]
                _, result = backend.capture(SimpleNamespace(connection=object()), lambda _:None, False)
            self.assertEqual(len(result['records']), 3)
            self.assertFalse(any(r['matches_elf'] for r in result['records']))
            self.assertEqual(result['performance_samples'], 0)
            self.assertFalse(result['timing_performance_accepted'])

    def test_unexpected_halt_stops_before_next_transfer(self):
        with tempfile.TemporaryDirectory() as tmp:
            backend = object.__new__(d.TransferObservationBackend)
            backend.run = Path(tmp)
            backend.plan = dict(addresses=ADDRESSES, transfer_observation=dict(
                ranges=[dict(name='boot', address=ADDRESSES['boot'], size=64)]))
            with patch.object(d.retained, 'Control') as control:
                control.return_value.call.side_effect = [packet(0x50001),raw([0]*16,'word-block',0x30003)]
                with self.assertRaises(ValueError):
                    backend.capture(SimpleNamespace(connection=object()),lambda _:None,False)
                self.assertEqual(control.return_value.call.call_count, 2)
            self.assertTrue((backend.run/'boot-word-block.json').exists())


if __name__ == '__main__':unittest.main()
