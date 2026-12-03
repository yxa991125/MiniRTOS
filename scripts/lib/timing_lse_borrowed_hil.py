"""Exact admitted B2 pair with preserved, already-running LSE support."""
from pathlib import Path

from timing_lse_prepared_hil import PreparedIrqBackend
import timing_lse_metrics_hil as retained


class BorrowedIrqBackend(PreparedIrqBackend):
    image_sha = '45AB3E29D38A9613702B3C25CA665DBC2CC2476C13BFF87C4D061F6C0D8AE6A2'
    meta_path = 'runs/build/20261124_210216_7b238d_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path = 'runs/build/20261124_210319_5cb2fc_f411-nucleo_release_protected-reference/build_meta.json'
    budget_path = 'runs/queue-cost/20261124-b2-borrowed/resource/admission/timing-budget.json'
    budget_sha = '2980AEBE4B4DDD3B4CEF55CB0652AF50E0047B36996EDCA1A8BD6E35017F9153'

    def prepare_plan(self):
        plan = super().prepare_plan()
        retained.h.clock.require(plan['lse_prepared']['bytes'] == 36,'borrowed LSE record required')
        path = Path(__file__).resolve()
        plan['inputs'][path.relative_to(retained.ROOT).as_posix()] = retained.h.image.sha(path.read_bytes())
        plan['lse_acquisition']['reference_ownership'] = 'recorded-started-or-borrowed-crystal'
        return plan
