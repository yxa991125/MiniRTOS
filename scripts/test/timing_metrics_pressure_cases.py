"""Pressure integration tests use real image bindings and synthetic host evidence."""
import base64
from copy import deepcopy
import io
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import timing_metrics_load as owner
import timing_metrics_pressure as pressure
import timing_hil as h
from timing_metrics_load_cases import Tests as NormalTests, result_fixture


def fixture(directory, plan, *, drops=3):
    result_fixture(directory, plan)
    for name in ("summary.json", "health_summary.json", "soak_meta.json"):
        data = json.loads((directory / name).read_text())
        data["timing_load"] = "pressure"
        if name == "summary.json": data.update(commands_sent=8, commands_passed=8)
        if name == "health_summary.json": data.update(stat_frames=8, sample_records=2, last_sample={"log_drop": drops})
        (directory / name).write_text(json.dumps(data), encoding="utf-8")
    records = [{"index": i + 1, "start_ms": i * 200, "deadline_ms": i * 200 + 3000,
                "completed_ms": i * 200 + 100, "frames": 4, "bytes_written": 20} for i in range(2)]
    frame = {"Header": {"queue": 2, "tx_pending": 900, "rx_pending": 0},
             "Tasks": {r: {} for r in ("idle", "command", "rx", "tx", "health")}}
    (directory / "pressure_bursts.jsonl").write_text("\n".join(json.dumps(r) for r in records) + "\n", encoding="utf-8")
    (directory / "stat_frames.jsonl").write_text("\n".join(json.dumps(frame) for _ in range(8)) + "\n", encoding="utf-8")
    summary = {"class": "pressure", "bursts": 2, "remaining": 0, "failure": None, "first_log_drops": 0,
               "last_log_drops": drops, "diagnostic_drop_delta": drops, "command_queue_peak": 2, "tx_pending_peak": 900}
    (directory / "pressure_summary.json").write_text(json.dumps(summary), encoding="utf-8")
    journal = [{"endpoint": "app", "phase": phase, "encoding": "base64", "text": base64.b64encode(pressure.BURST).decode()}
               for _ in records for phase in ("pressure-tx-attempt", "pressure-tx-written")]
    for n in (0, drops):
        journal.append({"endpoint": "app", "phase": "rx-line", "text": f"health_sample: known=5 unknown=0 stale=0 oldest_age=4000ms steps=8 log_drop={n}\r"})
    (directory / "serial.jsonl").write_text("\n".join(json.dumps(r) for r in journal) + "\n", encoding="utf-8")


