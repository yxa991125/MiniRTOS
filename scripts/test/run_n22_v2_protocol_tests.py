"""Offline v1/v2 protocol, conservation and causal readout regression tests."""
import argparse
from copy import deepcopy
import io
import json
from pathlib import Path
import struct
import sys
import unittest
from elftools.elf.elffile import ELFFile

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import timing_calibration as c
import timing_lse_irq as irq
import timing_lse_prepared as prepared
import timing_lse_prepared_readout as readout
import timing_metrics as metrics
import timing_svc_envelope as envelope
from run_timing_calibration_tests import Clock, sample
from run_timing_metrics_tests import fixture, pack
from run_timing_lse_irq_tests import mutate_attr


def witness(cycles=8400, ticks=100, slot=3, switches=2,
            zero_cycles=4200, zero_ticks=50, zero_slot=1, samples=3):
    return struct.pack('<4H6I', 0, 0xffff, 2, 3, cycles | (slot << 24), ticks, switches,
                       zero_cycles | (zero_slot << 24), zero_ticks, samples)


def layout(v2=True):
    result = dict(symbol=irq.SYMBOL, bytes=60, address=0x20002000,
                  field_offsets={name: 4*i for i, name in enumerate(irq.FIELDS_V2 if v2 else irq.FIELDS)})
    if v2:
        result['protocol'] = irq.PROTOCOL_V2
    return result


def record(**changes):
    raw = dict.fromkeys(irq.FIELDS_V2, 0)
    raw.update(publication=2, captures=130, windows=1, first=0xfffffff0, last=84,
               in_window=2, minimum_window_ticks=12800, maximum_window_ticks=12800,
               minimum_interval_ticks=100, maximum_interval_ticks=100, total_ticks_lo=12900)
    raw.update(changes)
    return struct.pack('<15I', *(raw[k] for k in irq.FIELDS_V2))


