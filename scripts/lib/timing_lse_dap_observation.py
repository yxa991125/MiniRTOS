"""Exact B2 read-only collection using ST-Link DAP and a memory-only target."""
from pathlib import Path

from timing_lse_transfer_observation import TransferObservationBackend
import timing_lse_metrics_hil as retained

clock = retained.h.clock
CONFIG = 'interface/stlink-dap.cfg'
CONFIG_SHA = 'CFF9BA09CB4390AD0D4367AB185FDFF6AC54C1C5B7F7EA9981C6AF9DE6D20A0D'


def observer_script(probe, port):
    # Reuse the retained selector/port validation, not its CPU-target script.
    retained.h.observer_config(probe, port)
    return '\n'.join([
        'source [find interface/stlink-dap.cfg]', 'transport select dapdirect_swd',
        'adapter serial '+probe.rsplit(':',1)[1], 'adapter speed 1800', 'reset_config none',
        'source [find target/swj-dp.tcl]',
        'swj_newdap stm32f4x cpu -irlen 4 -ircapture 0x1 -irmask 0xf -expected-id 0x2ba01477',
        'dap create stm32f4x.dap -chain-position stm32f4x.cpu',
        'target create stm32f4x.mem mem_ap -dap stm32f4x.dap -ap-num 0',
        'bindto 127.0.0.1', 'gdb_port disabled', 'telnet_port disabled',
        'tcl_port '+str(port), 'init', '',
    ])


class DapObservationBackend(TransferObservationBackend):
    diagnostic_option = 'dap_observation'

    def prepare_plan(self):
        clock.require(not getattr(self.args, 'transfer_observation', False),
                      'DAP and HLA observations must be separate')
        plan = super().prepare_plan()
        path = self.args.openocd_scripts/CONFIG
        clock.require(retained.h.image.sha(path.read_bytes()) == CONFIG_SHA,
                      'unreviewed DAP configuration')
        self.pins[str(path.resolve())] = CONFIG_SHA
        path = Path(__file__).resolve()
        plan['inputs'][path.relative_to(retained.ROOT).as_posix()] = retained.h.image.sha(path.read_bytes())
        plan['dap_observation'] = dict(transport='dapdirect_swd', target='mem_ap', ap=0,
            configuration={CONFIG:CONFIG_SHA}, cpu_target_created=False,
            dp_ap_setup_writes=True, target_memory_write_commands=0,
            performance_samples=0, target_status_source='real DHCSR reads, not mem_ap logical state')
        return plan

    def preflight(self):
        super().preflight()
        source = self.args.openocd_scripts/CONFIG
        clock.require(retained.h.image.sha(source.read_bytes()) == CONFIG_SHA,
                      'DAP configuration changed')
        dest = self.run/'openocd-config'/CONFIG
        dest.parent.mkdir(parents=True,exist_ok=True)
        with dest.open('xb') as stream:stream.write(source.read_bytes())

    def observer_script(self, port):
        return observer_script(self.args.probe, port)

    def capture(self, reader, emit, diagnostic):
        name, result = super().capture(reader,emit,diagnostic)
        result['dap_observation'] = self.plan['dap_observation']
        return name, result
