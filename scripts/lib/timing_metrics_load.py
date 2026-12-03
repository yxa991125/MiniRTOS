"""Owned normal serial load for the formal reference timing HIL, not a flash path."""
from datetime import datetime, timezone
import json
from pathlib import Path
import subprocess
import time

import timing_calibration as c
import timing_calibration_image as image
import timing_metrics_errors as errors
import timing_metrics_pressure as pressure

MODE = "normal"
SOURCES = ("scripts/lib/timing_metrics_load.py", "scripts/test/soak_default_app.ps1",
           "scripts/lib/app_test_image.ps1", "scripts/lib/app_serial.ps1", "scripts/lib/app_health.ps1",
           "scripts/lib/bridge_protocol.ps1")
SOURCES += ("scripts/lib/app_pressure.ps1",)


def specification():
    return {"class": MODE, "body_seconds": 60, "startup_observation_ms": 2500, "health_warmup_ms": 15000,
            "commands": ["PING", "ECHO soak", "LED TOGGLE", "PWM 50"], "stat_every": 1,
            "pause_ms": 100, "reply_deadline_ms": 1800, "retry_limit": 0, "baud": 115200,
            "worker_deadline_seconds": 100, "minimum_nominal_window_room_us": 90_000_000,
            "flash_allowed": False, "reset_allowed": False, "all_load_classes_covered": False}


def write_json(path, data):
    with path.open("x", encoding="utf-8") as stream:
        json.dump(data, stream, indent=2)
        stream.write("\n")


def command(backend):
    return [str(p) for p in (backend.args.powershell, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
            "-File", backend.root / "scripts/test/soak_default_app.ps1", "-Board", "f411-nucleo",
            "-Port", backend.args.port, "-Probe", backend.args.probe, "-Baud", "115200",
            "-Mode", "protected-reference-timing", "-BuildMeta", backend.args.build_meta.resolve(),
            "-NoFlash", "-NoReset", "-FullHealth", "-DurationSec", "60", "-PauseMs", "100", "-StatEvery", "1",
            "-ReadSliceMs", "1800", "-RetryLimit", "0", "-OutputRoot", backend.run / "load", "-RunId", "normal")]


def nominal_room(window, words, minimum_us=90_000_000):
    c.require(window["phase"] == 2 and window["invalid"] == 0, "normal load requires active valid capture")
    c.validate_words(words)
    anchor, raw = words["epoch"][1], words["timer"][0]
    delta = ((raw >> 20) - (anchor & 4095)) & 4095
    c.require(delta <= 1 and anchor + delta <= c.MASK, "normal-load clock anchor cannot be projected")
    current = ((anchor + delta) << 20) | (raw & ((1 << 20) - 1))
    end = window["end_lo"] | (window["end_hi"] << 32)
    room = end - current
    c.require(room >= minimum_us, "not enough nominal capture room for declared serial load")
    return room


