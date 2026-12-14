"""Offline fixed-span, provenance, dispatch and fail-stop controls; no device access."""
import argparse
from contextlib import redirect_stdout
import copy
from datetime import datetime
import io
import json
from pathlib import Path
import shutil
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import reference_burst_rx_diagnostic as d

PLAN = None
TOOLS = None
RUN = None


class Connection:
    def __init__(self, reply):
        self.reply, self.sent = reply, []
    def getpeername(self): return ('127.0.0.1', 1)
    def settimeout(self, value): pass
    def sendall(self, raw): self.sent.append(raw)
    def recv(self, count): return self.reply


def snapshot():
    return dict(errors=[0], overflows=[224], received=[2307], error_detail=[0]*8, dhcsr=[0x10001], freeze=[0])


class Tests(unittest.TestCase):
    def test_actual_elf_spans_and_no_runtime_attestation(self):
        self.assertEqual(PLAN['layout']['spans'], [list(row) for row in d.SPAN_SPEC])
        self.assertEqual(PLAN['layout']['words_per_observation'], 13)
        self.assertEqual(PLAN['firmware_sha256'], d.FIRMWARE_SHA)
        self.assertFalse(PLAN['runtime_image_attested'])
        self.assertFalse(PLAN['hardware_access'])

    def test_only_exact_sealed_failure_and_its_image_owner_are_accepted(self):
        for path in (ROOT/'absent', ROOT/d.FAILED/'result.json'):
            with self.assertRaisesRegex(ValueError, 'only the sealed burst failure'):
                d.prepare(ROOT/d.BUILD/'build_meta.json', path)
        with self.assertRaisesRegex(ValueError, 'not the sealed burst image owner'):
            d.prepare(ROOT/d.FAILED/'result.json', ROOT/d.FAILURE)

    def assert_drift_refused(self, path, message):
        original = Path.read_bytes
        def changed(p):
            raw = original(p)
            return raw+b' ' if p.resolve() == path.resolve() else raw
        with patch.object(Path, 'read_bytes', changed), \
                patch.object(d.common.subprocess, 'Popen', side_effect=AssertionError('DEVICE_FORBIDDEN')):
            with self.assertRaisesRegex(ValueError, message):
                d.prepare(ROOT/d.BUILD/'build_meta.json', ROOT/d.FAILURE)

    def test_changed_failure_receipt_is_refused_before_device(self):
        self.assert_drift_refused(ROOT/d.FAILURE, 'input hash mismatch')

    def test_changed_raw_failed_uart_is_refused_before_device(self):
        self.assert_drift_refused(ROOT/d.FAILED/'load/ordinary/serial.jsonl', 'input hash mismatch')

    def test_current_native_source_is_checked_without_historical_alias(self):
        self.assert_drift_refused(ROOT/'crates/cortexos-core/src/task/scheduler.rs', 'input hash mismatch: crates/cortexos-core/src/task/scheduler.rs')

    def test_other_elf_or_incomplete_elf_is_refused(self):
        for raw in (b'', (ROOT/d.BUILD/'CortexOS.elf').read_bytes()[:-1]):
            with self.assertRaisesRegex(ValueError, 'sealed burst Debug ELF required'):
                d.audit(raw)

    def test_mutated_span_or_image_is_refused_before_transport(self):
        for name, value in (('firmware_sha256', '0'*64), ('fixture_protocol', 'other')):
            plan = {**PLAN, name:value}
            with self.assertRaisesRegex(ValueError, 'fixed burst RX spans changed'):
                d.FixedReader(None, plan)
        for index in (0, 3, 4, 5):
            plan = copy.deepcopy(PLAN)
            plan['layout']['spans'][index][1] = 0x40004404
            with self.assertRaisesRegex(ValueError, 'fixed burst RX spans changed'):
                d.FixedReader(None, plan)

    def test_exact_thirteen_word_transport_and_arbitrary_command_refusal(self):
        words = [word for name, _, _ in d.SPAN_SPEC for word in snapshot()[name]]
        connection = Connection((' '.join(map(str, words))).encode()+b'\x1a')
        reader = d.FixedReader(connection, PLAN)
        for command in ('halt', 'reset run', 'resume', 'mww 0x20000000 0', 'read_memory 0x40004404 32 1'):
            with self.assertRaises(ValueError): reader._exchange(command)
        self.assertEqual(connection.sent, [])
        self.assertEqual(reader.snapshot(), snapshot())
        self.assertEqual(connection.sent, [reader.request.encode()+b'\x1a'])
        self.assertNotIn('0x4000', reader.request)

    def test_bad_transport_is_poisoned_without_a_retry(self):
        for reply in (b'1\x1a', b'Error: read failed\x1a', b'\xff\x1a', b'0\x1a0\x1a'):
            connection = Connection(reply)
            reader = d.FixedReader(connection, PLAN)
            for _ in range(2):
                with self.assertRaises(ValueError): reader.snapshot()
            self.assertEqual(len(connection.sent), 1)

    def test_decoding_does_not_attribute_counters_to_failed_burst_or_epoch(self):
        result = d.errors.interpret([snapshot(), snapshot()], PLAN)
        self.assertEqual(result['snapshots'][0]['counters']['overflows'], 224)
        self.assertEqual(result['snapshots'][0]['detail']['overrun'], 0)
        for name in ('runtime_image_attested', 'root_cause_proved', 'isolation_verified', 'timing_verified', 'complete_goal'):
            self.assertFalse(result[name])

    def test_first_invalid_sample_stops_capture_and_forbidden_operations_stay_forbidden(self):
        for invalid in (False, True):
            data = snapshot()
            if invalid: data['dhcsr'] = [1 << 17]
            reads, emitted = [], []
            def sample():
                reads.append(1)
                return data
            backend = d.Backend(TOOLS, RUN/'unused')
            backend.plan = PLAN
            reader = SimpleNamespace(snapshot=sample, last_raw=b'test-only')
            if invalid:
                with self.assertRaises(ValueError): backend.capture(reader, emitted.append, True)
            else:
                filename, result = backend.capture(reader, emitted.append, True)
                self.assertEqual(filename, 'reference-rx-errors.json')
                self.assertFalse(result['root_cause_proved'])
            self.assertEqual(len(reads), 1 if invalid else 2)
            self.assertEqual(len(reads), len(emitted))
            for method in (backend.flash, backend.reset, backend.readback):
                with self.assertRaises(ValueError): method()

    def test_actual_formal_preflight_archives_provenance_without_device_access(self):
        folder = RUN/'preflight'
        folder.mkdir()
        backend = d.Backend(TOOLS, folder)
        with patch.object(d.common.subprocess, 'Popen', side_effect=AssertionError('DEVICE_FORBIDDEN')):
            backend.preflight()
        self.assertFalse(backend.hardware_access)
        for path in (ROOT/d.FAILURE, ROOT/d.BUILD/'build_meta.json', Path(d.__file__), Path(d.errors.__file__)):
            self.assertIn(str(path.resolve()), backend.pins)

    def test_existing_formal_dispatch_selects_adapter_only_for_explicit_errors(self):
        legacy = d.errors.legacy
        seen = []
        def sequence(backend, confirmed, disconnected, diagnostic):
            self.assertTrue(confirmed and disconnected and diagnostic)
            seen.append(type(backend))
            return {'test_only':True, 'root_cause_proved':False}
        argv = ['reference_diagnostic.py', '--build-meta', str(TOOLS.build_meta),
            '--failure-evidence', str(TOOLS.failure_evidence), '--probe', TOOLS.probe, '--port', TOOLS.port,
            '--confirmed-f411', '--motion-disconnected']
        for name in ('openocd', 'openocd_scripts', 'probe_rs', 'powershell'):
            argv += ['--'+name.replace('_','-'), str(getattr(TOOLS, name))]
        for flags in ([], ['--rx-errors']):
            with patch.object(sys, 'argv', argv+flags), patch.object(legacy, 'ROOT', RUN/'dispatch'), \
                    patch.object(legacy.common, 'sequence', side_effect=sequence), redirect_stdout(io.StringIO()):
                self.assertEqual(legacy.main(), 0)
        self.assertEqual(seen, [legacy.Backend, d.Backend])


