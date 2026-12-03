"""Exact current-envelope cost binding for the existing four-stop HIL recipe."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import struct
import sys
from types import SimpleNamespace
from uuid import uuid4

import svc_envelope_cost as cost
import svc_span_hil as staged
import svc_tail_hil as parent
from timing_calibration import require

h, ROOT = parent.h, parent.ROOT


def smoke_summary(stdout, root, *, expected_sha):
    allowed = frozenset(profile.get('normal_sha', cost.NORMAL) for profile in cost.PROFILES.values())
    require(expected_sha in allowed, 'exact current ordinary restoration required')
    # Keep the existing receipt checks; the old public image allowlist is unchanged.
    result = cost.rebound(parent.restore.smoke_summary,
        RESTORE_PROFILES=frozenset((expected_sha,)))(stdout, root, expected_sha=expected_sha)
    require(result['summary']['protocol_passed'] is True, 'ordinary protocol did not pass')
    return result


class Backend(parent.Backend):
    def prepare_plan(self):
        plan = cost.prepare(self.args)
        _, loads = h.flash_geometry((self.args.build_meta.parent/'CortexOS.elf').read_bytes())
        sp, pc = struct.unpack('<II', loads[0][1][:8])
        require((sp, pc & ~1) == (cost.owned.RESET_SP, cost.owned.RESET_PC), 'fixed Reset vector differs')
        for name, digest in parent.FROZEN.items():
            require(h.image.sha((ROOT/name).read_bytes()) == digest, 'frozen Goal changed')
            plan['inputs'][name] = digest
        paths = {Path(__file__), ROOT/cost.prior.FRAME_PATH}
        paths.update(Path(module.__file__).resolve() for module in tuple(sys.modules.values())
            if getattr(module, '__file__', None) and Path(module.__file__).resolve().is_relative_to(ROOT/'scripts')
            and Path(module.__file__).suffix == '.py')
        for path in paths:
            plan['inputs'][path.relative_to(ROOT).as_posix()] = h.image.sha(path.read_bytes())
        plan.update(status='exact-envelope-cost-diagnostic-ready', hardware_entry_ready=True,
            reset_vector=[sp, pc], target_writes='owned reset/debug/FPB/DFSR only; no RAM, timer or IRQ writes',
            sampling=dict(selected_heartbeat_calls=1, waits=4, halt_wait_ms=1000,
                halted_counter_gap_ms=20, observation_retry_count=0, process_timeout_seconds=45))
        return cost.checked_plan(plan)

    # Preserve the existing finite ownership, process termination, cleanup and
    # ordinary-restore driver; only the exact-image plan/decoder is substituted.
    reset = cost.rebound(staged.Backend.reset, span=cost, transaction=cost)
    restore_normal = cost.rebound(h.ReferenceFixtureBackend.restore_normal,
        reference_capture=SimpleNamespace(smoke_summary=smoke_summary))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta', 'restore-build-meta', 'openocd', 'openocd-scripts', 'probe-rs', 'powershell'):
        parser.add_argument('--'+name, type=Path, required=True)
    parser.add_argument('--probe', required=True)
    parser.add_argument('--port', required=True)
    parser.add_argument('--confirmed-f411', action='store_true')
    parser.add_argument('--motion-disconnected', action='store_true')
    parser.add_argument('--offline-plan', action='store_true')
    args = parser.parse_args()
    args.build_meta, args.restore_build_meta = args.build_meta.resolve(), args.restore_build_meta.resolve()
    args.clock_fixture = args.clock_reference = args.metrics = args.read_latency_diagnostic = False
    args.normal_build_meta = args.budget_evidence = None
    args.metrics_load = args.boundary = 'none'
    args.timing_protocol = 'full-v1'
    run = ROOT/'runs/mpu-svc-envelope-cost-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    backend = Backend(args, run)
    result = dict(started_utc=datetime.now(timezone.utc).isoformat(), status='incomplete', protocol=cost.PROTOCOL,
        cycle_cost_observed=False, normal_app_restored=False, physical_calibration_verified=False,
        timing_performance_accepted=False, complete_goal=False)
    code = 1
    try:
        if args.offline_plan:
            backend.preflight()
            result.update(status='offline-plan-passed', hardware_access=False)
        else:
            result['observation'] = h.sequence(backend, args.confirmed_f411, args.motion_disconnected)
            result['cycle_cost_observed'] = True
            result['normal_restore'] = backend.restore_normal()
            result.update(status='single-command-envelope-cost-observed-normal-app-restored', normal_app_restored=True)
        code = 0
    except Exception as error:
        result.update(status='failed', error=str(error))
        if not args.offline_plan:
            try:
                result['failure_cleanup'] = backend.restore_failed_capture()
                result['normal_app_restored'] = result['failure_cleanup'].get('normal_app_restored') is True
            except Exception as cleanup_error:
                result['normal_restore_error'] = str(cleanup_error)
    finally:
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(), hardware_access=backend.hardware_access,
            board_state=backend.board_state, process_tree_unknown=backend.process_tree_unknown)
        h.write_json(run/'result.json', result)
        print(json.dumps({key: value for key, value in result.items() if key != 'observation'}, indent=2))
        print('Artifacts:', run)
    return code


if __name__ == '__main__': raise SystemExit(main())
