"""Normal-load cases added to the actual-ELF metrics suite. No serial/device I/O."""
from copy import deepcopy
import base64
import io
import json
from pathlib import Path
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch, Mock

import timing_metrics_load as load
import timing_hil as h
import timing_metrics as metrics
from run_timing_calibration_tests import Clock, sample


class Process:
    def __init__(self, code=None):
        self.returncode, self.pid, self.killed, self.waits = code, 12345, False, []
    def poll(self): return self.returncode
    def kill(self): self.killed, self.returncode = True, -1
    def wait(self, timeout): self.waits.append(timeout);return self.returncode


def window():
    return {"phase": 2, "invalid": 0, "end_lo": 120_000_000, "end_hi": 0}


def result_fixture(directory, plan):
    directory.mkdir(parents=True)
    summary = {"mode": "protected-reference-timing", "firmware_sha256": plan["firmware_sha256"],
               "flashed": False, "reset": False, "protocol_passed": True, "full_health_requested": True,
               "full_stat_observation_passed": True, "commands_sent": 100, "commands_passed": 100,
               "command_retries": 0, "commands_failed": 0, "fault_lines": 0, "error_lines": 0,
               "duration_sec": 60, "serial_dtr_enable": False, "serial_rts_enable": False}
    summary.update({k: 0 for k in ("max_stale", "max_rx_overflow", "max_tx_overflow", "max_rx_errors", "max_tx_errors",
                                  "max_tx_recovers", "max_line_drop", "max_cmd_drop")})
    health = {"mode": "protected-reference-timing", "completed": True, "full_stat_observation_passed": True,
              "failure": None, "observed_ms": 60_100, "roles": {r: i for i, r in enumerate(("idle", "command", "rx", "tx", "health"))},
              "stat_frames": 50, "periodic_records": 12, "sample_records": 12,
              "first_stat": {"feeds": 1}, "last_stat": {"feeds": 100}}
    meta = {"mode": "protected-reference-timing", "status": "protocol-completed", "flash_requested": False, "reset_requested": False}
    provenance = {"mode": "protected-reference-timing", "firmware_sha256": plan["firmware_sha256"],
                  "status": "receipt-and-elf-verified", "profile": plan["profile"]}
    for name, data in (("summary", summary), ("health_summary", health), ("soak_meta", meta), ("image_preflight", provenance)):
        (directory / (name + ".json")).write_text(json.dumps(data), encoding="utf-8")
    for name in ("serial.jsonl", "session.log", "stat_frames.jsonl"):
        (directory / name).write_text("synthetic data, not physical observation\n", encoding="utf-8")


