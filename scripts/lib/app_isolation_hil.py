"""Explicit run_mpu_hil.ps1 -AppIsolationProbe backend; no automatic retries."""
import argparse
from datetime import datetime, timezone
import json
import math
import os
from pathlib import Path
import re
import struct
import subprocess
import time
from uuid import uuid4

import app_isolation_observation as observation
import timing_calibration as clock
import timing_calibration_image as image
import timing_hil as common
import timing_probe

ROOT = common.ROOT


def check_pins(pins):
    for path, digest in pins.items():
        clock.require(image.sha(Path(path).read_bytes()) == digest, "input/tool changed before isolation stage")


def ready(value, token, pid, port, baud):
    clock.require(value == {"token": token, "pid": pid, "port": port, "baud": baud}, "serial ready endpoint/token/PID mismatch")


def publish_control(path, token):
    temporary = path.with_name(path.name + ".pending")
    with temporary.open("x", encoding="ascii") as stream:
        stream.write(token)
    os.rename(temporary, path)


class SerialCollector:
    """One owned child with no child-spawning commands, raw bytes and a hard stop."""
    def __init__(self, backend):
        self.backend, self.process = backend, None
        self.token, self.handles = uuid4().hex, []
        self.closed = False

    def extra_arguments(self):
        return []

    def start(self):
        b = self.backend
        check_pins(b.pins)
        argv = [b.args.powershell, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
                ROOT / "scripts/lib/app_isolation_serial.ps1", "-Port", b.args.port, "-Baud", str(b.board["baud"]),
                "-Run", b.run, *self.extra_arguments(), "-Token", self.token]
        common.write_json(b.run / "serial.command.json", {"arguments": [str(a) for a in argv], "startup_seconds": 10})
        for name in ("stdout", "stderr"):
            self.handles.append((b.run / ("serial." + name + ".log")).open("xb"))
        self.process = subprocess.Popen([str(v) for v in argv], cwd=ROOT, stdout=self.handles[0], stderr=self.handles[1],
                                        creationflags=subprocess.CREATE_NO_WINDOW)
        until = time.monotonic() + 10
        while time.monotonic() < until:
            clock.require(self.process.poll() is None, "serial collector exited before ready")
            path = b.run / "serial.ready.json"
            if path.exists():
                try:
                    value = json.loads(path.read_text(encoding="utf-8-sig"))
                except json.JSONDecodeError:
                    time.sleep(0.01)
                    continue
                ready(value, self.token, self.process.pid, b.args.port, b.board["baud"])
                return
            time.sleep(0.02)
        raise ValueError("serial collector readiness deadline")

    def arm(self):
        clock.require(self.process is not None and self.process.poll() is None, "serial collector not live before reset")
        publish_control(self.backend.run / "serial.arm", self.token)

    def close(self):
        if self.closed:
            return
        b, p, error, forced = self.backend, self.process, None, False
        try:
            if p is not None and p.poll() is None:
                publish_control(b.run / "serial.stop", self.token)
                try:
                    p.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    forced = True
                    p.terminate()
                    try:
                        p.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        p.kill()
                        p.wait(timeout=5)
        except (OSError, subprocess.SubprocessError) as failure:
            error = str(failure)
            if p is not None and p.poll() is None:
                try:
                    forced = True
                    p.kill()
                    p.wait(timeout=5)
                except (OSError, subprocess.SubprocessError) as cleanup:
                    error += "; cleanup: " + str(cleanup)
                    b.process_tree_unknown = True
        finally:
            live = p is not None and p.poll() is None
            b.process_tree_unknown |= live
            for handle in self.handles:
                handle.close()
            self.closed = True
            common.write_json(b.run / "serial.process.json", {"pid": p.pid if p else None,
                "exit_code": p.returncode if p else None, "owned_process_stopped": not live,
                "forced": forced, "error": error, "process_tree_unknown": b.process_tree_unknown})
        clock.require(p is not None and not live and p.returncode == 0 and not forced and error is None,
                      "serial collector did not stop cleanly")
        result = json.loads((b.run / "serial.result.json").read_text(encoding="utf-8-sig"))
        clock.require(result["status"] == "passed" and result["token"] == self.token and result["pid"] == p.pid
                      and result["armed"] is True and result["serial_closed"] is True and result["error"] is None,
                      "serial capture failed or wrong owner")
        raw = (b.run / "serial.capture.bin").read_bytes()
        clock.require(len(raw) == result["bytes_capture"], "serial byte count mismatch")
        validator = getattr(b, "validate_serial", observation.validate_serial)
        serial = validator(raw, b.plan)
        common.write_json(b.run / "serial-validation.json", serial)
        return serial


class FixedReader(clock.ReadOnlyTcl):
    def __init__(self, connection, runtime):
        super().__init__(connection)
        self.request = observation.command(runtime)

    def _exchange(self, command):
        clock.require(command == self.request, "isolation transport allows only its bound read plan")
        return super()._exchange(command)


