"""Offline controls for the small, fixed reference latency diagnostic."""
import base64
import copy
from pathlib import Path
import subprocess
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import reference_latency_diagnostic as d


class LatencyTests(unittest.TestCase):
    root, meta, plan, tools, artifacts = (None,) * 5
    def snapshot(self):
        result = {name: [0] * count for name, _, count in d.SPAN_SPEC}
        result["latency"][:14] = [0x52584c31, 1, 2, 0, 84_000_000, 4, 3, 3, 20000, 1000, 9000, 500, 1000, 9000]
        result["dwt_ctrl"], result["demcr"] = [1], [1 << 24]
        return result

    def test_actual_image_is_role12_and_all_fixed_ranges_are_linked_kernel_objects(self):
        self.assertEqual(self.plan["layout"]["words"], 60)
        self.assertEqual(self.plan["layout"]["spans"], [list(row) for row in d.SPAN_SPEC])
        self.assertFalse(self.plan["hardware_access"])

    def test_other_or_changed_image_and_production_source_drift_are_rejected(self):
        for data in (b"", (self.meta.parent / "CortexOS.elf").read_bytes() + b" "):
            with self.assertRaises(ValueError): d.audit(data)
        original = Path.read_bytes
        changed = self.root / "src/task/rx_latency_state.rs"
        def read(path):
            data = original(path)
            return data + b" " if path.resolve() == changed.resolve() else data
        with patch.object(Path, "read_bytes", read), patch.object(d.common.subprocess, "Popen", side_effect=AssertionError("DEVICE_FORBIDDEN")):
            with self.assertRaisesRegex(ValueError, "hash mismatch"):
                d.prepare(self.meta)

    def test_mutated_read_plan_cannot_construct_a_transport(self):
        plan = copy.deepcopy(self.plan)
        plan["layout"]["spans"][4][1] = 0x40004400
        with self.assertRaisesRegex(ValueError, "spans changed"): d.FixedReader(None, plan)

    def test_transport_is_fixed_and_parse_failure_prevents_a_second_read(self):
        snapshot = self.snapshot()
        values = [value for name, _, _ in d.SPAN_SPEC for value in snapshot[name]]
        for reply in (" ".join(map(str, values)).encode() + b"\x1a", b"1\x1a", b"Error\x1a"):
            class Connection:
                sent = 0
                def getpeername(self): return ("127.0.0.1", 1234)
                def settimeout(self, value): pass
                def sendall(self, data): self.sent += 1
                def recv(self, size): return reply
            connection = Connection()
            reader = d.FixedReader(connection, self.plan)
            for command in ("halt", "reset run", "mww 0x20000000 0", "read_memory 0x40004400 32 1"):
                with self.assertRaises(ValueError): reader._exchange(command)
            self.assertEqual(connection.sent, 0)
            if reply.startswith(b"0 "):
                self.assertEqual(reader.snapshot(), snapshot)
            else:
                with self.assertRaises(ValueError): reader.snapshot()
                with self.assertRaises(ValueError): reader.snapshot()
                self.assertEqual(connection.sent, 1)

    def test_uninitialized_active_invalid_stopped_faulted_and_mutating_records_are_not_accepted(self):
        for word, value in ((0, 0), (2, 1), (3, 1), (4, 0), (5, 0)):
            snapshot = self.snapshot()
            snapshot["latency"][word] = value
            with self.assertRaises(ValueError): d.interpret([snapshot, snapshot])
        for name, value in (("dwt_ctrl", 0), ("demcr", 0), ("dhcsr", 1 << 17), ("freeze", 0x800), ("cfsr", 1)):
            snapshot = self.snapshot()
            snapshot[name][0] = value
            with self.assertRaises(ValueError): d.interpret([snapshot, snapshot])
        first, second = self.snapshot(), self.snapshot()
        second["latency"][8] += 1
        with self.assertRaises(ValueError): d.interpret([first, second])

    def test_decode_preserves_raw_cycles_and_does_not_accept_performance_or_root_cause(self):
        result = d.interpret([self.snapshot(), self.snapshot()])
        self.assertEqual(result["observations"][0]["maxima_cycles"], [20000, 1000, 9000])
        for field in ("timing_verified", "root_cause_proved", "runtime_image_attested", "complete_goal"):
            self.assertFalse(result[field])

    def test_capture_stops_on_first_invalid_read_and_cannot_flash_or_reset(self):
        for fail in (False, True):
            snapshot = self.snapshot()
            if fail: snapshot["cfsr"][0] = 1
            calls, events = [], []
            def sample():
                calls.append(1)
                return snapshot
            reader = SimpleNamespace(snapshot=sample, last_raw=b"test-only")
            backend = d.Backend(self.tools, self.artifacts / "unused")
            backend.plan = self.plan
            if fail:
                with self.assertRaises(ValueError): backend.capture(reader, events.append, True)
            else:
                self.assertEqual(backend.capture(reader, events.append, True)[0], "reference-rx-latency.json")
            self.assertEqual(len(calls), 1 if fail else 2)
            for method in (backend.flash, backend.readback, backend.reset):
                with self.assertRaises(ValueError): method()

    def test_actual_image_preflight_distinguishes_role12_from_normal_reference(self):
        root = self.root
        base = (f"$ErrorActionPreference='Stop'; . '{root}/scripts/lib/board_profiles.ps1'; "
                f". '{root}/scripts/lib/app_test_image.ps1'; $board=Resolve-BoardConfig -Name f411-nucleo; ")
        for mode, passed in (("protected-reference", False), ("protected-reference-rx-latency", True)):
            source = base + (f"$s=Open-AppTestImage -BoardConfig $board -RepoRoot '{root}' -Mode {mode} -BuildMeta '{self.meta}'; "
                             "if(!$s.Provenance.firmware_identity.dedicated_fixture){throw 'Fixture identity missing'}; Close-AppTestImage $s; Write-Output ROLE12_PREFLIGHT_OK")
            result = subprocess.run([self.tools.powershell, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                "-OutputFormat", "Text", "-EncodedCommand", base64.b64encode(source.encode("utf-16le")).decode()],
                capture_output=True, timeout=40, creationflags=subprocess.CREATE_NO_WINDOW)
            (self.artifacts / (mode + ".stdout.log")).write_bytes(result.stdout)
            (self.artifacts / (mode + ".stderr.log")).write_bytes(result.stderr)
            self.assertEqual(result.returncode == 0, passed)
            self.assertEqual(b"ROLE12_PREFLIGHT_OK" in result.stdout, passed)