def validate_result(directory, plan, *, load_mode="normal"):
    directory = Path(directory)
    names = ("summary.json", "health_summary.json", "soak_meta.json", "image_preflight.json",
             "serial.jsonl", "session.log", "stat_frames.jsonl")
    for name in names:
        c.require((directory / name).is_file() and (directory / name).stat().st_size > 0,
                  "missing normal-load evidence: " + name)
    summary = json.loads((directory / "summary.json").read_text(encoding="utf-8-sig"))
    health = json.loads((directory / "health_summary.json").read_text(encoding="utf-8-sig"))
    meta = json.loads((directory / "soak_meta.json").read_text(encoding="utf-8-sig"))
    provenance = json.loads((directory / "image_preflight.json").read_text(encoding="utf-8-sig"))
    c.require(load_mode in ("normal", "pressure") and summary.get("timing_load", "normal") == health.get("timing_load", "normal")
              == meta.get("timing_load", "normal") == load_mode, "serial load class mismatch")
    for field in ("commands_sent", "commands_passed", "commands_failed", "command_retries", "fault_lines", "error_lines", "duration_sec"):
        c.uint(summary[field])
    for field in ("observed_ms", "stat_frames", "periodic_records", "sample_records"):
        c.uint(health[field], 64)
    c.require(summary["mode"] == health["mode"] == meta["mode"] == provenance["mode"] == "protected-reference-timing"
              and summary["firmware_sha256"] == provenance["firmware_sha256"] == plan["firmware_sha256"],
              "normal-load candidate or mode mismatch")
    c.require(provenance["status"] == "receipt-and-elf-verified" and provenance["profile"] == plan["profile"],
              "normal-load source receipt not verified")
    c.require(meta["status"] == "protocol-completed" and meta["flash_requested"] is False and meta["reset_requested"] is False
              and summary["flashed"] is False and summary["reset"] is False, "normal load attempted a flash/reset or did not finish")
    c.require(summary["protocol_passed"] is True and summary["full_health_requested"] is True
              and summary["full_stat_observation_passed"] is True and summary["commands_sent"] == summary["commands_passed"] > 0
              and summary["command_retries"] == summary["commands_failed"] == summary["fault_lines"] == summary["error_lines"] == 0,
              "normal-load protocol/health failure or command replay")
    for field in ("max_stale", "max_rx_overflow", "max_tx_overflow", "max_rx_errors", "max_tx_errors",
                  "max_tx_recovers", "max_line_drop", "max_cmd_drop"):
        c.require(type(summary[field]) is int and summary[field] == 0, "normal-load unhealthy counter: " + field)
    c.require(summary["duration_sec"] == 60 and summary["serial_dtr_enable"] is False and summary["serial_rts_enable"] is False
              and health["completed"] is True and health["full_stat_observation_passed"] is True and health["failure"] is None
              and health["observed_ms"] >= 60_000 and set(health["roles"]) == {"idle", "command", "rx", "tx", "health"}
              and health["stat_frames"] >= 2 and health["periodic_records"] >= 2 and health["sample_records"] >= 2,
              "normal load has incomplete progress evidence")
    c.require(health["last_stat"]["feeds"] > health["first_stat"]["feeds"], "normal-load watchdog did not progress")
    return {"class": load_mode, "observed": True, "commands": summary["commands_sent"], "stat_frames": health["stat_frames"],
            "periodic_records": health["periodic_records"], "sample_records": health["sample_records"],
            "artifacts": {name: image.sha((directory / name).read_bytes()) for name in names},
            "all_load_classes_covered": False, "timing_performance_accepted": False}


