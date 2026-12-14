"""Optional role11 boundary cases for the existing offline HIL test entry."""
import base64
import copy
import json
from pathlib import Path
import struct
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import reference_diagnostic as d


class ReferenceTests(unittest.TestCase):
    root, meta, evidence, tools, plan, artifacts = (None,) * 6

    def snapshot(self):
        payload = self.plan["failed_nonce"].encode()
        incoming = struct.pack("<2I", 0, len(payload)) + payload
        return dict(errors=[0], overflows=[0], received=[len(payload) + 2], header=[0x08000001, 0x20018008],
                    line=list(struct.unpack("<48I", payload.ljust(192, b"\0"))),
                    incoming=list(struct.unpack("<50I", incoming.ljust(200, b"\0"))), dhcsr=[0], freeze=[0])

    def test_real_failed_elf_dwarf_bootstrap_and_fixed_ranges(self):
        self.assertEqual(self.plan["layout"]["state_pointer_offset"], 4)
        self.assertEqual(self.plan["layout"]["spans"], [list(row) for row in d.SPAN_SPEC])
        self.assertFalse(self.plan["hardware_access"])
        self.assertEqual(len(self.plan["inputs"]), 157)

    def test_changed_failure_anchor_or_nonfailed_receipt_rejected_before_device(self):
        with tempfile.TemporaryDirectory(dir=self.artifacts) as directory:
            path = Path(directory) / "bad.json"
            path.write_text(self.evidence.read_text(encoding="utf-8-sig") + " ", encoding="utf-8")
            with patch.object(d.common.subprocess, "Popen", side_effect=AssertionError("DEVICE_FORBIDDEN")):
                with self.assertRaisesRegex(ValueError, "hash mismatch"):
                    d.prepare(self.meta, path)
                with self.assertRaisesRegex(ValueError, "not the failed image owner"):
                    d.prepare(path, self.evidence)

    def test_other_actual_elf_and_modified_identity_rejected(self):
        data = (self.meta.parent / "CortexOS.elf").read_bytes()
        for raw in (b"", data[:-1], data + b"\0"):
            with self.assertRaisesRegex(ValueError, "failed debug ELF"):
                d.audit(raw)

    def test_production_source_drift_rejected_without_launching_device_tool(self):
        original = Path.read_bytes
        changed = (self.root / "apps/app-protected-ref/src/command_worker.rs").resolve()
        def read(path):
            raw = original(path)
            return raw + b"\0" if path.resolve() == changed else raw
        with patch.object(Path, "read_bytes", read), \
                patch.object(d.common.subprocess, "Popen", side_effect=AssertionError("DEVICE_FORBIDDEN")):
            with self.assertRaisesRegex(ValueError, "input hash mismatch: apps/app-protected-ref/src/command_worker.rs"):
                d.prepare(self.meta, self.evidence)

    def test_diagnostic_stage_failure_stops_without_flash_reset_or_retry(self):
        order = ("preflight", "identify", "observe")
        for broken in (*order, None):
            calls = []
            backend = SimpleNamespace()
            for stage in (*order, "flash", "readback", "reset"):
                def action(*args, stage=stage, **kwargs):
                    calls.append(stage)
                    if stage == "observe": self.assertIs(kwargs["diagnostic"], True)
                    if stage == broken: raise ValueError("injected")
                    return {"test_only": True}
                setattr(backend, stage, action)
            if broken:
                with self.assertRaises(ValueError): d.common.sequence(backend, True, True, diagnostic=True)
                self.assertEqual(calls, list(order[:order.index(broken) + 1]))
            else:
                d.common.sequence(backend, True, True, diagnostic=True)
                self.assertEqual(calls, list(order))

    def test_mutated_span_plan_cannot_construct_reader_request(self):
        for address, count in ((0x20000000, 1), (0x40000000, 1), (0x20018000, 1024)):
            plan = copy.deepcopy(self.plan)
            plan["layout"]["spans"][3][1:] = [address, count]
            with self.assertRaisesRegex(ValueError, "spans changed"):
                d.read_command(plan)

    def test_read_transport_has_no_write_arbitrary_read_or_failed_retry(self):
        snapshot = self.snapshot()
        words = [v for name, _, _ in d.SPAN_SPEC for v in snapshot[name]]
        class Connection:
            def __init__(self): self.sent = []
            def getpeername(self): return ("127.0.0.1", 1234)
            def settimeout(self, value): pass
            def sendall(self, data): self.sent.append(data)
            def recv(self, count): return " ".join(map(str, words)).encode() + b"\x1a"
        connection = Connection()
        reader = d.FixedReader(connection, self.plan)
        for command in ("halt", "reset run", "resume", "mww 0x20000000 0", "read_memory 0x20000000 32 1"):
            with self.assertRaises(ValueError): reader._exchange(command)
        self.assertEqual(connection.sent, [])
        self.assertEqual(reader.snapshot(), snapshot)
        reader.failed = True
        with self.assertRaises(ValueError): reader.snapshot()
        self.assertEqual(len(connection.sent), 1)

    def test_incomplete_error_oversized_transport_no_second_send(self):
        for reply in (b"1\x1a", b"Error: read failed\x1a", b"9" * 16386 + b"\x1a", b"\xff\x1a"):
            class Connection:
                sent = 0
                def getpeername(self): return ("127.0.0.1", 1234)
                def settimeout(self, value): pass
                def sendall(self, data): self.sent += 1
                def recv(self, count): return reply
            connection = Connection()
            reader = d.FixedReader(connection, self.plan)
            with self.assertRaises(ValueError): reader.snapshot()
            self.assertTrue(reader.failed)
            with self.assertRaises(ValueError): reader.snapshot()
            self.assertEqual(connection.sent, 1)

    def test_snapshot_preconditions_reject_without_following_user_pointer(self):
        for name, values in (("header", [0, 0x20000000]), ("dhcsr", [1 << 17]),
                             ("freeze", [0x800]), ("incoming", [0]), ("errors", [-1])):
            snapshot = self.snapshot()
            snapshot[name] = values
            with self.assertRaises(ValueError): d.interpret([snapshot, snapshot], self.plan)

    def test_snapshot_decode_matches_copy_but_never_claims_root_cause(self):
        snapshot = self.snapshot()
        result = d.interpret([snapshot, snapshot], self.plan)
        self.assertTrue(result["buffers_stable"])
        self.assertTrue(result["snapshots"][0]["failed_nonce_matches"])
        self.assertTrue(result["snapshots"][0]["copied_line_matches"])
        for name in ("root_cause_proved", "runtime_image_attested", "complete_goal", "isolation_verified"):
            self.assertFalse(result[name])
        changed = copy.deepcopy(snapshot)
        changed["line"][0] ^= 1
        result = d.interpret([snapshot, changed], self.plan)
        self.assertFalse(result["buffers_stable"])
        self.assertFalse(result["snapshots"][1]["copied_line_matches"])

    def test_invalid_packet_length_is_data_not_arbitrary_followup_read(self):
        snapshot = self.snapshot()
        snapshot["incoming"][1] = 0xFFFFFFFF
        result = d.interpret([snapshot, snapshot], self.plan)
        self.assertFalse(result["snapshots"][0]["incoming_header_valid"])
        self.assertIsNone(result["snapshots"][0]["payload_hex"])

    def test_preflight_pins_production_failure_and_actual_tools_offline(self):
        with tempfile.TemporaryDirectory(dir=self.artifacts) as directory:
            backend = d.Backend(self.tools, Path(directory))
            with patch.object(d.common.subprocess, "Popen", side_effect=AssertionError("DEVICE_FORBIDDEN")):
                backend.preflight()
            self.assertFalse(backend.hardware_access)
            for path in (self.evidence, self.meta, self.root / "scripts/lib/reference_diagnostic.py",
                         self.root / "scripts/test/run_mpu_hil.ps1"):
                self.assertIn(str(path.resolve()), backend.pins)
            for method in (backend.flash, backend.readback, backend.reset):
                with self.assertRaises(ValueError): method()

    def test_capture_first_bad_sample_stops_before_another_request(self):
        for fail in (False, True):
            snapshot = self.snapshot()
            if fail: snapshot["header"][1] = 0
            calls, events = [], []
            reader = SimpleNamespace(last_raw=b"synthetic test only")
            def sample():
                calls.append(1)
                return snapshot
            reader.snapshot = sample
            backend = d.Backend(SimpleNamespace(), Path("unused"))
            backend.plan = self.plan
            if fail:
                with self.assertRaises(ValueError): backend.capture(reader, events.append, True)
            else:
                filename, result = backend.capture(reader, events.append, True)
                self.assertEqual(filename, "reference-diagnostic.json")
                self.assertFalse(result["root_cause_proved"])
            self.assertEqual(len(calls), 1 if fail else 2)
            self.assertEqual(len(events), len(calls))

    def test_actual_observer_owns_cleanup_on_diagnostic_success_or_bad_sample(self):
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
                self.assertNotIn("halt", script)
                self.assertNotIn("mww", script)
                self.assertNotIn("reset run", script)
                token = next(line.split(" ", 1)[1] for line in script.splitlines()
                             if line.startswith("echo TIMING_OBSERVER_READY_"))
                kwargs["stderr"].write(token.encode() + b"\n")
                kwargs["stderr"].flush()
                events.append("launch")
                return process
            snapshot = self.snapshot()
            if fail: snapshot["dhcsr"][0] = 1 << 17
            reader = SimpleNamespace(last_raw=b"synthetic test only", snapshot=lambda: snapshot)
            with tempfile.TemporaryDirectory(dir=self.artifacts) as directory:
                backend = d.Backend(self.tools, Path(directory))
                backend.plan = self.plan
                with patch.object(d.common.socket, "socket", return_value=Reservation()), \
                        patch.object(d.common.socket, "create_connection", return_value=Connection()), \
                        patch.object(d.common.subprocess, "Popen", side_effect=launch), \
                        patch.object(backend, "make_reader", return_value=reader):
                    if fail:
                        with self.assertRaises(ValueError): backend.observe(diagnostic=True)
                    else:
                        self.assertFalse(backend.observe(diagnostic=True)["root_cause_proved"])
                self.assertEqual(events, ["launch", "connection-closed", "terminate"])
                receipt = json.loads((Path(directory) / "observer.result.json").read_text())
                self.assertTrue(receipt["owned_process_stopped"])
                self.assertEqual((Path(directory) / "reference-diagnostic.json").exists(), not fail)

    def test_actual_powershell_conflicts_and_default_role11_rejection(self):
        script = self.root / "scripts/test/run_mpu_hil.ps1"
        base = ("$ErrorActionPreference='Stop'; function global:probe-rs { throw 'DEVICE_FORBIDDEN' }; "
                "function global:Start-Process { throw 'DEVICE_FORBIDDEN' }; "
                f"& '{script}' -BuildMeta '{self.meta}' -Port COM6 -Probe '{self.tools.probe}' "
                "-ConfirmF411 -MotionDisconnected ")
        cases = [("", "Only dedicated F411 MPU fixtures"),
                 ("-ReferenceReadDiagnostic", "required together"),
                 ("-FailureEvidence absent", "required together"),
                 ("-ReferenceReadDiagnostic -FailureEvidence absent", "requires explicit")]
        for mode in ("-AppIsolationProbe", "-TimingCalibration", "-TimingProbe", "-TimingReadDiagnostic",
                     "-TimingBoundary reset", "-TimingProtocol endpoint-v2"):
            cases.append(("-ReferenceReadDiagnostic -FailureEvidence absent " + mode, "cannot be combined"))
        for index, (arguments, expected) in enumerate(cases):
            source = base + arguments
            completed = subprocess.run([self.tools.powershell, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                "-OutputFormat", "Text", "-EncodedCommand", base64.b64encode(source.encode("utf-16le")).decode()],
                cwd=self.root, capture_output=True, timeout=40, creationflags=subprocess.CREATE_NO_WINDOW)
            (self.artifacts / f"reference-cli-{index}.stdout.log").write_bytes(completed.stdout)
            (self.artifacts / f"reference-cli-{index}.stderr.log").write_bytes(completed.stderr)
            text = (completed.stdout + completed.stderr).decode(errors="replace")
            self.assertNotEqual(completed.returncode, 0, text)
            self.assertIn(expected, text)
            self.assertNotIn("DEVICE_FORBIDDEN", text)
