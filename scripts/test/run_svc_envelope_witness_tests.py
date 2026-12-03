"""Actual ELF layout and synthetic readout checks; no resource admission or device I/O."""
import argparse
from copy import deepcopy
from datetime import datetime
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import unittest
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import timing_metrics as metrics
import timing_metrics_image as image
import timing_svc_envelope as span
import timing_lse_irq as reference
import run_timing_metrics_tests as retained
from run_timing_lse_irq_tests import reference_data, mutate_attr
from elftools.elf.elffile import ELFFile


def record(cycles=8300, ticks=100, slot=2, switches=2):
    return struct.pack('<8I', 5, 8, 9, 12, cycles, ticks, slot, switches)


def layout(data):
    clock = image.image.image_layout(data, 13)
    plan = dict(metrics=image.metric_layout(data, lse_reference=True), symbols=clock['symbols'],
        addresses={}, metric_abi=image.LSE_ABI, lse_irq_reference=reference.bind(data),
        metrics_protocol=image.LSE_ABI, firmware_sha256=hashlib.sha256(data).hexdigest().upper(), profile='offline')
    plan['svc_envelope'] = span.bind(data, plan, True)
    witness = span.bind_witness(data, plan)
    if witness is not None:
        plan['svc_envelope_witness'] = witness
    image.regions(plan)
    return plan


def payloads(plan):
    result = retained.pack(plan, retained.fixture(plan))
    result.update(span=struct.pack('<I', 8300), span_witness=record(), lse=reference_data())
    return result


class Reader(retained.Reader):
    def __init__(self, plan, clock, **kwargs):
        super().__init__(plan, clock, **kwargs)
        self.payloads = payloads(plan)


