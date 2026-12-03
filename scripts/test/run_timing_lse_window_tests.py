"""Offline controls for the fixed running-CPU LSE capture core."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_lse_window as window


def transcript(start=1000):
    rows=['LSE_WINDOW_BEGIN|1|129|8','LSE_WINDOW_ARMED']
    rows.extend(f'LSE_WINDOW_SAMPLE|{i}|16|{(start+i*20800)&0xffffffff}|0' for i in range(129))
    return '\n'.join(rows+['LSE_WINDOW_END|OK|NONE|129|129|1'])


MOCK=r'''
set scenario {SCENARIO}
set enabled 0
set number 0
set stage before
set writes {}
if {$scenario eq "deadline"} {
    set clock_calls 0
    proc clock {method} {
        global clock_calls
        incr clock_calls
        if {$clock_calls == 1} {return 0}
        return 501
    }
}
proc read_memory {address width count} {
    global enabled number stage scenario
    if {$width != 32 || $count != 1} {error MOCK_WIDTH}
    switch -- $address {
        0x40000c00 {if {$scenario eq "config"} {return {0}}; return {1}}
        0x40000c04 - 0x40000c08 - 0x40000c0c - 0x40000c18 - 0x40000c28 {return {0}}
        0x40000c1c {return {3328}}
        0x40000c2c {return {4294967295}}
        0x40000c50 {return {128}}
        0x40000c20 {
            if {$scenario eq "foreign" && $enabled != 0} {return {1}}
            return [list $enabled]
        }
        0x40000c10 {
            if {$enabled == 0} {return {0}}
            if {$scenario eq "noevent"} {return {0}}
            if {$stage eq "after"} {
                set stage before
                if {$scenario eq "after"} {return {4096}}
                return {0}
            }
            if {$scenario eq "before"} {return {4112}}
            if {$scenario eq "status"} {return {2}}
            return {16}
        }
        0x40000c40 {
            if {$scenario eq "target"} {error MOCK_TARGET}
            set base 1000
            if {$scenario eq "wrap"} {set base 4294901760}
            set value [expr {($base+$number*20800)&0xffffffff}]
            incr number
            set stage after
            return [list $value]
        }
        default {error MOCK_UNKNOWN_READ}
    }
}
proc mww {address value} {
    global enabled writes
    if {$address ne "0x40000c20" || $value ni {0 4096}} {error MOCK_UNKNOWN_WRITE}
    lappend writes $value
    set enabled $value
}
'''


class Tests(unittest.TestCase):
    def test_ratio_uses_capture_events_not_host_elapsed_time(self):
        result=window.parse(transcript())
        self.assertTrue(result['complete'])
        self.assertEqual(result['reference_periods'],1024)
        self.assertEqual(result['counter_ticks'],128*20800)
        self.assertFalse(result['source_clock_verified'])
        self.assertFalse(result['same_workload_window_verified'])
        self.assertFalse(result['physical_calibration_verified'])

    def test_single_counter_wrap_keeps_exact_delta(self):
        a=window.parse(transcript());b=window.parse(transcript(0xffff0000))
        self.assertEqual(a['counter_ticks'],b['counter_ticks'])
        self.assertEqual(a['nominal_reference_timer_hz'],b['nominal_reference_timer_hz'])

    def test_missing_duplicate_and_reordered_receipts(self):
        lines=transcript().splitlines()
        variants=[lines[1:],lines[:-1],lines[:1]+lines[2:],lines+lines[-1:],lines[:3]+lines[2:],
                  lines[:2]+[lines[3],lines[2]]+lines[4:]]
        for index,rows in enumerate(variants):
            with self.subTest(index=index),self.assertRaises(ValueError):window.parse('\n'.join(rows))

    def test_false_success_and_noncanonical_numbers(self):
        raw=transcript()
        with self.assertRaises(ValueError):window.parse(raw.replace('\n','\x85'))
        for before,after in [('OK|NONE|129|129|1','OK|NONE|128|129|1'),
            ('OK|NONE|129|129|1','OK|NONE|129|128|1'),('OK|NONE|129|129|1','OK|NONE|129|129|0'),
            ('SAMPLE|0|16|','SAMPLE|00|16|'),('SAMPLE|0|16|','SAMPLE|-1|16|'),
            ('SAMPLE|0|16|','SAMPLE|0|4112|'),('SAMPLE|0|16|1000|0','SAMPLE|0|16|1000|4096'),
            ('SAMPLE|0|16|1000|0','SAMPLE|0|0|1000|0'),('SAMPLE|1|16|21800|0','SAMPLE|1|16|1000|0'),
            ('SAMPLE|1|16|21800|0','SAMPLE|1|16|999|0')]:
            with self.subTest(after=after),self.assertRaises(ValueError):window.parse(raw.replace(before,after))

    def test_failure_preserves_progress_without_computing_a_frequency(self):
        rows=transcript().splitlines()[:4]
        result=window.parse('\n'.join(rows+['LSE_WINDOW_END|FAIL|OVERCAPTURE|2|3|1']))
        self.assertFalse(result['complete']);self.assertEqual(result['capture_count'],2)
        self.assertNotIn('counter_ticks',result)
        self.assertNotIn('nominal_reference_timer_hz',result)

    def test_v2_failure_requires_the_actual_rejected_status(self):
        raw='LSE_WINDOW_BEGIN|2|129|8\nLSE_WINDOW_ARMED\nLSE_WINDOW_FAULT|before|4112\nLSE_WINDOW_END|FAIL|OVERCAPTURE|0|1|1'
        result=window.parse(raw)
        self.assertEqual(result['failure_status'],dict(site='before',status=4112))
        for changed in (raw.replace('LSE_WINDOW_FAULT|before|4112\n',''),
                        raw.replace('|before|4112','|unknown|4112'),raw.replace('|before|4112','|before|16'),
                        raw.replace('|before|4112','|before|2')):
            with self.assertRaises(ValueError):window.parse(changed)

    def test_fixed_body_has_only_two_owned_channel_writes(self):
        script=window.capture_script()
        writes=[line.strip() for line in script.splitlines() if line.strip().startswith('mww ')]
        self.assertEqual(writes,['mww 0x40000c20 4096','mww 0x40000c20 0'])
        for command in ('reset','halt','resume','init','adapter','transport','mwb','mwh'):
            self.assertFalse(any(line.strip().startswith(command+' ') for line in script.splitlines()))
        self.assertIn('0x40000c0c 0',script)
        self.assertIn('$polls <= 8192',script)
        self.assertLess(window.LIMIT_MS,1000)
        self.assertIn(f'$started > {window.LIMIT_MS}',script)

    def test_actual_openocd_interpreter_with_mock_registers(self):
        definitions,invoke=window.capture_script().rsplit('\n',1)
        self.assertEqual(invoke,'cortexos_lse_window')
        for scenario,reason,writes in [('normal',None,'4096 0'),('wrap',None,'4096 0'),
                ('before','OVERCAPTURE','4096 0'),('after','OVERCAPTURE','4096 0'),
                ('config','CONFIG',''),('target','TARGET','4096 0'),
                ('noevent','POLL_LIMIT','4096 0'),('foreign','CLEANUP','4096'),
                ('deadline','DEADLINE','4096 0'),('status','STATUS','4096 0')]:
            with self.subTest(scenario=scenario):
                path=OUT/(scenario+'.tcl')
                text=MOCK.replace('SCENARIO',scenario)+'\n'+definitions+'''
set receipt [cortexos_lse_window]
echo LSE_MOCK_BEGIN
echo $receipt
echo LSE_MOCK_END
echo WRITES=$writes
shutdown
'''
                with path.open('x',encoding='ascii') as stream:stream.write(text)
                command=[str(OPENOCD),'-c','gdb_port disabled','-c','tcl_port disabled',
                         '-c','telnet_port disabled','-f',str(path)]
                with (OUT/(scenario+'.stdout.log')).open('xb') as out,(OUT/(scenario+'.stderr.log')).open('xb') as err:
                    child=subprocess.run(command,stdout=out,stderr=err,timeout=10,cwd=ROOT)
                raw=(OUT/(scenario+'.stdout.log')).read_text(encoding='utf-8')+'\n'+(OUT/(scenario+'.stderr.log')).read_text(encoding='utf-8')
                self.assertEqual(child.returncode,0,raw)
                self.assertEqual(raw.count('LSE_MOCK_BEGIN'),1,raw)
                receipt=raw.split('LSE_MOCK_BEGIN\n',1)[1].split('\nLSE_MOCK_END',1)[0]
                value=window.parse(receipt)
                self.assertEqual(value['failure'],reason)
                self.assertEqual('WRITES='+writes, next(line for line in raw.splitlines() if line.startswith('WRITES=')))
                if reason is None:self.assertEqual(value['counter_ticks'],128*20800)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',required=True,type=Path)
    parser.add_argument('--openocd',required=True,type=Path)
    args=parser.parse_args()
    OUT=args.output.resolve();OUT.relative_to(ROOT/'runs');OUT.mkdir(parents=True,exist_ok=False)
    OPENOCD=args.openocd.resolve()
    tool_sha=hashlib.sha256(OPENOCD.read_bytes()).hexdigest().upper()
    if tool_sha!='8E0EFE3B28FBFC20D0148A1FDB007838A097B19D208FBC3065EEA0B2700DD17F':raise ValueError('OpenOCD hash changed')
    suite=unittest.defaultTestLoader.loadTestsFromTestCase(Tests)
    with (OUT/'tests.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(suite)
    inputs={p.relative_to(ROOT).as_posix():hashlib.sha256(p.read_bytes()).hexdigest().upper()
        for p in (Path(__file__).resolve(),ROOT/'scripts/lib/timing_lse_window.py',
                  ROOT/'scripts/lib/timing_calibration.py')}
    with (OUT/'result.json').open('x',encoding='utf-8') as stream:
        json.dump(dict(passed=result.wasSuccessful(),tests=result.testsRun,failures=len(result.failures),
            errors=len(result.errors),openocd_sha256=tool_sha,inputs=inputs,hardware_access=False,
            target_interface_configured=False,physical_calibration_verified=False),stream,indent=2)
    print(json.dumps(dict(passed=result.wasSuccessful(),tests=result.testsRun,failures=len(result.failures),errors=len(result.errors))))
    raise SystemExit(0 if result.wasSuccessful() else 1)