class WitnessTests(unittest.TestCase):
    def check(self, data, maximum=8400, protocol=envelope.WITNESS_V2_PROTOCOL):
        return envelope.evaluate_witness(data, maximum, protocol=protocol)

    def test_separate_buckets_and_conservative_flags(self):
        r = self.check(witness())
        self.assertEqual(r['protocol'], envelope.WITNESS_V2_PROTOCOL)
        self.assertEqual(r['switch_counter_width_bits'], 16)
        self.assertEqual((r['maximum_cycles'], r['arena_slot'], r['context_switch_delta']), (8400, 3, 2))
        self.assertEqual((r['zero_switch_maximum_cycles'], r['zero_switch_arena_slot'],
                          r['zero_switch_samples'], r['zero_switch_nominal_counter_span_us']), (4200, 1, 3, 50))
        for key in ('timing_performance_accepted', 'physical_calibration_verified',
                    'zero_switch_count_proves_irq_absence', 'scheduling_cost_subtracted'):
            self.assertIs(r[key], False)
        for key in ('zero_switch_observed', 'zero_switch_full_caller_envelope_included',
                    'zero_switch_preemption_may_include_irq'):
            self.assertIs(r[key], True)

    def test_empty_and_switched_only(self):
        for cycles, switches in [(0, 0), (8400, 1)]:
            r = self.check(witness(cycles=cycles, ticks=100 if cycles else 0, slot=0,
                switches=switches, zero_cycles=0, zero_ticks=0, zero_slot=0, samples=0), cycles)
            self.assertFalse(r['zero_switch_observed'])
            self.assertIsNone(r['zero_switch_nominal_counter_span_us'])
            for key in ('zero_switch_maximum_cycles', 'zero_switch_tim2_ticks', 'zero_switch_arena_slot'):
                self.assertIsNone(r[key])

    def test_exact_capacity_ratio_and_counter_boundaries(self):
        for cycles, ticks in [(1, 0), (84, 0), (8400, 99), (0xffffff, 199728), (1, 1_000_000)]:
            r = self.check(witness(cycles=cycles, ticks=ticks, switches=0, zero_cycles=cycles,
                zero_ticks=ticks, zero_slot=3, samples=0xffffffff), cycles)
            self.assertEqual(r['zero_switch_maximum_cycles'], cycles)
        self.check(witness(switches=0xffff))
        for switches in (0x10000, 0xffffffff):
            with self.subTest(switches=switches), self.assertRaises(c.Refusal):
                self.check(witness(switches=switches))

    def test_reserved_bits_and_sample_bounds(self):
        for index in (4, 7):
            for bit in range(26, 32):
                words = list(struct.unpack('<4H6I', witness()))
                words[index] |= 1 << bit
                with self.subTest(index=index, bit=bit), self.assertRaises(c.Refusal):
                    self.check(struct.pack('<4H6I', *words))
        for kw in [dict(ticks=98), dict(ticks=1_000_001), dict(zero_ticks=48),
                   dict(zero_ticks=1_000_001), dict(zero_cycles=0), dict(zero_cycles=8401),
                   dict(samples=0), dict(switches=0), dict(cycles=0, ticks=0),
                   dict(zero_cycles=0, zero_slot=0, zero_ticks=0, samples=0, switches=0)]:
            with self.subTest(kw=kw), self.assertRaises(c.Refusal):
                self.check(witness(**kw), kw.get('cycles', 8400))
        for kw in [dict(ticks=1), dict(slot=1), dict(switches=1)]:
            base = dict(cycles=0, ticks=0, slot=0, switches=0, zero_cycles=0, zero_ticks=0, zero_slot=0, samples=0)
            base.update(kw)
            with self.subTest(empty=kw), self.assertRaises(c.Refusal):
                self.check(witness(**base), 0)

    def test_v1_and_length_mismatch(self):
        v1 = struct.pack('<8I', 0, 0, 0, 0, 8400, 100, 3, 0)
        self.assertEqual(envelope.evaluate_witness(v1, 8400)['protocol'], 'svc-envelope-witness-v1')
        for protocol in (None, 'svc-envelope-witness-v1'):
            self.assertEqual(self.check(v1, protocol=protocol)['protocol'], 'svc-envelope-witness-v1')
        for data in (witness()[:-1], witness() + bytes(8), bytearray(witness()), b''):
            with self.subTest(data=data), self.assertRaises(c.Refusal):
                self.check(data)
        with self.assertRaises(c.Refusal):
            self.check(witness(), protocol='unknown')
        for maximum in [True, -1, 0x1000000, 8401]:
            with self.assertRaises(c.Refusal):
                self.check(witness(), maximum)

    def test_malformed_witness_descriptors_refused(self):
        row = dict(protocol=envelope.WITNESS_V2_PROTOCOL, symbol=envelope.WITNESS_SYMBOL,
                   bytes=32, field_offsets=envelope.WITNESS_V2_FIELDS, address=0x20001000)
        malformed = [None, [], 'witness', {}] + [{k: v for k, v in row.items() if k != missing}
                                               for missing in row]
        for descriptor in malformed:
            with self.subTest(descriptor=descriptor), self.assertRaises(c.Refusal):
                envelope.witness_regions(dict(svc_envelope_witness=descriptor, svc_envelope={},
                                              metrics={}, symbols={}))

    def test_descriptor_versions_and_overlap(self):
        self.assertEqual(envelope.WITNESS_V2_SIZE, 32)
        self.assertEqual(envelope.WITNESS_V2_FIELDS, dict(overall_cycles_slot=8, overall_ticks=12,
            overall_switches=16, zero_switch_cycles_slot=20, zero_switch_ticks=24, zero_switch_samples=28))
        for size, protocol, fields in [(32, 'svc-envelope-witness-v1', envelope.WITNESS_FIELDS),
                                       (32, envelope.WITNESS_V2_PROTOCOL, envelope.WITNESS_V2_FIELDS)]:
            row = dict(symbol=envelope.WITNESS_SYMBOL, bytes=size, protocol=protocol,
                       field_offsets=fields, address=0x20001000)
            plan = dict(svc_envelope_witness=row, svc_envelope=dict(address=0x20000000, bytes=4),
                        metrics={}, symbols={})
            self.assertEqual(envelope.witness_regions(plan), (row['address'], row['address']+size))
            other_fields = envelope.WITNESS_FIELDS if protocol == envelope.WITNESS_V2_PROTOCOL else envelope.WITNESS_V2_FIELDS
            for change in [dict(bytes=40), dict(protocol='unknown'), dict(field_offsets=other_fields),
                           dict(field_offsets={}), dict(address=0x20000000), dict(address=0x2000fffc)]:
                with self.subTest(change=change), self.assertRaises(c.Refusal):
                    envelope.witness_regions({**plan, 'svc_envelope_witness': {**row, **change}})
            with self.assertRaises(c.Refusal):
                envelope.witness_regions({**plan, 'svc_deferred': dict(address=row['address']+size-4, bytes=36)})


