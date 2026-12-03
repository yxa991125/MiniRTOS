"""Offline retained-source binding checks; no USB or target access."""
import argparse
import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import timing_retained_sources as sources


class Tests(unittest.TestCase):
    def test_default_resolves_current_tree(self):
        self.assertEqual(sources.resolve(ROOT, 'build.rs'), ROOT / 'build.rs')

    def test_explicit_archive_matches_four_bound_sources(self):
        for name, digest in sources.SOURCES.items():
            path = sources.resolve(ROOT, name, True)
            self.assertEqual(sources.digest(path), digest)
            self.assertTrue(path.is_relative_to(ROOT / sources.SNAPSHOT))

    def test_other_sources_are_not_redirected(self):
        self.assertEqual(sources.resolve(ROOT, 'src/main.rs', True), ROOT / 'src/main.rs')

    def test_traversal_and_absolute_names_rejected(self):
        for name in ('../outside', 'src/../../outside', str(ROOT / 'build.rs'), ''):
            with self.assertRaises(ValueError):
                sources.resolve(ROOT, name, True)

    def test_changed_snapshot_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            path = root / sources.SNAPSHOT / 'build.rs'
            path.parent.mkdir(parents=True)
            shutil.copyfile(ROOT / sources.SNAPSHOT / 'build.rs', path)
            self.assertEqual(sources.resolve(root, 'build.rs', True), path)
            path.write_bytes(path.read_bytes() + b'\n// changed\n')
            with self.assertRaisesRegex(ValueError, 'retained source changed'):
                sources.resolve(root, 'build.rs', True)

    def test_missing_snapshot_does_not_fall_back(self):
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaises(FileNotFoundError):
                sources.resolve(temp, 'build.rs', True)

    def test_only_exact_candidate_pair_is_admitted(self):
        for name in sources.IMAGES:
            self.assertEqual(sources.validate_selection(ROOT, ROOT / name), name)
        with self.assertRaisesRegex(ValueError, 'exact CD52/692F'):
            sources.validate_selection(ROOT, ROOT / 'other/build_meta.json')

    def test_historical_tools_separate_from_executed_tools(self):
        for name, digest in sources.ARCHIVAL_TOOLS.items():
            self.assertEqual(sources.resolve(ROOT, name, True), ROOT / name)
            self.assertEqual(sources.digest(sources.resolve(ROOT, name, True, archival_tool=True)), digest)

    def test_input_binding_preserves_expected_hashes(self):
        original = dict(sources.SOURCES)
        original['src/main.rs'] = sources.digest(ROOT / 'src/main.rs')
        bound, record = sources.bind_inputs(ROOT, original)
        self.assertFalse(record['working_tree_rebuilt'])
        self.assertEqual(bound['src/main.rs'], original['src/main.rs'])
        for name, expected in sources.SOURCES.items():
            self.assertIn(name, original)
            self.assertNotIn(name, bound)
            entry = record['replacements'][name]
            self.assertEqual(bound[entry['path']], expected)
            self.assertEqual(sources.digest(ROOT / entry['path']), expected)

    def test_missing_or_changed_logical_binding_rejected(self):
        for value in (None, '0' * 64):
            rows = dict(sources.SOURCES)
            if value is None:
                rows.pop('build.rs')
            else:
                rows['build.rs'] = value
            with self.assertRaises(ValueError):
                sources.bind_inputs(ROOT, rows)

    def test_conflicting_physical_binding_rejected(self):
        rows = dict(sources.SOURCES)
        rows[sources.SNAPSHOT + '/build.rs'] = '0' * 64
        with self.assertRaisesRegex(ValueError, 'conflicting'):
            sources.bind_inputs(ROOT, rows)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    with (args.output / 'tests.log').open('x', encoding='utf-8') as stream:
        result = unittest.TextTestRunner(stream=stream, verbosity=2).run(
            unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    report = dict(status='PASS' if result.wasSuccessful() else 'FAIL', tests=result.testsRun,
                  hardware_access=False, inputs={str(p.relative_to(ROOT)): sources.digest(p)
                  for p in (Path(__file__).resolve(), Path(sources.__file__).resolve())})
    (args.output / 'result.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    print(json.dumps(report))
    raise SystemExit(0 if result.wasSuccessful() else 1)
