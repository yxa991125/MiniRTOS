"""Explicit role14 backend using existing owned serial/flash/reset/observer paths."""
import math
import json
import time

import app_isolation_hil as base
import app_isolation_observation as observation
import reference_fault_observation as reference
from timing_calibration import require
from timing_calibration_image import sha


class Backend(base.Backend):
    def prepare_plan(self):
        plan = reference.prepare(self.args.build_meta, base.ROOT)
        board = next(b for b in json.loads((base.ROOT/'scripts/config/board_profiles.json').read_text(encoding='utf-8-sig'))['boards'] if b['name']=='f411-nucleo')
        require(board['supports']['protected_reference'] is True and board['supports']['app_isolation_probe'] is True
            and board['baud']==115200, 'reference fault capability/baud missing')
        for name in ('scripts/lib/app_isolation_hil.py','scripts/lib/app_isolation_serial.ps1',
                     'scripts/lib/reference_fault_hil.py','scripts/lib/reference_fault_observation.py'):
            plan['inputs'][name] = sha((base.ROOT/name).read_bytes())
        return plan

    def capture(self, reader, emit, diagnostic):
        require(not diagnostic and self.serial is not None and self.serial.process.poll() is None, 'live owned serial collector required')
        resolution = math.ceil(time.get_clock_info('perf_counter').resolution*1_000_000_000)
        collector = reference.collect_reset if self.plan['inspection']['watchdog_policy']=='enabled' else observation.collect
        return 'ram-observation.json', collector(reader,self.plan,emit,resolution_ns=resolution)

    validate_serial = staticmethod(reference.validate_serial)


if __name__=='__main__':
    raise SystemExit(base.main(backend_type=Backend, reference=True))
