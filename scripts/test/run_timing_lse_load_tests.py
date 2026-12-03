"""Offline ownership, restoration and formal-entry controls; no target access."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import Mock,patch

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_transaction as tx
import timing_lse_metrics_hil as hil
import timing_lse_window as capture


def before(power=False):
    q={name:0 for name in tx.KEYS}
    q.update(cfgr=0x100a,dck=0,pll=654387720,cr=0x03000083,
             enable=0x20001|(tx.PWR if power else 0),sleep=0xffffffff,
             tick=123456,pwr=0x8000 if power else 0,dhcsr=0x01000001)
    return q


def owned():
    q=before();q.update(enable=q['enable']|tx.PWR|tx.TIMER,pwr=0x8100,bdcr=3)
    q.update({'t_'+n:value for n,value in tx.CONFIG.items()})
    return q


def packet():
    lines=['LSE_WINDOW_BEGIN|2|129|8','LSE_WINDOW_ARMED']
    lines.extend(f'LSE_WINDOW_SAMPLE|{i}|16|{1000+i*20800}|0' for i in range(129))
    return '\n'.join(lines+['LSE_WINDOW_END|OK|NONE|129|129|1']).encode('ascii')


def mock_source(q,hexadecimal=True):
    values={tx.REGISTERS[n]:q[n] for n in tx.REGISTERS}
    values.update({address:0 for address in tx.TIM5.values()});values[0x40007000]=0x8000
    values[0x40000c2c]=0xffffffff
    text=f'set return_hex {int(hexadecimal)}\nset mem [dict create]\nset writes {{}}\n'
    text+='\n'.join(f'dict set mem {a} {v}' for a,v in values.items())+'\n'
    text+=r'''
proc read_memory {address width count} {
    global mem return_hex
    if {$width != 32 || $count != 1} {error MOCK_WIDTH}
    set address [format %u $address]
    if {![dict exists $mem $address]} {error MOCK_READ_ADDRESS}
    if {$return_hex} {return [list [format 0x%08x [dict get $mem $address]]]}
    return [list [dict get $mem $address]]
}
proc mww {address value} {
    global mem writes stop_failure
    set address [format %u $address]
    if {$address ni {1073887296 1073887264 1073887344 1073770496
        1073744896 1073744900 1073744904 1073744908 1073744912
        1073744916 1073744920 1073744924 1073744928 1073744932
        1073744936 1073744940 1073744976}} {error MOCK_WRITE_ADDRESS}
    lappend writes [list $address $value]
    if {$address == 0x40023870} {
        if {([dict get $mem 1073770496] & 256) == 0} {error MOCK_BACKUP_LOCKED}
        if {$value == 1} {set value 3}
        if {$value == 0 && $stop_failure} {set value 2}
    }
    if {$address == 0x40023820 && ($value & 8) != 0} {
        foreach timer {1073744896 1073744900 1073744904 1073744908 1073744912
            1073744916 1073744920 1073744924 1073744928 1073744932
            1073744936 1073744940 1073744976} {dict set mem $timer 0}
        dict set mem 1073744940 4294967295
    }
    dict set mem $address $value
}
'''
    return text


class Tests(unittest.TestCase):
    def test_fixed_query_and_before_ownership(self):
        q=before();word=dict(boot=[2,84_000_000,84_000_000,q['cfgr'],q['dck'],q['pll'],q['cr']])
        tx.validate_before(q,word)
        encoded=' '.join(str(q[n]) for n in tx.KEYS).encode('ascii')
        self.assertEqual(tx.parse_query(encoded),q)
        for changed in [encoded+b' 0',encoded.rsplit(b' ',1)[0],b'not-a-register']:
            with self.assertRaises(ValueError):tx.parse_query(changed)

    def test_refuses_busy_clock_fault_freeze_and_shape(self):
        q=before();word=dict(boot=[2,84_000_000,84_000_000,q['cfgr'],q['dck'],q['pll'],q['cr']])
        for key,value in [('enable',q['enable']|8),('reset',4),('sleep',0),('bdcr',1),
            ('freeze',8),('dhcsr',1<<17),('dhcsr',1<<19),('cfsr',1),('hfsr',1),('cfgr',0x140a)]:
            changed=copy.deepcopy(q);changed[key]=value
            with self.subTest(key=key),self.assertRaises(ValueError):tx.validate_before(changed,word)
        changed=copy.deepcopy(q);changed.pop('pwr')
        with self.assertRaises(ValueError):tx.words(changed)

    def test_owned_configuration_has_no_irq_dma_or_extra_channel(self):
        tx.validate_owned(owned(),before(),0x8000,timer=True)
        for key,value in [('t_dier',1),('t_ccer',1),('t_psc',1),('t_remap',64),('t_cr1',0),('bdcr',1),('enable',0)]:
            changed=owned();changed[key]=value
            with self.subTest(key=key),self.assertRaises(ValueError):tx.validate_owned(changed,before(),0x8000,timer=True)

    def test_cleanup_requires_explicit_owned_stages(self):
        for flags in [(False,False,False),(True,False,True),(1,True,True)]:
            with self.subTest(flags=flags),self.assertRaises(ValueError):
                tx.cleanup_script(before(),0x8000,123456,power_attempted=flags[0],lse_attempted=flags[1],timer_attempted=flags[2])

    def test_real_interpreter_ownership_and_restoration(self):
        cases=('normal','decimal','power-enabled','power-only','lse-only','partial-timer',
            'foreign-gate','foreign-power','foreign-timer','foreign-clock','reset','epoch','stop-failure')
        for scenario in cases:
            with self.subTest(scenario=scenario):
                q=before(power=scenario=='power-enabled');pwr=0x8000
                lse=scenario!='power-only';timer=scenario not in ('power-only','lse-only')
                text=mock_source(q,hexadecimal=scenario!='decimal')+f'\nset stop_failure {int(scenario=="stop-failure")}\n'
                text+=tx.power_script(q)+'\n'
                if lse:text+=tx.enable_script(q,pwr,123456)+'\n'
                if timer:text+=tx.configure_script(q,pwr,123456)+'\n'
                mutations={
                    'partial-timer':f'dict set mem {tx.TIM5["cr1"]} 0',
                    'foreign-gate':f'dict set mem {tx.REGISTERS["enable"]} {q["enable"]|tx.PWR|8|0x40000}',
                    'foreign-power':'dict set mem 1073770496 33025',
                    'foreign-timer':f'dict set mem {tx.TIM5["dier"]} 1',
                    'foreign-clock':f'dict set mem {tx.REGISTERS["cfgr"]} 5130',
                    'reset':f'dict set mem {tx.REGISTERS["dhcsr"]} {1<<25}',
                    'epoch':f'dict set mem {tx.REGISTERS["tick"]} 1'}
                if scenario in mutations:text+=mutations[scenario]+'\n'
                text+='set writes_before [llength $writes]\nset cleanup_code [catch {\n'
                text+=tx.cleanup_script(q,pwr,123456,power_attempted=True,lse_attempted=lse,timer_attempted=timer)
                text+='} cleanup_message]\necho CLEANUP_CODE=$cleanup_code\necho CLEANUP_MESSAGE=$cleanup_message\necho WRITE_DELTA=[expr {[llength $writes]-$writes_before}]\necho FINAL_PWR=[dict get $mem 1073770496]\nshutdown\n'
                path=OUT/(scenario+'.tcl');path.write_text(text,encoding='ascii')
                command=[str(OPENOCD),'-c','gdb_port disabled','-c','tcl_port disabled','-c','telnet_port disabled','-f',str(path)]
                with (OUT/(scenario+'.stdout.log')).open('xb') as out,(OUT/(scenario+'.stderr.log')).open('xb') as err:
                    child=subprocess.run(command,stdout=out,stderr=err,timeout=10,cwd=ROOT)
                raw=(OUT/(scenario+'.stdout.log')).read_text(encoding='utf-8')+'\n'+(OUT/(scenario+'.stderr.log')).read_text(encoding='utf-8')
                self.assertEqual(child.returncode,0,raw)
                good=scenario in ('normal','decimal','power-enabled','power-only','lse-only','partial-timer')
                self.assertIn('CLEANUP_CODE='+str(int(not good)),raw)
                if good:
                    self.assertEqual(raw.count('LSE_FIELDS_RESTORED'),1,raw)
                    self.assertIn('FINAL_PWR=32768',raw)
                elif scenario!='stop-failure':self.assertIn('WRITE_DELTA=0',raw)

    def test_bundle_rejects_failed_or_cross_window_capture(self):
        for mode in ('valid','overcapture','cross-window'):
            with self.subTest(mode=mode):
                run=OUT/('bundle-'+mode);run.mkdir()
                args=argparse.Namespace();backend=hil.Backend(args,run)
                backend.before=before();backend.pwr_before=0x8000;backend.plan={}
                backend.snapshot=Mock(return_value=owned())
                raw=packet() if mode!='overcapture' else b'LSE_WINDOW_BEGIN|2|129|8\nLSE_WINDOW_ARMED\nLSE_WINDOW_FAULT|before|4112\nLSE_WINDOW_END|FAIL|OVERCAPTURE|0|1|1'
                backend.control=Mock();backend.control.call.return_value=raw
                header=dict(phase=2,end_lo=120000000,end_hi=0)
                after=dict(header,phase=4) if mode=='cross-window' else header
                reader=Mock();reader.read_metric.return_value=b'header'
                with patch.object(hil.h.metrics,'window',side_effect=[header,after]):
                    if mode=='valid':
                        backend.sample_reference(reader,Mock());self.assertEqual(len(backend.samples),1)
                        self.assertTrue(backend.samples[0]['same_workload_window_verified'])
                    else:
                        with self.assertRaises(ValueError):backend.sample_reference(reader,Mock())
                        self.assertFalse(backend.samples)
                self.assertEqual(backend.control.call.call_count,1)
                self.assertTrue((run/'lse-burst-0.raw').is_file())

    def test_load_reference_schedule_is_fixed_and_stops_at_drain(self):
        backend=Mock();load=hil.Load(backend,Mock(),Mock());load.started=0
        for t in (0,19,20):
            with patch.object(hil.time,'monotonic',return_value=t):load.observe_window(dict(phase=2))
        self.assertEqual(backend.sample_reference.call_count,2)
        with patch.object(hil.time,'monotonic',return_value=100):load.observe_window(dict(phase=3))
        self.assertEqual(backend.sample_reference.call_count,2)

    def test_unexplained_swd_disconnect_stops_without_a_second_connection(self):
        run=OUT/'link-stop';run.mkdir()
        (run/'observer.stderr.log').write_text('Error: JtagNoDeviceConnected\n',encoding='ascii')
        backend=hil.Backend(argparse.Namespace(),run);backend.power_attempted=True
        backend.invoke=Mock()
        with self.assertRaises(ValueError):backend.restore_fields()
        with self.assertRaises(ValueError):backend.restore_normal()
        backend.invoke.assert_not_called()

    def test_formal_entry_rejects_incomplete_or_mixed_modes_before_tools(self):
        for flags in ([],['-TimingMetrics'],['-TimingMetrics','-TimingMetricsLoad','none'],
                      ['-TimingMetrics','-TimingMetricsLoad','normal','-TimingProbe']):
            command=[POWERSHELL,'-NoProfile','-NonInteractive','-ExecutionPolicy','RemoteSigned','-File',
                str(ROOT/'scripts/test/run_mpu_hil.ps1'),'-BuildMeta','not-a-receipt','-Probe','not-a-probe',
                '-Port','not-a-port','-TimingLseLoad',*flags]
            value=subprocess.run(command,capture_output=True,timeout=10,cwd=ROOT)
            self.assertNotEqual(value.returncode,0)
            self.assertIn(b'TimingLseLoad requires exclusive',value.stderr)
            self.assertNotIn(b'Artifacts:',value.stdout)

    def test_restore_endpoint_logs_do_not_overwrite_initial_identity(self):
        run=OUT/'restore-logs';run.mkdir()
        (run/'probe-list.command.json').write_text('initial identity',encoding='ascii')
        args=argparse.Namespace(restore_meta=ROOT/hil.RESTORE)
        backend=hil.Backend(args,run)
        def identify():
            hil.h.write_json(backend.run/'probe-list.command.json',dict(stage='restore'))
            raise ValueError('end this offline trial before flashing')
        backend.identify=identify
        with self.assertRaises(ValueError):backend.restore_normal()
        self.assertEqual(backend.run,run)
        self.assertEqual((run/'probe-list.command.json').read_text(),'initial identity')
        self.assertTrue((run/'restore-endpoints/probe-list.command.json').is_file())


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',required=True,type=Path)
    parser.add_argument('--openocd',required=True,type=Path)
    args=parser.parse_args();OUT=args.output.resolve();OUT.relative_to(ROOT/'runs')
    OUT.mkdir(parents=True,exist_ok=False);OPENOCD=args.openocd.resolve()
    POWERSHELL='C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'
    assert hashlib.sha256(OPENOCD.read_bytes()).hexdigest().upper()=='8E0EFE3B28FBFC20D0148A1FDB007838A097B19D208FBC3065EEA0B2700DD17F'
    suite=unittest.defaultTestLoader.loadTestsFromTestCase(Tests)
    with (OUT/'tests.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(suite)
    inputs={p.relative_to(ROOT).as_posix():hashlib.sha256(p.read_bytes()).hexdigest().upper()
        for p in (Path(__file__).resolve(),ROOT/'scripts/lib/timing_lse_metrics_hil.py',
                  ROOT/'scripts/lib/timing_lse_transaction.py',ROOT/'scripts/lib/timing_lse_window.py',
                  ROOT/'scripts/test/run_mpu_hil.ps1')}
    with (OUT/'result.json').open('x',encoding='utf-8') as stream:
        json.dump(dict(passed=result.wasSuccessful(),tests=result.testsRun,failures=len(result.failures),
            errors=len(result.errors),inputs=inputs,hardware_access=False),stream,indent=2)
    print(json.dumps(dict(passed=result.wasSuccessful(),tests=result.testsRun,failures=len(result.failures),errors=len(result.errors))))
    raise SystemExit(0 if result.wasSuccessful() else 1)
