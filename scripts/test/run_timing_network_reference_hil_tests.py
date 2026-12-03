"""Offline formal-entry, ownership and recovery checks; no board or network access."""
from copy import deepcopy
from datetime import datetime
import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'scripts/lib'))
import timing_hil as h

RUN = ROOT/'runs/timing-network-reference-hil-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
MEASUREMENT = ROOT/'runs/build/20261113_200910_710459_f411-nucleo_release_protected-reference-timing/build_meta.json'
NORMAL = ROOT/'runs/build/20261113_201508_c99dcf_f411-nucleo_release_protected-reference/build_meta.json'
BUDGET = ROOT/'runs/mpu-svc-cost-resource/20261113-v1/timing-budget.json'


def write(path, value): path.write_text(json.dumps(value), encoding='utf-8')


class Tests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.args = SimpleNamespace(build_meta=MEASUREMENT, normal_build_meta=NORMAL,
            budget_evidence=BUDGET, metrics=True, metrics_network=True, metrics_load='none',
            port='COM6', probe='0483:374b:02290191523200213638414B',
            powershell=Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'),
            openocd=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe'),
            openocd_scripts=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts'),
            probe_rs=Path('C:/Users/XueAng/.cargo/bin/probe-rs.exe'))
        cls.plan = h.NetworkReferenceBackend(cls.args, RUN).prepare_plan()

    def setUp(self):
        self.folder = RUN/self._testMethodName
        self.folder.mkdir()

    def backend(self):
        value = h.NetworkReferenceBackend(deepcopy(self.args), self.folder)
        value.plan = deepcopy(self.plan)
        return value

    def test_options_fail_before_device_access(self):
        h.validate_reference_options(self.args)
        h.validate_metrics_options(self.args)
        for values in (dict(metrics=False), dict(metrics_load='pressure'), dict(metrics_cts=True),
                       dict(normal_build_meta=None), dict(target_connect_diagnostic=True),
                       dict(clock_fixture=True), dict(boundary='reset'), dict(timing_protocol='endpoint-v2'),
                       dict(read_latency_diagnostic=True), dict(budget_evidence=None)):
            args = SimpleNamespace(**{**vars(self.args), **values})
            with self.subTest(values=values), self.assertRaises(ValueError):
                h.validate_reference_options(args)
                h.validate_metrics_options(args)

    def test_actual_preflight_pins_both_images_and_recovery_sources(self):
        backend = self.backend()
        with patch.object(backend,'invoke',side_effect=AssertionError('no tool invocation in preflight')):
            backend.preflight()
        self.assertEqual(backend.plan['firmware_sha256'], h.network_reference.IMAGE)
        self.assertEqual(backend.plan['normal_restore']['firmware_sha256'], h.reference_capture.DEFERRED_NORMAL_SHA)
        self.assertFalse(backend.hardware_access)
        for name in h.network_reference.SOURCES:
            self.assertIn(str((ROOT/name).resolve()), backend.pins)
        for name, digest in backend.pins.items():
            self.assertEqual(h.image.sha(Path(name).read_bytes()), digest)

    def test_capture_uses_only_reference_collector_and_checks_drift(self):
        backend = self.backend()
        source = self.folder/'fixed-input.txt'
        source.write_text('unchanged', encoding='ascii')
        backend.pins[str(source)] = h.image.sha(source.read_bytes())
        def collect(reader, plan, emit, client, check):
            check()
            source.write_text('changed', encoding='ascii')
            with self.assertRaisesRegex(ValueError,'input changed'): check()
            return dict(average_frequency_only=True, physical_calibration_verified=False)
        with patch.object(h.network_reference,'collect',side_effect=collect), \
             patch.object(h.metrics,'collect',side_effect=AssertionError('not a frozen-metrics run')):
            name, result = backend.capture(object(),lambda e:None,False)
        self.assertEqual(name,'network-reference.json')
        self.assertFalse(result['physical_calibration_verified'])

    def test_reset_failure_does_not_authorize_restore(self):
        backend = self.backend()
        with patch.object(h.Backend,'reset',side_effect=ValueError('reset failed')):
            with self.assertRaises(ValueError): backend.reset()
        self.assertFalse(backend.restore_network_normal()['attempted'])

    def test_restore_requires_terminal_observer_and_is_single_attempt(self):
        for fail in (False,True):
            folder = self.folder/str(fail)
            folder.mkdir()
            backend = h.NetworkReferenceBackend(deepcopy(self.args),folder)
            backend.plan = deepcopy(self.plan)
            self.assertFalse(backend.restore_network_normal()['attempted'])
            backend.network_epoch_started = True
            with self.assertRaisesRegex(ValueError,'terminal network'): backend.restore_network_normal()
            write(folder/'observer.result.json',dict(owned_process_stopped=True))
            backend.process_tree_unknown = True
            with self.assertRaises(ValueError): backend.restore_network_normal()
            backend.process_tree_unknown = False
            with patch.object(backend,'restore_metrics_normal',
                    side_effect=ValueError('restore failed') if fail else None,
                    return_value=dict(attempted=True,normal_app_restored=True)) as restore:
                if fail:
                    with self.assertRaises(ValueError): backend.restore_network_normal()
                else:
                    self.assertTrue(backend.restore_network_normal()['normal_app_restored'])
                self.assertFalse(backend.restore_network_normal()['attempted'])
                restore.assert_called_once_with('network')

    def test_main_has_distinct_status_and_nonzero_failure(self):
        for kind in ('success','capture-error','restore-error'):
            model = self.folder/kind
            model.mkdir()
            argv = ['timing_hil.py','--build-meta',str(MEASUREMENT),'--openocd',str(self.args.openocd),
                '--openocd-scripts',str(self.args.openocd_scripts),'--probe-rs',str(self.args.probe_rs),
                '--powershell',str(self.args.powershell),'--probe',self.args.probe,'--port','COM6',
                '--confirmed-f411','--motion-disconnected','--metrics','--metrics-network',
                '--budget-evidence',str(BUDGET),'--normal-build-meta',str(NORMAL)]
            with patch.object(sys,'argv',argv), patch.object(h,'ROOT',model), \
                 patch.object(h,'sequence',side_effect=ValueError('capture failed') if kind=='capture-error' else None,
                     return_value=dict(average_frequency_only=True,physical_calibration_verified=False)), \
                 patch.object(h.NetworkReferenceBackend,'restore_network_normal',
                     side_effect=ValueError('restore failed') if kind=='restore-error' else None,
                     return_value=dict(attempted=True,normal_app_restored=True)), \
                 patch('sys.stdout',new_callable=io.StringIO):
                code = h.main()
            results = list(model.glob('runs/mpu-network-reference-hil/*/result.json'))
            self.assertEqual(len(results),1)
            record = json.loads(results[0].read_text())
            self.assertEqual(code,0 if kind=='success' else 1)
            self.assertEqual(record['status'],'network-reference-mean-band-observed' if kind=='success' else 'failed')
            self.assertFalse(record['metrics_readout_verified'])
            self.assertFalse(record['physical_calibration_verified'])
            self.assertFalse(record['timing_performance_accepted'])

    def test_actual_powershell_parameter_guard_without_dispatch(self):
        script = self.folder/'guards.ps1'
        source = ROOT/'scripts/test/run_mpu_hil.ps1'
        body = r'''$ErrorActionPreference='Stop'
$tokens=$null; $errors=$null
$ast=[System.Management.Automation.Language.Parser]::ParseFile('__SOURCE__',[ref]$tokens,[ref]$errors)
if($errors.Count){throw 'source AST failed'}
$branch=@($ast.FindAll({param($n) $n -is [System.Management.Automation.Language.IfStatementAst] -and $n.Clauses[0].Item1.Extent.Text.Trim([char[]]'() ') -ceq '$TimingNetworkReference'},$true))
if($branch.Count -ne 1){throw 'one fixed guard required'}
$s=$branch[0].Clauses[0].Item2.Statements
if($s[1] -isnot [System.Management.Automation.Language.IfStatementAst]){throw 'guard shape changed'}
$commands=@($s[0].FindAll({param($n) $n -is [System.Management.Automation.Language.CommandAst]},$true))
$commands+=@($s[1].FindAll({param($n) $n -is [System.Management.Automation.Language.CommandAst]},$true))
if(@($commands | Where-Object {$_.GetCommandName() -ne 'Where-Object'}).Count){throw 'unexpected guard command'}
$fixed=[scriptblock]::Create($ast.ParamBlock.Extent.Text+"`n"+$s[0].Extent.Text+"`n"+$s[1].Extent.Text+"`n'accepted'")
$base=@{BuildMeta='unused';Port='COM6';Probe='unused';ConfirmF411=$true;MotionDisconnected=$true;TimingMetrics=$true;TimingNetworkReference=$true;TimingBudgetEvidence='unused';TimingRestoreBuildMeta='unused';OpenOcd='unused';OpenOcdScripts='unused';Python='unused'}
$count=0
$value=& $fixed @base
if($value -cne 'accepted'){throw 'valid guard rejected'}
$count++
foreach($key in @('ConfirmF411','MotionDisconnected','TimingMetrics','TimingBudgetEvidence','TimingRestoreBuildMeta','OpenOcd','OpenOcdScripts','Python')){
  $v=$base.Clone();$v.Remove($key);$rejected=$false
  try{$null=& $fixed @v}catch{$rejected=$true}
  if(!$rejected){throw "missing parameter accepted: $key"};$count++
}
foreach($key in @('TimingCtsLogSaturation','ReferenceSamplingObservation','TimingProbe','TimingCalibration','ReferenceFaultProbe','SvcSpanObservation','TargetConnectDiagnostic')){
  $v=$base.Clone();$v[$key]=$true;$rejected=$false
  try{$null=& $fixed @v}catch{$rejected=$true}
  if(!$rejected){throw "conflicting parameter accepted: $key"};$count++
}
foreach($mode in @('normal','errors','pressure')){
  $v=$base.Clone();$v['TimingMetricsLoad']=$mode;$rejected=$false
  try{$null=& $fixed @v}catch{$rejected=$true}
  if(!$rejected){throw 'serial load accepted'};$count++
}
"NETWORK_GUARDS=$count"
'''.replace('__SOURCE__',str(source).replace("'","''"))
        script.write_text(body,encoding='utf-8')
        outcome = subprocess.run([str(self.args.powershell),'-NoProfile','-NonInteractive','-ExecutionPolicy',
            'RemoteSigned','-File',str(script)],capture_output=True,timeout=20,creationflags=subprocess.CREATE_NO_WINDOW)
        (self.folder/'guards.stdout.bin').write_bytes(outcome.stdout)
        (self.folder/'guards.stderr.bin').write_bytes(outcome.stderr)
        self.assertEqual(outcome.returncode,0,outcome.stderr)
        self.assertIn(b'NETWORK_GUARDS=19',outcome.stdout)

    def test_network_restore_checks_full_image_and_default_five_commands(self):
        for good in (True,False):
            folder = self.folder/str(good)/'model-root/runs/smoke/normal'
            folder.mkdir(parents=True)
            digest = h.reference_capture.DEFERRED_NORMAL_SHA
            write(folder/'summary.json',dict(mode='protected-reference',firmware_sha256=digest if good else '0'*64,
                protocol_passed=True,commands_sent=5,commands_passed=5,commands_failed=0,flash_completed=False))
            write(folder/'smoke_meta.json',dict(reset_before_capture=False,flash=False,status='protocol-completed'))
            backend = self.backend()
            calls = []
            def invoke(name, arguments, timeout):
                calls.append(name)
                self.assertEqual(arguments[arguments.index('-ExecutionPolicy')+1],'RemoteSigned')
                if name == 'network-normal-warm-smoke':
                    self.assertNotIn('-ResetBeforeCapture',arguments)
                    self.assertNotIn('-RequireBootBanner',arguments)
                    return 'smoke ok: '+str(folder)+'\n',''
                return '',''
            with patch.object(backend,'invoke',side_effect=invoke), patch.object(backend,'readback_image') as readback, \
                 patch.object(h,'ROOT',folder.parents[2]):
                if good:
                    self.assertTrue(backend.restore_metrics_normal('network')['normal_app_restored'])
                else:
                    with self.assertRaisesRegex(ValueError,'warm recovery failed'):
                        backend.restore_metrics_normal('network')
                self.assertEqual(readback.call_args.args[1],'normal-')
                self.assertEqual(hashlib.sha256(readback.call_args.args[0]).hexdigest().upper(),digest)
                self.assertEqual(calls,['network-normal-flash','network-normal-warm-smoke'])


