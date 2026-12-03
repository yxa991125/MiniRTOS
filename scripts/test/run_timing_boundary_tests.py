"""Offline hardware-boundary protocol tests with explicit simulated counters."""
import argparse
import copy
from datetime import datetime, timezone
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "scripts/lib"), str(ROOT / "scripts/test")]
import timing_boundary as b
import timing_hil as h
import run_timing_calibration_tests as f

TOOLS = None
META = None
PROBE = "0483:374b:02290191523200213638414B"


def audit(total, ns):
    value = f.sample()["words"]
    value["timer"][0] = total & b.c.MASK
    value["epoch"] = [1, total >> 20, (total - 100) & b.c.MASK]
    value["dwt"][1] = (total * 84) & b.c.MASK
    return {"raw_before_ns": ns, "raw_after_ns": ns + 1_000_000,
            "before_ns": ns, "after_ns": ns + 1_000_000, "host_resolution_ns": 0, "words": value}


def crossed():
    first = (1 << 32) - 750_000
    return [audit(first + i * 500_000, i * 500_000_000) for i in range(6)]


class Reader:
    def __init__(self, clock, offset=(1 << 32) - 2_000_000, delay=1_000_000, fail=None):
        self.clock, self.offset, self.delay, self.fail = clock, offset, delay, fail
        self.calls, self.last_raw = 0, b""

    def read(self, addresses):
        self.calls += 1
        self.clock.now += self.delay
        if self.fail == self.calls:
            self.last_raw = b"partial"
            raise OSError("injected transport failure")
        words = audit(self.offset + self.clock.now // 1000, self.clock.now)["words"]
        self.last_raw = f.replies(words)
        return words


class ResetReader(Reader, b.ResetChallengeReader):
    def reset_target(self):
        self.offset = -self.clock.now // 1000
        return b""


class Tests(unittest.TestCase):
    def test_natural_raw_rollover_extends_real_shape_and_keeps_four_successors(self):
        result = b.evaluate(crossed())
        self.assertTrue(result["natural_wrap_verified"])
        self.assertEqual(result["rollover_index"], 2)
        self.assertEqual(result["post_rollover_samples"], 4)
        self.assertGreater(result["last_extended"], 1 << 32)
        self.assertFalse(result["reset_absence_proven"])
        self.assertFalse(result["counter_rate_accepted"])

    def test_missing_rollover_successors_or_coarse_publication_rejected(self):
        values = crossed()
        for wrong in (values[:-1], [audit(i * 500_000, i * 500_000_000) for i in range(6)]):
            with self.assertRaises(b.c.Refusal):
                b.evaluate(wrong)
        values[-1]["words"]["epoch"][1] = 0
        with self.assertRaises(b.c.Refusal):
            b.evaluate(values)

    def test_every_original_hardware_word_check_is_applied(self):
        for group, values in crossed()[0]["words"].items():
            for index in range(len(values)):
                if group in ("timer", "dwt", "epoch") or group == "boot":
                    continue
                bad = crossed()
                bad[2]["words"][group][index] ^= 0xFFFFFFFF
                with self.subTest(group=group, index=index), self.assertRaises(b.c.Refusal):
                    b.evaluate(bad)

    def test_anchor_backwards_unknown_gap_and_boot_change_refused(self):
        for mutation in (lambda v: v["words"]["epoch"].__setitem__(1, 4094),
                         lambda v: v["words"]["boot"].__setitem__(13, 100),
                         lambda v: v["words"]["timer"].__setitem__(0, 10_000_000)):
            values = crossed()
            mutation(values[3])
            with self.assertRaises(b.c.Refusal):
                b.evaluate(values)

    def test_host_time_width_total_and_non_wrap_decrease_refused(self):
        for values in (crossed() * 100,):
            with self.assertRaises(b.c.Refusal):
                b.evaluate(values)
        first, last = audit(3_000_000, 0), audit(100_000, 500_000_000)
        with self.assertRaises(b.c.Refusal):
            b.pair(first, last)
        values = crossed()
        values[2]["after_ns"] += 100_000_001
        values[2]["raw_after_ns"] += 100_000_001
        with self.assertRaises(b.c.Refusal):
            b.evaluate(values)

    def test_collect_natural_fixed_schedule_stops_after_successors(self):
        clock, events = f.Clock(), []
        reader = Reader(clock)
        result = b.collect(reader, f.ADDRESSES, events.append, "natural-wrap", clock_ns=clock.read, sleep=clock.sleep)
        self.assertTrue(result["natural_wrap_verified"])
        self.assertLess(reader.calls, 20)
        self.assertEqual(sum(event["event"] == "boundary-read" for event in events), reader.calls)

    def test_collect_coarse_schedule_observes_multiple_cycles_without_forcing_counter(self):
        clock = f.Clock()
        reader = Reader(clock, offset=(1 << 32) - 30_000_000)
        result = b.collect(reader, f.ADDRESSES, lambda _: None, "natural-wrap", clock_ns=clock.read, sleep=clock.sleep)
        self.assertTrue(result["natural_wrap_verified"])
        self.assertGreater(clock.now, 30_000_000_000)
        self.assertGreater(result["observed_raw_cyccnt_decreases"], 0)

    def test_reset_requires_explicit_transport_and_two_valid_independent_epochs(self):
        clock, events = f.Clock(), []
        reader = ResetReader(clock, offset=3_000_000)
        result = b.collect(reader, f.ADDRESSES, events.append, "reset", clock_ns=clock.read, sleep=clock.sleep)
        self.assertTrue(result["reset_boundary_verified"])
        self.assertEqual(reader.calls, 2)
        self.assertIn("controlled-reset", [event["event"] for event in events])
        with self.assertRaises(b.c.Refusal):
            b.collect(Reader(clock), f.ADDRESSES, lambda _: None, "reset", clock_ns=clock.read, sleep=clock.sleep)

    def test_failed_reset_wire_or_new_epoch_is_not_rejection_success(self):
        for failure in ("command", "no-reset", "post-read"):
            clock = f.Clock()
            reader = ResetReader(clock, offset=3_000_000, fail=2 if failure == "post-read" else None)
            if failure == "command":
                reader.reset_target = lambda: b"Error: reset failed"
            if failure == "no-reset":
                reader.reset_target = lambda: b""
            with self.subTest(failure=failure), self.assertRaises((b.c.Refusal, OSError)):
                b.collect(reader, f.ADDRESSES, lambda _: None, "reset", clock_ns=clock.read, sleep=clock.sleep)

    def test_wire_error_deadline_and_capacity_never_retry(self):
        clock, events = f.Clock(), []
        reader = Reader(clock, fail=1)
        with self.assertRaises(OSError):
            b.collect(reader, f.ADDRESSES, events.append, "natural-wrap", clock_ns=clock.read, sleep=clock.sleep)
        self.assertEqual(reader.calls, 1)
        self.assertEqual(events[-1]["event"], "boundary-read-error")
        clock = f.Clock()
        with patch.object(b, "MAX_SAMPLES", 2), self.assertRaises(b.c.Refusal):
            b.collect(Reader(clock, offset=0), f.ADDRESSES, lambda _: None, "natural-wrap", clock_ns=clock.read, sleep=clock.sleep)
        clock = f.Clock()
        with self.assertRaises(b.c.Refusal):
            b.collect(Reader(clock, delay=100_000_001), f.ADDRESSES, lambda _: None, "natural-wrap", clock_ns=clock.read, sleep=clock.sleep)

    def test_reset_transport_has_one_fixed_command_not_a_general_write_api(self):
        connection = f.Connection([b"\x1a"])
        reader = b.ResetChallengeReader(connection)
        self.assertEqual(reader.reset_target(), b"")
        self.assertEqual(connection.sent, [b"reset run\x1a"])
        self.assertFalse(hasattr(b.c.ReadOnlyTcl(connection), "reset_target"))

    def test_actual_role8_preflight_two_modes_and_wrong_protocol_refused(self):
        for mode in ("reset", "natural-wrap"):
            with tempfile.TemporaryDirectory() as directory:
                args = SimpleNamespace(**vars(TOOLS), build_meta=META, probe=PROBE, port="COM6",
                                       timing_protocol="endpoint-v2", clock_fixture=False, read_latency_diagnostic=False, boundary=mode)
                backend = h.BoundaryBackend(args, Path(directory))
                backend.preflight()
                self.assertFalse(backend.hardware_access)
                self.assertEqual(backend.plan["sampling"]["max_samples"], 2 if mode == "reset" else 512)
                self.assertNotEqual(backend.plan["timing_protocol"], "endpoint-v2")
                args.timing_protocol = "full-v1"
                with self.assertRaises(b.c.Refusal):
                    backend.prepare_plan()

    def test_formal_ps_mode_conflicts_rejected_before_tools(self):
        base = [str(TOOLS.powershell), "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(ROOT / "scripts/test/run_mpu_hil.ps1"),
                "-BuildMeta", str(META), "-Probe", PROBE, "-Port", "COM6", "-ConfirmF411", "-MotionDisconnected", "-TimingBoundary", "reset"]
        for flags in ([], ["-TimingCalibration"], ["-TimingCalibration", "-TimingProtocol", "endpoint-v2", "-TimingReadDiagnostic"],
                      ["-TimingProbe", "-TimingProtocol", "endpoint-v2"]):
            result = subprocess.run(base + flags, env=dict(os.environ, PATH=""), capture_output=True, timeout=15,
                                    creationflags=subprocess.CREATE_NO_WINDOW)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b"TimingBoundary requires explicit", result.stderr)