class LseTests(unittest.TestCase):
    def test_total_wrap_and_conservation_boundaries(self):
        r = irq.evaluate(record(), layout())
        self.assertEqual(r['total_ticks'], 12900)
        for total in (5120000000, 5120000100, 5171200000):
            r = irq.evaluate(record(captures=51200001, windows=400000, in_window=1, first=0, last=0,
                maximum_window_ticks=12928, maximum_interval_ticks=101,
                total_ticks_lo=total & c.MASK, total_ticks_hi=total >> 32), layout())
            self.assertEqual(r['total_ticks'], total)
            self.assertIsNone(r['frequency_floor_hz'])
            self.assertFalse(r['physical_calibration_verified'])
            self.assertFalse(r['timing_performance_accepted'])

    def test_invalid_counts_bounds_totals_and_failures(self):
        for change in [dict(total_ticks_lo=12899), dict(total_ticks_lo=12901), dict(total_ticks_hi=1),
                       dict(total_ticks_lo=c.MASK, total_ticks_hi=c.MASK), dict(windows=0),
                       dict(captures=129), dict(in_window=0), dict(in_window=129),
                       dict(minimum_interval_ticks=0), dict(maximum_interval_ticks=irq.LIMIT),
                       dict(minimum_window_ticks=12799), dict(maximum_window_ticks=12801),
                       dict(maximum_window_ticks=irq.LIMIT), dict(last=83), dict(last=85),
                       dict(rejected_before=16), dict(rejected_after=16)]:
            with self.subTest(change=change), self.assertRaises(c.Refusal):
                irq.evaluate(record(**change), layout())
        for error in range(1, 9):
            with self.assertRaises(c.Refusal):
                irq.evaluate(record(error=error), layout())

    def test_five_states_and_v1_exact_refusals(self):
        for state in range(5):
            self.assertEqual(irq.publication(record(publication=state), layout()), state)
            if state != 2:
                with self.assertRaises(c.Refusal):
                    irq.evaluate(record(publication=state), layout())
            if state > 2:
                for old in (None, layout(False)):
                    with self.assertRaises(c.Refusal):
                        irq.publication(record(publication=state), old)
        for state in [5, 0xffffffff] + [0x80000000 | code for code in (1, 8, 0x100, 0x101, 0x102, 0x103, 0x200)]:
            with self.assertRaises(c.Refusal):
                irq.publication(record(publication=state), layout())
        for data in (b'', record()[:-1], bytearray(record())):
            with self.assertRaises(c.Refusal):
                irq.publication(data, layout())

    def test_versioned_layout_and_v1_evaluation(self):
        old = layout(False)
        self.assertEqual(irq.region(old), irq.region({**old, 'protocol': 'lse-irq-record-v1'}))
        v1 = struct.pack('<15I', 2, 130, 1, 0xfffffff0, 84, 2, 12800, 12800, 100, 100, 0, 12800, 0, 0, 0)
        self.assertEqual(irq.evaluate(v1, old)['protocol'], 'lse-irq-record-v1')
        for bad in [{**old, 'protocol': irq.PROTOCOL_V2}, {**layout(), 'protocol': 'lse-irq-record-v1'},
                    {**layout(), 'protocol': 'unknown'}, {**layout(), 'bytes': 56},
                    {**layout(), 'address': 0x2000fffc}]:
            with self.assertRaises(c.Refusal):
                irq.region(bad)


