"""Exact B2 prepared-LSE candidate through the existing formal HIL entry."""
from pathlib import Path

from timing_lse_clock_fixed import ClockFixedIrqBackend
import timing_lse_metrics_hil as retained
import timing_lse_prepared_readout as readout


class PreparedIrqBackend(ClockFixedIrqBackend):
    image_sha = '2E3E4A9D6CF6D3ECDA57AC5D963640C79568F2AB138E9B46BADA74AB282BA9E2'
    normal_sha = '7CF02EABE11521FB1D8A2A5CF52DB029DCB7626EA92250C5D8637EC92808AD58'
    meta_path = 'runs/build/20261124_201447_6ca479_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path = 'runs/build/20261124_201554_2d6cb0_f411-nucleo_release_protected-reference/build_meta.json'
    budget_path = 'runs/queue-cost/20261124-b2-prepared/resource-v2/timing-budget.json'
    budget_sha = 'E93B8CD9F262F611AF023CDDF8110BB46DBC61BE27B472F3A38A9B8178BD105A'

    def check_cts_admission(self):
        retained.h.clock.require(not getattr(self.args,'metrics_cts',False),
            'prepared candidate CTS native binding is not yet admitted')

    def prepare_plan(self):
        self.check_cts_admission()
        plan = super().prepare_plan()
        readout.bind(plan,(self.args.build_meta.parent/'CortexOS.elf').read_bytes())
        for name in ('timing_lse_prepared_hil.py','timing_lse_prepared_readout.py','timing_lse_prepared.py'):
            path = Path(__file__).parent/name
            plan['inputs'][path.relative_to(retained.ROOT).as_posix()] = retained.h.image.sha(path.read_bytes())
        plan['lse_acquisition']['protocol'] = 'firmware-prepared-lse-irq-load-v1'
        plan['lse_acquisition']['preparation_owner'] = 'firmware-before-window'
        return plan

    def make_reader(self,connection):
        return readout.Reader(connection,self.plan)

    def capture(self,reader,emit,diagnostic):
        retained.h.clock.require(not diagnostic,'prepared readout is not a latency diagnostic')
        self.control = retained.Control(reader.connection,emit)
        self.load = self.irq_load(reader,emit)
        try:
            value = retained.h.metrics.collect(reader,self.plan,emit,load=self.load,
                frozen_snapshot=lambda r,p,e,w,c: readout.snapshot(r,p,e,w,c,self.control))
            self.finish_irq_load(value)
            self.verify_archives()
            self.prepared_release_verified = value['prepared_release_verified']
            value['lse_acquisition'] = dict(self.plan['lse_acquisition'],
                native_stop_verified=True,firmware_release_verified=True,
                reference_windows=value['lse_irq_reference']['raw']['windows'],
                capture_count=value['lse_irq_reference']['raw']['captures'])
            return 'frozen-metrics.json',value
        except Exception as error:
            self.load.failure = self.load.failure or str(error)
            if str(error) == 'clock startup not successful' and not reader.failed:
                self.save_startup_failure(reader,emit,error)
            raise
        finally:
            self.load.close()

    def save_startup_failure(self,reader,emit,error):
        record = dict(original_error=str(error),diagnostic_only=True,
            timing_performance_accepted=False,measurement_retry=False,copies=[])
        try:
            for index in range(2):
                data = reader.read_metric('prepared')
                record['copies'].append(data.hex())
                emit(dict(event='prepared-startup-failure-bank',copy=index,payload_hex=data.hex(),
                    raw_hex=reader.last_raw.hex(),chunks=reader.last_chunks))
            raw = self.control.call('prepared-startup-failure-registers',
                                    readout.tx.query_script(irq_capture=True))
            record['registers'] = readout.tx.parse_query(raw,irq_capture=True)
            record['stable'] = record['copies'][0] == record['copies'][1]
            record['execution_state'] = 'running-read-not-halted-attestation'
        except Exception as diagnostic_error:
            record['diagnostic_error'] = str(diagnostic_error)
        retained.h.write_json(self.run/'prepared-startup-failure.json',record)

    def restore_fields(self):
        # No host register acquisition took place. On an incomplete run the
        # ordinary flash/reset path recovers the board, not a guessed cleanup.
        return dict(attempted=False,owner='firmware',
            restored=getattr(self,'prepared_release_verified',False),
            ordinary_reset_required=not getattr(self,'prepared_release_verified',False))
