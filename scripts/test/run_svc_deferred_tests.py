"""Focused typed deferred-SVC readout checks using actual measurement ELFs."""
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
sys.path.insert(0, str(ROOT/'scripts/lib'))
import run_svc_envelope_witness_tests as witness
from run_timing_lse_irq_tests import mutate_attr
from elftools.elf.elffile import ELFFile

m, image, span, retained = witness.metrics, witness.image, witness.span, witness.retained


def record(cycles=8200, pending=None):
    return struct.pack('<9I', *(pending or [0]*8), cycles)


class Tests(unittest.TestCase):
    def reader(self, clock, **kwargs):
        reader = witness.Reader(self.plan, clock, **kwargs)
        reader.payloads['svc_deferred'] = record()
        return reader

    def test_actual_typed_record_and_legacy_absence(self):
        self.assertEqual(self.plan['svc_deferred']['bytes'], 36)
        self.assertEqual(span.bind_deferred(self.data, self.plan), self.plan['svc_deferred'])
        legacy = witness.layout(self.legacy)
        self.assertIsNone(span.bind_deferred(self.legacy, legacy))
        image.regions(self.plan)

    def test_paired_result_does_not_change_original_statistics(self):
        values = witness.payloads(self.plan)
        old_plan = deepcopy(self.plan)
        old_plan.pop('svc_deferred')
        old = m.evaluate(old_plan, values)
        current = m.evaluate(self.plan, {**values, 'svc_deferred': record()})
        self.assertEqual(old, {k: v for k, v in current.items() if k != 'svc_deferred_observation'})
        result = current['svc_deferred_observation']
        self.assertEqual(result['maximum_cycles'], 8200)
        self.assertFalse(result['full_processing_cost_verified'])
        self.assertFalse(result['thread_resume_wait_included'])

    def test_pending_missing_overflow_and_outside_envelope_are_refused(self):
        for p in range(8):
            words = [0]*8
            words[p] = 0xffffffff
            with self.subTest(page=p), self.assertRaises(m.c.Refusal):
                span.evaluate_deferred(record(pending=words), 8300)
        for data in [b'', record()[:-1], record()+b'\0', record(0), record(8301),
                     record(0xffffff), record(0xfffffffe), record(0xffffffff)]:
            with self.subTest(data=data.hex()), self.assertRaises(m.c.Refusal):
                span.evaluate_deferred(data, 8300)
        with self.assertRaises(m.c.Refusal):
            m.evaluate(self.plan, witness.payloads(self.plan))

    def test_exact_capacity_and_empty_records(self):
        for cycles in [1, 8300, 0xffffff]:
            self.assertEqual(span.evaluate_deferred(record(cycles), cycles)['maximum_cycles'], cycles)
        self.assertFalse(span.evaluate_deferred(record(0), 0)['observed'])
        with self.assertRaises(m.c.Refusal):
            span.evaluate_deferred(record(), True)

    def test_bad_descriptor_and_overlap_are_rejected_before_io(self):
        mutations = [dict(bytes=32), dict(bytes=True), dict(protocol='other'), dict(symbol='other'),
                     dict(address=0x20010000), dict(address=self.plan['metrics']['svc']['address']),
                     dict(address=self.plan['svc_envelope_witness']['address']),
                     dict(field_offsets={'pending': 0, 'maximum': 28})]
        for changes in mutations:
            plan = deepcopy(self.plan)
            plan['svc_deferred'].update(changes)
            connection = retained.Connection([])
            with self.subTest(changes=changes), self.assertRaises(m.c.Refusal):
                m.MetricsReader(connection, plan)
            self.assertEqual(connection.sent, [])

    def test_actual_type_size_mutation_is_refused(self):
        elf = ELFFile(io.BytesIO(self.data))
        die = next(d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
            if d.tag == 'DW_TAG_structure_type' and d.attributes.get('DW_AT_name')
            and d.attributes['DW_AT_name'].value == b'Deferred')
        changed = mutate_attr(self.data, die.offset, 'DW_AT_byte_size', 32)
        with self.assertRaises(m.c.Refusal):
            span.bind_deferred(changed, self.plan)

    def test_bounded_collection_reads_the_same_frozen_record_twice(self):
        clock = retained.Clock()
        reader = self.reader(clock)
        result = m.collect(reader, self.plan, lambda e: None, now=clock.read, sleep=clock.sleep)
        self.assertEqual(reader.calls.count('svc_deferred'), 2)
        self.assertEqual(result['svc_deferred_observation']['maximum_cycles'], 8200)
        self.assertFalse(result['timing_performance_accepted'])

    def test_changed_frozen_record_is_not_accepted(self):
        clock = retained.Clock()
        count = 0
        def change(n, key, value):
            nonlocal count
            if key == 'svc_deferred':
                count += 1
                if count == 2:
                    return record(8201)
            return value
        reader = self.reader(clock, mutate=change)
        with self.assertRaisesRegex(m.c.Refusal, 'deferred record changed'):
            m.collect(reader, self.plan, lambda e: None, now=clock.read, sleep=clock.sleep)
        self.assertEqual(count, 2)

    def test_invalid_window_keeps_raw_deferred_data_without_acceptance(self):
        clock = retained.Clock()
        reader = self.reader(clock)
        raw = retained.fixture(self.plan)
        raw['window']['invalid']['v']['value'] = 1
        reader.payloads['window'] = retained.pack(self.plan, raw)['window']
        result = m.invalid_window_snapshot(reader, self.plan, reader.payloads['window'],
            lambda e: None, now=clock.read)
        self.assertEqual(reader.calls.count('svc_deferred'), 2)
        self.assertEqual(result['payload_hex']['svc_deferred'], record().hex())
        self.assertFalse(result['metrics_readout_verified'])

    def test_transport_failure_cannot_retry_or_request_other_memory(self):
        connection = retained.Connection([OSError('offline transport failure')])
        reader = m.MetricsReader(connection, self.plan)
        with self.assertRaises(OSError):
            reader.read_metric('svc_deferred')
        with self.assertRaises(m.c.Refusal):
            reader.read_metric('svc_deferred')
        self.assertEqual(len(connection.sent), 1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--elf', type=Path, nargs='+', required=True)
    parser.add_argument('--legacy-elf', type=Path, required=True)
    args = parser.parse_args()
    run = ROOT/'runs/svc-deferred-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S')+'-'+uuid4().hex[:6])
    run.mkdir(parents=True)
    suite = unittest.TestSuite()
    files = {Path(__file__), Path(witness.__file__), Path(m.__file__), Path(image.__file__),
        Path(span.__file__), Path(retained.__file__), ROOT/'scripts/test/run_timing_lse_irq_tests.py',
        args.legacy_elf.resolve()}
    for index, path in enumerate(args.elf):
        data = path.read_bytes()
        plan = witness.layout(data)
        plan['svc_deferred'] = span.bind_deferred(data, plan)
        assert plan['svc_deferred'] is not None
        cls = type('Deferred_'+str(index), (Tests,), dict(plan=plan, data=data, legacy=args.legacy_elf.read_bytes()))
        suite.addTests(unittest.defaultTestLoader.loadTestsFromTestCase(cls))
        files.add(path.resolve())
    log = io.StringIO()
    result = unittest.TextTestRunner(stream=log, verbosity=2).run(suite)
    (run/'tests.log').write_text(log.getvalue(), encoding='utf-8')
    inputs = {}
    for path in sorted(files):
        data = path.read_bytes()
        name = path.relative_to(ROOT).as_posix()
        inputs[name] = hashlib.sha256(data).hexdigest().upper()
        target = run/'inputs'/name
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open('xb') as out:
            out.write(data)
    (run/'result.json').write_text(json.dumps(dict(passed=result.wasSuccessful(), tests=result.testsRun,
        failures=len(result.failures), errors=len(result.errors), inputs=inputs, hardware_access=False,
        resource_admission_verified=False, physical_timing_accepted=False), indent=2), encoding='utf-8')
    print(log.getvalue())
    print('Artifacts:', run)
    return 0 if result.wasSuccessful() else 1


if __name__ == '__main__':
    raise SystemExit(main())
