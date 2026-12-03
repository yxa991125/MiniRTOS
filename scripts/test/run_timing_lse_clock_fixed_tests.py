"""Offline exact-pair and default probe-speed checks; never opens the board."""
import argparse
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.dont_write_bytecode = True
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_clock_fixed as fixed

Backend = fixed.ClockFixedIrqBackend
hil = fixed.retained


def arguments(mode='normal'):
    return argparse.Namespace(build_meta=ROOT/Backend.meta_path, restore_meta=ROOT/Backend.restore_path,
        budget_evidence=ROOT/Backend.budget_path, port='COM6',probe='0483:374b:02290191523200213638414B',
        metrics=True,metrics_load=mode,timing_protocol='full-v1',read_latency_diagnostic=False,
        metrics_cts=False,normal_build_meta=None)


class Tests(unittest.TestCase):
    def test_current_plan_keeps_original_metric_and_reference_abi(self):
        plan=Backend(arguments(),OUT).prepare_plan()
        self.assertEqual(plan['firmware_sha256'],Backend.image_sha)
        self.assertEqual(plan['sampling']['measurement_bytes'],3972)
        self.assertEqual(plan['svc_deferred']['bytes'],36)
        self.assertEqual(plan['lse_irq_reference']['bytes'],60)
        self.assertEqual(plan['metrics']['ready']['bytes'],712)
        self.assertEqual(plan['probe_command_speed'],'default')
        self.assertIsNone(plan['lse_acquisition']['frequency_floor_hz'])
        self.assertFalse(plan['lse_acquisition']['timing_performance_accepted'])
        hil.h.write_json(OUT/'normal-plan.json',plan)

    def test_existing_error_and_pressure_loads(self):
        for mode in ('errors','pressure'):
            with self.subTest(mode=mode):
                plan=Backend(arguments(mode),OUT).prepare_plan()
                expected=(hil.h.metrics_load.errors.specification(plan['load']['nonce']) if mode=='errors'
                          else hil.h.metrics_load.pressure.specification())
                self.assertEqual(plan['load'],expected)
                self.assertEqual(plan['firmware_sha256'],Backend.image_sha)
                hil.h.write_json(OUT/(mode+'-plan.json'),plan)

    def test_mixed_receipts_and_endpoints_rejected(self):
        for field,value in [('build_meta',ROOT/hil.FrameLookupIrqBackend.meta_path),
                            ('restore_meta',ROOT/hil.FrameLookupIrqBackend.restore_path),
                            ('budget_evidence',ROOT/'runs/mpu-svc-isolated-budget/20261117-v1/timing-budget.json'),
                            ('port','COM7'),('probe','0483:374b:'+'0'*24)]:
            args=arguments()
            setattr(args,field,value)
            with self.subTest(field=field),self.assertRaises(ValueError):
                Backend(args,OUT).prepare_plan()

    def test_archival_resource_hashes(self):
        Backend(arguments(),OUT).verify_archives()

    def test_only_new_pair_uses_default_probe_commands(self):
        backend=Backend(arguments(),OUT)
        for stage,option in [('flash','-Speed'),('normal-flash','-Speed'),('normal-smoke','-ProbeSpeed')]:
            command=['formal-entry',option,'1800','-Other','keep']
            with self.subTest(stage=stage),patch.object(hil.h.Backend,'invoke',return_value=('','')) as invoke:
                backend.invoke(stage,command,180)
                self.assertEqual(invoke.call_args.args,(stage,['formal-entry',option,'0','-Other','keep'],180))
                self.assertEqual(command[2],'1800')

    def test_reset_omits_explicit_speed(self):
        with patch.object(hil.h.Backend,'invoke',return_value=('','')) as invoke:
            Backend(arguments(),OUT).invoke('new-epoch-reset',['probe-rs','reset','--speed','1800','--chip','STM32F411RETx'],30)
            self.assertEqual(invoke.call_args.args,('new-epoch-reset',['probe-rs','reset','--chip','STM32F411RETx'],30))

    def test_unexpected_speed_shape_fails_before_execution(self):
        for command in (['tool'],['tool','-Speed','100'],['tool','-Speed','1800','-Speed','1800']):
            with self.subTest(command=command),patch.object(hil.h.Backend,'invoke') as invoke,self.assertRaises(ValueError):
                Backend(arguments(),OUT).invoke('flash',command,180)
            invoke.assert_not_called()

    def test_readback_and_cleanup_untouched(self):
        for stage in ('flash-readback','normal-flash-readback','lse-cleanup','probe-list','serial-inventory'):
            command=['tool','unchanged']
            with self.subTest(stage=stage),patch.object(hil.h.Backend,'invoke',return_value=('','')) as invoke:
                Backend(arguments(),OUT).invoke(stage,command,20)
                self.assertEqual(invoke.call_args.args,(stage,command,20))


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',required=True,type=Path)
    args=parser.parse_args()
    OUT=args.output.resolve()
    OUT.relative_to(ROOT/'runs')
    OUT.mkdir(parents=True,exist_ok=False)
    with (OUT/'tests.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    value=dict(passed=result.wasSuccessful(),tests=result.testsRun,failures=len(result.failures),errors=len(result.errors),
        hardware_access=False,formal_selector_integrated=False,
        inputs={p.relative_to(ROOT).as_posix():hil.h.image.sha(p.read_bytes()) for p in
                (Path(__file__),Path(fixed.__file__),Path(hil.__file__))})
    hil.h.write_json(OUT/'result.json',value)
    print(json.dumps(value))
    raise SystemExit(0 if result.wasSuccessful() else 1)
