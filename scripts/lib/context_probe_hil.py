"""Explicit context-probe HIL; shared reviewed flash/reset/serial ownership."""
import argparse
from datetime import datetime
import math
from pathlib import Path
import time
from uuid import uuid4

import app_isolation_hil as shared
import context_probe as observe
import context_probe_image as image
import timing_calibration as clock
import timing_hil as common

ROOT = common.ROOT


class FixedReader(clock.ReadOnlyTcl):
    def __init__(self, connection, plan):
        super().__init__(connection)
        self.request = observe.command(plan)
    def _exchange(self, command):
        clock.require(command == self.request, 'context transport permits only the bound fixed read')
        return super()._exchange(command)


class Backend(shared.Backend):
    def prepare_plan(self):
        plan = image.prepare(self.args.build_meta, ROOT)
        clock.require(plan['profile'] == 'release', 'context HIL requires a release receipt')
        clock.require(plan['inspection']['variant'] in range(1,11), 'unsupported context variant')
        plan['sampling'] = dict(samples=3,settle_ns=1_000_000_000,period_ns=5_500_000_000,
                                max_read_ns=1_000_000_000,total_ns=16_000_000_000,min_span_ns=10_000_000_000)
        for name in ('scripts/lib/context_probe_hil.py','scripts/lib/context_probe.py',
                     'scripts/lib/app_isolation_hil.py','scripts/lib/app_isolation_serial.ps1'):
            plan['inputs'][name] = image.sha((ROOT/name).read_bytes())
        return plan
    def make_reader(self, connection): return FixedReader(connection, self.plan)
    def validate_serial(self, raw, plan): return observe.validate_serial(raw, plan)
    def capture(self, reader, emit, diagnostic):
        clock.require(not diagnostic and self.serial is not None and self.serial.process.poll() is None,
                      'context observation requires the live owned collector')
        resolution = math.ceil(time.get_clock_info('perf_counter').resolution*1_000_000_000)
        return 'ram-observation.json', observe.collect(reader,self.plan,emit,resolution_ns=resolution)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','openocd','openocd-scripts','probe-rs','powershell'):
        parser.add_argument('--'+name,type=Path,required=True)
    for name in ('probe','port'): parser.add_argument('--'+name,required=True)
    parser.add_argument('--confirmed-f411',action='store_true')
    parser.add_argument('--motion-disconnected',action='store_true')
    args = parser.parse_args()
    run = ROOT/'runs/mpu-context-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    backend = Backend(args,run)
    ram, serial, error, cleanup = None,None,None,None
    try: ram = common.sequence(backend,args.confirmed_f411,args.motion_disconnected)
    except Exception as failure: error = repr(failure)
    finally:
        if (run/'observer.command.json').exists() and not (run/'observer.result.json').exists(): backend.process_tree_unknown = True
        if backend.serial is not None:
            try: serial = backend.serial.close()
            except Exception as failure: cleanup = repr(failure)
        try: shared.check_pins(backend.pins)
        except Exception as failure: cleanup = repr(failure)
        passed = ram is not None and serial is not None and error is None and cleanup is None and not backend.process_tree_unknown
        result = dict(status='passed' if passed else 'failed',error=error,cleanup_error=cleanup,
            ram_observation=ram,serial=serial,hardware_access=backend.hardware_access,
            process_tree_unknown=backend.process_tree_unknown,context_fixture_verified=passed,
            board_state='context-fixture-stopped-no-normal-restoration' if passed else backend.board_state,
            full_fp_irq_accepted=False,timing_verified=False,complete_goal=False)
        common.write_json(run/'result.json',result)
        print('Artifacts:',run)
    return 0 if passed else 2


if __name__ == '__main__': raise SystemExit(main())
