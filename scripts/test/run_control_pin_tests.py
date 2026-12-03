"""D459 controls: pure pad decoding and no-device Tcl/PowerShell models."""
import argparse
from copy import deepcopy
from datetime import datetime, timezone
import io
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tkinter
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import control_pin_observation as pins

RUN=ARGS=None
TOKEN='1'*32


def samples(stage):
    led,pwm=pins.STATES[stage]
    rows=[]
    for index in range(pins.SAMPLES):
        row={name:0 for name,_ in pins.READS}
        row.update(moder=0xA8000000|(1<<10)|(2<<16),afrh=1,ahb1enr=1,apb2enr=1,
            cr1=0x81,ccer=1,ccmr1=0x68,bdtr=1<<15,psc=83,arr=99,ccr1=pwm,cnt=index,
            odr=led<<5,idr=(led<<5)|((index%2 if pwm==50 else int(pwm==100))<<8),
            chip=0x10006431,dhcsr=0x10001)
        rows.append(row)
    return rows


def transcript(rows,token=TOKEN):
    return '\n'.join(['CONTROL_PAD_%s_%d_%s=%d' % (token,index,name,row[name])
        for index,row in enumerate(rows) for name,_ in pins.READS]+['CONTROL_PAD_'+token+'_DONE=ok'])


def fixture(rows):
    script='set cp_index -1\nset cp_reads {}\nset cp_output {}\n'
    for index,row in enumerate(rows):
        for name,address in pins.READS:
            script+='set cp_model(%d,%d) %d\n' % (index,address,row[name])
    script+=r'''
proc read_memory {address width count} {
    global cp_index cp_model cp_reads
    lappend cp_reads $address
    if {$width != 32 || $count != 1} {error {Non-fixed read}}
    set address [expr {$address+0}]
    set index [expr {$cp_index < 0 ? 0 : ($cp_index > 15 ? 15 : $cp_index)}]
    if {![info exists cp_model($index,$address)]} {error {Foreign read address}}
    return [list $cp_model($index,$address)]
}
proc echo {line} {
    global cp_output
    append cp_output "$line\n"
}
proc after {ms} {
    global cp_index
    incr cp_index
}
proc shutdown {} {}
'''
    # The first field access of each snapshot chooses its model row.
    script+='rename read_memory cp_original_read\nproc read_memory {address width count} {global cp_index; if {[expr {$address+0}] == 0x40020000 && $cp_index < 0} {set cp_index 0}; cp_original_read $address $width $count}\n'
    return script


