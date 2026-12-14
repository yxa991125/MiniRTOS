"""Owned process lifecycle for the reference serial load."""
import json
import hil_observation as c
from pathlib import Path
import subprocess
import time

def write_json(path, data):
    with path.open("x", encoding="utf-8") as stream:
        json.dump(data, stream, indent=2)
        stream.write("\n")


class NormalLoad:
    mode = "normal"

    def path(self, suffix): return self.backend.run / (self.mode + "-load." + suffix)

    def __init__(self, backend, *, now=time.monotonic):
        self.backend, self.now = backend, now
        self.process, self.stdout, self.stderr = None, None, None
        self.started, self.failure, self.completed, self.closed = None, None, None, False
        self.timed_out, self.cleanup_error = False, None
        self.completed_in_capture = False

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
