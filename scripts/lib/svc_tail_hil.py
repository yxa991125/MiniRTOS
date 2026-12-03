"""Explicit run_mpu_hil.ps1 SVC-tail diagnostic; reuse formal Flash and restoration."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import struct
from uuid import uuid4

import svc_tail_observation as tail
import svc_tail_transaction as transaction
import timing_hil as h
import timing_reference_capture as restore
from timing_calibration import require

ROOT = Path(__file__).resolve().parents[2]
SOURCES = (
    "scripts/lib/svc_tail_hil.py", "scripts/lib/svc_tail_observation.py",
    "scripts/lib/svc_tail_transaction.py", "scripts/lib/timing_reference_capture.py",
    "scripts/test/run_app_smoke.ps1", "scripts/lib/app_test_image.ps1",
    "scripts/lib/app_serial.ps1", "scripts/lib/app_framing.ps1",
)
FROZEN = {
    "docs/dev/MPU_IMPLEMENTATION_TODO.md": "AAC6FDF5AB667808B582E00A122D1A7C8C75138DE1B732078CDDF7A6A0AA8885",
    "docs/dev/MPU_NATIVE_ARCHITECTURE.md": "24F5FF02A0FCB9CA506AF9C344BC78F34AA05F304B32C2A1D4802B0BE62227AC",
}


class Backend(h.ReferenceFixtureBackend):
    def prepare_plan(self):
        plan = tail.prepare(self.args.build_meta, ROOT,
                            publication_span=getattr(self.args, "observer_costs", False))
        transaction.checked_plan(plan)
        _, loads = h.flash_geometry((self.args.build_meta.parent / "CortexOS.elf").read_bytes())
        sp, pc = struct.unpack("<II", loads[0][1][:8])
        require((sp, pc & ~1) == (transaction.RESET_SP, transaction.RESET_PC), "fixed Reset vector differs")
        restore_sha = {
            tail.ELF_SHA: restore.NORMAL_SHA,
            tail.CURRENT_ELF_SHA: restore.CURRENT_NORMAL_SHA,
            tail.DEFERRED_ELF_SHA: restore.DEFERRED_NORMAL_SHA,
            tail.OBSERVER_ELF_SHA: restore.DEFERRED_NORMAL_SHA,
            tail.PUBLICATION_ELF_SHA: restore.DEFERRED_NORMAL_SHA,
            tail.STARTUP_ELF_SHA: restore.STARTUP_NORMAL_SHA,
        }[plan["firmware_sha256"]]
        normal = restore.restore_plan(self.args.restore_build_meta, ROOT, expected_sha=restore_sha)
        plan["inputs"].update(normal["inputs"])
        for name in SOURCES:
            plan["inputs"][name] = h.image.sha((ROOT / name).read_bytes())
        for name, digest in FROZEN.items():
            require(h.image.sha((ROOT / name).read_bytes()) == digest, "frozen Goal changed")
            plan["inputs"][name] = digest
        plan.update(normal_restore=normal, fixture_protocol=plan["protocol"], hardware_entry_ready=True,
                    status="exact-image-tail-diagnostic-ready", reset_vector=[sp, pc],
                    target_writes="owned reset/debug/FPB/DFSR only; no RAM, Flash, timer or IRQ writes",
                    sampling=dict(cold_svc_pairs=1, waits=2, halt_wait_ms=1000, halted_counter_gap_ms=20,
                                  observation_retry_count=0, process_timeout_seconds=30))
        return plan

    def _terminal_process(self, name):
        require(not self.process_tree_unknown, "unknown process tree; no cleanup or restoration")
        path = self.run / (name + ".result.json")
        require(path.is_file(), "no authoritative process result")
        value = json.loads(path.read_text(encoding="utf-8"))
        require(value.get("started") is True and type(value.get("pid")) is int
                and type(value.get("exit_code")) is int and value.get("parent_live") is False
                and value.get("process_tree_unknown") is False, "original owned process not proven terminal")
        return value

    def _raw(self, name):
        return "\n".join((self.run / (name + suffix)).read_text(encoding="utf-8-sig", errors="replace")
                         for suffix in (".stdout.log", ".stderr.log"))

    def _script(self, name, body):
        path = self.run / (name + ".tcl")
        path.write_text(h.observer_config(self.args.probe) + body + "\nputs $st_output\nshutdown\n", encoding="ascii")
        self.pins[str(path.resolve())] = h.image.sha(path.read_bytes())
        return [self.args.openocd, "-s", self.args.openocd_scripts, "-f", path]

    def _accept_cleaned(self, text, name, *, external=False):
        self._terminal_process(name)
        require(not re.search(r"(?im)^Error:", text), "OpenOCD error in cleanup transcript")
        receipt = transaction.cleanup_receipt(text, self.token, external=external)
        prefix = "svc-tail-owned-v1|%s|%s\n" % (self.token, self.plan["firmware_sha256"])
        for suffix in ("epoch", "resume-started", "cleaned"):
            require(Path(str(self.owner) + "." + suffix).read_text(encoding="ascii") == prefix,
                    "owned epoch/resume journal missing or foreign")
        # The inherited restoration requires a verified owned epoch and a
        # terminated observer. Here these are supplied by the two-stop transaction.
        self.reference_epoch_resumed = True
        self.reference_observer_stopped = True
        h.write_json(self.run / (name + ".cleanup.json"), receipt)
        self.board_state = "tail-debug-state-restored-resumed-normal-restoration-pending"
        return receipt

    def reset(self):
        require(getattr(self, "initial_debug_cr", None) == 0, "initial debug state not established")
        self.reference_epoch_resumed = self.reference_observer_stopped = False
        self.token = uuid4().hex
        self.owner = self.run / "svc-tail.owned"
        body = transaction.transaction_script(self.plan, self.token, self.owner)
        command = self._script("tail-transaction", body)
        self.board_state = "tail-owned-reset-and-two-stop-transaction-started"
        invoke_error = None
        try:
            self.invoke("tail-transaction", command, 30)
        except Exception as error:
            invoke_error = error
        # A timeout never authorizes another measurement. Only owned debug cleanup
        # may run after this process is proven dead, and cannot overwrite RAM.
        self._terminal_process("tail-transaction")
        raw = self._raw("tail-transaction")
        try:
            cleanup_receipt = self._accept_cleaned(raw, "tail-transaction")
        except Exception as cleanup_error:
            h.write_json(self.run / "tail-primary-cleanup-refusal.json", {"error": str(cleanup_error)})
            if Path(str(self.owner) + ".epoch").is_file():
                cleanup = self._script("tail-external-cleanup", transaction.cleanup_script(self.plan, self.token, self.owner))
                self.invoke("tail-external-cleanup", cleanup, 20)
                self._accept_cleaned(self._raw("tail-external-cleanup"), "tail-external-cleanup", external=True)
            raise ValueError("tail transaction cleanup required recovery; measurement remains failed") from cleanup_error
        if invoke_error is not None:
            raise invoke_error
        if cleanup_receipt["measurement_status"] != "ok":
            errors = re.findall(r"(?m)^SVC_TAIL_ERROR=([^\r\n]*)$", raw)
            require(len(errors) == 1, "native transaction failure has no unique error record")
            raise ValueError("native SVC tail rejected: " + errors[0])
        self.observation = transaction.parse(raw, self.plan, self.token)
        self.observation.update(cycle_cost_observed=True, hardware_access=True)
        h.write_json(self.run / "tail-observation.json", self.observation)

    def observe(self, diagnostic=False):
        require(not diagnostic and getattr(self, "observation", None) is not None,
                "single tail transaction did not yield a complete observation")
        return self.observation


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("build-meta", "restore-build-meta", "openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--probe", required=True)
    parser.add_argument("--port", required=True)
    parser.add_argument("--confirmed-f411", action="store_true")
    parser.add_argument("--motion-disconnected", action="store_true")
    args = parser.parse_args()
    args.build_meta, args.restore_build_meta = args.build_meta.resolve(), args.restore_build_meta.resolve()
    args.clock_fixture = args.clock_reference = args.metrics = args.read_latency_diagnostic = False
    args.normal_build_meta = args.budget_evidence = None
    args.metrics_load = args.boundary = "none"
    args.timing_protocol = "full-v1"
    run = ROOT / "runs/mpu-svc-tail-hil" / (datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid4().hex[:6])
    run.mkdir(parents=True)
    backend = Backend(args, run)
    result = dict(started_utc=datetime.now(timezone.utc).isoformat(), status="incomplete", protocol="svc-return-tail-diagnostic-v1",
                  cycle_cost_observed=False, normal_app_restored=False, physical_calibration_verified=False,
                  timing_performance_accepted=False, full_resource_accepted=False, complete_goal=False)
    code = 1
    try:
        observation = h.sequence(backend, args.confirmed_f411, args.motion_disconnected)
        result["snapshot_active_cycles"] = observation["snapshot_active_cycles"]
        result["cycle_cost_observed"] = True
        result["normal_restore"] = backend.restore_normal()
        result.update(status="single-cold-svc-tail-observed-normal-app-restored", normal_app_restored=True)
        code = 0
    except Exception as error:
        result.update(status="failed", error=str(error))
        try:
            cleanup = backend.restore_failed_capture()
            result["failure_cleanup"] = cleanup
            result["normal_app_restored"] = cleanup.get("normal_app_restored") is True
        except Exception as cleanup_error:
            result["normal_restore_error"] = str(cleanup_error)
    finally:
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(), hardware_access=backend.hardware_access,
                      board_state=backend.board_state, process_tree_unknown=backend.process_tree_unknown)
        h.write_json(run / "result.json", result)
        print(json.dumps(result, indent=2))
        print("Artifacts:", run)
    return code


if __name__ == "__main__":
    raise SystemExit(main())
