"""Offline process/CLI boundaries of the explicit five-role HIL backend."""
import argparse
import base64
from datetime import datetime
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/lib"))
import app_isolation_hil as hil
import app_isolation_observation as observe
import timing_calibration_image as image


class Process:
    pid = 12345
    def __init__(self, argv, run, plan, timeout=False, unkillable=False):
        self.returncode, self.timeout, self.unkillable = None, timeout, unkillable
        self.run, self.token, self.plan = run, argv[-1], plan
        (run / "serial.ready.json").write_text(json.dumps({"pid": self.pid, "token": self.token,
                                                         "port": "COM6", "baud": 115200}), encoding="utf-8")
    def poll(self): return self.returncode
    def terminate(self):
        if not self.unkillable: self.returncode = 1
    def kill(self):
        if not self.unkillable: self.returncode = 2
    def wait(self, timeout):
        if self.unkillable or self.timeout and self.returncode is None: raise subprocess.TimeoutExpired("fake", timeout)
        if self.returncode is None:
            self.returncode = 0
            raw = observe.expected_fault_line(self.plan)
            (self.run / "serial.capture.bin").write_bytes(raw)
            (self.run / "serial.result.json").write_text(json.dumps({"status": "passed", "token": self.token,
                "pid": self.pid, "armed": (self.run / "serial.arm").exists(), "serial_closed": True,
                "error": None, "bytes_capture": len(raw)}), encoding="utf-8")
        return self.returncode


