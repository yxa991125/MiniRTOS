"""Real role14 ELF bindings plus synthetic reset/stop/process checks; no devices."""
import argparse
from copy import deepcopy
from datetime import datetime
import io
import json
from pathlib import Path
import sys
import tempfile
from types import MethodType, SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import app_isolation_hil as old_hil
import app_isolation_observation as base
import reference_fault_hil as hil
import reference_fault_observation as observe
import timing_metrics_load_cases as guarded
from timing_calibration_image import sha
from run_app_isolation_observation_tests import snapshot, wire, Reader, VirtualTime
from run_app_isolation_hil_tests import Process


def disabled_snapshot(plan):
    result = snapshot(plan)
    result['trace'][plan['runtime']['trace']['indices']['task_creates']] = 4
    spec = plan['inspection']
    if spec['fault_case'] in ('stale-addresses','guard-stack'):
        w = result['record']
        w[3],w[4],w[16] = spec['valid_flags'],spec['exception'],spec['fault_pc'] or 0
        result['icsr'] = [spec['exception']]
        if spec['fault_case'] == 'guard-stack':
            w[8] = w[18] = spec['frame_sp']
        else:
            result['fault_address'] = [0xDEADBEE0,0xBAADF00C]
    if 'boundary_state' in spec:
        case=base.image.REFERENCE_CASES.index(spec['fault_case']);held=int(case in (8,9))
        w=result['record'];w[3]=spec['valid_flags'];w[4]=6;w[7]=spec['exc_return'];w[16]=spec['fault_pc'] or 0
        result['icsr']=[6];result['boundary']=[0x424E4431,case,0xF0,11,held,1,held,1]
        result['uart_clock']=[0 if case==10 else 1<<17]
        if spec['trusted_handler']:
            w[8]=0x2001F000;w[9]=0;w[18]=0
        if not spec['domain_known']:w[11:14]=[0,0,0]
    return result


def reset_snapshot(plan, index=0):
    result = disabled_snapshot(plan)
    result.update(record=[0]*19,cfsr=[0,0],enabled=[1],feeds=[80+index*22],tick=[20000+index*5500],
        icsr=[0],reset_reason=[plan['runtime']['reset_reason']['iwdg_value']])
    if 'boundary_state' in plan['inspection']:
        result.update(boundary=[0]*8,uart_clock=[1<<17])
    return result


def boot(plan, reason):
    vectors=plan['boot_vectors']
    return (f"boot ok (F411)\nreset={reason}\nMSP=0x2001fe30 PSP=0x00000000 VTOR=0x00000000\n"
        f"VEC PendSV=0x{vectors['pendsv']:08x} SysTick=0x{vectors['systick']:08x}\ncpu=84000000Hz\n").encode()


def serial(plan):
    raw=boot(plan,'software')+(b'' if plan['inspection'].get('console_disabled') else base.expected_fault_line(plan))
    if plan['inspection']['watchdog_policy']=='disabled': return raw
    raw+=(b'\n' if plan.get('boot_record_boundary') else b'')+boot(plan,'iwdg')
    for i in range(1,6):
        raw+=(f'health: uptime={i*5000}ms reset=iwdg wd=true feeds={i*20} live=5 hb=4 stale=0 stack_warn=0 '
              'rx=0 tx=2000 rxov=0 txov=0 rxerr=0 txerr=0 txrec=0 line_drop=0 cmd_drop=0 queue=0\r\n').encode()
        raw+=(f'health_sample: known={4 if i<3 else 5} unknown={1 if i<3 else 0} stale=0 oldest_age=2000ms steps=8 log_drop=0\r\n').encode()
    return raw