class AssociationTests(unittest.TestCase):
    def setUp(self):
        self.reference = irq.evaluate(record(), layout())
        self.bracket = dict(start_tick=1000, end_tick=1200, elapsed_ticks=200)
        self.window = dict(phase=4, end_lo=1190, end_hi=0)

    def test_cold_prefix_and_full_window_without_frequency_claim(self):
        r = readout.associate(self.bracket, self.reference, self.window)
        self.assertEqual(r['protocol'], 'prepared-lse-counter-bracket-v2')
        self.assertEqual(r['captured_total_cycles'], 12900)
        self.assertEqual(r['unlocated_cycle_slack'], 84*201-12900)
        for key in ('cold_prefix_covered', 'full_metric_window_covered', 'same_run_reference', 'counter_alias_excluded'):
            self.assertIs(r[key], True)
        self.assertIsNone(r['frequency_floor_hz'])
        self.assertIs(r['timing_performance_accepted'], False)
        old = {**self.reference, 'protocol': 'lse-irq-record-v1'}
        self.assertFalse(readout.associate(self.bracket, old, self.window)['cold_prefix_covered'])

    def test_unknown_or_missing_protocol_refused(self):
        for protocol in ('unknown', None):
            reference = {k: v for k, v in self.reference.items() if k != 'protocol'}
            if protocol is not None:
                reference['protocol'] = protocol
            with self.subTest(protocol=protocol), self.assertRaises(c.Refusal):
                readout.associate(self.bracket, reference, self.window)

    def test_inconsistent_elapsed_ticks_refused(self):
        for protocol in ('lse-irq-record-v1', irq.PROTOCOL_V2):
            with self.subTest(protocol=protocol), self.assertRaises(c.Refusal):
                readout.associate({**self.bracket, 'elapsed_ticks': 201},
                                  {**self.reference, 'protocol': protocol}, self.window)

    def test_bad_end_span_alias_and_slack(self):
        for change in [dict(phase=3), dict(end_lo=1000), dict(end_lo=1201), dict(end_hi=1)]:
            with self.assertRaises(c.Refusal):
                readout.associate(self.bracket, self.reference, {**self.window, **change})
        for elapsed in (0, 20_200, 1 << 32):
            with self.assertRaises(c.Refusal):
                readout.associate({**self.bracket, 'elapsed_ticks': elapsed,
                    'end_tick': self.bracket['start_tick'] + elapsed}, self.reference, self.window)
        # Make the exact slack bound a multiple of 84, then exceed it by one tick.
        reference = deepcopy(self.reference)
        reference['raw']['maximum_interval_ticks'] = 126
        reference['total_ticks'] = 12852
        elapsed = (12852 + 252 + 84*20000)//84 - 1
        readout.associate({**self.bracket, 'elapsed_ticks': elapsed,
            'end_tick': self.bracket['start_tick'] + elapsed}, reference, self.window)
        with self.assertRaises(c.Refusal):
            readout.associate({**self.bracket, 'elapsed_ticks': elapsed+1,
                'end_tick': self.bracket['start_tick'] + elapsed+1}, reference, self.window)


