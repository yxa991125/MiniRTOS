"""Offline role14 descriptor, actual-ELF and formal-entry rejection checks."""
import argparse
from datetime import datetime
import hashlib
import json
from pathlib import Path
import sys
from types import MethodType, SimpleNamespace
import unittest
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/lib'))
import app_isolation_image as audit
import timing_metrics_load_cases as guarded


class DescriptorTests(unittest.TestCase):
    def test_reference_all_selections_and_each_descriptor_field(self):
        for variant in range(1, 70):
            actor,case,watchdog = audit.selection(variant,reference=True)
            words = [2, variant, actor, case, watchdog]
            for layout, (_, _, count) in zip(audit.LAYOUT[:4], audit.TYPES[:4]):
                words.extend((*layout, layout[0]+8, 1000, layout[0]+8, count))
            result = audit.descriptor(words, variant, reference=True)
            self.assertEqual(len(result['rows']), 4)
            self.assertEqual(result['watchdog_policy'], 'enabled' if watchdog else 'disabled')
            self.assertEqual(audit.variant_for(result['actor'],result['fault_case'],result['watchdog_policy'],reference=True),variant)
            if result['actor'] == 'health' and result['fault_case'].startswith('peer-'):
                self.assertEqual(result['fault_address'], audit.LAYOUT[0][0])
            for at in range(len(words)):
                broken = words.copy()
                broken[at] = 0xffffffff
                with self.subTest(variant=variant, field=at), self.assertRaises(ValueError):
                    audit.descriptor(broken, variant, reference=True)
            with self.assertRaises(ValueError):
                audit.descriptor(words, variant)

    def test_bounds_sizes_and_legacy_contract(self):
        for variant in (0, 70, -1, True):
            with self.assertRaises(ValueError):
                audit.descriptor([], variant, reference=True)
        for variant in range(1, 31):
            words = [1, variant, (variant-1)//6, (variant-1)%6, 0]
            for layout, (_, _, count) in zip(audit.LAYOUT, audit.TYPES):
                words.extend((*layout, layout[0]+8, 1000, layout[0]+8, count))
            result = audit.descriptor(words, variant)
            self.assertEqual(len(result['rows']), 5)
            self.assertNotIn('watchdog_policy', result)
            with self.assertRaises(ValueError):
                audit.descriptor(words, variant, reference=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-matrix', type=Path, required=True)
    parser.add_argument('--powershell', type=Path, required=True)
    args = parser.parse_args()
    run = ROOT / 'runs/reference-fault-tests' / (datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    checks, images, error, inputs = [], [], None, {}
    sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest().upper()
    try:
        tests = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(DescriptorTests))
        assert tests.wasSuccessful()
        checks += ['all-69-reference-descriptors-every-field-and-mode-boundary', 'legacy-30-descriptors-and-reference-bounds']
        matrix = json.loads(args.build_matrix.read_text(encoding='utf-8-sig'))
        seen = set()
        for row in matrix:
            if row['mode'] not in ('reference-fault-probe', 'app-isolation-probe'):
                continue
            directory = ROOT / 'runs/build' / row['directory']
            meta_path = directory / 'build_meta.json'
            meta = json.loads(meta_path.read_text(encoding='utf-8-sig'))
            reference = row['mode'] == 'reference-fault-probe'
            variant = audit.variant_for(meta['app_actor'],meta['fault_case'],meta.get('watchdog_policy') if reference else None,reference=reference)
            for source in json.loads((directory / 'source_hashes.json').read_text(encoding='utf-8-sig')):
                assert sha(ROOT / source['path']) == source['sha256'].upper(), source['path']
                inputs[source['path']] = source['sha256'].upper()
            elf = directory / 'CortexOS.elf'
            assert meta['status'] == 'passed' and sha(elf) == meta['firmware_sha256'] == row['elf']
            inspection = audit.audit(elf.read_bytes(), variant, reference=reference)
            assert json.loads(json.dumps(inspection)) == row['inspection']
            with unittest.TestCase().assertRaises(ValueError):
                audit.audit(elf.read_bytes(), variant, reference=not reference)
            if reference:
                assert inspection['watchdog_policy'] == meta['watchdog_policy']
                seen.add((meta['profile'], variant))
            images.append(dict(directory=row['directory'], profile=meta['profile'], variant=variant, reference=reference,
                firmware_sha256=sha(elf), inspection=inspection))
            for path in (meta_path, elf, directory / 'source_hashes.json'):
                inputs[path.relative_to(ROOT).as_posix()] = sha(path)
        assert {('release', v) for v in range(1,70)} | {('debug',3), ('debug',27)} <= seen
        selected = next(r for r in images if r['reference'])
        meta_path = ROOT / 'runs/build' / selected['directory'] / 'build_meta.json'
        caller = SimpleNamespace(root=ROOT, artifacts=run, plan={'profile':'reference-fault'}, tools=SimpleNamespace(powershell=args.powershell))
        caller.cli = MethodType(guarded.Tests.cli, caller)

        def rejected(name, script, arguments, expected):
            code = "function global:cargo {throw 'UNEXPECTED_CARGO'}; & '" + str(ROOT / script) + "' " + arguments
            result, _ = caller.cli(name, code, ROOT / script)
            output = (result.stdout+result.stderr).decode('utf-8-sig', errors='replace')
            assert result.returncode != 0 and expected in output and 'UNEXPECTED_' not in output and 'OFFLINE_SERIAL_BOUNDARY' not in output, (name,output)
            checks.append(name)

        for index, (arguments, message) in enumerate((
            ('-Board f411-nucleo -Mode reference-fault-probe', 'requires explicit WatchdogPolicy'),
            ('-Board f411-nucleo -Mode reference-fault-probe -AppActor sender -WatchdogPolicy disabled', 'requires explicit WatchdogPolicy'),
            ('-Board f411-nucleo -Mode protected-reference -WatchdogPolicy disabled', 'WatchdogPolicy requires mode'),
            ('-Board f411-nucleo -Mode app-isolation-probe -WatchdogPolicy enabled', 'WatchdogPolicy requires mode'),
            ('-Board f103c8-bluepill -Mode reference-fault-probe -WatchdogPolicy disabled', 'requires the supported F411'),
            ('-Board f411-nucleo -Mode app-isolation-probe -FaultCase stale-addresses', 'Diagnostic FaultCase requires mode'),
            ('-Board f411-nucleo -Mode app-isolation-probe -FaultCase guard-stack', 'Diagnostic FaultCase requires mode'),
            ('-Board f411-nucleo -Mode app-isolation-probe -FaultCase table-held', 'Diagnostic FaultCase requires mode'),
            ('-Board f411-nucleo -Mode reference-fault-probe -AppActor rx -FaultCase logger-held -WatchdogPolicy disabled', 'Trusted boundary requires command'),
            ('-Board f411-nucleo -Mode reference-fault-probe -AppActor command -FaultCase uart-disabled -WatchdogPolicy enabled', 'Trusted boundary requires command'),
        )):
            rejected('build-reject-'+str(index), 'scripts/build/build_board.ps1', arguments, message)
        rejected('ordinary-smoke-reject', 'scripts/test/run_app_smoke.ps1',
            "-Board f411-nucleo -Port OFFLINE_FORBIDDEN -Mode protected-reference -BuildMeta '"+str(meta_path)+"'", 'does not match selection')
        base = "-Port OFFLINE_FORBIDDEN -Probe OFFLINE_FORBIDDEN -ConfirmF411 -MotionDisconnected -BuildMeta '"+str(meta_path)+"'"
        rejected('default-hil-reject', 'scripts/test/run_mpu_hil.ps1', base, 'Only dedicated F411 MPU fixtures')
        # prepare() stops at the actual role before attempting any endpoint.
        from app_isolation_observation import prepare
        with unittest.TestCase().assertRaises(ValueError):
            prepare(meta_path, ROOT)
        checks.append('old-role10-observer-rejects-role14')
        for path in (Path(__file__), args.build_matrix.resolve(), Path(audit.__file__), Path(guarded.__file__),
                     ROOT / 'scripts/lib/app_isolation_observation.py', ROOT / 'scripts/test/run_mpu_hil.ps1'):
            inputs[path.relative_to(ROOT).as_posix()] = sha(path)
    except Exception as failure:
        error = repr(failure)
    finally:
        result = dict(status='passed' if error is None else 'failed', error=error, checks=checks, images=images, inputs=inputs,
            hardware_access=False, actual_fault_execution=False, watchdog_reset_verified=False, stable_stop_verified=False,
            complete_goal=False)
        with (run / 'result.json').open('x', encoding='utf-8') as stream:
            json.dump(result, stream, indent=2)
        print(json.dumps(dict(status=result['status'], error=error, checks=len(checks), actual_elfs=len(images), artifacts=str(run))))
    return 1 if error else 0


if __name__ == '__main__':
    raise SystemExit(main())
