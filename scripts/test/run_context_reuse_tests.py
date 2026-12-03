"""Check context reuse equality and refusal using actual current bound images."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
from pathlib import Path
import sys
import unittest
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import context_probe_image as image
import timing_hil as common


def leaves(value, path=()):
    if type(value) is dict:
        for key, item in value.items():
            yield from leaves(item, path + (key,))
    elif type(value) in (tuple, list):
        for index, item in enumerate(value):
            yield from leaves(item, path + (index,))
    else:
        yield path, value


class Tests(unittest.TestCase):
    pairs = []
    scalar_refusals = 0
    structure_refusals = 0

    def test_tuple_array_normalization_is_the_only_intended_change(self):
        native = dict(inspection=dict(domains=((1, 2), (3, 4))), fixture_protocol='fixed')
        archived = json.loads(json.dumps(native))
        self.assertNotEqual(native, archived)
        self.assertTrue(image.same_observation_binding(native, archived))
        self.assertTrue(image.same_observation_binding(archived, native))

    def test_invalid_or_unserializable_bindings_fail_closed(self):
        good = dict(inspection=dict(address=1), fixture_protocol='fixed')
        for bad in (None, [], {}, dict(inspection={}, fixture_protocol='fixed'),
                    dict(inspection=dict(address=1), fixture_protocol=None),
                    dict(inspection=dict(address=object()), fixture_protocol='fixed'),
                    dict(inspection=dict(address=float('nan')), fixture_protocol='fixed'),
                    dict(inspection=dict(address=float('inf')), fixture_protocol='fixed')):
            with self.subTest(value=repr(bad)):
                self.assertFalse(image.same_observation_binding(good, bad))
                self.assertFalse(image.same_observation_binding(bad, good))

    def test_boolean_integer_float_and_string_are_not_coerced(self):
        for left, right in ((True, 1), (False, 0), (1, 1.0), (1, '1')):
            a = dict(inspection=dict(value=left), fixture_protocol='fixed')
            b = dict(inspection=dict(value=right), fixture_protocol='fixed')
            self.assertFalse(image.same_observation_binding(a, b))

    def test_all_eight_actual_bindings_match_in_both_directions(self):
        self.assertEqual(len(self.pairs), 8)
        for current, archived in self.pairs:
            self.assertTrue(image.same_observation_binding(current, archived))
            self.assertTrue(image.same_observation_binding(archived, current))

    def test_original_comparison_reproduces_eight_false_negatives(self):
        for current, archived in self.pairs:
            self.assertFalse(all(current[k] == archived[k] for k in ('inspection', 'fixture_protocol')))

    def test_every_actual_binding_leaf_change_is_refused(self):
        for current, archived in self.pairs:
            for path, value in leaves({k: archived[k] for k in ('inspection', 'fixture_protocol')}):
                bad = deepcopy(archived)
                parent = bad
                for key in path[:-1]:
                    parent = parent[key]
                replacement = (not value if type(value) is bool else value + 1 if type(value) is int
                               else value + '-changed' if type(value) is str else 0)
                parent[path[-1]] = replacement
                with self.subTest(case=archived['inspection']['case'], path=path):
                    self.assertFalse(image.same_observation_binding(current, bad))
                type(self).scalar_refusals += 1
        self.assertGreater(self.scalar_refusals, 200)

    def test_missing_extra_or_protocol_fields_are_not_ignored(self):
        for current, archived in self.pairs:
            for key in archived['inspection']:
                bad = deepcopy(archived)
                del bad['inspection'][key]
                self.assertFalse(image.same_observation_binding(current, bad))
                type(self).structure_refusals += 1
            for key in ('inspection', 'fixture_protocol'):
                bad = deepcopy(archived)
                del bad[key]
                self.assertFalse(image.same_observation_binding(current, bad))
                type(self).structure_refusals += 1
            bad = deepcopy(archived)
            bad['inspection']['unexpected_read'] = [0x20000000, 4]
            self.assertFalse(image.same_observation_binding(current, bad))
            type(self).structure_refusals += 1

    def test_nonbinding_metadata_is_checked_elsewhere_not_compared_here(self):
        for current, archived in self.pairs:
            bad = deepcopy(archived)
            bad['archive_note'] = 'different provenance metadata'
            self.assertTrue(image.same_observation_binding(current, bad))

    def test_successor_preserves_flash_raw_and_failure_guards(self):
        original = (ROOT / 'runs/mpu-current-context-refresh/20261101-v2/run.py').read_text(encoding='utf-8')
        before = "same_binding = all(plan[k] == old_plan[k] for k in ('inspection', 'fixture_protocol'))"
        after = 'same_binding = image.same_observation_binding(plan, old_plan)'
        self.assertEqual(original.count(before), 1)
        self.assertEqual(self.corrected.read_text(encoding='utf-8'), original.replace(before, after, 1))
        self.assertIn('reused = same_flash and same_binding', original)
        self.assertIn('validate_child(old, old_plan)', original)
        self.assertIn('stopped-no-automatic-retry-or-restoration', original)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-matrix', type=Path, required=True)
    parser.add_argument('--prior-result', type=Path, required=True)
    parser.add_argument('--corrected-runner', type=Path, required=True)
    args = parser.parse_args()
    folder = ROOT / 'runs/context-reuse-tests' / (datetime.now().strftime('%Y%m%d-%H%M%S-') + uuid4().hex[:6])
    folder.mkdir(parents=True)
    inputs, error, tested, actual = {}, None, None, []
    try:
        Tests.corrected = args.corrected_runner
        matrix = json.loads(args.build_matrix.read_text(encoding='utf-8-sig'))
        previous = json.loads(args.prior_result.read_text(encoding='utf-8-sig'))
        for row in (r for r in matrix if r['profile'] == 'release'):
            plan = image.prepare(ROOT / 'runs/build' / row['directory'] / 'build_meta.json', ROOT)
            assert plan['firmware_sha256'] == row['elf']
            old = next(r for r in previous['samples'] if r['case'] == row['context_case'])
            path = ROOT / old['directory'] / 'plan.json'
            archived = json.loads(path.read_text(encoding='utf-8-sig'))
            same_flash = common.flash_geometry((ROOT / 'runs/build' / row['directory'] / 'CortexOS.elf').read_bytes()) == \
                         common.flash_geometry((path.parent / 'CortexOS.elf').read_bytes())
            assert same_flash
            Tests.pairs.append((plan, archived))
            inputs.update(plan['inputs'])
            inputs[path.relative_to(ROOT).as_posix()] = image.sha(path.read_bytes())
            inputs[(path.parent / 'CortexOS.elf').relative_to(ROOT).as_posix()] = image.sha((path.parent / 'CortexOS.elf').read_bytes())
            actual.append(dict(case=row['context_case'], complete_flash_identical=True,
                               observation_binding_equal=image.same_observation_binding(plan, archived),
                               old_raw_validation_required_separately=True))
        output = io.StringIO()
        tested = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (folder / 'tests.log').write_text(output.getvalue(), encoding='utf-8')
        assert tested.wasSuccessful()
        for path in (Path(__file__), args.build_matrix, args.prior_result, args.corrected_runner,
                     ROOT / 'scripts/lib/context_probe_image.py', ROOT / 'scripts/lib/timing_hil.py'):
            inputs[path.resolve().relative_to(ROOT).as_posix()] = image.sha(path.read_bytes())
    except Exception as failure:
        error = repr(failure)
    common.write_json(folder / 'result.json', dict(status='passed' if error is None else 'failed', error=error,
        unit_tests=tested.testsRun if tested else 0, actual_release_bindings=len(Tests.pairs),
        scalar_mutation_refusals=Tests.scalar_refusals, structure_mutation_refusals=Tests.structure_refusals,
        inputs=inputs, actual_comparisons=actual, hardware_access=False, firmware_changed=False,
        new_physical_executions=0, complete_goal=False))
    print(json.dumps(dict(status='passed' if error is None else 'failed', error=error,
                         tests=tested.testsRun if tested else 0, scalar_refusals=Tests.scalar_refusals,
                         structure_refusals=Tests.structure_refusals)))
    print('Artifacts:', folder)
    return int(error is not None)


if __name__ == '__main__':
    raise SystemExit(main())
