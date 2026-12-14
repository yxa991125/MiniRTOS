"""Offline-only error observer controls using the reviewed actual native ELF."""
import base64
import copy
import json
from pathlib import Path
import subprocess
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

import reference_rx_diagnostic as d


class ReferenceRxTests(unittest.TestCase):
    root, meta, tools, plan, artifacts, evidence = (None,) * 6

    @classmethod
    def fixture(cls, serial=None, proof_changes=None):
        folder = cls.root / "runs/smoke" / ("offline-rx-errors-" + uuid4().hex)
        folder.mkdir(parents=True)
        cls.fixture_dirs.append(folder)
        meta = d.legacy.json_at(cls.meta)
        data = dict(status="receipt-and-elf-verified", board="f411-nucleo", mode="protected-reference", profile="debug",
                    firmware_sha256=d.FIRMWARE_SHA, build_meta=str(cls.meta), build_meta_sha256=d.image.sha(cls.meta.read_bytes()),
                    source_hashes_sha256=d.image.sha((cls.meta.parent / "source_hashes.json").read_bytes()))
        (folder / "image_preflight.json").write_text(json.dumps(data), encoding="utf-8")
        (folder / "smoke_meta.json").write_text(json.dumps(dict(status="incomplete", board="f411-nucleo",
            mode="protected-reference", reset_before_capture=True, image=meta["snapshot"])), encoding="utf-8")
        nonce = "ECHO admit-" + "a" * 32 + "\r\n"
        rows = serial if serial is not None else [dict(phase="tx-attempt", text=nonce),
            dict(phase="tx-written", text=nonce), dict(phase="rx-line", text="ERR line_drop\r")]
        (folder / "serial.jsonl").write_text("\n".join(json.dumps(row) for row in rows) + "\n", encoding="utf-8")
        proof = dict(schema="reference-rx-error-failure-v1", firmware_sha256=d.FIRMWARE_SHA,
                     smoke_exit_code=1, automatic_retry=False, test_only=True,
                     smoke=folder.relative_to(cls.root).as_posix(), artifacts={
                         name: d.image.sha((folder / name).read_bytes())
                         for name in ("serial.jsonl", "image_preflight.json", "smoke_meta.json")})
        proof.update(proof_changes or {})
        evidence = folder / "test-only-proof.json"
        evidence.write_text(json.dumps(proof), encoding="utf-8")
        return evidence

    def snapshot(self):
        return dict(errors=[14], overflows=[0], received=[16], error_detail=[14, 0, 0, 0, 14, 0, 0xe8, 0xe8],
                    dhcsr=[0], freeze=[0])

    def prepare(self, evidence=None, meta=None):
        return d.prepare(meta or self.meta, evidence or self.evidence, allow_test=True)

    def test_actual_reviewed_elf_dwarf_symbols_and_thirteen_fixed_words(self):
        self.assertEqual(self.plan["layout"]["spans"], [list(row) for row in d.SPAN_SPEC])
        self.assertEqual(self.plan["layout"]["fields"], list(d.FIELDS))
        self.assertEqual(self.plan["layout"]["words_per_observation"], 13)
        self.assertFalse(self.plan["hardware_access"])

    def test_test_only_evidence_cannot_reach_hardware_without_test_patch(self):
        with patch.object(d.common.subprocess, "Popen", side_effect=AssertionError("DEVICE_FORBIDDEN")):
            with self.assertRaisesRegex(ValueError, "test-only failure"):
                d.prepare(self.meta, self.evidence)
            with self.assertRaisesRegex(ValueError, "test-only failure"):
                d.Backend(self.tools, self.artifacts / "not-created").prepare_plan()

    def test_other_or_corrupt_elf_rejected_and_legacy_does_not_implicitly_select_new_image(self):
        data = (self.meta.parent / "CortexOS.elf").read_bytes()
        for raw in (b"", data[:-1], data + b"\0"):
            with self.assertRaisesRegex(ValueError, "reviewed debug ELF"):
                d.audit(raw)
        with self.assertRaisesRegex(ValueError, "failed debug ELF"):
            d.legacy.audit(data)

    def test_failure_schema_image_exit_retry_path_and_hash_are_checked_before_device(self):
        for changes in (dict(schema="other"), dict(firmware_sha256="0" * 64), dict(smoke_exit_code=0),
                        dict(smoke_exit_code=True), dict(automatic_retry=True), dict(smoke="../outside"),
                        dict(artifacts={})):
            evidence = self.fixture(proof_changes=changes)
            with patch.object(d.common.subprocess, "Popen", side_effect=AssertionError("DEVICE_FORBIDDEN")):
                with self.assertRaises((ValueError, KeyError)):
                    self.prepare(evidence)
        evidence = self.fixture()
        (evidence.parent / "serial.jsonl").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "hash mismatch"):
            self.prepare(evidence)
        with self.assertRaisesRegex(ValueError, "not the failed image owner"):
            self.prepare(meta=self.evidence)

    def test_nonce_must_be_completed_once_and_followed_by_failed_reply(self):
        nonce = "ECHO admit-" + "a" * 32 + "\r\n"
        valid = [dict(phase="tx-attempt", text=nonce), dict(phase="tx-written", text=nonce)]
        for rows in ([], [valid[0]], valid + [valid[1], dict(phase="rx-line", text="ERR line_drop\r")],
                     valid + [dict(phase="rx-line", text="OK ECHO pass\r")],
                     [dict(phase="tx-attempt", text="PING\r\n"), dict(phase="tx-written", text="PING\r\n"),
                      dict(phase="rx-line", text="ERR unknown\r")]):
            with self.assertRaises(ValueError):
                self.prepare(self.fixture(serial=rows))

    def test_current_production_drift_is_rejected_before_observer(self):
        original = Path.read_bytes
        changed = self.root / "crates/cortexos-bsp/src/rx_errors.rs"
        def read(path):
            raw = original(path)
            return raw + b" " if path.resolve() == changed.resolve() else raw
        with patch.object(Path, "read_bytes", read), patch.object(d.common.subprocess, "Popen", side_effect=AssertionError("DEVICE_FORBIDDEN")):
            with self.assertRaisesRegex(ValueError, "input hash mismatch: crates/cortexos-bsp/src/rx_errors.rs"):
                self.prepare()

    def test_mutated_spans_rejected_before_any_transport(self):
        for address, count in ((0x20000000, 1), (0x40004400, 1), (0x20004aa8, 1024)):
            plan = copy.deepcopy(self.plan)
            plan["layout"]["spans"][3][1:] = [address, count]
            with self.assertRaisesRegex(ValueError, "spans changed"):
                d.FixedReader(None, plan)

    def test_fixed_transport_refuses_arbitrary_commands_and_poisoned_read_retries(self):
        snapshot = self.snapshot()
        words = [word for name, _, _ in d.SPAN_SPEC for word in snapshot[name]]
        for reply in (" ".join(map(str, words)).encode() + b"\x1a", b"1\x1a", b"Error: read failed\x1a",
                      b"\xff\x1a", b"9" * 16386 + b"\x1a"):
            class Connection:
                sent = 0
                def getpeername(self): return ("127.0.0.1", 1234)
                def settimeout(self, value): pass
                def sendall(self, data): self.sent += 1
                def recv(self, count): return reply
            connection = Connection()
            reader = d.FixedReader(connection, self.plan)
            for command in ("halt", "resume", "reset run", "mww 0x20000000 0", "read_memory 0x40004400 32 1"):
                with self.assertRaises(ValueError): reader._exchange(command)
            self.assertEqual(connection.sent, 0)
            if reply.startswith(b"14 "):
                self.assertEqual(reader.snapshot(), snapshot)
            else:
                with self.assertRaises(ValueError): reader.snapshot()
                with self.assertRaises(ValueError): reader.snapshot()
                self.assertEqual(connection.sent, 1)

    def test_error_decode_is_not_nonce_attribution_latency_or_root_cause(self):
        snapshot = self.snapshot()
        result = d.interpret([snapshot, snapshot], self.plan)
        self.assertTrue(result["detail_stable"])
        self.assertEqual(result["snapshots"][0]["first_flags"], dict(parity=False, framing=False, noise=False, overrun=True))
        changed = copy.deepcopy(snapshot)
        changed["error_detail"] = [15, 1, 1, 1, 15, 1, 0xe8, 0xf]
        result = d.interpret([snapshot, changed], self.plan)
        self.assertFalse(result["detail_stable"])
        self.assertTrue(all(result["snapshots"][1]["last_flags"].values()))
        for field in ("root_cause_proved", "runtime_image_attested", "timing_verified", "complete_goal"):
            self.assertFalse(result[field])

    def test_bad_snapshot_halt_freeze_unsigned_and_shape_rejected(self):
        for name, values in (("error_detail", [0]), ("errors", [-1]), ("received", [1 << 32]),
                             ("dhcsr", [1 << 17]), ("freeze", [0x800])):
            snapshot = self.snapshot()
            snapshot[name] = values
            with self.assertRaises(ValueError): d.interpret([snapshot, snapshot], self.plan)

    def test_capture_journals_first_bad_sample_then_stops_without_second_read(self):
        for fail in (False, True):
            calls, events = [], []
            snapshot = self.snapshot()
            if fail: snapshot["dhcsr"][0] = 1 << 17
            def sample():
                calls.append(1)
                return snapshot
            reader = SimpleNamespace(snapshot=sample, last_raw=b"test only")
            backend = d.Backend(self.tools, self.artifacts / "unused")
            backend.plan = self.plan
            if fail:
                with self.assertRaises(ValueError): backend.capture(reader, events.append, True)
            else:
                filename, result = backend.capture(reader, events.append, True)
                self.assertEqual(filename, "reference-rx-errors.json")
                self.assertFalse(result["root_cause_proved"])
            self.assertEqual(len(calls), 1 if fail else 2)
            self.assertEqual(len(events), len(calls))
            for method in (backend.flash, backend.readback, backend.reset):
                with self.assertRaises(ValueError): method()

    def test_actual_preflight_pins_new_module_inputs_and_never_opens_device(self):
        directory = self.artifacts / ("rx-preflight-" + uuid4().hex)
        directory.mkdir()
        backend = d.Backend(self.tools, directory)
        prepare = d.prepare
        with patch.object(d, "prepare", side_effect=lambda *args: prepare(*args, allow_test=True)), \
                patch.object(d.common.subprocess, "Popen", side_effect=AssertionError("DEVICE_FORBIDDEN")):
            backend.preflight()
        self.assertFalse(backend.hardware_access)
        for path in (self.evidence, self.meta, self.root / "scripts/lib/reference_rx_diagnostic.py",
                     self.root / "scripts/lib/reference_diagnostic.py", self.root / "scripts/test/run_mpu_hil.ps1"):
            self.assertIn(str(path.resolve()), backend.pins)

    def test_actual_owned_observer_stops_after_success_or_first_invalid_sample(self):
        for fail in (False, True):
            events = []
            class Reservation:
                def __enter__(self): return self
                def __exit__(self, *args): pass
                def bind(self, value): pass
                def getsockname(self): return ("127.0.0.1", 6666)
            class Connection:
                def __enter__(self): return self
                def __exit__(self, *args): events.append("connection-closed")
            class Process:
                returncode = None
                def poll(self): return self.returncode
                def terminate(self):
                    events.append("terminate")
                    self.returncode = -15
                def wait(self, timeout): return self.returncode
            process = Process()
            def launch(command, **kwargs):
                script = Path(command[-1]).read_text(encoding="ascii")
                for forbidden in ("halt", "mww", "reset run", "resume"):
                    self.assertNotIn(forbidden, script)
                token = next(line.split(" ", 1)[1] for line in script.splitlines() if line.startswith("echo TIMING_OBSERVER_READY_"))
                kwargs["stderr"].write(token.encode() + b"\n")
                kwargs["stderr"].flush()
                events.append("launch")
                return process
            snapshot = self.snapshot()
            if fail: snapshot["freeze"][0] = 0x800
            directory = self.artifacts / ("rx-observer-" + uuid4().hex)
            directory.mkdir()
            backend = d.Backend(self.tools, directory)
            backend.plan = self.plan
            reader = SimpleNamespace(snapshot=lambda: snapshot, last_raw=b"test only")
            with patch.object(d.common.socket, "socket", return_value=Reservation()), \
                    patch.object(d.common.socket, "create_connection", return_value=Connection()), \
                    patch.object(d.common.subprocess, "Popen", side_effect=launch), \
                    patch.object(backend, "make_reader", return_value=reader):
                if fail:
                    with self.assertRaises(ValueError): backend.observe(diagnostic=True)
                else:
                    self.assertFalse(backend.observe(diagnostic=True)["root_cause_proved"])
            self.assertEqual(events, ["launch", "connection-closed", "terminate"])
            self.assertTrue(d.legacy.json_at(directory / "observer.result.json")["owned_process_stopped"])

    def test_powershell_requires_explicit_error_selector_and_rejects_conflicting_modes(self):
        script = self.root / "scripts/test/run_mpu_hil.ps1"
        base = ("$ErrorActionPreference='Stop'; function global:probe-rs { throw 'DEVICE_FORBIDDEN' }; "
                f"& '{script}' -BuildMeta '{self.meta}' -Port COM6 -Probe '{self.tools.probe}' -ConfirmF411 -MotionDisconnected ")
        cases = [("-ReferenceRxErrors", "requires ReferenceReadDiagnostic"),
                 ("-ReferenceRxErrors -ReferenceReadDiagnostic", "required together"),
                 ("-ReferenceRxErrors -ReferenceReadDiagnostic -FailureEvidence absent", "requires explicit")]
        for mode in ("-AppIsolationProbe", "-TimingCalibration", "-TimingProbe", "-TimingBoundary reset"):
            cases.append(("-ReferenceRxErrors -ReferenceReadDiagnostic -FailureEvidence absent " + mode, "cannot be combined"))
        for index, (arguments, expected) in enumerate(cases):
            completed = subprocess.run([self.tools.powershell, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                "-OutputFormat", "Text", "-EncodedCommand", base64.b64encode((base + arguments).encode("utf-16le")).decode()],
                cwd=self.root, capture_output=True, timeout=40, creationflags=subprocess.CREATE_NO_WINDOW)
            (self.artifacts / f"rx-cli-{index}.stdout.log").write_bytes(completed.stdout)
            (self.artifacts / f"rx-cli-{index}.stderr.log").write_bytes(completed.stderr)
            text = (completed.stdout + completed.stderr).decode(errors="replace")
            self.assertNotEqual(completed.returncode, 0)
            self.assertIn(expected, text)
            self.assertNotIn("DEVICE_FORBIDDEN", text)


def configure(root, meta, tools, artifacts):
    ReferenceRxTests.root, ReferenceRxTests.meta = root, meta.resolve()
    ReferenceRxTests.artifacts, ReferenceRxTests.fixture_dirs = artifacts, []
    evidence = ReferenceRxTests.fixture()
    ReferenceRxTests.evidence = evidence
    ReferenceRxTests.tools = SimpleNamespace(**{**vars(tools), "build_meta": meta.resolve(), "failure_evidence": evidence})
    ReferenceRxTests.plan = d.prepare(meta, evidence, allow_test=True)
    return ReferenceRxTests.plan
