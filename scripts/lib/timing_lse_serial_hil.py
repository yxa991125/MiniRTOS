"""Exact timing-only serial witness candidate in the existing formal HIL flow."""
from pathlib import Path

from timing_lse_prepared_hil import PreparedIrqBackend
import timing_lse_metrics_hil as retained
import timing_lse_prepared_readout as readout
import timing_window_serial as serial_window
import timing_metrics_serial_cts as serial_cts


class SerialIrqBackend(PreparedIrqBackend):
    image_sha = 'CD52CC5277AEE25647634F1923460095348158CEEFAD66A82C4DF2EE11180CAB'
    normal_sha = '692F527DF5E264F3051A4A444A7CE4591D0FB58B4FBBFC76AE2DF1D89D84FC4B'
    meta_path = 'runs/build/20261124_215731_342a1c_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path = 'runs/build/20261124_215826_c06f7e_f411-nucleo_release_protected-reference/build_meta.json'
    budget_path = 'runs/queue-cost/20261124-b2-serial-witness/resource-v2/admission/timing-budget.json'
    budget_sha = '1C8D886AFE07FE2E0A5982EBD02761B9F15F2B2BD4E87B2163989DE4280A55DF'

    def check_cts_admission(self):
        if getattr(self.args,'metrics_cts',False):
            retained.h.clock.require(self.image_sha == serial_cts.live.transaction.SERIAL_WINDOW_IRQ_IMAGE
                and self.args.metrics_load == 'pressure'
                and self.args.normal_build_meta.resolve() == retained.ROOT/self.restore_path,
                'serial CTS requires exact candidate, pressure and ordinary restoration')

    def irq_load(self,reader=None,emit=None):
        if getattr(self.args,'metrics_cts',False):
            self.cts_load = serial_cts.Load(self,reader,emit)
            return self.cts_load
        return super().irq_load(reader,emit)

    def prepare_plan(self):
        plan = super().prepare_plan()
        for name in ('timing_lse_serial_hil.py','timing_window_serial.py',
                     'timing_window_witness.py','timing_window_exchange.ps1','timing_metrics_serial_cts.py'):
            path = Path(__file__).parent/name
            plan['inputs'][path.relative_to(retained.ROOT).as_posix()] = retained.h.image.sha(path.read_bytes())
        plan['prepared_readout'].update(protocol='serial-witness-frozen-readout-v2',
            live_window_admission=False,serial_window_admission=True)
        plan['serial_window'] = dict(protocol='timing-window-v2',actions=['START','END','FROZEN'],
            port='COM6',baud=115200,nonce_bits=128,automatic_retries=0,
            freeze_query_host_seconds=serial_window.FREEZE_QUERY_SECONDS,
            total_host_seconds=serial_window.TOTAL_SECONDS,
            original_load_unchanged=True,subtract_witness_overhead=False)
        if getattr(self.args,'metrics_cts',False):
            plan['serial_cts'] = dict(original_live_guards=4,first_register_baseline='before-arm',
                clock_ok_bit_substitutes_register_read=False,gpio_usart_transaction_unchanged=True,
                hold_seconds=50,release_gate_seconds=55,automatic_retries=0)
        if getattr(self.args,'retained_serial_sources',False):
            retained.retained_sources.validate_selection(retained.ROOT,self.args.build_meta)
            retained.retained_sources.validate_selection(retained.ROOT,self.args.restore_meta)
            plan['inputs'],plan['firmware_source_binding'] = retained.retained_sources.bind_inputs(
                retained.ROOT,plan['inputs'])
            historical = {}
            for name,sha in retained.retained_sources.ARCHIVAL_TOOLS.items():
                path = retained.retained_sources.resolve(retained.ROOT,name,True,archival_tool=True)
                key = path.relative_to(retained.ROOT).as_posix()
                plan['inputs'][key] = sha
                historical[name] = dict(path=key,sha256=sha)
                plan['inputs'][name] = retained.h.image.sha((retained.ROOT/name).read_bytes())
            plan['firmware_source_binding']['historical_resource_tools'] = historical
        return plan

    def capture(self,reader,emit,diagnostic):
        retained.h.clock.require(not diagnostic,'serial window capture is a formal load, not a read diagnostic')
        self.control = retained.Control(reader.connection,emit)
        self.load = self.irq_load(reader,emit)
        try:
            value = serial_window.collect(self.load,serial_window.Exchange(self,emit),
                lambda session: readout.snapshot(reader,self.plan,emit,None,None,self.control,
                                                  serial_session=session),emit)
            self.finish_irq_load(value)
            self.verify_archives()
            self.prepared_release_verified = value['prepared_release_verified']
            value['lse_acquisition'] = dict(self.plan['lse_acquisition'],native_stop_verified=True,
                firmware_release_verified=True,serial_window_verified=True,
                reference_windows=value['lse_irq_reference']['raw']['windows'],
                capture_count=value['lse_irq_reference']['raw']['captures'])
            return 'frozen-metrics.json',value
        except Exception as error:
            self.load.failure = self.load.failure or str(error)
            raise
        finally:
            self.load.close()


class Route1SerialIrqBackend(SerialIrqBackend):
    image_sha = '71F52ACA178E8FF3D1E3480F45883C3FC7F00E13CB60D8C52BC71CF3A4647E4E'
    normal_sha = '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92'
    meta_path = 'runs/build/20261201_201714_fd929d_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path = 'runs/build/20261201_201648_02ecc4_f411-nucleo_release_protected-reference/build_meta.json'
    budget_path = 'runs/n22-route1/20261201-resource/admission/timing-budget.json'
    budget_sha = '8DFABF3444683BAD5F5A13476DA9552AA5F3D6E46EDD50158BF80F1D0A6710A0'
    witness_protocol = 'svc-envelope-witness-v2'

    def check_cts_admission(self):
        if getattr(self.args, 'metrics_cts', False):
            retained.h.clock.require(self.image_sha == serial_cts.live.transaction.ROUTE1_SERIAL_WINDOW_IRQ_IMAGE
                and self.args.metrics_load == 'pressure'
                and self.args.normal_build_meta.resolve() == retained.ROOT/self.restore_path,
                'Route 1 CTS requires exact candidate, pressure and ordinary restoration')

    def prepare_plan(self):
        retained.h.clock.require(not getattr(self.args, 'retained_serial_sources', False),
                                 'Route 1 requires current pinned sources')
        plan = super().prepare_plan()
        retained.h.clock.require(plan['svc_envelope_witness']['protocol'] == 'svc-envelope-witness-v2'
            and plan['lse_irq_reference']['protocol'] == 'lse-irq-record-v2'
            and plan['lse_prepared']['bytes'] == 36, 'exact Route 1 v2 ABI required')
        return plan