class Tests(unittest.TestCase):
    plans=[]
    def test_trusted_boundary_requires_publication_held_lock_return_and_real_clock_state(self):
        selected=[p for p in self.plans if 'boundary_state' in p['inspection']]
        self.assertEqual(len(selected),5)
        for plan in selected:
            if plan['inspection']['watchdog_policy']=='enabled':
                value=reset_snapshot(plan)
                bad=deepcopy(value);bad['boundary'][0]=1
                with self.assertRaises(ValueError):observe.validate_reset(bad,plan)
                continue
            good=disabled_snapshot(plan);base.validate(good,plan)
            for i in range(8):
                bad=deepcopy(good);bad['boundary'][i]^=1
                with self.subTest(case=plan['inspection']['fault_case'],word=i),self.assertRaises(ValueError):base.validate(bad,plan)
            bad=deepcopy(good);bad['uart_clock'][0]^=1<<17
            with self.assertRaises(ValueError):base.validate(bad,plan)
            bad=deepcopy(good);bad['record'][16]^=2
            with self.assertRaises(ValueError):base.validate(bad,plan)
            if plan['inspection'].get('console_disabled'):
                self.assertTrue(observe.validate_serial(serial(plan),plan)['fault_requires_ram_evidence'])
                with self.assertRaises(ValueError):observe.validate_serial(serial(plan)+base.expected_fault_line(plan),plan)
            clock=VirtualTime();reader=Reader([wire(good,plan)]*3,clock)
            self.assertGreaterEqual(base.collect(reader,plan,lambda row:None,clock.clock,clock.sleep)['conservative_pc_span_ns'],10_000_000_000)
    def test_actual_collector_quiet_drain_with_fake_serial_no_device(self):
        folder=self.artifacts/'quiet-drain';folder.mkdir()
        caller=SimpleNamespace(root=ROOT,artifacts=self.artifacts,plan={'profile':'quiet-drain'},tools=self.tools)
        caller.cli=MethodType(guarded.Tests.cli,caller)
        code="""
$global:FakeRun='FOLDER';$global:FakeToken='aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa'
function global:New-Object {
    if($args[0] -in @('IO.Ports.SerialPort','System.IO.Ports.SerialPort')) {
        $s=[pscustomobject]@{DtrEnable=$false;RtsEnable=$false;ReadTimeout=0;ReadBufferSize=0;IsOpen=$false}
        $s|Add-Member ScriptMethod Open {$this.IsOpen=$true;$global:FakeWatch=[Diagnostics.Stopwatch]::StartNew();$global:FakeArmAt=$null}
        $s|Add-Member ScriptProperty BytesToRead {
            if((Test-Path "$global:FakeRun/serial.ready.json") -and !(Test-Path "$global:FakeRun/serial.arm")) {
                [IO.File]::WriteAllText("$global:FakeRun/serial.arm",$global:FakeToken)
                $global:FakeArmAt=$global:FakeWatch.ElapsedMilliseconds
            }
            if($null -ne $global:FakeArmAt -and $global:FakeWatch.ElapsedMilliseconds-$global:FakeArmAt -ge 50 -and !(Test-Path "$global:FakeRun/serial.stop")) {
                [IO.File]::WriteAllText("$global:FakeRun/serial.stop",$global:FakeToken)
            }
            return 0
        }
        $s|Add-Member ScriptMethod Close {$this.IsOpen=$false}
        $s|Add-Member ScriptMethod Dispose {}
        return $s
    }
    Microsoft.PowerShell.Utility\\New-Object @args
}
& 'SCRIPT' -Port COM9999 -Baud 115200 -Run $global:FakeRun -Token $global:FakeToken
""".replace('FOLDER',str(folder)).replace('SCRIPT',str(ROOT/'scripts/lib/app_isolation_serial.ps1'))
        process,_=caller.cli('actual-powershell-quiet-drain',code,ROOT/'scripts/lib/app_isolation_serial.ps1')
        self.assertEqual(process.returncode,0,(process.stdout+process.stderr).decode(errors='replace'))
        result=json.loads((folder/'serial.result.json').read_text())
        self.assertTrue(result['armed'] and result['serial_closed'])
        self.assertEqual(result['bytes_capture'],0)
        self.assertGreaterEqual(result['elapsed_ticks']*1000//result['stopwatch_frequency'],400)
        self.assertTrue((folder/'serial.ready.json').exists())
    def test_all_actual_reference_plans_modes_and_snapshots(self):
        for plan in self.plans:
            enabled=plan['inspection']['watchdog_policy']=='enabled'
            value=reset_snapshot(plan) if enabled else disabled_snapshot(plan)
            decoded=base.decode(wire(value,plan),plan['runtime'])
            (observe.validate_reset if enabled else base.validate)(decoded,plan)
            self.assertTrue(observe.validate_serial(serial(plan),plan)['serial_verified'])
            self.assertEqual(plan['reference'],True)
            self.assertFalse(plan['hardware_access'] or plan['complete_goal'])
            with self.assertRaises(ValueError):
                (base.validate if enabled else observe.validate_reset)(decoded,plan)

    def test_disabled_stable_window_keeps_original_span_and_rejects_progress(self):
        plan=next(p for p in self.plans if p['inspection']['watchdog_policy']=='disabled')
        clock=VirtualTime(); good=disabled_snapshot(plan)
        reader=Reader([wire(good,plan)]*3,clock)
        result=base.collect(reader,plan,lambda r:None,clock.clock,clock.sleep,resolution_ns=100)
        self.assertGreaterEqual(result['conservative_pc_span_ns'],10_000_000_000)
        for key in ('tick','feeds','trace'):
            bad=deepcopy(good);bad[key][0]+=1
            clock=VirtualTime();reader=Reader([wire(good,plan),wire(bad,plan)],clock)
            with self.assertRaises(ValueError): base.collect(reader,plan,lambda r:None,clock.clock,clock.sleep)
            self.assertTrue(reader.failed)

    def test_diagnostic_boundary_records_reject_guessed_pc_addresses_wrong_raw_seeds_and_frame(self):
        selected=[p for p in self.plans if p['inspection']['fault_case'] in ('stale-addresses','guard-stack')
            and p['inspection']['watchdog_policy']=='disabled']
        self.assertEqual(len(selected),8)
        for plan in selected:
            good=disabled_snapshot(plan)
            for at in (3,4,5,8,14,15,16,18):
                bad=deepcopy(good);bad['record'][at]^=16
                with self.subTest(variant=plan['inspection']['variant'],word=at),self.assertRaises(ValueError):
                    base.validate(bad,plan)
            if plan['inspection']['fault_case']=='stale-addresses':
                nonseed=deepcopy(good);nonseed['fault_address']=[0x2001ffac,0x2001ffac]
                base.validate(nonseed,plan)
                other=deepcopy(good);other['fault_address']=[1,0xffffffff]
                base.validate(other,plan)
                for at in (0,1):
                    bad=deepcopy(good);bad['fault_address'][at]=0
                    with self.assertRaises(ValueError):base.validate(bad,plan)
            clock=VirtualTime();reader=Reader([wire(good,plan)]*3,clock)
            result=base.collect(reader,plan,lambda row:None,clock.clock,clock.sleep)
            self.assertGreaterEqual(result['conservative_pc_span_ns'],10_000_000_000)

    def test_reset_three_samples_need_iwdg_cause_clear_fault_and_feeding(self):
        plan=next(p for p in self.plans if p['inspection']['watchdog_policy']=='enabled')
        clock=VirtualTime();reader=Reader([wire(reset_snapshot(plan,i),plan) for i in range(3)],clock)
        result=observe.collect_reset(reader,plan,lambda r:None,clock.clock,clock.sleep,resolution_ns=100)
        self.assertGreaterEqual(result['conservative_pc_span_ns'],10_000_000_000)
        self.assertFalse(result['watchdog_reset_verified'])
        original=reset_snapshot(plan)
        for key,value in (('record',[1]+[0]*18),('cfsr',[0x82,0]),('enabled',[0]),('feeds',[0]),
            ('reset_reason',[plan['runtime']['reset_reason']['software_value']]),('mpu_type',[0,0]),
            ('debug_cr',[0,1]),('optcr',[0]),('dhcsr',[2]),('dhcsr',[1<<19]),('icsr',[4]),('rcc_csr',[1<<29])):
            bad=deepcopy(original);bad[key]=value
            with self.subTest(key=key,value=value),self.assertRaises(ValueError): observe.validate_reset(bad,plan)
        for key in original:
            bad=deepcopy(original);bad[key]=[True]
            with self.assertRaises(ValueError): observe.validate_reset(bad,plan)

    def test_reset_progress_clock_deadline_and_transport_fail_without_replay(self):
        plan=next(p for p in self.plans if p['inspection']['watchdog_policy']=='enabled')
        for case in ('no-feed-progress','no-tick-progress','new-reset','late','missing','transport'):
            values=[reset_snapshot(plan,i) for i in range(3)]
            if case=='no-feed-progress': values[1]['feeds']=values[0]['feeds']
            if case=='no-tick-progress': values[1]['tick']=values[0]['tick']
            if case=='new-reset': values[1]['dhcsr']=[1<<25]
            replies=[wire(v,plan) for v in values]
            if case=='missing': replies[0]=b'0'
            if case=='transport': replies[0]=OSError('injected link loss')
            clock=VirtualTime();reader=Reader(replies,clock,duration=1_000_000_000 if case=='late' else 10_000_000)
            with self.subTest(case=case),self.assertRaises((ValueError,OSError)):
                observe.collect_reset(reader,plan,lambda r:None,clock.clock,clock.sleep,resolution_ns=100)
            self.assertTrue(reader.failed)
            self.assertLessEqual(len(reader.calls),2)

    def test_serial_rejects_reset_confusion_missing_fault_bad_health_and_truncation(self):
        plan=deepcopy(next(p for p in self.plans if p['inspection']['watchdog_policy']=='enabled'))
        plan['boot_record_boundary']=True
        raw=serial(plan)
        marker=b'\n'+boot(plan,'iwdg')
        self.assertTrue(observe.validate_serial(raw,plan)['serial_verified'])
        with self.assertRaisesRegex(ValueError,'missing startup record boundary'):
            observe.validate_serial(raw.replace(marker,boot(plan,'iwdg')),plan)
        for boundary in (b'\n\n',b'\r\n'):
            with self.subTest(boundary=boundary),self.assertRaises(ValueError):
                observe.validate_serial(raw.replace(marker,boundary+boot(plan,'iwdg')),plan)
        for historical in (False,None):
            if historical is None:
                del plan['boot_record_boundary']
            else:
                plan['boot_record_boundary']=historical
            self.assertTrue(observe.validate_serial(serial(plan),plan)['serial_verified'])
            with self.assertRaises(ValueError):observe.validate_serial(raw,plan)
        for plan in self.plans[:2]:
            raw=serial(plan)
            broken=[raw[:-1],raw.replace(b'reset=software',b'reset=pin_reset'),raw+base.expected_fault_line(plan),
                raw.replace(base.expected_fault_line(plan),b''),raw.replace(b'cfsr=',b'cfsr=9'),raw+b'\x00']
            if plan['inspection']['watchdog_policy']=='enabled':
                broken += [raw.replace(b'reset=iwdg',b'reset=software'),raw.replace(b'wd=true',b'wd=false'),
                    raw.replace(b'log_drop=0',b'log_drop=1'),raw.replace(b'feeds=100',b'feeds=20'),
                    raw.replace(b'known=5 unknown=0',b'known=4 unknown=1'),raw+boot(plan,'iwdg')]
            for bad in broken:
                with self.assertRaises(ValueError): observe.validate_serial(bad,plan)
            self.assertEqual(observe.validate_serial(b'old partial output'+raw,plan)['pre_admission_bytes'],18)

    def test_backend_reuses_flash_reset_readback_and_owner_cleanup(self):
        self.assertIs(hil.Backend.flash,old_hil.Backend.flash)
        self.assertIs(hil.Backend.reset,old_hil.Backend.reset)
        self.assertIs(hil.Backend.readback,old_hil.Backend.readback)
        for plan in self.plans[:2]:
            with tempfile.TemporaryDirectory(dir=self.artifacts) as temporary:
                folder=Path(temporary)
                backend=SimpleNamespace(run=folder,pins={},process_tree_unknown=False,plan=plan,
                    args=SimpleNamespace(powershell='not-executed',port='COM6'),board={'baud':115200},validate_serial=observe.validate_serial)
                class FakeProcess(Process):
                    def wait(self,timeout):
                        code=super().wait(timeout)
                        raw=serial(plan)
                        (folder/'serial.capture.bin').write_bytes(raw)
                        path=folder/'serial.result.json';value=json.loads(path.read_text());value['bytes_capture']=len(raw);path.write_text(json.dumps(value))
                        return code
                collector=old_hil.SerialCollector(backend)
                with patch.object(old_hil.subprocess,'Popen',side_effect=lambda argv,**kw:FakeProcess(argv,folder,plan)):
                    collector.start();collector.arm();result=collector.close()
                self.assertTrue(result['serial_verified'])
                self.assertFalse(backend.process_tree_unknown)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--build-matrix',type=Path,required=True)
    for name in ('powershell','openocd','openocd-scripts','probe-rs'):
        parser.add_argument('--'+name,type=Path,required=True)
    args=parser.parse_args()
    run=ROOT/'runs/reference-fault-hil-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6]);run.mkdir(parents=True)
    plans,inputs,checks,error=[],{},[],None
    try:
        matrix=json.loads(args.build_matrix.read_text(encoding='utf-8-sig'))
        selected=[r for r in matrix if r['mode']=='reference-fault-probe' and r['profile']=='release']
        assert len(selected)==69
        # Put the policy pair first for the process/serial negative controls.
        selected.sort(key=lambda r:(r['actor']!='command' or r['fault_case']!='kernel',r['watchdog_policy'],r['directory']))
        for row in selected:
            meta=ROOT/'runs/build'/row['directory']/'build_meta.json'
            plan=observe.prepare(meta,ROOT);plans.append(plan);inputs.update(plan['inputs'])
        Tests.plans=plans;Tests.artifacts=run;Tests.tools=SimpleNamespace(powershell=args.powershell)
        stream=io.StringIO();result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
        (run/'tests.log').write_text(stream.getvalue(),encoding='utf-8');print(stream.getvalue())
        assert result.wasSuccessful()
        for plan,row in zip(plans,selected):
            if row['actor']!='command' or row['fault_case']!='kernel': continue
            with tempfile.TemporaryDirectory(dir=run) as temporary:
                tools=SimpleNamespace(**vars(args),build_meta=(ROOT/'runs/build'/row['directory']/'build_meta.json'),
                    probe='0483:374b:02290191523200213638414B',port='COM6')
                backend=hil.Backend(tools,Path(temporary));backend.preflight()
                assert not backend.hardware_access and backend.plan['reference'] is True
                checks.append('actual-preflight-'+row['watchdog_policy'])
        caller=SimpleNamespace(root=ROOT,artifacts=run,plan={'profile':'reference-fault-hil'},tools=SimpleNamespace(powershell=args.powershell))
        caller.cli=MethodType(guarded.Tests.cli,caller)
        first=ROOT/'runs/build'/selected[0]['directory']/'build_meta.json'
        for switch in ('-AppIsolationProbe','-TimingMetrics','-TimingProbe','-ReferenceReadDiagnostic'):
            code=f"& '{ROOT/'scripts/test/run_mpu_hil.ps1'}' -BuildMeta '{first}' -Port OFFLINE_FORBIDDEN -Probe OFFLINE_FORBIDDEN -ConfirmF411 -MotionDisconnected -ReferenceFaultProbe {switch}"
            process,_=caller.cli(switch[1:],code,ROOT/'scripts/test/run_mpu_hil.ps1')
            text=(process.stdout+process.stderr).decode('utf-8-sig',errors='replace')
            assert process.returncode!=0 and 'ReferenceFaultProbe cannot be combined' in text and 'UNEXPECTED_' not in text
            checks.append('exclusive-'+switch)
        for path in (Path(__file__),args.build_matrix.resolve(),Path(observe.__file__),Path(hil.__file__),
            Path(base.__file__),Path(old_hil.__file__),ROOT/'scripts/lib/app_isolation_serial.ps1',ROOT/'scripts/test/run_mpu_hil.ps1'):
            inputs[path.relative_to(ROOT).as_posix()]=sha(path.read_bytes())
    except Exception as failure:
        error=repr(failure)
    finally:
        output=dict(status='passed' if error is None else 'failed',error=error,unit_tests=9,checks=checks,actual_plans=len(plans),inputs=inputs,
            hardware_access=False,watchdog_reset_verified=False,stable_stop_verified=False,complete_goal=False)
        (run/'result.json').write_text(json.dumps(output,indent=2),encoding='utf-8')
        print(json.dumps({k:v for k,v in output.items() if k!='inputs'}));print('Artifacts:',run)
    return 1 if error else 0


if __name__=='__main__': raise SystemExit(main())