class Tests(unittest.TestCase):
    cli = NormalTests.cli

    def setUp(self):
        self.pressure_plan = {**self.plan, "load": pressure.specification()}

    def backend(self, directory):
        return SimpleNamespace(args=self.tools, run=Path(directory), root=self.root, plan=self.pressure_plan,
                               pins={}, process_tree_unknown=False)

    def validate(self, directory):
        base = owner.validate_result(directory, self.pressure_plan, load_mode="pressure")
        return pressure.validate_result(directory, self.pressure_plan, base)

    def test_parent_receipt_preserves_raw_drop_count_and_exact_burst_conservation(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "pressure"
            fixture(path, self.pressure_plan)
            receipt = self.validate(path)
            self.assertTrue(receipt["observed"])
            self.assertEqual(receipt["commands"], 8)
            self.assertEqual(receipt["diagnostic_drop_delta"], 3)
            self.assertTrue(receipt["log_queue_full_observed"])
            self.assertFalse(receipt["diagnostic_drop_window_complete"])
            self.assertFalse(receipt["timing_performance_accepted"])
            with self.assertRaises(h.clock.Refusal): owner.validate_result(path, self.pressure_plan)

    def test_zero_reported_drops_is_not_fabricated_log_saturation(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "pressure"
            fixture(path, self.pressure_plan, drops=0)
            self.assertFalse(self.validate(path)["log_queue_full_observed"])

    def test_burst_missing_duplicate_late_or_wrong_width_rejected(self):
        for mode in ("missing", "duplicate", "late", "frames", "bytes", "deadline", "order"):
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "pressure"
                fixture(path, self.pressure_plan)
                rows = [json.loads(s) for s in (path / "pressure_bursts.jsonl").read_text().splitlines()]
                if mode == "missing": rows.pop()
                if mode == "duplicate": rows[1] = rows[0]
                if mode == "late": rows[0]["completed_ms"] = 3000
                if mode == "frames": rows[0]["frames"] = 3
                if mode == "bytes": rows[0]["bytes_written"] = 5
                if mode == "deadline": rows[0]["deadline_ms"] = 3100
                if mode == "order": rows.reverse()
                (path / "pressure_bursts.jsonl").write_text("\n".join(json.dumps(r) for r in rows), encoding="utf-8")
                with self.subTest(mode=mode), self.assertRaises(h.clock.Refusal): self.validate(path)

    def test_pressure_frame_roles_counts_and_occupancy_not_inferred_from_header_only(self):
        for mode in ("missing-frame", "missing-role", "tx-over", "q-over", "peak-forged"):
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "pressure"
                fixture(path, self.pressure_plan)
                rows = [json.loads(s) for s in (path / "stat_frames.jsonl").read_text().splitlines()]
                if mode == "missing-frame": rows.pop()
                if mode == "missing-role": del rows[0]["Tasks"]["health"]
                if mode == "tx-over": rows[0]["Header"]["tx_pending"] = 1025
                if mode == "q-over": rows[0]["Header"]["queue"] = 9
                if mode == "peak-forged": rows[0]["Header"]["queue"] = 3
                (path / "stat_frames.jsonl").write_text("\n".join(json.dumps(r) for r in rows), encoding="utf-8")
                with self.subTest(mode=mode), self.assertRaises(h.clock.Refusal): self.validate(path)

    def test_diagnostic_loss_must_match_actual_raw_samples(self):
        for mode in ("forged", "saturated", "backwards", "count", "wire"):
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "pressure"
                fixture(path, self.pressure_plan)
                data = json.loads((path / "pressure_summary.json").read_text())
                if mode == "forged": data["diagnostic_drop_delta"] = 4
                if mode == "saturated": data.update(last_log_drops=0xFFFFFFFF, diagnostic_drop_delta=0xFFFFFFFF)
                if mode == "backwards": data["first_log_drops"] = 4
                if mode == "count": data["bursts"] = 3
                if mode == "wire": data.update(last_log_drops=4, diagnostic_drop_delta=4)
                (path / "pressure_summary.json").write_text(json.dumps(data), encoding="utf-8")
                with self.subTest(mode=mode), self.assertRaises(h.clock.Refusal): self.validate(path)

    def test_raw_burst_is_one_twenty_byte_write_without_replay(self):
        for mode in ("missing", "replay", "short", "encoding"):
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "pressure"
                fixture(path, self.pressure_plan)
                rows = [json.loads(s) for s in (path / "serial.jsonl").read_text().splitlines()]
                if mode == "missing": rows.pop(0)
                if mode == "replay": rows.insert(0, rows[0])
                if mode == "short": rows[0]["text"] = base64.b64encode(b"STAT\n").decode()
                if mode == "encoding": rows[0]["encoding"] = "ascii"
                (path / "serial.jsonl").write_text("\n".join(json.dumps(r) for r in rows), encoding="utf-8")
                with self.subTest(mode=mode), self.assertRaises(h.clock.Refusal): self.validate(path)

    def test_pressure_requires_target_space_wait_and_diagnostic_samples_not_host_pause(self):
        for missing in (None, "wait", "submit", "drain", "queue", "tx"):
            result = {"svc": {"classes": [{"operation": i, "blocked": int(i == 16), "histogram": {"count": 1}} for i in range(30)]},
                      "pressure_load": {"command_queue_peak": 2, "tx_pending_peak": 900, "log_queue_full_observed": False}}
            if missing == "wait": result["svc"]["classes"][16]["blocked"] = 0
            if missing == "submit": result["svc"]["classes"][19]["histogram"]["count"] = 0
            if missing == "drain": result["svc"]["classes"][20]["histogram"]["count"] = 0
            if missing == "queue": result["pressure_load"]["command_queue_peak"] = 0
            if missing == "tx": result["pressure_load"]["tx_pending_peak"] = 0
            assessment = pressure.assess_capture(result)
            self.assertEqual(assessment["pressure_path_observed"], missing is None)
            self.assertFalse(assessment["every_burst_caused_a_block_proven"])
            self.assertFalse(assessment["complete_log_saturation_accepted"])

    def test_pressure_reuses_owner_protocol_and_fixes_child_mode(self):
        for name in ("start", "check", "finish", "observe_window", "close"):
            self.assertIs(getattr(owner.PressureLoad, name), getattr(owner.NormalLoad, name))
        worker = owner.PressureLoad(self.backend("unused"))
        arguments = worker.command()
        self.assertEqual(arguments[arguments.index("-RunId") + 1], "pressure")
        self.assertIn("-TimingPressure", arguments)
        self.assertIn("-NoFlash", arguments)
        self.assertIn("-NoReset", arguments)

    def test_pressure_actual_preflight_pins_host_parser_and_stimulus(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = h.MetricsBackend(SimpleNamespace(**{**vars(self.tools), "metrics_load": "pressure"}), Path(directory))
            backend.preflight()
            self.assertEqual(backend.plan["load"], pressure.specification())
            self.assertFalse(backend.hardware_access)
            for name in pressure.SOURCES: self.assertIn(str((self.root / name).resolve()), backend.pins)

    def test_pressure_soak_reaches_guarded_serial_without_flash_reset(self):
        output = self.artifacts / ("pressure-soak-boundary-" + self.plan["profile"])
        arguments = owner.PressureLoad(self.backend(output)).command()[6:]
        arguments[arguments.index("-Port") + 1] = "OFFLINE_FORBIDDEN"
        code = "& " + " ".join(a if a.startswith("-") else "'" + a.replace("'", "''") + "'" for a in arguments)
        process, _ = self.cli("pressure-boundary", code)
        self.assertNotEqual(process.returncode, 0)
        self.assertIn(b"OFFLINE_SERIAL_BOUNDARY", process.stderr)
        self.assertNotIn(b"UNEXPECTED_", process.stderr)

    def test_main_does_not_silently_promote_partial_pressure_or_missing_saturation(self):
        for path_seen, full_seen in ((False, False), (True, False), (True, True)):
            with tempfile.TemporaryDirectory() as directory:
                argv = ["timing_hil.py", *[s for key in ("build-meta", "openocd", "openocd-scripts", "probe-rs", "powershell", "probe", "port") for s in ("--" + key, "unused")],
                        "--confirmed-f411", "--motion-disconnected", "--metrics", "--budget-evidence", "unused", "--metrics-load", "pressure"]
                data = {"nominal_budgets_within": True, "metrics_readout_verified": True, "pressure_load": {"observed": True},
                        "pressure_assessment": {"pressure_path_observed": path_seen, "log_queue_full_observed": full_seen}}
                with patch.object(h, "ROOT", Path(directory)), patch.object(sys, "argv", argv), patch("sys.stdout", io.StringIO()), patch.object(h, "sequence", return_value=data):
                    self.assertEqual(h.main(), 0 if path_seen else 1)
                result = json.loads(next(Path(directory).glob("runs/mpu-timing-metrics-hil/*/result.json")).read_text())
                self.assertFalse(result["workload_coverage_accepted"])
                self.assertFalse(result["timing_performance_accepted"])
                if not path_seen: self.assertEqual(result["status"], "pressure-path-not-observed")
                elif not full_seen: self.assertEqual(result["status"], "pressure-observed-log-full-pending")