def main():
    global TOOLS, META
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-meta", type=Path, required=True)
    for name in ("openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    META = args.build_meta.resolve()
    TOOLS = SimpleNamespace(**{key: value for key, value in vars(args).items() if key != "build_meta"})
    run = ROOT / "runs/timing-boundary-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    result = {"status": "incomplete", "hardware_access": False}
    try:
        plan = h.image.prepare(META, ROOT)
        files = {Path(__file__), Path(b.__file__), Path(h.__file__), Path(f.__file__), Path(h.image.__file__),
                 Path(h.clock.__file__), Path(h.endpoints.__file__), Path(h.probe_fixture.__file__),
                 ROOT / "scripts/lib/windows_serial.py", ROOT / "scripts/test/run_mpu_hil.ps1"}
        files.update(ROOT / name for name in plan["inputs"])
        sources = {}
        for path in files:
            name = path.resolve().relative_to(ROOT).as_posix()
            data = path.read_bytes()
            target = run / "inputs" / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
            sources[name] = h.image.sha(data)
        result["sources"] = sources
        output = io.StringIO()
        tests = unittest.TextTestRunner(stream=output, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (run / "tests.log").write_text(output.getvalue(), encoding="utf-8")
        print(output.getvalue(), end="")
        result.update(status="passed" if tests.wasSuccessful() else "failed", tests=tests.testsRun,
                      errors=len(tests.errors), failures=len(tests.failures))
    except Exception as error:
        result.update(status="preflight-failed", error=str(error))
    finally:
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(), physical_calibration_verified=False, complete_goal=False)
        result["external_tools"] = {str(path.resolve()): h.image.sha(path.read_bytes())
                                    for path in (args.openocd, args.probe_rs, args.powershell) if path.is_file()}
        h.write_json(run / "result.json", result)
        print(f"Artifacts: {run}")
    return 0 if result["status"] == "passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())