class CollectionTests(unittest.TestCase):
    def collect(self, states, v2=True):
        plan = json.loads((ROOT/'runs/queue-cost/20261124-b2-prepared/resource-v2/abi-plan.json').read_bytes())
        if v2:
            old = plan['lse_irq_reference']
            plan['lse_irq_reference'] = {**old, **layout(), 'address': old['address']}
        clock = Clock()
        payload = pack(plan, fixture(plan))['window']
        calls, callbacks = [], []
        states = iter(states)

        class Reader:
            def read(self, addresses):
                return sample()['words']

            def read_metric(self, label):
                calls.append(label)
                return payload if label == 'window' else record(publication=next(states))

        def frozen(*args):
            callbacks.append(tuple(calls))
            return 'frozen'

        result = metrics.collect(Reader(), plan, lambda event: None, now=clock.read,
                                 sleep=clock.sleep, frozen_snapshot=frozen)
        self.assertEqual(result, 'frozen')
        self.assertEqual(len(callbacks), 1)
        return calls

    def test_waits_for_frozen_before_callback(self):
        self.assertEqual(self.collect([1, 3, 4, 2]), ['window', 'lse'] * 4)

    def test_v1_callback_order_unchanged(self):
        self.assertEqual(self.collect([], False), ['window'])

    def test_unstarted_failed_or_never_frozen_refused(self):
        for states in ([0], [0x80000100], [5], [3]*525):
            with self.assertRaises(c.Refusal):
                self.collect(states)


class NativeLayoutTests(unittest.TestCase):
    def test_malformed_v2_dwarf_refused(self):
        data = self.elf.read_bytes()
        plan = dict(metrics={}, symbols={})
        plan['svc_envelope'] = envelope.bind(data, plan, True)
        row = envelope.bind_witness(data, plan)
        elf = ELFFile(io.BytesIO(data))
        die = elf.get_dwarf_info().get_DIE_from_refaddr(row['witness_type_die'])
        members = {d.attributes['DW_AT_name'].value: d for d in die.iter_children() if d.tag == 'DW_TAG_member'}
        starts = members[b'starts'].get_DIE_from_attribute('DW_AT_type')
        scalar = starts.get_DIE_from_attribute('DW_AT_type')
        count = next(d for d in starts.iter_children() if d.tag == 'DW_TAG_subrange_type')
        mutations = [(die, 'DW_AT_byte_size', 40), (count, 'DW_AT_count', 3),
                     (scalar, 'DW_AT_byte_size', 4), (scalar, 'DW_AT_encoding', 5),
                     (members[b'starts'], 'DW_AT_data_member_location', 4),
                     (members[b'overall'], 'DW_AT_data_member_location', 16),
                     (members[b'zero_switch'], 'DW_AT_data_member_location', 28)]
        for name in (b'overall', b'zero_switch'):
            bucket = members[name].get_DIE_from_attribute('DW_AT_type')
            mutations.append((bucket, 'DW_AT_byte_size', 16))
            for member in bucket.iter_children():
                if member.tag == 'DW_TAG_member':
                    mutations.append((member, 'DW_AT_data_member_location', 12))
        for target, key, value in mutations:
            with self.subTest(die=target.offset, key=key), self.assertRaises(c.Refusal):
                envelope.bind_witness(mutate_attr(data, target.offset, key, value), plan)

    def test_real_arm_dwarf_and_sizes(self):
        data = self.elf.read_bytes()
        plan = dict(metrics={}, symbols={})
        plan['svc_envelope'] = envelope.bind(data, plan, True)
        w = envelope.bind_witness(data, plan)
        self.assertEqual((w['protocol'], w['bytes'], w['field_offsets']),
                         (envelope.WITNESS_V2_PROTOCOL, 32, envelope.WITNESS_V2_FIELDS))
        lse = irq.bind(data)
        self.assertEqual((lse['protocol'], lse['bytes']), (irq.PROTOCOL_V2, 60))
        p = prepared.bind(data)
        self.assertEqual(p['bytes'], 36)
        for row in (w, lse, p):
            print(f"{row['symbol']}={row['bytes']}", flush=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--elf', type=Path, help='Optional freshly built ARM ELF for exact v2 DWARF checks')
    args = parser.parse_args()
    classes = [WitnessTests, LseTests, AssociationTests, CollectionTests]
    if args.elf:
        NativeLayoutTests.elf = args.elf
        classes.append(NativeLayoutTests)
    suite = unittest.TestSuite(unittest.defaultTestLoader.loadTestsFromTestCase(cls) for cls in classes)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    raise SystemExit(0 if result.wasSuccessful() else 1)