class Tests(unittest.TestCase):
    def test_all_fixed_states_decode_physical_pad_fields(self):
        for stage in pins.STATES:
            result=pins.parse(transcript(samples(stage)),TOKEN,stage)
            self.assertTrue(result['digital_pad_observed'])
            self.assertFalse(result['optical_led_observed'])
            self.assertFalse(result['absolute_frequency_verified'])

    def test_odr_without_matching_idr_does_not_pass(self):
        data=samples('led-on');data[0]['idr']^=1<<5
        with self.assertRaises(ValueError): pins.parse(transcript(data),TOKEN,'led-on')
        for stage in ('baseline','pwm-full'):
            data=samples(stage);data[0]['idr']^=1<<8
            with self.assertRaises(ValueError): pins.parse(transcript(data),TOKEN,stage)

    def test_bad_route_timer_duty_debug_and_fault_refused(self):
        for key,value in (('moder',0),('afrh',0),('ccr1',101),('psc',84),('arr',100),
            ('ccer',0),('ccmr1',0),('bdtr',0),('dhcsr',0x20001),('freeze1',1),('cfsr',1),('chip',0)):
            data=samples('pwm-half');data[0][key]=value
            with self.subTest(key=key),self.assertRaises(ValueError): pins.parse(transcript(data),TOKEN,'pwm-half')

    def test_pwm_half_requires_both_observed_pad_levels(self):
        for level in (0,1):
            data=samples('pwm-half')
            for row in data: row['idr']=level<<8
            with self.assertRaises(ValueError): pins.parse(transcript(data),TOKEN,'pwm-half')

    def test_missing_duplicate_out_of_order_and_forged_tokens(self):
        raw=transcript(samples('baseline'));lines=raw.splitlines()
        for at in range(len(lines)):
            with self.assertRaises(ValueError): pins.parse('\n'.join(lines[:at]+lines[at+1:]),TOKEN,'baseline')
        for text in (raw+'\n'+raw,'\n'.join(reversed(lines)),raw.replace(TOKEN,'2'*32),raw+'\nCONTROL_PAD_FAKE=0'):
            with self.assertRaises(ValueError): pins.parse(text,TOKEN,'baseline')

    def test_generated_tcl_reads_only_and_native_guard_refuses_bad_chip(self):
        for stage in pins.STATES:
            interp=tkinter.Tcl();interp.eval(fixture(samples(stage)))
            script=pins.snapshot_script(TOKEN)
            interp.eval(script)
            pins.parse(interp.eval('set cp_output'),TOKEN,stage)
            for command in ('halt','resume','reset','mww','mmw','write_memory'):
                self.assertNotIn('\n'+command+' ',script)
        rows=samples('baseline')
        for row in rows: row['chip']=0
        interp=tkinter.Tcl();interp.eval(fixture(rows))
        with self.assertRaises(tkinter.TclError): interp.eval(pins.snapshot_script(TOKEN))
        self.assertNotIn(str(0x40020010),interp.eval('set cp_reads'))

    def test_real_offline_source_gate_without_device(self):
        folder=RUN/self._testMethodName;folder.mkdir()
        args=SimpleNamespace(**vars(ARGS),probe=pins.PROBE,port='COM6',clock_fixture=False,
            clock_reference=False,metrics=False,read_latency_diagnostic=False,normal_build_meta=None,
            budget_evidence=None,metrics_load='none',boundary='none',timing_protocol='full-v1')
        backend=pins.Backend(args,folder);backend.preflight()
        self.assertFalse(backend.hardware_access)
        self.assertEqual(backend.plan['firmware_sha256'],json.loads(ARGS.build_meta.read_text('utf-8-sig'))['firmware_sha256'])
        with self.assertRaises(ValueError): backend.flash()
        with self.assertRaises(ValueError): backend.reset()

    def test_native_jim_without_interface_or_target(self):
        folder=RUN/self._testMethodName;folder.mkdir()
        script='noinit\ngdb_port disabled\ntelnet_port disabled\ntcl_port disabled\nrename shutdown cp_native_shutdown\n'
        script+=fixture(samples('pwm-half'))+pins.snapshot_script(TOKEN)
        script+='\nputs NATIVE_BEGIN\nputs $cp_output\nputs NATIVE_END\ncp_native_shutdown\n'
        path=folder/'synthetic-only.tcl';path.write_text(script,encoding='ascii')
        child=subprocess.run([str(ARGS.openocd),'-f',str(path)],capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
        (folder/'stdout.log').write_bytes(child.stdout);(folder/'stderr.log').write_bytes(child.stderr)
        self.assertEqual(child.returncode,0,(child.stdout+child.stderr).decode('utf-8',errors='replace'))
        raw=(child.stdout+b'\n'+child.stderr).decode('ascii').replace('\r\n','\n')
        pins.parse(raw.split('NATIVE_BEGIN\n',1)[1].split('NATIVE_END',1)[0],TOKEN,'pwm-half')

    def test_flash_readback_uses_complete_loads_and_refuses_changed_bytes(self):
        for changed in (False,True):
            folder=RUN/self._testMethodName/str(changed);folder.mkdir(parents=True)
            args=SimpleNamespace(**vars(ARGS),probe=pins.PROBE,port='COM6',clock_fixture=False,
                clock_reference=False,metrics=False,read_latency_diagnostic=False,normal_build_meta=None,
                budget_evidence=None,metrics_load='none',boundary='none',timing_protocol='full-v1')
            backend=pins.Backend(args,folder);backend.preflight()
            span,loads=pins.common.flash_geometry(backend.data)
            def invoke(name,command,timeout):
                script=(folder/'read-only.tcl').read_text(encoding='ascii')
                for forbidden in ('halt','resume','reset','mww','mmw','write_memory'):
                    self.assertNotIn('\n'+forbidden+' ',script)
                self.assertNotIn('dump_image',script)
                self.assertIn('read_memory $address 32 $count',script)
                self.assertIn('if {$count > 64} {set count 64}',script)
                raw=bytearray(b'\xff'*span)
                for address,blob in loads: raw[address-0x08000000:address-0x08000000+len(blob)]=blob
                if changed: raw[loads[-1][0]-0x08000000+len(loads[-1][1])-1]^=1
                token=re.search(r'CONTROL_FLASH_([0-9a-f]{32})_DONE',script)[1]
                lines=[]
                for offset in range(0,span,256):
                    words=struct.unpack('<'+'I'*(len(raw[offset:offset+256])//4),raw[offset:offset+256])
                    lines.append('CONTROL_FLASH_%s_%08X=%s'%(token,0x08000000+offset,' '.join(str(word) for word in words)))
                lines.append('CONTROL_FLASH_'+token+'_DONE')
                text='\n'.join(lines)
                for bad in (text.replace(lines[0]+'\n',''),text+'\n'+lines[0],text.replace(token,'2'*32),
                            text.replace(lines[0],lines[1]),text.replace(lines[-1],'')):
                    with self.assertRaises(ValueError): pins.parse_flash(bad,token,backend.data)
                return text,''
            with patch.object(backend,'invoke',side_effect=invoke):
                if changed:
                    with self.assertRaises(ValueError): backend.capture_stage('flash-before')
                else:
                    result=backend.capture_stage('flash-before')
                    self.assertTrue(result['flash_readback_verified'])
                    self.assertEqual(result['compared_bytes'],pins.IMAGES[backend.plan['firmware_sha256']])
            self.assertFalse(backend.hardware_access)

    def test_native_flash_chunk_script_without_interface_or_target(self):
        folder=RUN/self._testMethodName;folder.mkdir()
        script='noinit\ngdb_port disabled\ntelnet_port disabled\ntcl_port disabled\nrename shutdown cp_native_shutdown\n'
        script+=fixture(samples('baseline'))
        script+='rename read_memory cp_guard_read\nproc read_memory {address width count} {\n'
        script+='if {$address >= 0x08000000 && $address < 0x08000204 && $width == 32 && $count >= 1 && $count <= 64} {return [lrepeat $count 4294967295]}\n'
        script+='return [cp_guard_read $address $width $count]\n}\n'
        script+=pins.flash_script(TOKEN,516)
        script+='\nputs NATIVE_BEGIN\nputs $cp_output\nputs NATIVE_END\ncp_native_shutdown\n'
        path=folder/'synthetic-only.tcl';path.write_text(script,encoding='ascii')
        child=subprocess.run([str(ARGS.openocd),'-f',str(path)],capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
        (folder/'stdout.log').write_bytes(child.stdout);(folder/'stderr.log').write_bytes(child.stderr)
        self.assertEqual(child.returncode,0,(child.stdout+child.stderr).decode('utf-8',errors='replace'))
        raw=(child.stdout+b'\n'+child.stderr).decode('ascii').replace('\r\n','\n')
        lines=raw.split('NATIVE_BEGIN\n',1)[1].split('NATIVE_END',1)[0].strip().splitlines()
        self.assertEqual(len(lines),4)
        self.assertEqual([len(line.split('=',1)[1].split()) for line in lines[:-1]],[64,64,1])
        self.assertEqual(lines[-1],'CONTROL_FLASH_'+TOKEN+'_DONE')

    def test_paused_flash_reuses_existing_reader_and_does_not_fallback(self):
        for failed in (False,True):
            folder=RUN/self._testMethodName/str(failed);folder.mkdir(parents=True)
            args=SimpleNamespace(**vars(ARGS),probe=pins.PROBE,port='COM6',paused_flash=True,
                clock_fixture=False,clock_reference=False,metrics=False,read_latency_diagnostic=False,
                normal_build_meta=None,budget_evidence=None,metrics_load='none',boundary='none',timing_protocol='full-v1')
            backend=pins.Backend(args,folder);backend.preflight()
            self.assertEqual(backend.plan['fixture_protocol'],'reference-control-pads-paused-flash-v1')
            def capture(data,prefix):
                self.assertEqual(data,backend.data);self.assertEqual(prefix,'')
                if failed:raise ValueError('Restoration not confirmed')
                pins.common.write_json(folder/'flash-comparison.json',{'compared_bytes':pins.IMAGES[backend.plan['firmware_sha256']]})
            with patch.object(backend,'readback_image',side_effect=capture) as reader,patch.object(backend,'invoke') as native:
                if failed:
                    with self.assertRaises(ValueError):backend.capture_stage('flash-before')
                else:
                    result=backend.capture_stage('flash-before')
                    self.assertTrue(result['halt_requested'] and result['debug_state_restored'])
                reader.assert_called_once();native.assert_not_called()
            self.assertFalse(backend.hardware_access)

    def test_formal_cli_rejects_orphaned_and_wrong_modes(self):
        base=[str(ARGS.powershell),'-NoProfile','-ExecutionPolicy','RemoteSigned','-File',
            str(ROOT/'scripts/test/run_app_smoke.ps1'),'-Board','f411-nucleo','-Port','COM6']
        for index,extra in enumerate((['-ControlPython','unused'],['-ControlPausedFlash'],['-ControlEndpointsOnly'],
            ['-ControlPinValidation','-ControlEndpointsOnly'],['-ControlPinValidation'],
            ['-ControlPinValidation','-Mode','app'],['-ControlPinValidation','-Flash'])):
            child=subprocess.run(base+extra,capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
            (RUN/('guard-%d.stdout.log'%index)).write_bytes(child.stdout)
            (RUN/('guard-%d.stderr.log'%index)).write_bytes(child.stderr)
            self.assertNotEqual(child.returncode,0)
            self.assertIn('CONTROL_PINS:',(child.stdout+child.stderr).decode('utf-8',errors='replace'))

    def test_default_reply_functions_and_basic_command_asts_are_unchanged(self):
        folder=RUN/self._testMethodName;folder.mkdir()
        script=r'''
param($Before,$Current)
$ErrorActionPreference='Stop'
$old=[Management.Automation.Language.Parser]::ParseFile($Before,[ref]$null,[ref]$null)
$new=[Management.Automation.Language.Parser]::ParseFile($Current,[ref]$null,[ref]$null)
foreach($name in @('Read-LineWithDeadline','Normalize-Line','Send-ExpectLine')) {
    $a=$old.FindAll({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq $name},$true)
    $b=$new.FindAll({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq $name},$true)
    if($a.Count -ne 1 -or $b.Count -ne 1 -or $a[0].Extent.Text -cne $b[0].Extent.Text){throw 'Default reply function changed'}
}
$a=@($old.FindAll({param($n) $n -is [Management.Automation.Language.CommandAst] -and $n.GetCommandName() -eq 'Send-ExpectLine'},$true)|ForEach-Object {$_.Extent.Text})
$b=@($new.FindAll({param($n) $n -is [Management.Automation.Language.CommandAst] -and $n.GetCommandName() -eq 'Send-ExpectLine'},$true)|ForEach-Object {$_.Extent.Text})
if(($a -join "`n") -cne ($b -join "`n")){throw 'Default commands changed'}
Write-Output 'DEFAULT_REPLY_AST_UNCHANGED'
'''
        path=folder/'ast.ps1';path.write_text(script,encoding='utf-8')
        child=subprocess.run([str(ARGS.powershell),'-NoProfile','-ExecutionPolicy','RemoteSigned','-File',str(path),
            str(ROOT/'runs/mpu-control-pads-admission/20261113-v1/before/scripts/test/run_app_smoke.ps1'),
            str(ROOT/'scripts/test/run_app_smoke.ps1')],capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
        (folder/'stdout.log').write_bytes(child.stdout);(folder/'stderr.log').write_bytes(child.stderr)
        self.assertEqual(child.returncode,0,(child.stdout+child.stderr).decode('utf-8',errors='replace'))

    def test_ps_reply_cases_and_failure_stop_without_serial(self):
        cases=((False,False,'',''),(False,False,'pwm-full',''),(True,False,'',''),
            (True,False,'pwm-full',''),(True,False,'','flash-before'),(True,True,'',''),
            (True,True,'pwm-full',''),(True,True,'','flash-before'),(True,True,'','flash-after'))
        old='D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303'
        new='3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92'
        cases=tuple((*case,old,old,'','') for case in cases)+(
            (False,False,'','',old,new,'','flash-after'),
            (False,False,'','',old,old,new,'flash-before'),
            (False,False,'','',new,new,new,''))
        for index,(paused,endpoints,failed,no_restore,before,after,expected,binding_failure) in enumerate(cases):
            folder=RUN/self._testMethodName/str(index);folder.mkdir(parents=True)
            script=r'''
param($Root,$Out)
$ErrorActionPreference='Stop'; Set-StrictMode -Version Latest
. "$Root/scripts/lib/app_framing.ps1"
. "$Root/scripts/lib/app_control_pins.ps1"
$script:written=[Collections.Generic.List[string]]::new()
$script:replies=[Collections.Generic.Queue[string]]::new()
function Write-AppSerialCommand {param($Serial,$Path,$Command,$Mode)
    $script:written.Add($Command)
    $script:replies.Enqueue($(if($Command -ceq 'PWM 101'){'ERR pwm'}elseif($Command -ceq 'LED BLINK'){'ERR led'}else{'OK'}))
}
function Read-AppSerialLine {param($Serial,$Path) $script:replies.Dequeue()}
function Read-ControlModel {
    & "$Root/scripts/test/fixtures/control_pin_reader.ps1" @args
    if($global:LASTEXITCODE -ne 0){return}
    $stage=$args[[Array]::IndexOf($args,'--stage')+1]
    if(!$stage.StartsWith('flash-')){return}
    $path=Join-Path $args[[Array]::IndexOf($args,'--output')+1] 'result.json'
    $receipt=Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
    $sha=if($stage -ceq 'flash-before'){$env:CP_BEFORE}else{$env:CP_AFTER}
    $receipt.observation.firmware_sha256=$sha
    $receipt.observation.compared_bytes=if($sha -ceq '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92'){123592}else{124160}
    $receipt | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $path -Encoding UTF8
}
$binding=@{}
if($env:CP_EXPECTED){$binding.ExpectedFirmwareSha256=$env:CP_EXPECTED}
$serial=[pscustomobject]@{ReadTimeout=3000}
$failed=$false
try {
    $result=Invoke-AppControlPinValidation -Serial $serial -OutputDir $Out -WireLog unused -BuildMeta unused `
        -OpenOcd unused -OpenOcdScripts unused -Python Read-ControlModel -Probe unused -Port unused @binding `
        -PausedFlash:($env:CORTEXOS_CONTROL_MODEL_PAUSED -ceq 'yes') -EndpointsOnly:($env:CORTEXOS_CONTROL_MODEL_ENDPOINTS -ceq 'yes')
} catch {$failed=$true}
@{failed=$failed;written=@($script:written);timeout=$serial.ReadTimeout;hardware_operations=0} |
    ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$Out/model.json" -Encoding UTF8
'''
            path=folder/'model.ps1';path.write_text(script,encoding='utf-8')
            child=subprocess.run([str(ARGS.powershell),'-NoProfile','-ExecutionPolicy','RemoteSigned','-File',str(path),str(ROOT),str(folder)],
                capture_output=True,timeout=25,creationflags=subprocess.CREATE_NO_WINDOW,
                env={**os.environ,'CORTEXOS_CONTROL_MODEL_ROOT':str(folder),'CORTEXOS_CONTROL_MODEL_FAIL':failed,
                    'CP_BEFORE':before,'CP_AFTER':after,'CP_EXPECTED':expected,
                    'CORTEXOS_CONTROL_MODEL_PAUSED':'yes' if paused else 'no','CORTEXOS_CONTROL_MODEL_NO_RESTORE':no_restore,
                    'CORTEXOS_CONTROL_MODEL_ENDPOINTS':'yes' if endpoints else 'no'})
            (folder/'stdout.log').write_bytes(child.stdout);(folder/'stderr.log').write_bytes(child.stderr)
            self.assertEqual(child.returncode,0,(child.stdout+child.stderr).decode('utf-8',errors='replace'))
            data=json.loads((folder/'model.json').read_text(encoding='utf-8-sig'))
            result=json.loads((folder/'control-pins-result.json').read_text(encoding='utf-8-sig'))
            self.assertEqual(data['timeout'],3000)
            self.assertEqual(data['failed'],bool(failed or no_restore or binding_failure))
            self.assertEqual(result['passed'],not bool(failed or no_restore or binding_failure))
            if binding_failure:
                self.assertEqual(result['error'],'CONTROL_PINS: Complete ordinary image readback required')
            expected_commands=0 if 'flash-before' in (no_restore,binding_failure) else (2 if endpoints else 6) if failed else 5 if endpoints else 9
            self.assertEqual(len(data['written']),expected_commands)
            self.assertEqual(result['halt_requested'],paused)
            self.assertFalse(result['pad_sampling_halt_requested'])
            passed=not bool(failed or no_restore or binding_failure)
            self.assertEqual(result['full_suite_passed'],passed and not endpoints)
            self.assertEqual(result['endpoint_controls_passed'],passed and endpoints)
            self.assertEqual(result['coverage'],'remaining-endpoints-v1' if endpoints else 'full-eight-states-v1')
            plan=json.loads((folder/'control-pins-plan.json').read_text(encoding='utf-8-sig'))
            self.assertEqual([case['id'] for case in plan],
                ['pwm-full','pwm-invalid','led-invalid','safe'] if endpoints else list(pins.STATES))
            if endpoints:self.assertEqual(plan[0]['commands'],[['LED OFF','OK'],['PWM 100','OK']])


def main():
    global RUN,ARGS
    parser=argparse.ArgumentParser(description=__doc__)
    for key in ('build-meta','openocd','openocd-scripts','probe-rs','powershell'): parser.add_argument('--'+key,type=Path,required=True)
    parser.add_argument('--output-dir',type=Path)
    ARGS=parser.parse_args();ARGS.build_meta=ARGS.build_meta.resolve()
    RUN=ARGS.output_dir.resolve() if ARGS.output_dir else ROOT/'runs/control-pin-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    RUN.mkdir(parents=True)
    output=io.StringIO()
    result=unittest.TextTestRunner(stream=output,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    paths={Path(__file__),ROOT/'scripts/test/fixtures/control_pin_reader.ps1'}
    paths.update(Path(m.__file__) for m in tuple(sys.modules.values()) if getattr(m,'__file__',None)
        and Path(m.__file__).resolve().is_relative_to(ROOT/'scripts') and Path(m.__file__).suffix=='.py')
    paths.update(ROOT/name for name in ('scripts/lib/app_control_pins.ps1','scripts/lib/app_framing.ps1','scripts/lib/app_serial.ps1','scripts/test/run_app_smoke.ps1'))
    inputs={str(path.resolve()):pins.common.image.sha(path.read_bytes()) for path in paths}
    for path in paths:
        target=RUN/'inputs'/path.resolve().relative_to(ROOT);target.parent.mkdir(parents=True,exist_ok=True);target.write_bytes(path.read_bytes())
    (RUN/'tests.log').write_text(output.getvalue(),encoding='utf-8')
    (RUN/'result.json').write_text(json.dumps(dict(status='passed' if result.wasSuccessful() else 'failed',
        tests=result.testsRun,failures=len(result.failures),errors=len(result.errors),inputs=inputs,
        hardware_access=False,new_cpu_executions=0,complete_goal=False),indent=2),encoding='utf-8')
    print(output.getvalue());print('Artifacts:',RUN)
    return int(not result.wasSuccessful())


if __name__=='__main__': raise SystemExit(main())