def main():
    global PLAN, TOOLS, RUN
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('openocd', 'openocd-scripts', 'probe-rs', 'powershell'):
        parser.add_argument('--'+name, type=Path, required=True)
    args = parser.parse_args()
    RUN = ROOT/'runs/reference-burst-rx-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    RUN.mkdir(parents=True)
    TOOLS = SimpleNamespace(**vars(args), build_meta=ROOT/d.BUILD/'build_meta.json', failure_evidence=ROOT/d.FAILURE,
        probe='0483:374b:02290191523200213638414B', port='COM6')
    result = dict(hardware_access=False, firmware_executed=False, complete_goal=False)
    inputs = {}
    try:
        PLAN = d.prepare(TOOLS.build_meta, TOOLS.failure_evidence)
        inputs.update(PLAN['inputs'])
        inputs[Path(__file__).relative_to(ROOT).as_posix()] = d.image.sha(Path(__file__).read_bytes())
        output = io.StringIO()
        executed = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (RUN/'tests.log').write_text(output.getvalue(), encoding='utf-8')
        print(output.getvalue(), end='')
        result.update(passed=executed.wasSuccessful(), tests=executed.testsRun, failures=len(executed.failures), errors=len(executed.errors))
    except Exception as error:
        result.update(passed=False, preflight_error=repr(error))
        raise
    finally:
        result['inputs'] = inputs
        (RUN/'result.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
        for name, digest in inputs.items():
            source = ROOT/name
            target = RUN/'source'/name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)
            assert d.image.sha(target.read_bytes()) == digest
        print('Artifacts:', RUN)
    return int(not result['passed'])


if __name__ == '__main__':
    raise SystemExit(main())
