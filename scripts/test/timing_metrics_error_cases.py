"""Errors-load tests: actual framing planner and image, never a board connection."""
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
import timing_metrics_errors as errors
import timing_hil as h
from timing_metrics_load_cases import Process, Tests as NormalTests, window
from run_timing_calibration_tests import Clock, sample


def fixture(directory, plan):
    directory.mkdir(parents=True)
    spec = plan["load"]
    cases, records, journal = [], [], []
    for row in spec["cases"]:
        cases.append({**row, "fragments": [{"base64": s, "bytes": list(base64.b64decode(s))} for s in row["fragments"]]})
        records.append({"id": row["id"], "status": "passed", "writes_completed": len(row["fragments"]),
                        "replies": len(row["expected"]), "line_drops": row["line_drops"], "elapsed_ms": 100})
        for encoded in row["fragments"]:
            for phase in ("framing-tx-attempt", "framing-tx-written"):
                journal.append({"endpoint": "app", "phase": phase, "text": encoded, "encoding": "base64"})
    summary = {"mode": "protected-reference-timing", "firmware_sha256": plan["firmware_sha256"],
               "flash_completed": False, "protocol_passed": True, "framing_validation_requested": True,
               "framing_validation_passed": True, "startup_channel_synchronized": True,
               "commands_sent": 5, "commands_passed": 5, "commands_failed": 0}
    meta = {"mode": "protected-reference-timing", "status": "protocol-completed", "flash": False, "reset_before_capture": False,
            "require_boot_banner": False, "baud_rate": 115200, "read_timeout_ms": 3000, "startup_window_ms": 2500,
            "serial_dtr_enable": False, "serial_rts_enable": False}
    provenance = {"mode": "protected-reference-timing", "firmware_sha256": plan["firmware_sha256"],
                  "status": "receipt-and-elf-verified", "profile": plan["profile"]}
    stimulus = {"protocol": "app-framing-v1", "mode": "protected-reference", "nonce": spec["nonce"], "cases": cases,
                "case_timeout_ms": 3000, "fragment_quiet_ms": 40, "final_quiet_ms": 80}
    result = {"protocol": "app-framing-v1", "mode": "protected-reference", "nonce": spec["nonce"],
              "passed": True, "cases": records, "error": None}
    for name, data in (("summary", summary), ("smoke_meta", meta), ("image_preflight", provenance),
                       ("framing-plan", stimulus), ("framing-result", result)):
        (directory / (name + ".json")).write_text(json.dumps(data), encoding="utf-8")
    (directory / "serial.jsonl").write_text("\n".join(json.dumps(r) for r in journal) + "\n", encoding="utf-8")
    (directory / "session.log").write_text("synthetic transcript, not hardware\n", encoding="utf-8")