class NormalLoad:
    mode = "normal"

    def specification(self): return specification()
    def command(self): return command(self.backend)
    def validate(self): return validate_result(self.backend.run / "load/normal", self.backend.plan)
    def path(self, suffix): return self.backend.run / (self.mode + "-load." + suffix)

    def __init__(self, backend, *, now=time.monotonic):
        self.backend, self.now = backend, now
        self.process, self.stdout, self.stderr = None, None, None
        self.started, self.failure, self.completed, self.closed = None, None, None, False
        self.timed_out, self.cleanup_error = False, None
        self.completed_in_capture = False

    def start(self, window, words):
        spec = self.specification()
        room = nominal_room(window, words, spec["minimum_nominal_window_room_us"])
        self._launch(room)

    def start_serial(self, raw):
        from timing_window_witness import parse
        row = parse(raw)
        c.require(row['action'] == 'START', 'load requires serial START receipt')
        room = row['deadline'] - row['now']
        c.require(room >= self.specification()['minimum_nominal_window_room_us'],
                  'serial witness has insufficient original load room')
        self._launch(room, row)

    def _launch(self, room, serial_start=None):
        c.require(self.started is None and self.process is None and not self.closed, "normal load cannot restart")
        spec = self.specification()
        for path, digest in self.backend.pins.items():
            c.require(image.sha(Path(path).read_bytes()) == digest, "input/tool changed before normal load")
        arguments = self.command()
        write_json(self.path("command.json"), {"arguments": arguments, "specification": spec,
                   "nominal_room_us": room, "serial_start": serial_start,
                   "started_utc": datetime.now(timezone.utc).isoformat()})
        self.stdout = self.path("stdout.log").open("xb")
        self.stderr = self.path("stderr.log").open("xb")
        self.started = self.now()
        self.process = subprocess.Popen(arguments, cwd=self.backend.root, stdout=self.stdout, stderr=self.stderr,
                                        creationflags=subprocess.CREATE_NO_WINDOW)

    def check(self):
        if self.started is None:
            return
        c.require(self.failure is None, "normal load already failed")
        c.require(self.process is not None, "normal-load process missing")
        if self.completed is None and self.now() - self.started > self.specification()["worker_deadline_seconds"]:
            self.timed_out = True
            self.failure = self.mode + "-load worker deadline"
            raise c.Refusal(self.failure)
        code = self.process.poll()
        if code is not None and code != 0:
            self.failure = self.mode + "-load worker exit " + str(code)
            raise c.Refusal(self.failure)
        elif code == 0 and self.completed is None:
            self.completed = self.validate()

    def finish(self):
        self.check()
        c.require(self.completed is not None and self.completed_in_capture,
                  "normal load completion was not observed during CAPTURE")
        return {**self.completed, "completion_observed_during_capture": True}

    def observe_window(self, window):
        if window["phase"] == 2 and self.completed is not None and not self.completed_in_capture:
            self.completed_in_capture = True
            return True
        return False

    def close(self):
        if self.closed:
            return
        self.closed = True
        try:
            if self.process is not None:
                if self.process.poll() is None:
                    try:
                        killed = subprocess.run(["taskkill", "/PID", str(self.process.pid), "/T", "/F"],
                                                capture_output=True, timeout=10, creationflags=subprocess.CREATE_NO_WINDOW)
                        self.path("taskkill.stdout.log").write_bytes(killed.stdout)
                        self.path("taskkill.stderr.log").write_bytes(killed.stderr)
                        if killed.returncode != 0:
                            self.backend.process_tree_unknown = True
                            self.cleanup_error = "normal-load taskkill exit " + str(killed.returncode)
                    except (OSError, subprocess.SubprocessError) as error:
                        self.backend.process_tree_unknown = True
                        self.cleanup_error = str(error)
                        self.path("taskkill.stdout.log").write_bytes(getattr(error, "output", None) or b"")
                        self.path("taskkill.stderr.log").write_bytes(getattr(error, "stderr", None) or b"")
                    finally:
                        if self.process.poll() is None:
                            self.process.kill()
                try:
                    self.process.wait(timeout=5)
                except (OSError, subprocess.SubprocessError) as error:
                    self.backend.process_tree_unknown = True
                    self.cleanup_error = str(error)
        finally:
            for stream in (self.stdout, self.stderr):
                if stream is not None:
                    stream.close()
            live = self.process is not None and self.process.poll() is None
            if live:
                self.backend.process_tree_unknown = True
            write_json(self.path("result.json"), {
                "started": self.process is not None, "pid": self.process.pid if self.process is not None else None,
                "exit_code": self.process.returncode if self.process is not None else None, "parent_live": live,
                "failure": self.failure, "timed_out": self.timed_out, "cleanup_error": self.cleanup_error,
                "process_tree_unknown": self.backend.process_tree_unknown,
                "observed": self.completed is not None and self.completed_in_capture,
                "completion_observed_during_capture": self.completed_in_capture,
                "all_load_classes_covered": False, "timing_performance_accepted": False})
        c.require(not live and not self.backend.process_tree_unknown, "normal-load process cleanup unverified")


class ErrorLoad(NormalLoad):
    mode = "errors"

    def specification(self): return self.backend.plan["load"]
    def command(self): return errors.command(self.backend)
    def validate(self): return errors.validate_result(self.backend.run / "load/errors", self.backend.plan)


class PressureLoad(NormalLoad):
    mode = "pressure"

    def specification(self): return pressure.specification()
    def command(self):
        arguments = command(self.backend)
        arguments[arguments.index("-RunId") + 1] = "pressure"
        return arguments + ["-TimingPressure"]
    def validate(self):
        directory = self.backend.run / "load/pressure"
        base = validate_result(directory, self.backend.plan, load_mode="pressure")
        return pressure.validate_result(directory, self.backend.plan, base)
