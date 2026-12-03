"""Offline HIL orchestration tests: real ELF, fake stage actions, no device I/O."""
import argparse
from datetime import datetime, timezone
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import timing_hil as h
import windows_serial as serial

PROBE = "0483:374b:02290191523200213638414B"
DEVICE = {"status": "OK", "friendly_name": "STLink Virtual COM Port (COM6)",
          "parent": "USB\\VID_0483&PID_374B\\02290191523200213638414B", "instance": "test-only"}
DATA = None


class FakeBackend:
    def __init__(self, failure=None):
        self.calls, self.failure = [], failure

    def stage(self, name):
        self.calls.append(name)
        if self.failure == name:
            raise h.clock.Refusal("injected: " + name)
        return {"status": "simulated-observation-not-hardware"}

    def preflight(self): return self.stage("preflight")
    def identify(self): return self.stage("identify")
    def flash(self): return self.stage("flash")
    def readback(self): return self.stage("readback")
    def reset(self): return self.stage("reset")
    def observe(self, diagnostic=False): return self.stage("diagnostic" if diagnostic else "observe")
    def diagnose_connection(self): return self.stage("target-connect-info")


def transcript(data):
    span, loads = h.flash_geometry(data)
    raw = bytearray(span)
    for at, value in loads:
        raw[at - 0x08000000:at - 0x08000000 + len(value)] = value
    lines = ["DEBUG_FREEZE_ORIGINAL=00000000"]
    for offset in range(0, span, 256):
        chunk = raw[offset:offset + 256]
        words = struct.unpack("<" + "I" * (len(chunk) // 4), chunk)
        lines.append(f"FLASH_CHUNK_{0x08000000 + offset:08X}=" + " ".join(hex(w) for w in words))
    lines.extend(["FLASH_WORD_READ_COMPLETE", "DEBUG_FREEZE_RESTORED=00000000",
                  "DEBUG_FREEZE_RESTORED_AND_RESUMED"])
    return "\n".join(lines)


class Tests(unittest.TestCase):
    def test_target_connection_sequence_only_identifies_and_attaches_under_reset(self):
        for failure in (None, "preflight", "identify", "target-connect-info"):
            backend = FakeBackend(failure)
            if failure:
                with self.assertRaises(h.clock.Refusal): h.sequence(backend, True, True, target_connection=True)
            else:
                h.sequence(backend, True, True, target_connection=True)
            order = ["preflight", "identify", "target-connect-info"]
            self.assertEqual(backend.calls, order if failure is None else order[:order.index(failure) + 1])
        for confirmed, disconnected, diagnostic in ((False, True, False), (True, False, False), (True, True, True)):
            backend = FakeBackend()
            with self.assertRaises(h.clock.Refusal):
                h.sequence(backend, confirmed, disconnected, diagnostic=diagnostic, target_connection=True)
            self.assertEqual(backend.calls, [])

    def test_target_connection_options_cannot_start_other_modes_or_loads(self):
        for metrics, load, legacy in ((False, "none", False), (True, "normal", False), (True, "errors", False),
                                       (True, "pressure", False), (True, "none", True)):
            args = SimpleNamespace(target_connect_diagnostic=True, metrics=metrics,
                                   budget_evidence="unused" if metrics else None, metrics_load=load,
                                   read_latency_diagnostic=legacy)
            with self.subTest(metrics=metrics, load=load, legacy=legacy), self.assertRaises(h.clock.Refusal):
                h.validate_metrics_options(args)
        h.validate_metrics_options(SimpleNamespace(target_connect_diagnostic=True, metrics=True,
                                                  budget_evidence="unused", metrics_load="none"))

    def test_target_connection_command_has_no_flash_erase_or_runtime_read(self):
        args = SimpleNamespace(target_connect_diagnostic=True, metrics=True, budget_evidence="unused",
                               probe_rs="probe-rs", probe=PROBE)
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(args, Path(directory))
            backend.board = {"chip": "STM32F411RETx", "probe_protocol": "swd"}
            calls = []
            backend.invoke = lambda *args: calls.append(args)
            observation = backend.diagnose_connection()
            self.assertEqual(calls, [("target-connect-info", ["probe-rs", "info", "--chip", "STM32F411RETx",
                             "--protocol", "swd", "--probe", PROBE, "--speed", "1800",
                             "--connect-under-reset", "--non-interactive"], 30)])
            self.assertFalse(observation["target_connection_verified"])
            self.assertFalse(observation["runtime_verified"])
            self.assertFalse(observation["firmware_written"])
            self.assertTrue(observation["raw_output_requires_review"])
            backend.invoke = lambda *args: (_ for _ in ()).throw(h.clock.Refusal("injected failure"))
            with self.assertRaises(h.clock.Refusal): backend.diagnose_connection()
            self.assertEqual(backend.board_state, "under-reset-connection-attempted-runtime-unverified")

    def test_target_connection_main_never_accepts_runtime_or_metrics(self):
        for failure in (False, True):
            with tempfile.TemporaryDirectory() as directory:
                argv = ["timing_hil.py", "--build-meta", "unused", "--openocd", "unused", "--openocd-scripts", "unused",
                        "--probe-rs", "unused", "--powershell", "unused", "--probe", PROBE, "--port", "COM6",
                        "--confirmed-f411", "--motion-disconnected", "--metrics", "--budget-evidence", "unused",
                        "--target-connect-diagnostic"]
                with patch.object(h, "ROOT", Path(directory)), patch.object(sys, "argv", argv), patch("sys.stdout", io.StringIO()), \
                     patch.object(h, "sequence", side_effect=h.clock.Refusal("injected") if failure else None,
                                  return_value={"command_completed": True, "target_connection_verified": False}) as sequence:
                    code = h.main()
                sequence.assert_called_once()
                self.assertTrue(sequence.call_args.kwargs["target_connection"])
                run = next(Path(directory).glob("runs/mpu-target-connection/*"))
                result = json.loads((run / "result.json").read_text())
                self.assertEqual(code, 1 if failure else 0)
                self.assertEqual(result["status"], "failed" if failure else "target-connection-diagnostic-only")
                for key in ("target_connection_verified", "counter_rate_accepted", "full_v1_accepted", "metrics_readout_verified",
                            "timing_performance_accepted", "normal_load_observed", "complete_goal"):
                    self.assertFalse(result[key])
                self.assertEqual((run / "connection-observation.json").exists(), not failure)
                self.assertFalse((run / "frozen-metrics.json").exists())

    def test_unknown_or_diagnostic_endpoint_protocol_rejected_before_device(self):
        for protocol, diagnostic in (("unknown", False), ("endpoint-v2", True)):
            with tempfile.TemporaryDirectory() as directory:
                args = SimpleNamespace(timing_protocol=protocol, read_latency_diagnostic=diagnostic)
                backend = h.Backend(args, Path(directory))
                with self.subTest(protocol=protocol, diagnostic=diagnostic), self.assertRaises(h.clock.Refusal):
                    backend.preflight()
                self.assertFalse(backend.hardware_access)
                self.assertEqual(list(Path(directory).iterdir()), [])

    def test_diagnostic_sequence_cannot_flash_halt_readback_or_reset(self):
        backend = FakeBackend()
        h.sequence(backend, True, True, diagnostic=True)
        self.assertEqual(backend.calls, ["preflight", "identify", "diagnostic"])

    def test_diagnostic_sequence_preserves_safety_gate(self):
        backend = FakeBackend()
        with self.assertRaises(h.clock.Refusal):
            h.sequence(backend, True, False, diagnostic=True)
        self.assertEqual(backend.calls, [])

    def test_diagnostic_failed_stage_has_no_flash_fallback_or_retry(self):
        order = ["preflight", "identify", "diagnostic"]
        for index, name in enumerate(order):
            backend = FakeBackend(name)
            with self.subTest(stage=name), self.assertRaises(h.clock.Refusal):
                h.sequence(backend, True, True, diagnostic=True)
            self.assertEqual(backend.calls, order[:index + 1])

    def test_native_serial_selection_skips_phantom_and_retains_actual_parent(self):
        class Tree:
            def describe(self, instance):
                return None if instance == "stale" else {"status": "OK", "parent": DEVICE["parent"]}
        rows = [{"instance": "stale", "friendly_name": DEVICE["friendly_name"], "port": "COM6"},
                {"instance": "present", "friendly_name": DEVICE["friendly_name"], "port": "COM6"}]
        result = serial.inventory(PROBE, "COM6", rows, Tree())
        self.assertEqual(len(result), 1)
        self.assertEqual(result[0]["instance"], "present")
        self.assertEqual(h.endpoint(PROBE, "COM6", "[0]: " + PROBE, result)["parent"], DEVICE["parent"])

    def test_native_serial_status_and_wrong_parent_still_rejected(self):
        class Tree:
            def __init__(self, data): self.data = data
            def describe(self, instance): return self.data
        row = {"instance": "present", "friendly_name": DEVICE["friendly_name"], "port": "COM6"}
        for data in ({"status": "NOT_STARTED_OR_PROBLEM", "parent": DEVICE["parent"]},
                     {"status": "OK", "parent": "USB\\wrong"}):
            result = serial.inventory(PROBE, "COM6", [row], Tree(data))
            with self.subTest(data=data), self.assertRaises(h.clock.Refusal):
                h.endpoint(PROBE, "COM6", "[0]: " + PROBE, result)

    def test_native_serial_api_errors_do_not_fall_back_to_registry_only(self):
        class Tree:
            def describe(self, instance): raise h.clock.Refusal("native lookup failed")
        row = {"instance": "present", "friendly_name": DEVICE["friendly_name"], "port": "COM6"}
        with self.assertRaises(h.clock.Refusal):
            serial.inventory(PROBE, "COM6", [row], Tree())

    def test_native_serial_selector_and_candidate_port_must_match(self):
        class Tree:
            def describe(self, instance): raise AssertionError("must not query")
        row = {"instance": "present", "friendly_name": DEVICE["friendly_name"], "port": "COM24"}
        with self.assertRaises(h.clock.Refusal):
            serial.inventory(PROBE, "COM6", [row], Tree())
        with self.assertRaises(h.clock.Refusal):
            serial.inventory(PROBE + "; reset", "COM6", [], Tree())

    def test_safety_required_before_any_stage(self):
        for f411, disconnected in ((False, True), (True, False), (False, False), (1, True)):
            backend = FakeBackend()
            with self.subTest(f411=f411, disconnected=disconnected), self.assertRaises(h.clock.Refusal):
                h.sequence(backend, f411, disconnected)
            self.assertEqual(backend.calls, [])

    def test_full_sequence_has_flash_check_then_new_epoch_before_capture(self):
        backend = FakeBackend()
        r = h.sequence(backend, True, True)
        self.assertEqual(backend.calls, ["preflight", "identify", "flash", "readback", "reset", "observe"])
        self.assertEqual(r["status"], "simulated-observation-not-hardware")

    def test_every_failed_stage_stops_without_retry_or_later_stage(self):
        order = ["preflight", "identify", "flash", "readback", "reset", "observe"]
        for index, stage in enumerate(order):
            backend = FakeBackend(stage)
            with self.subTest(stage=stage), self.assertRaises(h.clock.Refusal):
                h.sequence(backend, True, True)
            self.assertEqual(backend.calls, order[:index + 1])

    def test_current_probe_and_serial_parent_match(self):
        self.assertEqual(h.endpoint(PROBE, "COM6", "[0]: STLink -- " + PROBE + " (ST-LINK)\n", [DEVICE]), DEVICE)

    def test_wrong_multiple_or_missing_probe_rejected(self):
        for text in ("", "[0]: wrong", "[0]: " + PROBE + "\n[1]: another", "[0]: " + PROBE + "0"):
            with self.subTest(text=text), self.assertRaises(h.clock.Refusal):
                h.endpoint(PROBE, "COM6", text, [DEVICE])

    def test_wrong_duplicate_serial_parent_or_bad_status_rejected(self):
        for devices in ([], [DEVICE, DEVICE], [{**DEVICE, "parent": "USB\\other"}],
                        [{**DEVICE, "status": "Error"}], [{**DEVICE, "friendly_name": "Other (COM7)"}]):
            with self.subTest(devices=devices), self.assertRaises(h.clock.Refusal):
                h.endpoint(PROBE, "COM6", "[0]: " + PROBE, devices)

    def test_endpoint_selector_injection_and_defaults_refused(self):
        for probe, port in ((PROBE + "; reset", "COM6"), ("auto", "COM6"), (PROBE, "COM6;halt"), (PROBE, "COM0")):
            with self.subTest(probe=probe, port=port), self.assertRaises(h.clock.Refusal):
                h.endpoint(probe, port, "[0]: " + PROBE, [DEVICE])

    def test_running_config_has_no_halt_reset_write_or_watchdog_freeze(self):
        text = h.observer_config(PROBE, 6666)
        self.assertIn("bindto 127.0.0.1", text)
        self.assertIn("set WORKAREASIZE 0", text)
        self.assertIn("gdb_port disabled", text)
        self.assertIn("telnet_port disabled", text)
        for event in ("examine-end", "reset-init", "reset-start"):
            self.assertLess(text.index("source [find target/stm32f4x.cfg]"), text.index("-event " + event + " {}"))
            self.assertLess(text.index("-event " + event + " {}"), text.index("\ninit\n"))
        for command in ("halt", "reset run", "reset halt", "mww", "mmw", "resume", "dump_image", "program"):
            self.assertFalse(any(line.startswith(command) for line in text.splitlines()), command)

    def test_tcl_numeric_inputs_rejected_before_config_generation(self):
        for port in (True, 0, 65536, "6666; halt"):
            with self.subTest(port=port), self.assertRaises(h.clock.Refusal):
                h.observer_config(PROBE, port)

    def test_readback_has_restore_and_resume_even_if_inner_read_fails(self):
        text = h.readback_config(PROBE, 1024)
        self.assertLess(text.index("set result [catch"), text.index("halt\n"))
        self.assertLess(text.index("mww 0xE0042008 $prior"), text.index("if {$result}"))
        self.assertLess(text.index("\nresume\n"), text.index("if {$result}"))
        self.assertIn("tcl_port disabled", text)

    def test_unbounded_or_unaligned_readback_refused(self):
        for span in (0, -4, 513 * 1024, 3, True):
            with self.subTest(span=span), self.assertRaises(h.clock.Refusal):
                h.readback_config(PROBE, span)

    def test_actual_elf_full_file_backed_load_comparison(self):
        raw, result = h.compare_readback(transcript(DATA), DATA)
        self.assertEqual(len(raw), h.flash_geometry(DATA)[0])
        self.assertEqual(result["status"], "all-file-backed-PT_LOAD-bytes-match")
        self.assertFalse(result["runtime_image_attested"])

    def test_mismatched_flash_byte_refused(self):
        text = transcript(DATA)
        line = next(v for v in text.splitlines() if v.startswith("FLASH_CHUNK_"))
        words = line.split("=", 1)[1].split()
        words[0] = hex(int(words[0], 16) ^ 1)
        text = text.replace(line, line.split("=", 1)[0] + "=" + " ".join(words), 1)
        with self.assertRaises(h.clock.Refusal):
            h.compare_readback(text, DATA)

    def test_missing_restore_completion_error_or_truncation_refused(self):
        good = transcript(DATA)
        lines = good.splitlines()
        chunk = next(v for v in lines if v.startswith("FLASH_CHUNK_"))
        for text in (good.replace("DEBUG_FREEZE_RESTORED_AND_RESUMED", ""),
                     good.replace("FLASH_WORD_READ_COMPLETE", ""), good + "\nError: failed",
                     good.replace(chunk + "\n", "", 1), good + "\n" + chunk):
            with self.subTest(kind=text[-40:]), self.assertRaises(h.clock.Refusal):
                h.compare_readback(text, DATA)

    def test_actual_flash_method_only_uses_formal_flash_entry_and_verified_reset(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(SimpleNamespace(powershell="powershell", probe=PROBE), Path(directory))
            backend.board = {"name": "f411-nucleo"}
            backend.elf = Path(directory) / "CortexOS.elf"
            calls = []
            backend.invoke = lambda *args: calls.append(args)
            backend.flash()
            name, command, deadline = calls[0]
            self.assertEqual(name, "flash")
            self.assertEqual(deadline, 180)
            self.assertIn(h.ROOT / "scripts/build/flash_board.ps1", command)
            self.assertIn("-ResetAfter", command)
            self.assertNotIn("-SkipVerify", command)
            self.assertNotIn("-AllowLegacyImage", command)
            self.assertEqual(command[command.index("-Image") + 1], backend.elf)

    def test_actual_readback_method_checks_current_elf_and_retains_dump(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(SimpleNamespace(probe=PROBE, openocd="not-executed", openocd_scripts="not-executed"), Path(directory))
            backend.data = DATA
            calls = []
            def invoke(name, command, deadline):
                calls.append(name)
                return "", transcript(DATA)
            backend.invoke = invoke
            backend.readback()
            self.assertEqual(calls, ["flash-readback"])
            self.assertTrue((Path(directory) / "flash-readback.bin").exists())
            self.assertTrue((Path(directory) / "flash-comparison.json").exists())
            self.assertEqual(backend.board_state, "readback-matched-freeze-restored-resumed-new-epoch-required")

    def test_failed_readback_cleanup_is_not_a_retry_or_measurement(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(SimpleNamespace(probe=PROBE, openocd="not-executed", openocd_scripts="not-executed"), Path(directory))
            backend.data = DATA
            calls = []
            def invoke(name, command, deadline):
                calls.append(name)
                if name == "flash-readback":
                    (Path(directory) / "flash-readback.stderr.log").write_text("DEBUG_FREEZE_ORIGINAL=00000000\n")
                    raise h.clock.Refusal("read timeout")
                return "", "TIMING_FAILURE_FREEZE_CLEANED_AND_RESUMED"
            backend.invoke = invoke
            with self.assertRaisesRegex(h.clock.Refusal, "read timeout"):
                backend.readback()
            self.assertEqual(calls, ["flash-readback", "readback-cleanup"])
            self.assertEqual(backend.board_state, "failed-readback-cleaned-no-measurement-started")

    def test_failed_readback_does_not_clear_unknown_preexisting_freeze(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(SimpleNamespace(probe=PROBE, openocd="not-executed", openocd_scripts="not-executed"), Path(directory))
            backend.data = DATA
            calls = []
            def invoke(name, command, deadline):
                calls.append(name)
                (Path(directory) / "flash-readback.stderr.log").write_text("DEBUG_FREEZE_ORIGINAL=00001800\n")
                raise h.clock.Refusal("preexisting freeze")
            backend.invoke = invoke
            with self.assertRaises(h.clock.Refusal):
                backend.readback()
            self.assertEqual(calls, ["flash-readback"])
            self.assertEqual(backend.board_state, "readback-failed-debug-state-unknown-see-raw-logs")

    def test_actual_reset_method_uses_selected_profile_chip_protocol_and_probe(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(SimpleNamespace(probe_rs="not-executed", probe=PROBE), Path(directory))
            backend.board = {"chip": "profile-chip", "probe_protocol": "profile-protocol"}
            calls = []
            backend.invoke = lambda *args: calls.append(args)
            backend.reset()
            name, command, deadline = calls[0]
            self.assertEqual(name, "new-epoch-reset")
            self.assertEqual(command[command.index("--chip") + 1], "profile-chip")
            self.assertEqual(command[command.index("--protocol") + 1], "profile-protocol")
            self.assertEqual(command[command.index("--probe") + 1], PROBE)

    def test_subprocess_timeout_stops_owned_tree_and_retains_raw_output(self):
        class Process:
            pid, returncode = 123456, None
            def wait(self, timeout):
                if self.returncode is None:
                    raise h.subprocess.TimeoutExpired("test-only", timeout)
                return self.returncode
            def poll(self): return self.returncode
        process, kills = Process(), []
        def kill(command, **kwargs):
            kills.append(command)
            process.returncode = 1
            return h.subprocess.CompletedProcess(command, 0, stdout=b"killed", stderr=b"")
        def start(command, **kwargs):
            kwargs["stdout"].write(b"partial-out")
            kwargs["stderr"].write(b"partial-error")
            return process
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(None, Path(directory))
            with patch.object(h.subprocess, "Popen", side_effect=start), patch.object(h.subprocess, "run", side_effect=kill):
                with self.assertRaises(h.clock.Refusal):
                    backend.invoke("timeout", ["not-executed"], 1)
            self.assertEqual(kills, [["taskkill", "/PID", "123456", "/T", "/F"]])
            self.assertEqual((Path(directory) / "timeout.stdout.log").read_bytes(), b"partial-out")
            self.assertTrue(json.loads((Path(directory) / "timeout.result.json").read_text())["timed_out"])

    def test_taskkill_timeout_keeps_logs_kills_owned_parent_and_marks_tree_unknown(self):
        class Process:
            pid, returncode = 123456, None
            def poll(self): return self.returncode
            def communicate(self, timeout):
                raise h.subprocess.TimeoutExpired("test-only", timeout, output=b"partial-out", stderr=b"partial-err")
            def wait(self, timeout):
                if self.returncode is None:
                    raise h.subprocess.TimeoutExpired("test-only", timeout)
                return self.returncode
            def kill(self): self.returncode = -9
        process = Process()
        def start(command, **kwargs):
            if hasattr(kwargs["stdout"], "write"):
                kwargs["stdout"].write(b"partial-out")
                kwargs["stderr"].write(b"partial-err")
            return process
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(None, Path(directory))
            with patch.object(h.subprocess, "Popen", side_effect=start), patch.object(h.subprocess, "run", side_effect=h.subprocess.TimeoutExpired("taskkill", 10, output=b"kill-out", stderr=b"kill-err")):
                with self.assertRaises(h.clock.Refusal):
                    backend.invoke("timeout", ["not-executed"], 1)
            self.assertEqual(process.returncode, -9)
            self.assertEqual((Path(directory) / "timeout.stdout.log").read_bytes(), b"partial-out")
            self.assertTrue(backend.process_tree_unknown)
            self.assertTrue(json.loads((Path(directory) / "timeout.result.json").read_text())["process_tree_unknown"])
            self.assertEqual((Path(directory) / "timeout.taskkill.stdout.log").read_bytes(), b"kill-out")
            self.assertEqual((Path(directory) / "timeout.taskkill.stderr.log").read_bytes(), b"kill-err")

    def test_process_start_failure_has_terminal_receipt_and_empty_raw_logs(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(None, Path(directory))
            with patch.object(h.subprocess, "Popen", side_effect=FileNotFoundError("missing executable")):
                with self.assertRaises(h.clock.Refusal):
                    backend.invoke("start", ["not-executed"], 1)
            result = json.loads((Path(directory) / "start.result.json").read_text())
            self.assertFalse(result["started"])
            self.assertFalse(result["parent_live"])
            self.assertIsNone(result["exit_code"])
            self.assertEqual((Path(directory) / "start.stderr.log").read_bytes(), b"")

    def test_taskkill_nonzero_blocks_followup_even_when_parent_fallback_exits(self):
        class Process:
            pid, returncode = 123456, None
            def poll(self): return self.returncode
            def wait(self, timeout):
                if self.returncode is None:
                    raise h.subprocess.TimeoutExpired("test-only", timeout)
                return self.returncode
            def kill(self): self.returncode = -9
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(None, Path(directory))
            process = Process()
            failed = h.subprocess.CompletedProcess([], 1, stdout=b"", stderr=b"cannot kill tree")
            with patch.object(h.subprocess, "Popen", return_value=process), patch.object(h.subprocess, "run", return_value=failed):
                with self.assertRaises(h.clock.Refusal):
                    backend.invoke("first", ["not-executed"], 1)
            self.assertEqual(process.returncode, -9)
            with patch.object(h.subprocess, "Popen") as start:
                with self.assertRaises(h.clock.Refusal):
                    backend.invoke("second", ["not-executed"], 1)
                start.assert_not_called()
            self.assertTrue(backend.process_tree_unknown)
            self.assertEqual((Path(directory) / "first.taskkill.stderr.log").read_bytes(), b"cannot kill tree")

    def test_unknown_process_tree_prevents_readback_cleanup_attach(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(SimpleNamespace(probe=PROBE, openocd="not-executed", openocd_scripts="not-executed"), Path(directory))
            backend.data = DATA
            calls = []
            def invoke(name, command, timeout):
                calls.append(name)
                backend.process_tree_unknown = True
                (Path(directory) / "flash-readback.stderr.log").write_text("DEBUG_FREEZE_ORIGINAL=00000000\n")
                raise h.clock.Refusal("owned tree termination unverified")
            backend.invoke = invoke
            with self.assertRaises(h.clock.Refusal):
                backend.readback()
            self.assertEqual(calls, ["flash-readback"])
            self.assertFalse((Path(directory) / "readback-cleanup.tcl").exists())

    def test_failed_parent_kill_records_live_handle_without_acceptance(self):
        class Process:
            pid, returncode = 123456, None
            def poll(self): return None
            def wait(self, timeout): raise h.subprocess.TimeoutExpired("test-only", timeout)
            def kill(self): raise PermissionError("cannot terminate parent")
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(None, Path(directory))
            failed = h.subprocess.CompletedProcess([], 1, stdout=b"", stderr=b"tree stop failed")
            with patch.object(h.subprocess, "Popen", return_value=Process()), patch.object(h.subprocess, "run", return_value=failed):
                with self.assertRaises(h.clock.Refusal):
                    backend.invoke("live", ["not-executed"], 1)
            result = json.loads((Path(directory) / "live.result.json").read_text())
            self.assertTrue(result["parent_live"])
            self.assertTrue(result["process_tree_unknown"])
            self.assertEqual(result["pid"], 123456)

    def test_wait_error_uses_parent_handle_but_does_not_certify_descendants(self):
        class Process:
            pid, returncode = 123456, None
            def poll(self): return self.returncode
            def wait(self, timeout):
                if self.returncode is None:
                    raise OSError("wait failure")
                return self.returncode
            def kill(self): self.returncode = -9
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(None, Path(directory))
            process = Process()
            with patch.object(h.subprocess, "Popen", return_value=process):
                with self.assertRaises(h.clock.Refusal):
                    backend.invoke("wait", ["not-executed"], 1)
            result = json.loads((Path(directory) / "wait.result.json").read_text())
            self.assertFalse(result["parent_live"])
            self.assertTrue(result["process_tree_unknown"])
            self.assertEqual(result["error"], "wait failure")

    def test_formal_powershell_rejections_never_reach_backend_or_probe(self):
        base = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
                str(ROOT / "scripts/test/run_mpu_hil.ps1"), "-BuildMeta", str(META), "-Port", "COM6", "-Probe", PROBE]
        cases = [([], "Explicit F411 identification"),
                 (["-ConfirmF411", "-MotionDisconnected", "-TargetConnectDiagnostic"], "requires TimingMetrics"),
                 (["-ConfirmF411", "-MotionDisconnected", "-TargetConnectDiagnostic", "-TimingMetrics",
                   "-TimingBudgetEvidence", "unused", "-TimingMetricsLoad", "normal"], "without a serial load"),
                 (["-ConfirmF411", "-MotionDisconnected"], "Only dedicated F411 MPU fixtures"),
                 (["-ConfirmF411", "-MotionDisconnected", "-TimingCalibration"], "requires explicit OpenOcd"),
                 (["-ConfirmF411", "-MotionDisconnected", "-TimingReadDiagnostic"], "requires explicit TimingCalibration"),
                 (["-ConfirmF411", "-MotionDisconnected", "-TimingProtocol", "endpoint-v2"], "requires explicit TimingCalibration"),
                 (["-ConfirmF411", "-MotionDisconnected", "-TimingCalibration", "-TimingReadDiagnostic",
                   "-TimingProtocol", "endpoint-v2"], "requires full-v1 protocol")]
        for flags, message in cases:
            with self.subTest(flags=flags):
                # These three branches reject before any device object/process.
                result = h.subprocess.run(base + flags, capture_output=True, timeout=20,
                                          creationflags=h.subprocess.CREATE_NO_WINDOW)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(message.encode(), result.stderr)

    def test_real_backend_preflight_binds_actual_files_without_hardware(self):
        with tempfile.TemporaryDirectory() as directory:
            backend = h.Backend(TOOLS, Path(directory))
            backend.preflight()
            self.assertFalse(backend.hardware_access)
            self.assertEqual(backend.board_state, "untouched")
            self.assertEqual(h.image.sha(backend.elf.read_bytes()), backend.plan["firmware_sha256"])
            self.assertEqual(backend.plan["firmware_sha256"], h.image.sha(DATA))
            pins = json.loads((Path(directory) / "inputs.json").read_text())
            self.assertIn(str(backend.elf.resolve()), pins)
            for name, digest in pins.items():
                self.assertEqual(h.image.sha(Path(name).read_bytes()), digest)

    def test_endpoint_preflight_records_distinct_protocol_not_legacy_read_budget(self):
        with tempfile.TemporaryDirectory() as directory:
            args = SimpleNamespace(**vars(TOOLS), timing_protocol="endpoint-v2")
            backend = h.Backend(args, Path(directory))
            backend.preflight()
            self.assertFalse(backend.hardware_access)
            self.assertEqual(backend.plan["timing_protocol"], "endpoint-v2")
            self.assertNotIn("max_read_ns", backend.plan["sampling"])
            self.assertNotIn("read_command", backend.plan)
            self.assertEqual(backend.plan["sampling"]["max_endpoint_ns"], 10_000_000)
            self.assertEqual(backend.plan["sampling"]["max_audit_ns"], 100_000_000)
            self.assertEqual(backend.plan["sampling"]["target_words"], 1445)
            self.assertFalse(backend.plan["sampling"]["full_v1_accepted"])

    def test_running_observer_stops_its_owned_process_after_success_or_error(self):
        for fail, diagnostic, protocol in ((False, False, "full-v1"), (True, False, "full-v1"),
                                           (False, True, "full-v1"), (True, True, "full-v1"),
                                           (False, False, "endpoint-v2"), (True, False, "endpoint-v2")):
            events = []
            class Reservation:
                def __enter__(self): return self
                def __exit__(self, *args): events.append("reservation-closed")
                def bind(self, value): self.value = value
                def getsockname(self): return "127.0.0.1", 6666
            class Connection:
                def __enter__(self): return self
                def __exit__(self, *args): events.append("connection-closed")
                def getpeername(self): return "127.0.0.1", 6666
            class Process:
                returncode = None
                def poll(self): return self.returncode
                def terminate(self):
                    events.append("terminate")
                    self.returncode = -15
                def wait(self, timeout): return self.returncode
            process = Process()
            def start(command, **kwargs):
                config = Path(command[-1]).read_text()
                token = next(line.split(" ", 1)[1] for line in config.splitlines() if line.startswith("echo TIMING_OBSERVER_READY_"))
                kwargs["stderr"].write(token.encode() + b"\n")
                kwargs["stderr"].flush()
                events.append("start")
                return process
            def collect(reader, addresses, emit):
                events.append("collect")
                emit({"event": "synthetic-test-only"})
                if fail:
                    raise h.clock.Refusal("injected capture failure")
                return {"status": "simulated-only", "timing_performance_accepted": False}
            with tempfile.TemporaryDirectory() as directory:
                backend = h.Backend(SimpleNamespace(probe=PROBE, openocd=Path("not-executed"), openocd_scripts=Path("not-executed"),
                                                   timing_protocol=protocol), Path(directory))
                backend.plan = {"addresses": {"boot": 0x20000100, "epoch": 0x20000200, "source": 0x2000020C}}
                with self.subTest(fail=fail), patch.object(h.socket, "socket", return_value=Reservation()), \
                        patch.object(h.socket, "create_connection", return_value=Connection()), \
                        patch.object(h.subprocess, "Popen", side_effect=start), \
                        patch.object(h.clock, "collect", side_effect=collect) as legacy, \
                        patch.object(h.clock, "profile_reads", side_effect=collect) as latency, \
                        patch.object(h.endpoints, "collect", side_effect=collect) as endpoint:
                    if fail:
                        with self.assertRaises(h.clock.Refusal):
                            backend.observe(diagnostic=diagnostic)
                    else:
                        self.assertEqual(backend.observe(diagnostic=diagnostic)["status"], "simulated-only")
                    self.assertEqual(legacy.call_count, int(not diagnostic and protocol == "full-v1"))
                    self.assertEqual(latency.call_count, int(diagnostic))
                    self.assertEqual(endpoint.call_count, int(not diagnostic and protocol == "endpoint-v2"))
                self.assertEqual(events, ["reservation-closed", "start", "collect", "connection-closed", "terminate"])
                self.assertTrue(json.loads((Path(directory) / "observer.result.json").read_text())["owned_process_stopped"])
                self.assertEqual((Path(directory) / "counter-rate.json").exists(), not fail and not diagnostic)
                self.assertEqual((Path(directory) / "read-latency.json").exists(), not fail and diagnostic)


def main():
    global DATA, META, TOOLS
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-meta", type=Path)
    parser.add_argument("--reference-meta", type=Path)
    parser.add_argument("--failure-evidence", type=Path)
    parser.add_argument("--reference-rx-errors", action="store_true")
    parser.add_argument("--reference-latency-meta", type=Path)
    for name in ("openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    if args.reference_latency_meta and (args.build_meta or args.reference_meta or args.failure_evidence or args.reference_rx_errors):
        parser.error("reference-latency-meta is exclusive")
    if args.reference_rx_errors and (not args.reference_meta or args.failure_evidence):
        parser.error("reference-rx-errors requires reference-meta without failure-evidence; this offline suite creates test-only evidence")
    if not args.reference_rx_errors and bool(args.reference_meta) != bool(args.failure_evidence):
        parser.error("reference-meta and failure-evidence are required together")
    if not args.build_meta and not args.reference_meta and not args.reference_latency_meta:
        parser.error("build-meta or the explicit reference-meta/failure-evidence pair is required")
    META = args.build_meta.resolve() if args.build_meta else None
    TOOLS = SimpleNamespace(**vars(args), probe=PROBE, port="COM6")
    run = ROOT / "runs/timing-hil-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    result = {"started_utc": datetime.now(timezone.utc).isoformat(), "status": "incomplete", "hardware_access": False}
    code = 1
    sources = {}
    try:
        plan = h.image.prepare(args.build_meta, ROOT) if args.build_meta else None
        DATA = (args.build_meta.resolve().parent / "CortexOS.elf").read_bytes() if args.build_meta else None
        files = [Path(__file__).resolve(), Path(h.__file__).resolve(), Path(h.clock.__file__).resolve(),
                 Path(h.probe_fixture.__file__).resolve(),
                 Path(h.boundary.__file__).resolve(),
                 Path(h.metrics.__file__).resolve(), Path(h.metrics_image.__file__).resolve(),
                 Path(h.metrics_load.__file__).resolve(),
                 Path(h.metrics_load.errors.__file__).resolve(),
                 Path(h.metrics_load.pressure.__file__).resolve(),
                 Path(h.endpoints.__file__).resolve(),
                 Path(h.image.__file__).resolve(), Path(serial.__file__).resolve(), ROOT / "scripts/test/run_mpu_hil.ps1"]
        if plan is not None:
            files.extend(ROOT / name for name in plan["inputs"])
        reference_tests = None
        if args.reference_latency_meta:
            import reference_latency_cases as latency
            reference_plan = latency.d.prepare(args.reference_latency_meta)
            latency.LatencyTests.root, latency.LatencyTests.meta = ROOT, args.reference_latency_meta.resolve()
            latency.LatencyTests.plan, latency.LatencyTests.artifacts = reference_plan, run
            latency.LatencyTests.tools = SimpleNamespace(**{**vars(TOOLS), "build_meta": args.reference_latency_meta.resolve()})
            files.extend(ROOT / name for name in reference_plan["inputs"])
            files.extend((Path(latency.__file__).resolve(), ROOT / "scripts/lib/app_test_image.ps1", ROOT / "scripts/lib/firmware_identity.ps1"))
            reference_tests = unittest.defaultTestLoader.loadTestsFromTestCase(latency.LatencyTests)
        elif args.reference_rx_errors:
            import reference_rx_diagnostic_cases as reference_rx
            reference_plan = reference_rx.configure(ROOT, args.reference_meta, TOOLS, run)
            files.extend(ROOT / name for name in reference_plan["inputs"])
            files.append(Path(reference_rx.__file__).resolve())
            reference_tests = unittest.defaultTestLoader.loadTestsFromTestCase(reference_rx.ReferenceRxTests)
        elif args.reference_meta:
            import reference_diagnostic_cases as reference
            reference_plan = reference.d.prepare(args.reference_meta, args.failure_evidence)
            reference.ReferenceTests.root = ROOT
            reference.ReferenceTests.meta = args.reference_meta.resolve()
            reference.ReferenceTests.evidence = args.failure_evidence.resolve()
            # Keep the original timing suite's tool namespace/build receipt intact.
            reference.ReferenceTests.tools = SimpleNamespace(**{
                **vars(TOOLS), "build_meta": args.reference_meta.resolve(),
                "failure_evidence": args.failure_evidence.resolve()})
            reference.ReferenceTests.plan, reference.ReferenceTests.artifacts = reference_plan, run
            files.extend(ROOT / name for name in reference_plan["inputs"])
            files.append(Path(reference.__file__).resolve())
            reference_tests = unittest.defaultTestLoader.loadTestsFromTestCase(reference.ReferenceTests)
        for path in set(files):
            data = path.read_bytes()
            name = path.relative_to(ROOT).as_posix()
            sources[name] = hashlib.sha256(data).hexdigest().upper()
            snapshot = run / "inputs" / name
            snapshot.parent.mkdir(parents=True, exist_ok=True)
            snapshot.write_bytes(data)
        output = io.StringIO()
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(Tests) if plan is not None else unittest.TestSuite()
        if reference_tests is not None:
            suite.addTests(reference_tests)
        tests = unittest.TextTestRunner(stream=output, verbosity=2).run(suite)
        log = output.getvalue()
        (run / "tests.log").write_text(log, encoding="utf-8")
        print(log, end="")
        result.update(status="passed" if tests.wasSuccessful() else "failed", tests=tests.testsRun,
                      failures=len(tests.failures), errors=len(tests.errors),
                      timing_suite_executed=plan is not None, reference_suite_executed=reference_tests is not None)
        if args.reference_rx_errors:
            result.update(reference_rx_error_suite_executed=True, test_only_failure_evidence=True,
                          fixture_directories=[str(path) for path in reference_rx.ReferenceRxTests.fixture_dirs])
        if args.reference_latency_meta:
            result["reference_latency_suite_executed"] = True
        code = 0 if tests.wasSuccessful() else 1
    except Exception as error:
        result.update(status="preflight-failed", error=str(error))
    finally:
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(), sources=sources,
                      physical_calibration_verified=False, qemu_executions=0, rust_tests=0)
        result["external_tools"] = {str(p.resolve()): h.image.sha(p.read_bytes())
                                    for p in (args.openocd, args.probe_rs, args.powershell) if p.is_file()}
        result["openocd_config"] = {name: h.image.sha((args.openocd_scripts / name).read_bytes())
                                    for name in h.CONFIG_HASHES if (args.openocd_scripts / name).is_file()}
        write = run / "result.json"
        write.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(f"Artifacts: {run}")
    return code


if __name__ == "__main__":
    raise SystemExit(main())