def main():
    RUN.mkdir(parents=True)
    files = {Path(__file__).resolve(), ROOT/'scripts/test/run_mpu_hil.ps1'}
    files.update(Path(module.__file__).resolve() for module in tuple(sys.modules.values())
        if getattr(module,'__file__',None) and Path(module.__file__).resolve().is_relative_to(ROOT/'scripts')
        and Path(module.__file__).suffix == '.py')
    sources = {}
    for path in sorted(files):
        name, data = path.relative_to(ROOT).as_posix(), path.read_bytes()
        sources[name] = hashlib.sha256(data).hexdigest().upper()
        dest = RUN/'inputs'/name
        dest.parent.mkdir(parents=True,exist_ok=True)
        dest.write_bytes(data)
    output = io.StringIO()
    outcome = unittest.TextTestRunner(stream=output,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    (RUN/'tests.log').write_text(output.getvalue(),encoding='utf-8')
    print(output.getvalue(),end='')
    write(RUN/'result.json',dict(status='passed' if outcome.wasSuccessful() else 'failed',tests=outcome.testsRun,
        failures=len(outcome.failures),errors=len(outcome.errors),sources=sources,hardware_access=False,
        network_access=False,physical_calibration_verified=False,timing_performance_accepted=False))
    print('Artifacts:',RUN)
    return 0 if outcome.wasSuccessful() else 1


if __name__=='__main__':
    raise SystemExit(main())
