"""Actual-ELF and synthetic IRQ readout checks; no target or network access."""
import argparse
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
from types import SimpleNamespace
import unittest
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import timing_metrics as m
import timing_metrics_image as image
import timing_lse_irq as reference
import run_timing_metrics_tests as legacy
from elftools.elf.elffile import ELFFile


def reference_data(**changes):
    first = 0xffffffff - 10_000
    last = (first + 128 * 20_840) & 0xffffffff
    raw = dict(publication=2, captures=129, windows=1, first=last, last=last, in_window=1,
        minimum_window_ticks=2_667_520, maximum_window_ticks=2_667_520,
        minimum_interval_ticks=20_840, maximum_interval_ticks=20_840,
        minimum_first=first, minimum_last=last, error=0, rejected_before=0, rejected_after=0)
    raw.update(changes)
    return struct.pack('<15I', *(raw[name] for name in reference.FIELDS))


def payloads(plan):
    raw = legacy.fixture(plan)
    return {**legacy.pack(plan, raw), 'span': (1400).to_bytes(4, 'little'), 'lse': reference_data()}


class Reader(legacy.Reader):
    def __init__(self, plan, clock, **kwargs):
        super().__init__(plan, clock, **kwargs)
        self.payloads = payloads(plan)


def mutate_attr(data, die_offset, key, value):
    elf = ELFFile(io.BytesIO(data))
    die = elf.get_dwarf_info().get_DIE_from_refaddr(die_offset)
    attribute = die.attributes[key]
    widths = {'DW_FORM_data1': 1, 'DW_FORM_data2': 2, 'DW_FORM_data4': 4}
    assert attribute.form in widths
    width = widths[attribute.form]
    at = elf.get_section_by_name('.debug_info')['sh_offset'] + attribute.offset
    raw = bytearray(data)
    assert int.from_bytes(raw[at:at + width], 'little') == attribute.value
    raw[at:at + width] = value.to_bytes(width, 'little')
    return bytes(raw)