class Tests(unittest.TestCase):
    artifacts, plan, normal_meta, tools = None, None, None, None

    def backend(self, folder):
        return SimpleNamespace(run=folder, pins={}, process_tree_unknown=False, plan=self.plan,
                               args=SimpleNamespace(powershell="not-executed", port="COM6"), board={"baud": 115200})

    def test_ready_binds_exact_child_token_and_endpoint(self):
        good = {"token": "a" * 32, "pid": 12345, "port": "COM6", "baud": 115200}
        hil.ready(good, "a" * 32, 12345, "COM6", 115200)
        for key in good:
            with self.assertRaises(ValueError): hil.ready({**good, key: None}, "a" * 32, 12345, "COM6", 115200)

    def test_real_backend_preflight_is_offline_and_pins_serial_and_observer(self):
        with tempfile.TemporaryDirectory(dir=self.artifacts) as directory:
            backend = hil.Backend(self.tools, Path(directory))
            backend.preflight()
            self.assertFalse(backend.hardware_access)
            self.assertEqual(backend.plan["fixture_protocol"], observe.PROTOCOL)
            for name in ("scripts/lib/app_isolation_hil.py", "scripts/lib/app_isolation_serial.ps1",
                         "scripts/lib/app_isolation_observation.py", "scripts/test/run_mpu_hil.ps1"):
                self.assertIn(str((ROOT / name).resolve()), backend.pins)
            self.assertTrue((Path(directory) / "CortexOS.elf").is_file())

    def test_owned_serial_success_and_atomic_control_files(self):
        with tempfile.TemporaryDirectory(dir=self.artifacts) as directory:
            folder = Path(directory)
            b = self.backend(folder)
            collector = hil.SerialCollector(b)
            with patch.object(hil.subprocess, "Popen", side_effect=lambda argv, **kw: Process(argv, folder, self.plan)):
                collector.start()
                collector.arm()
                self.assertEqual((folder / "serial.arm").read_text(), collector.token)
                self.assertFalse((folder / "serial.arm.pending").exists())
                result = collector.close()
            self.assertTrue(result["serial_verified"])
            self.assertFalse(result["isolation_verified"])
            self.assertTrue(all(h.closed for h in collector.handles))
            self.assertTrue(json.loads((folder / "serial.process.json").read_text())["owned_process_stopped"])
            self.assertFalse(b.process_tree_unknown)

    def test_serial_start_failure_timeout_and_unknown_process(self):
        for scenario in ("start", "timeout", "unkillable", "unarmed"):
            with tempfile.TemporaryDirectory(dir=self.artifacts) as directory:
                folder = Path(directory)
                b, factory = self.backend(folder), None
                if scenario == "start": factory = lambda *a, **k: (_ for _ in ()).throw(OSError("fake launch failure"))
                else: factory = lambda argv, **kw: Process(argv, folder, self.plan, timeout=scenario == "timeout", unkillable=scenario == "unkillable")
                collector = hil.SerialCollector(b)
                with patch.object(hil.subprocess, "Popen", side_effect=factory):
                    if scenario == "start":
                        with self.assertRaises(OSError): collector.start()
                    else:
                        collector.start()
                        if scenario != "unarmed": collector.arm()
                    with self.assertRaises(ValueError): collector.close()
                self.assertTrue(all(h.closed for h in collector.handles))
                self.assertEqual(b.process_tree_unknown, scenario == "unkillable")
                self.assertTrue((folder / "serial.process.json").exists())

    def test_fixed_reader_denies_writes_and_failed_transport_retry(self):
        class Connection:
            def __init__(self): self.sent = []
            def getpeername(self): return ("127.0.0.1", 1234)
            def settimeout(self, value): pass
            def sendall(self, data): self.sent.append(data)
            def recv(self, count): return b"\x1a"
        connection = Connection()
        reader = hil.FixedReader(connection, self.plan["runtime"])
        for command in ("reset run", "halt", "mww 0x20000000 0", "read_memory 0x20000000 32 1"):
            with self.assertRaises(ValueError): reader._exchange(command)
        self.assertEqual(connection.sent, [])
        reader._exchange(observe.command(self.plan["runtime"]))
        self.assertEqual(len(connection.sent), 1)
        reader.failed = True
        with self.assertRaises(ValueError): reader._exchange(observe.command(self.plan["runtime"]))

    def test_stage_failure_never_advances_or_retries(self):
        stages = ("preflight", "identify", "flash", "readback", "reset", "observe")
        for broken in stages:
            calls = []
            backend = SimpleNamespace()
            for stage in stages:
                def call(stage=stage):
                    calls.append(stage)
                    if stage == broken: raise ValueError(stage)
                setattr(backend, stage, call)
            with self.assertRaises(ValueError): hil.common.sequence(backend, True, True)
            self.assertEqual(calls, list(stages[:stages.index(broken) + 1]))

    def powershell(self, name, source):
        arguments = ["powershell", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand",
                     base64.b64encode(source.encode("utf-16le")).decode()]
        result = subprocess.run(arguments, cwd=ROOT, capture_output=True, timeout=40, creationflags=subprocess.CREATE_NO_WINDOW)
        (self.artifacts / (name + ".stdout.log")).write_bytes(result.stdout)
        (self.artifacts / (name + ".stderr.log")).write_bytes(result.stderr)
        (self.artifacts / (name + ".command.ps1")).write_text(source, encoding="utf-8")
        return result.returncode, (result.stdout + result.stderr).decode(errors="replace")

    def test_collector_ps_syntax_and_no_child_process_commands(self):
        path = ROOT / "scripts/lib/app_isolation_serial.ps1"
        source = ("$ErrorActionPreference='Stop'; $tokens=$null; $errors=$null; "
                  f"$ast=[System.Management.Automation.Language.Parser]::ParseFile('{path}',[ref]$tokens,[ref]$errors); "
                  "if ($errors.Count) { throw ($errors | Out-String) }; "
                  "$nodes=@($ast.FindAll({param($n) $n -is [System.Management.Automation.Language.CommandAst]},$true)); "
                  "$allowed=@('Set-StrictMode','Resolve-Path','New-Object','Join-Path','ConvertTo-Json','Test-Path','Save-NewJson','Start-Sleep',"
                  "'New-UartDeadlineInput','Write-UartDeadlineInput','Assert-UartDeadlineInputComplete'); "
                  "foreach ($node in $nodes) { $c=$node.GetCommandName(); if ($null -eq $c) { "
                  "if ($node.Extent.Text -cne '. (Join-Path $PSScriptRoot ''uart_deadline_input.ps1'')') { throw 'Unexpected dynamic command' }; "
                  "continue }; if ($c -notin $allowed) { throw ('Unexpected command: '+$c) } }; "
                  "$nodes | ForEach-Object { $_.GetCommandName() } | Sort-Object -Unique | ConvertTo-Json")
        code, text = self.powershell("collector-ast", source)
        self.assertEqual(code, 0, text)

    def test_actual_cli_mode_conflicts_before_device_or_python(self):
        path = ROOT / "scripts/test/run_mpu_hil.ps1"
        base = ("$ErrorActionPreference='Stop'; function global:probe-rs { throw 'DEVICE_FORBIDDEN' }; "
                "function global:Start-Process { throw 'DEVICE_FORBIDDEN' }; "
                f"& '{path}' -BuildMeta OFFLINE -Port OFFLINE -Probe OFFLINE -ConfirmF411 -MotionDisconnected -AppIsolationProbe ")
        for index, arguments in enumerate(("-TimingCalibration", "-TimingProbe", "-TimingReadDiagnostic",
                                          "-TimingBoundary reset", "-TimingProtocol endpoint-v2")):
            code, text = self.powershell("mode-" + str(index), base + arguments)
            self.assertNotEqual(code, 0)
            self.assertIn("AppIsolationProbe cannot be combined", text)
            self.assertNotIn("DEVICE_FORBIDDEN", text)
        code, text = self.powershell("missing-tools", base)
        self.assertNotEqual(code, 0)
        self.assertIn("AppIsolationProbe requires explicit", text)
        self.assertNotIn("DEVICE_FORBIDDEN", text)

    def test_normal_receipt_rejected_by_explicit_cli_before_endpoint(self):
        path = ROOT / "scripts/test/run_mpu_hil.ps1"
        python = Path(sys.executable)
        source = (f"& '{path}' -BuildMeta '{self.normal_meta}' -Port OFFLINE_FORBIDDEN -Probe OFFLINE_FORBIDDEN "
                  f"-ConfirmF411 -MotionDisconnected -AppIsolationProbe -Python '{python}' "
                  f"-OpenOcd '{path}' -OpenOcdScripts '{ROOT / 'scripts'}'")
        code, text = self.powershell("normal-receipt", source)
        self.assertNotEqual(code, 0, text)
        line = next(line for line in text.splitlines() if line.startswith("Artifacts: "))
        folder = Path(line[len("Artifacts: "):])
        folder.relative_to(ROOT)
        result = json.loads((folder / "result.json").read_text())
        self.assertIn("dedicated F411 role10 release receipt required", result["error"])
        self.assertFalse(result["hardware_access"])

    def test_precondition_rejects_hardware_watchdog_and_unknown_debug_before_flash(self):
        for optcr, debug, freeze, accepted in ((32, 0, 0, True), (32, 7, 0, True),
                                             (0, 0, 0, False), (32, 8, 0, False), (32, 0, 0x1800, False)):
            with tempfile.TemporaryDirectory(dir=self.artifacts) as directory:
                args = SimpleNamespace(probe="0483:374b:02290191523200213638414B", openocd=Path("unused"), openocd_scripts=Path("unused"))
                backend = hil.Backend(args, Path(directory))
                text = f"ISOLATION_OPTCR={optcr:08X}\nISOLATION_DEBUG={debug:08X}\nISOLATION_FREEZE={freeze:08X}\n"
                backend.invoke = lambda *a: (text, "")
                with patch.object(hil.common.Backend, "flash") as formal:
                    if accepted:
                        backend.flash()
                        formal.assert_called_once()
                    else:
                        with self.assertRaises(ValueError): backend.flash()
                        formal.assert_not_called()

    def test_partial_output_open_failure_keeps_owned_handles_for_cleanup(self):
        with tempfile.TemporaryDirectory(dir=self.artifacts) as directory:
            folder = Path(directory)
            (folder / "serial.stderr.log").write_bytes(b"preexisting")
            collector = hil.SerialCollector(self.backend(folder))
            with self.assertRaises(FileExistsError): collector.start()
            with self.assertRaises(ValueError): collector.close()
            self.assertTrue(all(h.closed for h in collector.handles))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-meta", type=Path, required=True)
    parser.add_argument("--normal-meta", type=Path, required=True)
    for name in ("openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    run = ROOT / "runs/app-isolation-hil-tests" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    inputs = {}
    paths = [Path(__file__).resolve(), args.build_meta.resolve(), args.normal_meta.resolve(),
             *(ROOT / p for p in ("scripts/lib/app_isolation_hil.py", "scripts/lib/app_isolation_serial.ps1",
                                  "scripts/lib/app_isolation_observation.py", "scripts/lib/app_isolation_image.py",
                                  "scripts/lib/timing_hil.py", "scripts/lib/timing_probe.py", "scripts/lib/timing_boundary.py",
                                  "scripts/lib/timing_endpoints.py", "scripts/lib/timing_calibration.py",
                                  "scripts/lib/timing_calibration_image.py", "scripts/test/run_mpu_hil.ps1"))]
    for path in paths:
        target = run / "inputs" / path.relative_to(ROOT)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(path.read_bytes())
        inputs[path.relative_to(ROOT).as_posix()] = image.sha(path.read_bytes())
    success, error, count = False, None, 0
    try:
        Tests.artifacts, Tests.normal_meta = run, args.normal_meta.resolve()
        Tests.tools = SimpleNamespace(**vars(args), probe="0483:374b:02290191523200213638414B", port="COM6")
        Tests.plan = observe.prepare(args.build_meta, ROOT)
        (run / "plan.json").write_text(json.dumps(Tests.plan, indent=2), encoding="utf-8")
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(Tests)
        count = suite.countTestCases()
        with (run / "unittest.log").open("x", encoding="utf-8") as stream:
            result = unittest.TextTestRunner(stream=stream, verbosity=2).run(suite)
        success = result.wasSuccessful()
        if not success: raise ValueError("HIL backend boundary tests failed")
    except Exception as failure:
        error = repr(failure)
        raise
    finally:
        (run / "result.json").write_text(json.dumps({"status": "passed" if success else "failed", "error": error,
            "model_tests": count, "inputs": inputs, "hardware_access": False, "isolation_verified": False,
            "complete_goal": False}, indent=2), encoding="utf-8")
        print("Artifacts:", run)


if __name__ == "__main__": main()
