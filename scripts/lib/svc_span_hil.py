"""Formal exact-image SVC span with its hash-bound ordinary restoration."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import re
from uuid import uuid4

import svc_span_observation as span
import svc_span_transaction as transaction
import svc_tail_hil as parent
from timing_calibration import require

h, ROOT = parent.h, parent.ROOT
SOURCES = ("scripts/lib/svc_span_hil.py", "scripts/lib/svc_span_observation.py",
           "scripts/lib/svc_span_transaction.py", span.FRAME_PATH)


class Backend(parent.Backend):
    def prepare_plan(self):
        plan = super().prepare_plan()
        specific = span.prepare(self.args.build_meta, ROOT, observer_costs=getattr(self.args, "observer_costs", False),
                                first_update=getattr(self.args, "first_publication", False))
        stack_key = "registered_command_stack" if span.first_publication(specific) else "registered_health_stack"
        for name in ("span_protocol", "thread_sites", stack_key, "initial_sample_policy"):
            plan[name] = specific[name]
        plan["inputs"].update(specific["inputs"])
        if span.cost_mode(specific):
            plan.update(span_protocol=specific["span_protocol"], same_call_cost_pc=specific["same_call_cost_pc"],
                        same_call_cost_frame_bytes=specific["same_call_cost_frame_bytes"])
        for name in SOURCES:
            plan["inputs"][name] = h.image.sha((ROOT / name).read_bytes())
        plan.update(fixture_protocol=plan["span_protocol"], status="four-stop-SVC-span-diagnostic-ready",
                    hardware_entry_ready=True,
                    sampling=dict(selected_heartbeat_calls=1, waits=4, halt_wait_ms=1000,
                                  halted_counter_gap_ms=20, observation_retry_count=0, process_timeout_seconds=45))
        return span.checked_plan(plan)

    def reset(self):
        require(getattr(self, "initial_debug_cr", None) == 0, "initial debug state not established")
        self.reference_epoch_resumed = self.reference_observer_stopped = False
        self.token = uuid4().hex
        self.owner = self.run / "svc-tail.owned"
        command = self._script("span-transaction", transaction.transaction_script(self.plan, self.token, self.owner))
        self.board_state = "span-owned-reset-and-four-stop-transaction-started"
        invoke_error = None
        try:
            self.invoke("span-transaction", command, 45)
        except Exception as error:
            invoke_error = error
        self._terminal_process("span-transaction")
        raw = self._raw("span-transaction")
        try:
            receipt = self._accept_cleaned(raw, "span-transaction")
        except Exception as cleanup_error:
            h.write_json(self.run / "span-primary-cleanup-refusal.json", {"error": str(cleanup_error)})
            if Path(str(self.owner)+".epoch").is_file():
                cleanup = self._script("span-external-cleanup", transaction.cleanup_script(self.plan, self.token, self.owner))
                self.invoke("span-external-cleanup", cleanup, 20)
                self._accept_cleaned(self._raw("span-external-cleanup"), "span-external-cleanup", external=True)
            raise ValueError("span cleanup required recovery; measurement remains failed") from cleanup_error
        if invoke_error is not None: raise invoke_error
        if receipt["measurement_status"] != "ok":
            errors = re.findall(r"(?m)^SVC_TAIL_ERROR=([^\r\n]*)$", raw)
            require(len(errors) == 1, "native span failure has no unique error record")
            raise ValueError("native SVC span rejected: " + errors[0])
        self.observation = transaction.parse(raw, self.plan, self.token)
        self.observation.update(cycle_cost_observed=self.hardware_access, hardware_access=self.hardware_access)
        h.write_json(self.run / "span-observation.json", self.observation)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("build-meta", "restore-build-meta", "openocd", "openocd-scripts", "probe-rs", "powershell"):
        parser.add_argument("--"+name, type=Path, required=True)
    parser.add_argument("--probe", required=True)
    parser.add_argument("--port", required=True)
    parser.add_argument("--confirmed-f411", action="store_true")
    parser.add_argument("--motion-disconnected", action="store_true")
    parser.add_argument("--observer-costs", action="store_true")
    parser.add_argument("--first-publication", action="store_true")
    args = parser.parse_args()
    args.build_meta, args.restore_build_meta = args.build_meta.resolve(), args.restore_build_meta.resolve()
    args.clock_fixture = args.clock_reference = args.metrics = args.read_latency_diagnostic = False
    args.normal_build_meta = args.budget_evidence = None
    args.metrics_load = args.boundary = "none"
    args.timing_protocol = "full-v1"
    run = ROOT / "runs/mpu-svc-span-hil" / (datetime.now().strftime("%Y%m%d-%H%M%S-")+uuid4().hex[:6])
    run.mkdir(parents=True)
    backend = Backend(args, run)
    result = dict(started_utc=datetime.now(timezone.utc).isoformat(), status="incomplete",
                  protocol=span.COST_PROTOCOL if args.observer_costs else span.PROTOCOL,
                  cycle_cost_observed=False, normal_app_restored=False, physical_calibration_verified=False,
                  timing_performance_accepted=False, complete_goal=False)
    code = 1
    try:
        result["observation"] = h.sequence(backend, args.confirmed_f411, args.motion_disconnected)
        result["cycle_cost_observed"] = True
        result["normal_restore"] = backend.restore_normal()
        result.update(status=("first-command-publication-observed-normal-app-restored" if args.first_publication else
                              "single-heartbeat-entry-return-span-observed-normal-app-restored"), normal_app_restored=True)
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
        if getattr(backend, "plan", None) is not None:
            result["protocol"] = backend.plan["span_protocol"]
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(), hardware_access=backend.hardware_access,
                      board_state=backend.board_state, process_tree_unknown=backend.process_tree_unknown)
        h.write_json(run / "result.json", result)
        print(json.dumps(result, indent=2))
        print("Artifacts:", run)
    return code


if __name__ == "__main__": raise SystemExit(main())