class Backend(common.Backend):
    def __init__(self, args, run):
        super().__init__(args, run)
        self.serial = None

    def prepare_plan(self):
        plan = observation.prepare(self.args.build_meta, ROOT)
        board = next(b for b in json.loads((ROOT / "scripts/config/board_profiles.json").read_text(encoding="utf-8-sig"))["boards"]
                     if b["name"] == "f411-nucleo")
        clock.require(board["supports"]["app_isolation_probe"] is True and board["baud"] == 115200,
                      "app isolation capability/baud missing")
        for name in ("scripts/lib/app_isolation_hil.py", "scripts/lib/app_isolation_serial.ps1"):
            plan["inputs"][name] = image.sha((ROOT / name).read_bytes())
        return plan

    def flash(self):
        script = self.run / "watchdog-precondition.tcl"
        script.write_text(common.observer_config(self.args.probe) +
            "echo [format {ISOLATION_OPTCR=%08X} [lindex [read_memory 0x40023c14 32 1] 0]]\n"
            "echo [format {ISOLATION_DEBUG=%08X} [lindex [read_memory 0xE0042004 32 1] 0]]\n"
            "echo [format {ISOLATION_FREEZE=%08X} [lindex [read_memory 0xE0042008 32 1] 0]]\nshutdown\n", encoding="ascii")
        self.pins[str(script.resolve())] = image.sha(script.read_bytes())
        out, err = self.invoke("watchdog-precondition", [self.args.openocd, "-s", self.args.openocd_scripts, "-f", script], 15)
        text = out + "\n" + err
        clock.require(not re.search(r"(?im)^Error:", text), "watchdog precondition OpenOCD error")
        values = {}
        for name in ("OPTCR", "DEBUG", "FREEZE"):
            found = re.findall(r"(?m)^ISOLATION_" + name + r"=([0-9A-F]{8})\s*$", text)
            clock.require(len(found) == 1, "missing/duplicate isolation precondition")
            values[name] = int(found[0], 16)
        timing_probe.watchdog(values["OPTCR"])
        clock.require(values["DEBUG"] & ~7 == 0 and values["FREEZE"] == 0, "unexpected existing debug state")
        common.write_json(self.run / "watchdog-precondition.json", {**values, "option_bytes_modified": False,
                          "debug_normalization_before_observation": True})
        super().flash()
        self.board_state = "isolation-fixture-flashed-not-yet-read-back"

    def make_serial_collector(self):
        return SerialCollector(self)

    def reset(self):
        self.serial = self.make_serial_collector()
        self.serial.start()
        _, loads = common.flash_geometry(self.data)
        sp, pc = struct.unpack("<II", loads[0][1][:8])
        script = self.run / "isolation-reset.tcl"
        script.write_text(timing_probe.reset_config(self.args.probe, common.observer_config(self.args.probe), sp, pc), encoding="ascii")
        self.pins[str(script.resolve())] = image.sha(script.read_bytes())
        self.serial.arm()
        self.board_state = "isolation-reset-started-halt-or-debug-state-unverified"
        out, err = self.invoke("isolation-reset", [self.args.openocd, "-s", self.args.openocd_scripts, "-f", script], 30)
        text = out + "\n" + err
        clock.require(text.count("FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED") == 1
                      and not re.search(r"(?im)^Error:", text), "isolation reset/vector/debug restore incomplete")
        self.board_state = "isolation-reset-vector-debug-restored-resumed-observation-pending"

    def make_reader(self, connection):
        return FixedReader(connection, self.plan["runtime"])

    def capture(self, reader, emit, diagnostic):
        clock.require(not diagnostic and self.serial is not None and self.serial.process.poll() is None,
                      "isolation requires a live owned serial collector")
        resolution = math.ceil(time.get_clock_info("perf_counter").resolution * 1_000_000_000)
        return "ram-observation.json", observation.collect(reader, self.plan, emit, resolution_ns=resolution)


def main(backend_type=None, *, reference=False):
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("build-meta", "openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--probe", required=True)
    parser.add_argument("--port", required=True)
    parser.add_argument("--confirmed-f411", action="store_true")
    parser.add_argument("--motion-disconnected", action="store_true")
    args = parser.parse_args()
    run = ROOT / ("runs/mpu-reference-fault-hil" if reference else "runs/mpu-app-isolation-hil") / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    backend, observation_result, serial, error, cleanup = (backend_type or Backend)(args, run), None, None, None, None
    try:
        observation_result = common.sequence(backend, args.confirmed_f411, args.motion_disconnected)
    except Exception as failure:
        error = repr(failure)
    finally:
        if (run / "observer.command.json").exists() and not (run / "observer.result.json").exists():
            backend.process_tree_unknown = True
        if backend.serial is not None:
            try:
                serial = backend.serial.close()
            except Exception as failure:
                cleanup = repr(failure)
        if reference and error is None and cleanup is None:
            try:
                check_pins(backend.pins)
            except Exception as failure:
                cleanup = repr(failure)
        passed = observation_result is not None and serial is not None and error is None and cleanup is None and not backend.process_tree_unknown
        if passed:
            backend.board_state = "isolation-fault-window-observed-fixture-remains-no-normal-app-restoration"
        result = {"status": "passed" if passed else "failed", "error": error,
            "cleanup_error": cleanup, "hardware_access": backend.hardware_access, "board_state": backend.board_state,
            "process_tree_unknown": backend.process_tree_unknown, "ram_observation": observation_result,
            "serial": serial, "isolation_fixture_verified": passed, "stable_halt_window_verified": passed,
            "normal_app_accepted": False, "timing_verified": False, "complete_goal": False,
            "confirmed_f411": args.confirmed_f411, "motion_disconnected": args.motion_disconnected}
        if reference:
            enabled = backend.plan is not None and backend.plan['inspection']['watchdog_policy']=='enabled'
            result.update(stable_halt_window_verified=passed and not enabled, watchdog_reset_verified=passed and enabled)
            if passed:
                backend.board_state = 'reference-watchdog-restarted-workers-observed' if enabled else 'reference-disabled-watchdog-stable-fault-observed'
                result['board_state'] = backend.board_state
        common.write_json(run / "result.json", result)
        print("Artifacts:", run)
    return 0 if passed else 2


if __name__ == "__main__": raise SystemExit(main())