class Tests(unittest.TestCase):
    def ready_plan(self):
        return {**deepcopy(self.plan), 'ready_role_order': image.READY_ROLE_ORDER,
                'metric_roles': list(image.READY_ROLES), 'ready_arena_starts': list(image.READY_ARENAS)}

    def test_ready_roles_match_arena_slots_with_distinct_statistics(self):
        plan = self.ready_plan()
        raw = retained.fixture(plan)
        for index, row in enumerate(metrics.unbank(raw['ready'])['tasks']):
            row['selected'] = retained.hist(10 + index)
            row['responded'] = retained.hist(20 + index)
        values = {**payloads(plan), **retained.pack(plan, raw)}
        new = metrics.evaluate(plan, values)
        old = metrics.evaluate(self.plan, values)
        self.assertEqual([row['role'] for row in new['ready']['tasks']], ['command', 'health', 'rx', 'tx'])
        self.assertEqual([(row['selected']['maximum'], row['responded']['maximum']) for row in new['ready']['tasks']],
                         [(10, 20), (11, 21), (12, 22), (13, 23)])
        self.assertEqual(new['ready']['role_order'], 'f411-arena-v1')
        self.assertEqual(new['ready']['arena_starts'], [0x20018000, 0x2001a000, 0x2001c000, 0x2001d000])
        self.assertEqual({k: v for k, v in old.items() if k != 'ready'},
                         {k: v for k, v in new.items() if k != 'ready'})
        for key in ('totals', 'faults'):
            self.assertEqual(old['ready'][key], new['ready'][key])
        for a, b in zip(old['ready']['tasks'], new['ready']['tasks']):
            self.assertEqual({k: v for k, v in a.items() if k != 'role'},
                             {k: v for k, v in b.items() if k != 'role'})

    def test_unversioned_ready_reports_keep_historical_labels(self):
        result = metrics.evaluate(self.plan, payloads(self.plan))
        self.assertEqual([row['role'] for row in result['ready']['tasks']], ['command', 'rx', 'tx', 'health'])
        self.assertNotIn('role_order', result['ready'])
        self.assertNotIn('arena_starts', result['ready'])

    def test_bad_ready_role_bindings_refused_without_transport(self):
        cases = [dict(ready_role_order='other'), dict(ready_role_order=None),
                 dict(metric_roles=['command', 'rx', 'tx', 'health']), dict(metric_roles='command,health,rx,tx'),
                 dict(ready_arena_starts=list(reversed(image.READY_ARENAS))),
                 dict(ready_arena_starts=[float(v) for v in image.READY_ARENAS]), dict(ready_arena_starts=[])]
        for changes in cases:
            plan = {**self.ready_plan(), **changes}
            connection = retained.Connection([])
            with self.subTest(changes=changes), self.assertRaises(metrics.c.Refusal):
                metrics.MetricsReader(connection, plan)
            self.assertEqual(connection.sent, [])
        for missing in ('metric_roles', 'ready_arena_starts', 'ready_role_order'):
            plan = self.ready_plan()
            plan.pop(missing)
            with self.subTest(missing=missing), self.assertRaises(metrics.c.Refusal):
                image.regions(plan)

    def test_empty_ready_slot_uses_correct_role_without_hiding_gap(self):
        plan = self.ready_plan()
        raw = retained.fixture(plan)
        ready = metrics.unbank(raw['ready'])
        ready['tasks'][1]['selected'] = retained.hist(0, count=0)
        ready['tasks'][1]['responded'] = retained.hist(0, count=0)
        ready['totals'].update(published=3, selected=3, responses_started=3, responses_completed=3)
        result = metrics.evaluate(plan, {**payloads(plan), **retained.pack(plan, raw)})
        self.assertEqual(result['unobserved']['ready_roles'], ['health'])
        self.assertFalse(result['timing_performance_accepted'])

    def test_actual_typed_record_is_32_bytes_and_disjoint(self):
        self.assertEqual(self.plan['svc_envelope_witness']['bytes'], 32)
        self.assertEqual(span.bind_witness(self.data, self.plan), self.plan['svc_envelope_witness'])
        image.regions(self.plan)

    def test_same_maximum_is_retained_with_switch_count_without_acceptance(self):
        result = metrics.evaluate(self.plan, payloads(self.plan))
        witness = result['svc_envelope_witness']
        self.assertEqual((witness['maximum_cycles'], witness['tim2_ticks'], witness['arena_slot'],
                          witness['context_switch_delta']), (8300, 100, 2, 2))
        self.assertTrue(witness['context_switch_path_observed'])
        self.assertFalse(witness['different_task_execution_proven'])
        self.assertFalse(witness['scheduling_cost_subtracted'])
        self.assertFalse(result['timing_performance_accepted'])
        self.assertEqual(result['svc_envelope_observation']['maximum_upper_cycles'], 8300)

    def test_zero_delta_does_not_prove_irq_absence(self):
        result = span.evaluate_witness(record(switches=0), 8300)
        self.assertFalse(result['context_switch_path_observed'])
        self.assertFalse(result['zero_switch_count_proves_irq_absence'])

    def test_all_raw_unsigned_switch_deltas_remain_visible(self):
        self.assertEqual(span.evaluate_witness(record(switches=0xffffffff), 8300)['context_switch_delta'], 0xffffffff)

    def test_empty_maximum_allows_start_counters_but_not_sample_fields(self):
        result = span.evaluate_witness(record(cycles=0, ticks=0, slot=0, switches=0), 0)
        self.assertFalse(result['observed'])
        for key in ('ticks', 'slot', 'switches'):
            args = dict(cycles=0, ticks=0, slot=0, switches=0)
            args[key] = 1
            with self.subTest(key=key), self.assertRaises(metrics.c.Refusal):
                span.evaluate_witness(record(**args), 0)

    def test_missing_extra_and_malformed_payloads_refused(self):
        good = payloads(self.plan)
        for data in (b'', bytes(28), bytes(36), bytearray(32)):
            with self.subTest(data=data), self.assertRaises(metrics.c.Refusal):
                metrics.evaluate(self.plan, {**good, 'span_witness': data})
        with self.assertRaises(metrics.c.Refusal):
            metrics.evaluate(self.plan, {k: v for k, v in good.items() if k != 'span_witness'})
        with self.assertRaises(metrics.c.Refusal):
            metrics.evaluate(self.plan, {**good, 'other': bytes(4)})

    def test_maximum_ratio_tick_capacity_and_slots_refused(self):
        for args in (dict(cycles=8301), dict(ticks=0), dict(ticks=1_000_001), dict(slot=4)):
            with self.subTest(args=args), self.assertRaises(metrics.c.Refusal):
                span.evaluate_witness(record(**args), 8300)
        for maximum in (-1, True, 0x1000000):
            with self.subTest(maximum=maximum), self.assertRaises(metrics.c.Refusal):
                span.evaluate_witness(record(), maximum)

    def test_old_image_without_symbol_keeps_original_readout(self):
        old = layout(self.legacy_data)
        self.assertNotIn('svc_envelope_witness', old)
        values = payloads(old)
        values.pop('span_witness')
        self.assertTrue(metrics.evaluate(old, values)['metrics_readout_verified'])
        with self.assertRaises(metrics.c.Refusal):
            metrics.evaluate(old, {**values, 'span_witness': record()})

    def test_witness_requires_original_envelope(self):
        plan = deepcopy(self.plan)
        plan.pop('svc_envelope')
        with self.assertRaises(metrics.c.Refusal):
            span.bind_witness(self.data, plan)
        with self.assertRaises(metrics.c.Refusal):
            image.regions(plan)

    def test_each_metric_clock_lse_and_span_overlap_refused(self):
        occupied = list(self.plan['metrics'].values()) + list(self.plan['symbols'].values())
        occupied += [self.plan['lse_irq_reference'], self.plan['svc_envelope']]
        for row in occupied:
            plan = deepcopy(self.plan)
            plan['svc_envelope_witness']['address'] = row['address']
            with self.subTest(address=row['address']), self.assertRaises(metrics.c.Refusal):
                image.regions(plan)

    def test_descriptor_range_size_and_offsets_refused(self):
        for key, value in (('address', 0x20018000), ('address', 0x20010000 - 28), ('address', True),
                           ('address', self.plan['svc_envelope_witness']['address'] + 1), ('bytes', 28),
                           ('protocol', 'other'), ('field_offsets', {**span.WITNESS_FIELDS, 'slot': 28})):
            plan = deepcopy(self.plan)
            plan['svc_envelope_witness'][key] = value
            with self.subTest(key=key, value=value), self.assertRaises(metrics.c.Refusal):
                image.regions(plan)

    def test_symbol_size_type_and_duplicate_refused(self):
        elf = ELFFile(io.BytesIO(self.data))
        table = elf.get_section_by_name('.symtab')
        index = next(i for i, s in enumerate(table.iter_symbols()) if s.name == span.WITNESS_SYMBOL)
        at = table['sh_offset'] + index * table['sh_entsize']
        for offset, width, value in ((8, 4, 28), (12, 1, 0x12), (4, 4, 0x20018000)):
            data = bytearray(self.data)
            data[at + offset:at + offset + width] = value.to_bytes(width, 'little')
            with self.subTest(offset=offset), self.assertRaises(metrics.c.Refusal):
                span.bind_witness(bytes(data), self.plan)
        other = next(i for i, s in enumerate(table.iter_symbols()) if s.name == 'CORTEXOS_TIMING_SPAN')
        data = bytearray(self.data)
        start = table['sh_offset'] + other * table['sh_entsize']
        data[start:start + 4] = data[at:at + 4]
        with self.assertRaises(metrics.c.Refusal):
            span.bind_witness(bytes(data), self.plan)

    def test_dwarf_record_size_offsets_array_count_and_scalar_encoding_refused(self):
        elf = ELFFile(io.BytesIO(self.data))
        witness = elf.get_dwarf_info().get_DIE_from_refaddr(self.plan['svc_envelope_witness']['witness_type_die'])
        members = {d.attributes['DW_AT_name'].value: d for d in witness.iter_children() if d.tag == 'DW_TAG_member'}
        starts = members[b'starts'].get_DIE_from_attribute('DW_AT_type')
        count = next(d for d in starts.iter_children() if d.tag == 'DW_TAG_subrange_type')
        scalar = starts.get_DIE_from_attribute('DW_AT_type')
        for die, key, value in ((witness, 'DW_AT_byte_size', 28),
                                (members[b'maximum'], 'DW_AT_data_member_location', 12),
                                (count, 'DW_AT_count', 3), (scalar, 'DW_AT_encoding', 5)):
            data = mutate_attr(self.data, die.offset, key, value)
            with self.subTest(key=key), self.assertRaises(metrics.c.Refusal):
                span.bind_witness(data, self.plan)

    def test_readonly_transport_reads_exactly_eight_words(self):
        values = struct.unpack('<8I', record())
        connection = retained.Connection([(' '.join(map(str, values)) + '\x1a').encode()])
        reader = metrics.MetricsReader(connection, self.plan)
        self.assertEqual(reader.read_metric('span_witness'), record())
        self.assertEqual(connection.sent, [('read_memory 0x%08x 32 8\x1a' %
            self.plan['svc_envelope_witness']['address']).encode()])

    def test_frozen_witness_read_twice_without_deadline_change(self):
        clock = retained.Clock()
        reader = Reader(self.plan, clock)
        events = []
        result = metrics.collect(reader, self.plan, events.append, now=clock.read, sleep=clock.sleep)
        self.assertEqual(reader.calls.count('span_witness'), 2)
        self.assertTrue(result['svc_envelope_witness']['same_maximum_verified'])
        self.assertEqual([e['label'] for e in events if e['event'] == 'metrics-read'].count('span_witness'), 2)

    def test_changed_frozen_witness_refused_without_retry(self):
        clock = retained.Clock()
        count = 0
        def change(n, key, value):
            nonlocal count
            if key == 'span_witness':
                count += 1
                if count == 2:
                    return record(switches=3)
            return value
        reader = Reader(self.plan, clock, mutate=change)
        with self.assertRaisesRegex(metrics.c.Refusal, 'frozen envelope witness changed'):
            metrics.collect(reader, self.plan, lambda e: None, now=clock.read, sleep=clock.sleep)
        self.assertEqual(count, 2)

    def test_partial_transport_stops_without_retry(self):
        connection = retained.Connection([b'1 2\x1a'])
        reader = metrics.MetricsReader(connection, self.plan)
        with self.assertRaises(metrics.c.Refusal):
            reader.read_metric('span_witness')
        with self.assertRaises(metrics.c.Refusal):
            reader.read_metric('span_witness')
        self.assertEqual(len(connection.sent), 1)

    def failed_reader(self, clock, **kwargs):
        reader = Reader(self.plan, clock, **kwargs)
        raw = retained.fixture(self.plan)
        raw['window']['invalid']['v']['value'] = 1
        reader.payloads['window'] = retained.pack(self.plan, raw)['window']
        reader.payloads['span'] = struct.pack('<I', 8300 | (1 << 31))
        return reader

    def test_invalid_window_retains_raw_witness_without_acceptance(self):
        clock = retained.Clock()
        reader = self.failed_reader(clock)
        result = metrics.invalid_window_snapshot(reader, self.plan, reader.payloads['window'],
            lambda e: None, now=clock.read)
        self.assertEqual(reader.calls.count('span_witness'), 2)
        self.assertEqual(result['payload_hex']['span_witness'], record().hex())
        self.assertFalse(result['metrics_readout_verified'])
        self.assertFalse(result['timing_performance_accepted'])

    def test_invalid_window_changed_witness_refused(self):
        clock = retained.Clock()
        count = 0
        def change(n, key, value):
            nonlocal count
            if key == 'span_witness':
                count += 1
                if count == 2:
                    return record(switches=3)
            return value
        reader = self.failed_reader(clock, mutate=change)
        with self.assertRaisesRegex(metrics.c.Refusal, 'witness changed'):
            metrics.invalid_window_snapshot(reader, self.plan, reader.payloads['window'],
                lambda e: None, now=clock.read)
        self.assertEqual(count, 2)

    def test_extra_reads_do_not_extend_original_snapshot_deadline(self):
        clock = retained.Clock()
        def delay_metric_reads(n, key, value):
            if key != 'clock':
                clock.now += 2_000_000_001
            return value
        reader = Reader(self.plan, clock, mutate=delay_metric_reads)
        with self.assertRaisesRegex(metrics.c.Refusal, 'snapshot deadline'):
            metrics.collect(reader, self.plan, lambda e: None, now=clock.read, sleep=clock.sleep)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--elf', type=Path, nargs='+', required=True)
    parser.add_argument('--legacy-elf', type=Path, required=True)
    args = parser.parse_args()
    run = ROOT/'runs/svc-envelope-witness-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S')+'-'+uuid4().hex[:6])
    run.mkdir(parents=True)
    suite = unittest.TestSuite()
    files = {Path(__file__), Path(metrics.__file__), Path(image.__file__), Path(span.__file__),
             Path(reference.__file__), Path(retained.__file__), ROOT/'scripts/test/run_timing_lse_irq_tests.py',
             args.legacy_elf.resolve()}
    for index, path in enumerate(args.elf):
        data = path.read_bytes()
        plan = layout(data)
        cls = type('Witness_' + str(index), (Tests,), dict(plan=plan, data=data,
            legacy_data=args.legacy_elf.read_bytes()))
        suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(cls))
        files.add(path.resolve())
    output = io.StringIO()
    result = unittest.TextTestRunner(stream=output, verbosity=2).run(suite)
    (run/'tests.log').write_text(output.getvalue(), encoding='utf-8')
    print(output.getvalue())
    sources = {}
    for path in sorted(files):
        data = path.read_bytes()
        name = path.relative_to(ROOT).as_posix()
        sources[name] = hashlib.sha256(data).hexdigest().upper()
        target = run/'inputs'/name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    (run/'result.json').write_text(json.dumps(dict(passed=result.wasSuccessful(), tests=result.testsRun,
        failures=len(result.failures), errors=len(result.errors), inputs=sources, hardware_access=False,
        resource_admission_verified=False, physical_timing_accepted=False), indent=2), encoding='utf-8')
    print('Artifacts:', run)
    return 0 if result.wasSuccessful() else 1


if __name__ == '__main__':
    raise SystemExit(main())
