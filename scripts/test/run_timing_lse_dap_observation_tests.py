"""Offline admission and configuration checks for the memory-only DAP reader."""
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_dap_observation as d
from run_timing_lse_clock_fixed_tests import arguments


def args():
    a=arguments();a.irq_capture=True;a.dap_observation=True
    a.transfer_observation=False;a.read_observation=False
    a.openocd_scripts=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts')
    return a


class Tests(unittest.TestCase):
    def test_native_plan_keeps_same_image_ranges_budget_and_no_performance(self):
        a=args();b=d.DapObservationBackend(a,ROOT/'runs');plan=b.prepare_plan()
        self.assertEqual(plan['firmware_sha256'],b.image_sha)
        self.assertEqual(plan['dap_observation']['target'],'mem_ap')
        self.assertFalse(plan['dap_observation']['cpu_target_created'])
        self.assertTrue(plan['dap_observation']['dp_ap_setup_writes'])
        self.assertEqual(len(plan['transfer_observation']['ranges']),3)
        self.assertEqual(plan['dap_observation']['performance_samples'],0)
        self.assertEqual(b.pins[str((a.openocd_scripts/d.CONFIG).resolve())],d.CONFIG_SHA)

    def test_config_has_no_cpu_target_or_memory_write_or_halt(self):
        text=d.observer_script(args().probe,12345)
        self.assertIn('target create stm32f4x.mem mem_ap',text)
        self.assertIn('transport select dapdirect_swd',text)
        self.assertIn('reset_config none',text)
        self.assertIn('tcl_port 12345',text)
        for forbidden in ('cortex_m','target/stm32f4x.cfg','halt','resume','write_memory',
                          'mww','reset run','reset halt','connect_assert_srst'):
            self.assertNotIn(forbidden,text)

    def test_invalid_probe_and_port_refused(self):
        for probe,port in [('any',12345),(args().probe,1),(args().probe,65536)]:
            with self.assertRaises(ValueError):d.observer_script(probe,port)

    def test_original_observer_bytes_unchanged(self):
        a=args();base=d.retained.h.Backend(a,ROOT/'runs')
        self.assertEqual(base.observer_script(12345),d.retained.h.observer_config(a.probe,12345))
        self.assertIn('transport select hla_swd',base.observer_script(12345))

    def test_wrong_load_or_mixed_diagnostic_refused(self):
        for key,value in [('transfer_observation',True),('read_observation',True),
                          ('metrics_load','pressure'),('metrics_cts',True),('irq_capture',False)]:
            a=args();setattr(a,key,value)
            with self.assertRaises(ValueError):d.DapObservationBackend(a,ROOT/'runs').prepare_plan()

    def test_changed_external_config_refused(self):
        a=args();original=Path.read_bytes
        def changed(path):
            return b'unreviewed' if path==a.openocd_scripts/d.CONFIG else original(path)
        with patch.object(Path,'read_bytes',changed):
            with self.assertRaisesRegex(ValueError,'unreviewed DAP'):
                d.DapObservationBackend(a,ROOT/'runs').prepare_plan()

    def test_base_flash_and_restore_commands_are_not_switched_to_dap(self):
        self.assertNotIn('dapdirect',d.retained.h.readback_config(args().probe,16))
        self.assertIn('transport select hla_swd',d.retained.h.readback_config(args().probe,16))


if __name__=='__main__':unittest.main()