class Tests(unittest.TestCase):
    def test_actual_layout_is_explicit_four_slots_and_typed_reference(self):
        self.assertEqual(self.plan['metric_abi'], image.LSE_ABI)
        ready = self.plan['metrics']['ready']
        self.assertEqual(ready['bytes'], 712)
        tasks = ready['layout']['fields']['__0']['type']['fields']['value']['type']['fields']['tasks']['type']
        self.assertEqual(tasks['count'], 4)
        self.assertEqual(reference.bind(self.data), self.plan['lse_irq_reference'])
        self.assertEqual(self.plan['sampling']['measurement_bytes'], 3904)

    def test_default_and_reverse_layout_selection_refused(self):
        for data, flag in ((self.data, False), (self.legacy_data, True), (self.data, 'true'), (self.data, 1)):
            with self.subTest(flag=flag), self.assertRaises(m.c.Refusal):
                image.metric_layout(data, lse_reference=flag)

    def test_receipt_requires_explicit_opt_in_before_formal_backend(self):
        with self.assertRaises(m.c.Refusal):
            image.prepare(self.meta, ROOT, self.budget)

    def test_new_protocol_and_legacy_protocol_cannot_be_mixed(self):
        for abi in ('unknown', 'reference-metrics-v1'):
            plan = deepcopy(self.plan)
            plan['metric_abi'] = abi
            with self.subTest(abi=abi), self.assertRaises(m.c.Refusal):
                m.evaluate(plan, payloads(self.plan))
        plan = deepcopy(self.plan)
        plan['metrics_protocol'] = m.PROTOCOL
        with self.assertRaises(m.c.Refusal):
            m.evaluate(plan, payloads(self.plan))

    def test_valid_wrapped_reference_is_integrity_only(self):
        result = reference.evaluate(reference_data(), self.plan['lse_irq_reference'])
        self.assertTrue(result['record_integrity_verified'])
        for key in ('counter_alias_excluded', 'capture_freshness_verified', 'same_workload_window_verified',
                    'physical_calibration_verified', 'timing_performance_accepted', 'partial_window_used'):
            self.assertIs(result[key], False)
        self.assertIsNone(result['frequency_floor_hz'])

    def test_partial_window_does_not_replace_complete_window(self):
        base = struct.unpack('<15I', reference_data())[3]
        result = reference.evaluate(reference_data(captures=130, in_window=2, last=(base + 20_840) & 0xffffffff),
            self.plan['lse_irq_reference'])
        self.assertEqual(result['raw']['minimum_window_ticks'], 2_667_520)
        self.assertFalse(result['partial_window_used'])

    def test_bad_reference_states_progress_and_witnesses_refused(self):
        cases = [dict(publication=n) for n in (0, 1, 3, 0x80000001, 0xffffffff)]
        cases += [dict(captures=128), dict(captures=130), dict(windows=0), dict(windows=2),
                  dict(in_window=0), dict(in_window=129), dict(error=1), dict(rejected_before=16),
                  dict(rejected_after=4096), dict(minimum_interval_ticks=0), dict(maximum_interval_ticks=1),
                  dict(maximum_interval_ticks=reference.LIMIT), dict(minimum_window_ticks=0),
                  dict(maximum_window_ticks=reference.LIMIT), dict(minimum_first=0), dict(minimum_last=0),
                  dict(first=0), dict(last=0)]
        for change in cases:
            with self.subTest(change=change), self.assertRaises(m.c.Refusal):
                reference.evaluate(reference_data(**change), self.plan['lse_irq_reference'])

    def test_payload_type_and_length_refused(self):
        for data in (b'', reference_data()[:-4], reference_data() + b'\0' * 4, bytearray(reference_data()), None):
            with self.subTest(kind=type(data).__name__), self.assertRaises(m.c.Refusal):
                reference.evaluate(data, self.plan['lse_irq_reference'])

    def test_reference_region_alignment_size_and_overlaps_refused(self):
        addresses = [0, True, 0x2000ffff, self.plan['metrics']['ready']['address'],
                     self.plan['symbols']['boot']['address'], self.plan['svc_envelope']['address']]
        for address in addresses:
            plan = deepcopy(self.plan)
            plan['lse_irq_reference']['address'] = address
            with self.subTest(address=address), self.assertRaises(m.c.Refusal):
                image.regions(plan)
        for size in (4, 56, 64, 60.0):
            plan = deepcopy(self.plan)
            plan['lse_irq_reference']['bytes'] = size
            with self.subTest(size=size), self.assertRaises(m.c.Refusal):
                image.regions(plan)

    def test_reference_field_descriptor_is_not_an_arbitrary_memory_read(self):
        for field in reference.FIELDS:
            plan = deepcopy(self.plan)
            plan['lse_irq_reference']['field_offsets'][field] += 4
            with self.subTest(field=field), self.assertRaises(m.c.Refusal):
                image.regions(plan)

    def test_missing_or_extra_reference_payload_refused(self):
        for key in ('lse', 'ready', 'span'):
            data = payloads(self.plan)
            del data[key]
            with self.subTest(key=key), self.assertRaises(m.c.Refusal):
                m.evaluate(self.plan, data)
        data = payloads(self.plan)
        data['foreign'] = b'\0' * 4
        with self.assertRaises(m.c.Refusal):
            m.evaluate(self.plan, data)

    def test_whole_readout_does_not_accept_performance_or_freshness(self):
        result = m.evaluate(self.plan, payloads(self.plan))
        self.assertEqual(len(result['ready']['tasks']), 4)
        self.assertTrue(result['lse_irq_reference']['record_integrity_verified'])
        self.assertFalse(result['timing_performance_accepted'])
        self.assertFalse(result['lse_irq_reference']['counter_alias_excluded'])
        self.assertEqual(result['protocol'], image.LSE_ABI)

    def test_collector_waits_for_reference_after_native_freeze(self):
        calls = []
        def mutate(index, key, value):
            if key == 'lse':
                calls.append(index)
                if len(calls) == 1:
                    return reference_data(publication=1)
            return value
        clock, events = legacy.Clock(), []
        reader = Reader(self.plan, clock, mutate=mutate)
        result = m.collect(reader, self.plan, events.append, now=clock.read, sleep=clock.sleep)
        self.assertTrue(result['metrics_readout_verified'])
        self.assertEqual(len(calls), 3)
        self.assertFalse(result['physical_calibration_verified'])

    def test_collector_rejects_unstarted_and_failed_reference_without_retry(self):
        for state in (0, 0x80000001):
            clock, events = legacy.Clock(), []
            reader = Reader(self.plan, clock)
            reader.payloads['lse'] = reference_data(publication=state)
            with self.subTest(state=state), self.assertRaises(m.c.Refusal):
                m.collect(reader, self.plan, events.append, now=clock.read, sleep=clock.sleep)
            self.assertEqual(reader.calls.count('lse'), 1)

    def test_reference_freeze_does_not_extend_original_freeze_deadline(self):
        clock, events = legacy.Clock(), []
        def mutate(index, key, value):
            if key == 'lse':
                clock.now += 132_000_000_000
            return value
        reader = Reader(self.plan, clock, mutate=mutate)
        with self.assertRaisesRegex(m.c.Refusal, 'freeze deadline'):
            m.collect(reader, self.plan, events.append, now=clock.read, sleep=clock.sleep)
        self.assertEqual(reader.calls.count('lse'), 1)

    def test_reference_change_after_freeze_is_rejected(self):
        calls = []
        def mutate(index, key, value):
            if key == 'lse':
                calls.append(index)
                if len(calls) == 2:
                    return reference_data(captures=130)
            return value
        clock, events = legacy.Clock(), []
        reader = Reader(self.plan, clock, mutate=mutate)
        with self.assertRaisesRegex(m.c.Refusal, 'changed during readout'):
            m.collect(reader, self.plan, events.append, now=clock.read, sleep=clock.sleep)
        self.assertEqual(len(calls), 2)

    def test_active_reference_cannot_force_success_at_native_freeze(self):
        clock, events = legacy.Clock(), []
        reader = Reader(self.plan, clock)
        reader.payloads['lse'] = reference_data(publication=1)
        with self.assertRaises(m.c.Refusal):
            m.collect(reader, self.plan, events.append, now=clock.read, sleep=clock.sleep)
        self.assertLessEqual(reader.calls.count('lse'), 525)
        self.assertFalse(any(e['event'] == 'metrics-evaluated' for e in events))

    def test_load_completion_and_reference_drain_do_not_restart_load(self):
        clock, events, reference_reads = legacy.Clock(), [], []
        def mutate(index, key, value):
            if key == 'lse':
                reference_reads.append(index)
                if len(reference_reads) == 1:
                    return reference_data(publication=1)
            return value
        reader = Reader(self.plan, clock, mutate=mutate, waiting=1)
        class Load:
            starts, finishes, done = 0, 0, False
            def check(self):
                pass
            def start(self, window, words):
                self.starts += 1
                self.assert_capture = window['phase'] == 2
            def observe_window(self, window):
                if window['phase'] == 2 and not self.done:
                    self.done = True
                    return True
                return False
            def finish(self):
                assert self.done and self.assert_capture and len(reference_reads) == 2
                self.finishes += 1
        load = Load()
        result = m.collect(reader, self.plan, events.append, now=clock.read, sleep=clock.sleep, load=load)
        self.assertEqual((load.starts, load.finishes), (1, 1))
        self.assertTrue(result['lse_irq_reference']['record_integrity_verified'])
        self.assertFalse(result['workload_coverage_accepted'])

    def test_resource_budget_cannot_relabel_legacy_slots_or_reference_size(self):
        original = json.loads(self.budget.read_text(encoding='utf-8-sig'))
        for key, value in (('ready_slots', 5), ('reference_record_bytes', 64), ('lse_reference', False)):
            budget = deepcopy(original)
            row = next(r for r in budget['profiles'] if r['profile'] == self.plan['profile'])
            row[key] = value
            path = self.artifacts / (self.plan['profile'] + '-' + key + '-bad-budget.json')
            path.write_text(json.dumps(budget), encoding='utf-8')
            with self.subTest(key=key), self.assertRaises(m.c.Refusal):
                image.prepare(self.meta, ROOT, path, lse_reference=True)

    def test_reference_read_is_fixed_and_plan_mutation_cannot_redirect(self):
        plan = deepcopy(self.plan)
        at, size = plan['lse_irq_reference']['address'], 60
        replies, requests, offset = [], [], 0
        while offset < size:
            address = at + offset
            words = min(64, (1024 - address % 1024) // 4, (size - offset) // 4)
            replies.append(' '.join('0' for _ in range(words)).encode() + b'\x1a')
            requests.append(f'read_memory 0x{address:08x} 32 {words}'.encode() + b'\x1a')
            offset += 4 * words
        connection = legacy.Connection(replies)
        reader = m.MetricsReader(connection, plan)
        plan['lse_irq_reference']['address'] = 0
        self.assertEqual(reader.read_metric('lse'), b'\0' * 60)
        self.assertEqual(connection.sent, requests)

    def test_real_dwarf_reference_size_and_field_offsets_refused(self):
        layout = self.plan['lse_irq_reference']
        for offset, size in ((layout['reference_type_die'], 64), (layout['snapshot_type_die'], 52)):
            with self.subTest(offset=offset), self.assertRaises(m.c.Refusal):
                reference.bind(mutate_attr(self.data, offset, 'DW_AT_byte_size', size))
        elf = ELFFile(io.BytesIO(self.data))
        die = elf.get_dwarf_info().get_DIE_from_refaddr(layout['snapshot_type_die'])
        member = next(d for d in die.iter_children() if d.tag == 'DW_TAG_member'
                      and d.attributes['DW_AT_name'].value == b'rejected_after')
        with self.assertRaises(m.c.Refusal):
            reference.bind(mutate_attr(self.data, member.offset, 'DW_AT_data_member_location', 48))

    def test_real_dwarf_ready_array_cannot_be_relabelled_as_five_slots(self):
        ready = self.plan['metrics']['ready']['layout']['fields']['__0']['type']['fields']['value']['type']
        elf = ELFFile(io.BytesIO(self.data))
        array = elf.get_dwarf_info().get_DIE_from_refaddr(ready['fields']['tasks']['type']['die'])
        dimension = next(d for d in array.iter_children() if d.tag == 'DW_TAG_subrange_type')
        with self.assertRaises(m.c.Refusal):
            image.metric_layout(mutate_attr(self.data, dimension.offset, 'DW_AT_count', 5), lse_reference=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-meta', type=Path, action='append', required=True)
    parser.add_argument('--budget-evidence', type=Path, required=True)
    parser.add_argument('--legacy-plan', type=Path, action='append', required=True)
    args = parser.parse_args()
    run = ROOT / 'runs/timing-lse-irq-tests' / (datetime.now().strftime('%Y%m%d-%H%M%S-') + uuid4().hex[:6])
    run.mkdir(parents=True)
    suite, sources, plans = unittest.TestSuite(), {}, []
    legacy_plans = [json.loads(p.read_text(encoding='utf-8-sig')) for p in args.legacy_plan]
    legacy_data = []
    for plan in legacy_plans:
        name = next(n for n in plan['inputs'] if n.endswith('/CortexOS.elf'))
        data = (ROOT / name).read_bytes()
        assert hashlib.sha256(data).hexdigest().upper() == plan['firmware_sha256']
        assert image.metric_layout(data) == plan['metrics']
        legacy_data.append(data)
    for meta in args.build_meta:
        plan = image.prepare(meta, ROOT, args.budget_evidence, lse_reference=True)
        plans.append(plan)
        data = (meta.resolve().parent / 'CortexOS.elf').read_bytes()
        cls = type('IRQ_' + plan['profile'], (Tests,), dict(plan=plan, data=data,
            legacy_data=legacy_data[0], meta=meta, budget=args.budget_evidence, artifacts=run))
        suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(cls))
        with (run / (plan['profile'] + '-plan.json')).open('x', encoding='utf-8') as stream:
            json.dump(plan, stream, indent=2)
    # Historical fixture replay exercises the unchanged five-slot decoder and
    # collector. Current-device admission is tested separately by explicit refusal.
    excluded = {'test_real_formal_preflight_pins_metrics_and_existing_stages_without_hardware'}
    for plan, data in zip(legacy_plans, legacy_data):
        meta = ROOT / next(n for n in plan['inputs'] if n.endswith('/build_meta.json'))
        budget = ROOT / plan['resource_evidence']['path']
        tools = SimpleNamespace(build_meta=meta, budget_evidence=budget,
            powershell=Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'))
        cls = type('LegacyFixture_' + plan['profile'], (legacy.Tests,), dict(plan=plan, data=data,
            legacy_data=b'invalid-legacy-identity', tools=tools))
        for name in unittest.defaultTestLoader.getTestCaseNames(cls):
            if name not in excluded:
                suite.addTest(cls(name))
    files = [Path(__file__), Path(m.__file__), Path(image.__file__), Path(reference.__file__),
             Path(legacy.__file__), *args.legacy_plan, args.budget_evidence]
    for plan in plans:
        files.extend(ROOT / name for name in plan['inputs'])
    for path in set(p.resolve() for p in files):
        name = path.relative_to(ROOT).as_posix()
        sources[name] = hashlib.sha256(path.read_bytes()).hexdigest().upper()
    output = io.StringIO()
    tests = unittest.TextTestRunner(stream=output, verbosity=2).run(suite)
    (run / 'tests.log').write_text(output.getvalue(), encoding='utf-8')
    print(output.getvalue(), end='')
    result = dict(status='passed' if tests.wasSuccessful() else 'failed', tests=tests.testsRun,
        failures=len(tests.failures), errors=len(tests.errors), sources=sources,
        legacy_scope='Historical ELF readout fixture replay, not current-device preflight or hardware evidence',
        legacy_excluded_current_preflight=sorted(excluded), hardware_access=False,
        timing_performance_accepted=False, artifacts=run.relative_to(ROOT).as_posix())
    (run / 'result.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
    print(json.dumps({k: v for k, v in result.items() if k != 'sources'}))
    return 0 if tests.wasSuccessful() else 1


if __name__ == '__main__':
    raise SystemExit(main())