class Tests(unittest.TestCase):
    cli = NormalTests.cli

    def setUp(self):
        self.error_plan = {**self.plan, "load": errors.specification("001122")}

    def backend(self, directory):
        return SimpleNamespace(args=self.tools, run=Path(directory), root=self.root, plan=self.error_plan,
                               pins={}, process_tree_unknown=False)

    def command(self, output):
        backend = self.backend(output.parent.parent)
        command = errors.command(backend)
        command[command.index("-Port") + 1] = "OFFLINE_FORBIDDEN"
        command[command.index("-TimingOutputDir") + 1] = str(output)
        return command

    def test_errors_command_cannot_flash_reset_or_claim_full_health(self):
        command = self.command(Path("unused/load/errors"))
        self.assertEqual(command[command.index("-File") + 1], str(self.root / "scripts/test/run_app_smoke.ps1"))
        for flag in ("-Flash", "-ResetBeforeCapture", "-RequireBootBanner", "-FullHealth"):
            self.assertNotIn(flag, command)
        self.assertIn("-FramingValidation", command)
        self.assertEqual(command[command.index("-FramingNonce") + 1], "001122")
        self.assertFalse(errors.specification("001122")["full_health_accepted"])

    def test_actual_powershell_planner_matches_all_declared_bytes_and_replies(self):
        code = ". '" + str(self.root / "scripts/lib/app_framing.ps1") + "'; Get-AppFramingPlan -Mode protected-reference -Nonce 001122 | ConvertTo-Json -Depth 8"
        process, _ = self.cli("errors-actual-plan", code, self.root / "scripts/test/run_app_smoke.ps1")
        self.assertEqual(process.returncode, 0, process.stderr)
        plan = json.loads(process.stdout.decode("utf-8-sig"))
        self.assertEqual(plan["case_timeout_ms"], 3000)
        for expected, actual in zip(errors.cases("001122"), plan["cases"]):
            self.assertEqual(actual["id"], expected["id"])
            self.assertEqual(actual["expected"], expected["expected"])
            self.assertEqual(actual["line_drops"], expected["line_drops"])
            self.assertEqual([f["base64"] for f in actual["fragments"]], expected["fragments"])
            self.assertEqual([f["bytes"] for f in actual["fragments"]], [list(base64.b64decode(s)) for s in expected["fragments"]])

    def test_fixed_192_193_and_no_invalid_nonce(self):
        rows = errors.cases("001122")
        self.assertEqual(len(base64.b64decode(rows[0]["fragments"][0]).rstrip(b"\r\n")), 192)
        self.assertEqual(len(base64.b64decode(rows[7]["fragments"][0])), 193)
        for nonce in (None, "00112", "ABCDEF", "001122; reset", "0000000"):
            with self.assertRaises(h.clock.Refusal): errors.cases(nonce)

    def test_synthetic_error_result_is_not_healthy_or_performance_acceptance(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "errors"
            fixture(path, self.error_plan)
            result = errors.validate_result(path, self.error_plan)
            self.assertTrue(result["observed"])
            self.assertEqual(result["expected_line_drops"], 2)
            self.assertEqual(result["expected_parser_refusals"], 4)
            for flag in ("full_health_accepted", "all_load_classes_covered", "timing_performance_accepted"):
                self.assertFalse(result[flag])

    def test_each_plan_case_boundary_reply_or_drop_change_is_refused(self):
        for mode in ("nonce", "order", "boundary", "reply", "drop", "bytes", "case-timeout", "quiet"):
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "errors"
                fixture(path, self.error_plan)
                data = json.loads((path / "framing-plan.json").read_text())
                if mode == "nonce": data["nonce"] = "aabbcc"
                if mode == "order": data["cases"].reverse()
                if mode == "boundary": data["cases"][0]["fragments"][0]["base64"] = base64.b64encode(b"ECHO short\n").decode()
                if mode == "reply": data["cases"][5]["expected"][3] = "ERR cnc"
                if mode == "drop": data["cases"][7]["line_drops"] = 0
                if mode == "bytes": data["cases"][0]["fragments"][0]["bytes"][0] += 1
                if mode == "case-timeout": data["case_timeout_ms"] = 3001
                if mode == "quiet": data["fragment_quiet_ms"] = 0
                (path / "framing-plan.json").write_text(json.dumps(data), encoding="utf-8")
                with self.subTest(mode=mode), self.assertRaises(h.clock.Refusal): errors.validate_result(path, self.error_plan)

    def test_result_missing_case_late_case_or_duplicate_completion_is_refused(self):
        for mode in ("missing", "duplicate", "late", "reply", "drop", "write", "failed"):
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "errors"
                fixture(path, self.error_plan)
                data = json.loads((path / "framing-result.json").read_text())
                if mode == "missing": data["cases"].pop()
                if mode == "duplicate": data["cases"][1] = data["cases"][0]
                if mode == "late": data["cases"][0]["elapsed_ms"] = 3000
                if mode == "reply": data["cases"][0]["replies"] = 0
                if mode == "drop": data["cases"][6]["line_drops"] = 2
                if mode == "write": data["cases"][1]["writes_completed"] = 0
                if mode == "failed": data["passed"] = False
                (path / "framing-result.json").write_text(json.dumps(data), encoding="utf-8")
                with self.subTest(mode=mode), self.assertRaises(h.clock.Refusal): errors.validate_result(path, self.error_plan)

    def test_raw_write_ledger_must_match_exact_attempt_written_sequence(self):
        for mode in ("missing", "duplicate", "wrong-bytes", "wrong-encoding", "extra-phase"):
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "errors"
                fixture(path, self.error_plan)
                data = [json.loads(s) for s in (path / "serial.jsonl").read_text().splitlines()]
                if mode == "missing": data.pop()
                if mode == "duplicate": data.append(data[-1])
                if mode == "wrong-bytes": data[0]["text"] = "AA=="
                if mode == "wrong-encoding": data[0]["encoding"] = "ascii"
                if mode == "extra-phase": data[0]["phase"] = "framing-tx-other"
                (path / "serial.jsonl").write_text("\n".join(json.dumps(r) for r in data), encoding="utf-8")
                with self.subTest(mode=mode), self.assertRaises(h.clock.Refusal): errors.validate_result(path, self.error_plan)

    def test_wrong_candidate_replayed_reset_or_missing_admission_is_refused(self):
        for mode in ("candidate", "reset", "flash", "admission", "smoke", "raw-missing"):
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "errors"
                fixture(path, self.error_plan)
                if mode == "raw-missing": (path / "serial.jsonl").unlink()
                else:
                    file = "smoke_meta.json" if mode in ("reset", "flash") else "summary.json"
                    data = json.loads((path / file).read_text())
                    key, value = {"candidate": ("firmware_sha256", "0" * 64), "reset": ("reset_before_capture", True),
                                  "flash": ("flash", True), "admission": ("startup_channel_synchronized", False),
                                  "smoke": ("commands_passed", 4)}[mode]
                    data[key] = value
                    (path / file).write_text(json.dumps(data), encoding="utf-8")
                with self.subTest(mode=mode), self.assertRaises(h.clock.Refusal): errors.validate_result(path, self.error_plan)

    def test_errors_reuse_the_same_owned_process_and_capture_completion_protocol(self):
        for name in ("start", "check", "finish", "observe_window", "close"):
            self.assertIs(getattr(owner.ErrorLoad, name), getattr(owner.NormalLoad, name))
        with tempfile.TemporaryDirectory() as directory:
            process, backend = Process(), self.backend(directory)
            worker = owner.ErrorLoad(backend)
            with patch.object(owner.subprocess, "Popen", return_value=process):
                worker.start(window(), sample()["words"])
                fixture(Path(directory) / "load/errors", self.error_plan)
                process.returncode = 0
                worker.check()
                with self.assertRaises(h.clock.Refusal): worker.finish()
                self.assertTrue(worker.observe_window(window()))
                self.assertTrue(worker.finish()["observed"])
                worker.close()
            self.assertTrue((Path(directory) / "errors-load.result.json").is_file())
            self.assertFalse((Path(directory) / "normal-load.result.json").exists())

    def test_error_worker_deadline_is_55_seconds_not_normal_100(self):
        with tempfile.TemporaryDirectory() as directory:
            clock, process = Clock(), Process()
            worker = owner.ErrorLoad(self.backend(directory), now=lambda: clock.now / 1e9)
            with patch.object(owner.subprocess, "Popen", return_value=process):
                worker.start(window(), sample()["words"])
                clock.now = 56_000_000_000
                with self.assertRaises(h.clock.Refusal): worker.check()
                process.returncode = 1
                worker.close()
            self.assertTrue(worker.timed_out)

    def test_errors_preflight_binds_nonce_and_actual_framing_sources_before_hardware(self):
        with tempfile.TemporaryDirectory() as directory:
            args = SimpleNamespace(**{**vars(self.tools), "metrics_load": "errors"})
            backend = h.MetricsBackend(args, Path(directory))
            backend.preflight()
            self.assertFalse(backend.hardware_access)
            spec = backend.plan["load"]
            self.assertEqual(spec, errors.specification(spec["nonce"]))
            for name in errors.SOURCES: self.assertIn(str((self.root / name).resolve()), backend.pins)

    def test_smoke_errors_role13_reaches_only_guarded_serial(self):
        output = self.artifacts / ("errors-worker-boundary-" + self.plan["profile"])
        arguments = self.command(output)[6:]
        # -File is replaced with the call operator for the guarded interpreter.
        code = "& " + " ".join(a if a.startswith("-") else "'" + a.replace("'", "''") + "'" for a in arguments)
        process, _ = self.cli("errors-serial-boundary", code, self.root / "scripts/test/run_app_smoke.ps1")
        self.assertNotEqual(process.returncode, 0)
        self.assertIn(b"OFFLINE_SERIAL_BOUNDARY", process.stderr)
        self.assertNotIn(b"UNEXPECTED_", process.stderr)
        provenance = json.loads((output / "image_preflight.json").read_text(encoding="utf-8-sig"))
        self.assertEqual(provenance["firmware_sha256"], self.plan["firmware_sha256"])

    def test_smoke_error_worker_refuses_flash_reset_or_changed_bounds(self):
        script = self.root / "scripts/test/run_app_smoke.ps1"
        base = "& '" + str(script) + "' -Board f411-nucleo -Port OFFLINE_FORBIDDEN -Mode protected-reference-timing -FramingValidation -FramingNonce 001122 -TimingOutputDir '" + str(self.artifacts / "never-created") + "' -BaudRate 115200 -ReadTimeoutMs 3000 -StartupWindowMs 2500 "
        for i, flag in enumerate(("-Flash", "-ResetBeforeCapture", "-RequireBootBanner")):
            process, _ = self.cli("errors-gate-" + str(i), base + flag, script)
            self.assertNotEqual(process.returncode, 0)
            self.assertIn(b"Timing errors load requires", process.stderr)
            self.assertNotIn(b"OFFLINE_SERIAL_BOUNDARY", process.stderr)

    def test_main_separates_errors_from_normal_and_keeps_performance_false(self):
        for within in (False, True):
            with tempfile.TemporaryDirectory() as directory:
                argv = ["timing_hil.py", *[item for key in ("build-meta", "openocd", "openocd-scripts", "probe-rs", "powershell", "probe", "port") for item in ("--" + key, "unused")],
                        "--confirmed-f411", "--motion-disconnected", "--metrics", "--budget-evidence", "unused", "--metrics-load", "errors"]
                data = {"nominal_budgets_within": within, "metrics_readout_verified": True, "errors_load": {"observed": True}}
                with patch.object(h, "ROOT", Path(directory)), patch.object(sys, "argv", argv), patch("sys.stdout", io.StringIO()), patch.object(h, "sequence", return_value=data):
                    self.assertEqual(h.main(), 0 if within else 1)
                result = json.loads(next(Path(directory).glob("runs/mpu-timing-metrics-hil/*/result.json")).read_text())
                self.assertTrue(result["errors_load_observed"])
                self.assertFalse(result["normal_load_observed"])
                self.assertFalse(result["workload_coverage_accepted"])
                self.assertFalse(result["timing_performance_accepted"])