class Tests(unittest.TestCase):
    def backend(self, directory):
        return SimpleNamespace(args=self.tools, run=Path(directory), root=self.root, plan=self.plan,
                               pins={}, process_tree_unknown=False)

    def test_normal_command_is_existing_soak_without_flash_reset_or_retries(self):
        command = load.command(self.backend("unused"))
        self.assertEqual(command[0], str(self.tools.powershell))
        self.assertEqual(command[command.index("-File") + 1], str(self.root / "scripts/test/soak_default_app.ps1"))
        for key, value in (("-Mode", "protected-reference-timing"), ("-DurationSec", "60"), ("-PauseMs", "100"),
                           ("-StatEvery", "1"), ("-ReadSliceMs", "1800"), ("-RetryLimit", "0"), ("-Baud", "115200")):
            self.assertEqual(command[command.index(key) + 1], value)
        for switch in ("-NoFlash", "-NoReset", "-FullHealth", "-NonInteractive"):
            self.assertIn(switch, command)
        self.assertFalse(load.specification()["all_load_classes_covered"])

    def test_nominal_room_rejects_old_windows_invalid_anchor_or_ended_capture(self):
        self.assertGreater(load.nominal_room(window(), sample()["words"]), 90_000_000)
        for mode in ("short", "phase", "invalid", "anchor"):
            row, words = window(), sample()["words"]
            if mode == "short": row["end_lo"] = 4_000_000
            if mode == "phase": row["phase"] = 4
            if mode == "invalid": row["invalid"] = 1
            if mode == "anchor": words["epoch"][1] = 4000
            with self.subTest(mode=mode), self.assertRaises(h.clock.Refusal): load.nominal_room(row, words)

    def test_load_result_requires_exact_candidate_and_zero_errors(self):
        for mode in ("good", "candidate", "profile", "replay", "flash", "reset", "incomplete", "overflow", "stale", "missing-role", "no-feeds", "boolean-count"):
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "normal"
                result_fixture(path, self.plan)
                file = "summary.json"
                if mode == "candidate": key, value = "firmware_sha256", "0" * 64
                if mode == "profile": file, key, value = "image_preflight.json", "profile", "other"
                if mode == "replay": key, value = "command_retries", 1
                if mode == "flash": key, value = "flashed", True
                if mode == "reset": key, value = "reset", True
                if mode == "incomplete": file, key, value = "health_summary.json", "completed", False
                if mode == "overflow": key, value = "max_rx_overflow", 1
                if mode == "stale": key, value = "max_stale", 1
                if mode == "missing-role": file, key, value = "health_summary.json", "roles", {"command": 1}
                if mode == "no-feeds": file, key, value = "health_summary.json", "last_stat", {"feeds": 1}
                if mode == "boolean-count": key, value = "commands_sent", True
                if mode != "good":
                    data = json.loads((path / file).read_text())
                    data[key] = value
                    (path / file).write_text(json.dumps(data), encoding="utf-8")
                with self.subTest(mode=mode):
                    if mode == "good":
                        result = load.validate_result(path, self.plan)
                        self.assertTrue(result["observed"])
                        self.assertFalse(result["timing_performance_accepted"])
                    else:
                        with self.assertRaises(h.clock.Refusal): load.validate_result(path, self.plan)

    def test_missing_raw_load_artifacts_not_accepted(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "normal"
            result_fixture(path, self.plan)
            (path / "serial.jsonl").unlink()
            with self.assertRaises(h.clock.Refusal): load.validate_result(path, self.plan)

    def test_child_is_owned_terminal_and_cannot_restart(self):
        with tempfile.TemporaryDirectory() as directory:
            backend, process = self.backend(directory), Process()
            worker = load.NormalLoad(backend)
            with patch.object(load.subprocess, "Popen", return_value=process) as popen:
                worker.start(window(), sample()["words"])
                popen.assert_called_once()
                self.assertEqual(popen.call_args.kwargs["creationflags"], subprocess.CREATE_NO_WINDOW)
                result_fixture(Path(directory) / "load/normal", self.plan)
                process.returncode = 0
                worker.check()
                with self.assertRaises(h.clock.Refusal): worker.finish()
                self.assertTrue(worker.observe_window(window()))
                self.assertTrue(worker.finish()["completion_observed_during_capture"])
                with self.assertRaises(h.clock.Refusal): worker.start(window(), sample()["words"])
                worker.close()
            self.assertFalse(process.killed)
            self.assertEqual(process.waits, [5])
            receipt = json.loads((Path(directory) / "normal-load.result.json").read_text())
            self.assertTrue(receipt["observed"])
            self.assertFalse(receipt["parent_live"])

    def test_late_completion_first_seen_after_frozen_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            worker = load.NormalLoad(self.backend(directory))
            worker.completed = {"observed": True}
            self.assertFalse(worker.observe_window({"phase": 4}))
            with self.assertRaises(h.clock.Refusal): worker.finish()
            worker.close()

    def test_failed_worker_stops_without_another_process(self):
        with tempfile.TemporaryDirectory() as directory:
            process = Process(1)
            worker = load.NormalLoad(self.backend(directory))
            with patch.object(load.subprocess, "Popen", return_value=process) as popen:
                worker.start(window(), sample()["words"])
                with self.assertRaises(h.clock.Refusal): worker.check()
                worker.close()
                self.assertEqual(popen.call_count, 1)
            self.assertFalse(process.killed)

    def test_live_worker_cleanup_uses_owned_tree_then_handle(self):
        for killed_code in (0, 1):
            with tempfile.TemporaryDirectory() as directory:
                backend, process = self.backend(directory), Process()
                worker = load.NormalLoad(backend)
                with patch.object(load.subprocess, "Popen", return_value=process), \
                     patch.object(load.subprocess, "run", return_value=SimpleNamespace(returncode=killed_code, stdout=b"out", stderr=b"err")) as kill:
                    worker.start(window(), sample()["words"])
                    if killed_code:
                        with self.assertRaises(h.clock.Refusal): worker.close()
                    else: worker.close()
                    self.assertEqual(kill.call_args.args[0], ["taskkill", "/PID", "12345", "/T", "/F"])
                self.assertTrue(process.killed)
                self.assertEqual(backend.process_tree_unknown, killed_code != 0)
                receipt = json.loads((Path(directory) / "normal-load.result.json").read_text())
                self.assertFalse(receipt["parent_live"])

    def test_kill_timeout_preserves_partial_output_and_unknown_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            backend, process = self.backend(directory), Process()
            worker = load.NormalLoad(backend)
            error = subprocess.TimeoutExpired("taskkill", 10, output=b"partial", stderr=b"error")
            with patch.object(load.subprocess, "Popen", return_value=process), patch.object(load.subprocess, "run", side_effect=error):
                worker.start(window(), sample()["words"])
                with self.assertRaises(h.clock.Refusal): worker.close()
            self.assertTrue(process.killed)
            self.assertTrue(backend.process_tree_unknown)
            self.assertEqual((Path(directory) / "normal-load.taskkill.stdout.log").read_bytes(), b"partial")

    def test_start_failure_preserves_empty_raw_logs_and_terminal_receipt(self):
        with tempfile.TemporaryDirectory() as directory:
            worker = load.NormalLoad(self.backend(directory))
            with patch.object(load.subprocess, "Popen", side_effect=OSError("start failed")):
                with self.assertRaises(OSError): worker.start(window(), sample()["words"])
            worker.close()
            self.assertEqual((Path(directory) / "normal-load.stdout.log").read_bytes(), b"")
            self.assertFalse(json.loads((Path(directory) / "normal-load.result.json").read_text())["started"])

    def test_worker_deadline_does_not_retry_or_accept_late_exit(self):
        for exit_before_poll in (False, True):
            with tempfile.TemporaryDirectory() as directory:
                clock, process = Clock(), Process()
                worker = load.NormalLoad(self.backend(directory), now=lambda: clock.now / 1e9)
                with patch.object(load.subprocess, "Popen", return_value=process), \
                     patch.object(load.subprocess, "run", return_value=SimpleNamespace(returncode=0, stdout=b"", stderr=b"")):
                    worker.start(window(), sample()["words"])
                    clock.now = 101_000_000_000
                    if exit_before_poll: process.returncode = 0
                    with self.assertRaises(h.clock.Refusal): worker.check()
                    process.returncode = 0
                    with self.assertRaises(h.clock.Refusal): worker.check()
                    worker.close()
                self.assertTrue(worker.timed_out)

    def test_source_drift_refused_before_start(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = self.backend(directory)
            backend.pins[str(self.tools.build_meta)] = "0" * 64
            worker = load.NormalLoad(backend)
            with patch.object(load.subprocess, "Popen") as popen, self.assertRaises(h.clock.Refusal):
                worker.start(window(), sample()["words"])
            popen.assert_not_called()
            worker.close()

    def test_metrics_backend_cleans_load_on_capture_error_and_keeps_first_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            args = SimpleNamespace(**{**vars(self.tools), "metrics_load": "normal"})
            backend = h.MetricsBackend(args, Path(directory))
            backend.plan = self.plan
            worker = Mock(failure=None)
            with patch.object(h.metrics_load, "NormalLoad", return_value=worker), \
                 patch.object(h.metrics, "collect", side_effect=h.clock.Refusal("bad metric sample")):
                with self.assertRaises(h.clock.Refusal): backend.capture(None, None, False)
            self.assertEqual(worker.failure, "bad metric sample")
            worker.close.assert_called_once()

    def test_collect_starts_load_once_and_requires_completion_during_capture(self):
        from run_timing_metrics_tests import Reader
        for waiting in (0, 2):
            clock, events = Clock(), []
            reader = Reader(self.plan, clock, waiting=waiting)
            worker = Mock()
            worker.observe_window.return_value = False
            if waiting == 0:
                with self.assertRaises(h.clock.Refusal):
                    metrics.collect(reader, self.plan, events.append, now=clock.read, sleep=clock.sleep, load=worker)
                worker.start.assert_not_called()
            else:
                result = metrics.collect(reader, self.plan, events.append, now=clock.read, sleep=clock.sleep, load=worker)
                self.assertTrue(result["metrics_readout_verified"])
                worker.start.assert_called_once()
                worker.finish.assert_called_once()

    def test_normal_option_requires_metrics_before_host_or_device_actions(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(SimpleNamespace(metrics_load="normal"), Path(directory))
            with self.assertRaises(h.clock.Refusal): backend.preflight()
            self.assertEqual(list(Path(directory).iterdir()), [])

    def test_actual_normal_preflight_records_load_and_pins_serial_dependencies(self):
        with tempfile.TemporaryDirectory() as directory:
            args = SimpleNamespace(**{**vars(self.tools), "metrics_load": "normal"})
            backend = h.MetricsBackend(args, Path(directory))
            backend.preflight()
            self.assertFalse(backend.hardware_access)
            self.assertEqual(backend.plan["load"]["class"], "normal")
            for name in load.SOURCES:
                self.assertIn(str((self.root / name).resolve()), backend.pins)

    def cli(self, name, code, script_path=None):
        path = self.artifacts / ("load-cli-" + self.plan["profile"] + "-" + name)
        path.mkdir()
        script = script_path or self.root / "scripts/test/soak_default_app.ps1"
        prefix = "$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); "
        prefix += "$tokens=$null;$errors=$null;$a=[Management.Automation.Language.Parser]::ParseFile('" + str(script) + "',[ref]$tokens,[ref]$errors); "
        prefix += "if($errors.Count -or $a.Extent.Text -match '(?i)SerialPort.*::new'){throw 'unguarded syntax/serial constructor'}; "
        prefix += "function global:probe-rs {throw 'UNEXPECTED_PROBE'}; function global:powershell {throw 'UNEXPECTED_FLASH'}; function global:Start-Process {throw 'UNEXPECTED_PROCESS'}; "
        prefix += "function global:New-Object {if($args -contains 'System.IO.Ports.SerialPort'){throw 'OFFLINE_SERIAL_BOUNDARY'}; Microsoft.PowerShell.Utility\\New-Object @args}; "
        encoded = base64.b64encode((prefix + code).encode("utf-16le")).decode()
        args = [str(self.tools.powershell), "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-EncodedCommand", encoded]
        process = subprocess.run(args, capture_output=True, timeout=30, creationflags=subprocess.CREATE_NO_WINDOW)
        (path / "command.json").write_text(json.dumps(args), encoding="utf-8")
        (path / "stdout.log").write_bytes(process.stdout)
        (path / "stderr.log").write_bytes(process.stderr)
        return process, path

    def test_soak_actual_role13_reaches_guarded_serial_without_flash_or_reset(self):
        output = self.artifacts / ("load-worker-boundary-" + self.plan["profile"])
        command = "& '" + str(self.root / "scripts/test/soak_default_app.ps1") + "' -Port OFFLINE_FORBIDDEN -Board f411-nucleo -Mode protected-reference-timing -BuildMeta '" + str(self.tools.build_meta) + "' -NoFlash -NoReset -FullHealth -DurationSec 60 -PauseMs 100 -StatEvery 1 -ReadSliceMs 1800 -RetryLimit 0 -Baud 115200 -OutputRoot '" + str(output) + "' -RunId boundary"
        process, _ = self.cli("serial-boundary", command)
        self.assertNotEqual(process.returncode, 0)
        self.assertIn(b"OFFLINE_SERIAL_BOUNDARY", process.stderr)
        self.assertNotIn(b"UNEXPECTED_", process.stderr)
        evidence = json.loads((output / "boundary/image_preflight.json").read_text(encoding="utf-8-sig"))
        self.assertEqual(evidence["firmware_sha256"], self.plan["firmware_sha256"])
        self.assertEqual(evidence["mode"], "protected-reference-timing")

    def test_soak_timing_mode_cannot_flash_reset_or_change_normal_parameters(self):
        base = "& '" + str(self.root / "scripts/test/soak_default_app.ps1") + "' -Port OFFLINE_FORBIDDEN -Mode protected-reference-timing "
        args = "-NoFlash -NoReset -FullHealth -DurationSec 60 -PauseMs 100 -StatEvery 1 -ReadSliceMs 1800 -RetryLimit 0 -Baud 115200"
        changes = [("-NoFlash", ""), ("-NoReset", ""), ("-FullHealth", ""), ("-DurationSec 60", "-DurationSec 61"),
                   ("-RetryLimit 0", "-RetryLimit 1"), ("-Baud 115200", "-Baud 9600")]
        for i, (change, replacement) in enumerate(changes):
            process, _ = self.cli("gate-" + str(i), base + args.replace(change, replacement))
            self.assertNotEqual(process.returncode, 0)
            self.assertIn(b"Timing load requires", process.stderr)
            self.assertNotIn(b"OFFLINE_SERIAL_BOUNDARY", process.stderr)

    def test_soak_timing_identity_rejects_legacy_role8(self):
        legacy = self.tools.legacy_meta.resolve()
        code = ". '" + str(self.root / "scripts/lib/board_profiles.ps1") + "'; . '" + str(self.root / "scripts/lib/app_test_image.ps1") + "'; $s=Open-AppTestImage -BoardConfig (Resolve-BoardConfig f411-nucleo) -Mode protected-reference-timing -BuildMeta '" + str(legacy) + "' -RepoRoot '" + str(self.root) + "'; Close-AppTestImage $s"
        process, _ = self.cli("legacy-identity", code)
        self.assertNotEqual(process.returncode, 0)
        self.assertIn(b"does not match selection", process.stderr)
