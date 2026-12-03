"""Offline checks for finite read packets and first-transport-failure stop."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import sys
import unittest
from unittest.mock import patch

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import timing_sleep_read_hil as m


class Tests(unittest.TestCase):
    def setUp(self):
        self.addresses={'boot':0x20000000,'epoch':0x20000100,'source':0x20000200}
        raw=(m.build_path('wfi')/'CortexOS.elf').read_bytes()
        data,=[data[:64] for header,data in m.binding.loads(raw) if header[1]==0x08000000]
        self.flash=list(struct.unpack('<16I',data))
        self.count=sum(n for _,_,n in m.h.clock.spans(self.addresses))

    def packet(self,halt=False,sleep=False):
        dhcsr=1|(int(halt)<<17)|(int(sleep)<<18)
        return ' '.join(map(str,[dhcsr,7,*self.flash,*([0]*self.count),dhcsr])).encode('ascii')

    def test_state_and_flash_decode(self):
        with patch.object(m.h.clock,'validate_words'):
            value=m.decode(self.packet(sleep=True),self.addresses,self.flash)
        self.assertTrue(value['sleep_before'] and value['sleep_after'] and value['flash_matches'])
        self.assertFalse(value['halt_before'])

    def test_invalid_clock_is_an_observation(self):
        value=m.decode(self.packet(),self.addresses,self.flash)
        self.assertFalse(value['clock_record_valid'])
        self.assertIsNotNone(value['validation_error'])

    def test_halted_state_is_explicit(self):
        with patch.object(m.h.clock,'validate_words') as validate:
            m.decode(self.packet(halt=True),self.addresses,self.flash,halted=True)
        self.assertTrue(validate.call_args.kwargs['halted'])

    def test_actual_halted_wfi_record(self):
        path=ROOT/'runs/mpu-lse-load-hil/20261125-154101-f55ed4'
        plan=json.loads((path/'plan.json').read_text('utf-8'))
        events=[json.loads(line) for line in (path/'observations.jsonl').read_text('utf-8').splitlines()]
        event,=[e for e in events if e.get('label')=='halted-control']
        raw=bytes.fromhex(event['raw_hex'])
        self.assertTrue(raw.endswith(b'\x1a'))
        value=m.decode(raw[:-1],plan['addresses'],self.flash,halted=True)
        self.assertTrue(value['clock_record_valid'] and value['flash_matches'])

    def test_malformed_packets_rejected(self):
        raw=self.packet()
        for sample in (raw+b' 1',b' '.join(raw.split()[:-1]),b'Error: read failed',b'4294967296 '+raw,b'\xff'):
            with self.subTest(sample=sample[:20]),self.assertRaises(ValueError):
                m.decode(sample,self.addresses,self.flash)

    def test_flash_mismatch_is_not_pass(self):
        with patch.object(m.h.clock,'validate_words'):
            value=m.decode(self.packet(),self.addresses,[0]*16)
        self.assertFalse(value['flash_matches'])

    def test_running_packet_is_read_only(self):
        command=m.packet(self.addresses)
        for forbidden in ('halt','resume','mww','write_memory','reset'):
            self.assertNotIn(forbidden,command)
        self.assertEqual(command.count('0xe000edf0'),3)  # Includes the existing clock audit.

    def capture(self,responses):
        backend=object.__new__(m.SleepReadBackend)
        backend.mode='wfi';backend.plan={'addresses':self.addresses}
        backend.run=OUTPUT/self._testMethodName;backend.run.mkdir()
        class Reader: connection=None
        control=unittest.mock.Mock()
        control.call.side_effect=responses
        with patch.object(m.retained,'Control',return_value=control),patch.object(m.time,'sleep'),patch.object(m.h.clock,'validate_words'):
            try: value=backend.capture(Reader(),lambda _:None,False)
            finally: self.calls=control.call.call_args_list
        return value

    def test_exactly_eight_and_one_halted_control(self):
        name,value=self.capture([self.packet(sleep=True)]*8+[self.packet(halt=True)])
        self.assertEqual(name,'sleep-read.json')
        self.assertEqual(value['valid_running_reads'],8)
        self.assertTrue(value['halted_control_valid'])
        self.assertFalse(value['timing_performance_accepted'])
        self.assertEqual(len(self.calls),9)
        self.assertEqual(self.calls[-1].args[0],'halted-control')

    def test_transport_error_stops_without_retry(self):
        with self.assertRaises(OSError): self.capture([self.packet(),OSError('link failed')])
        self.assertEqual(len(self.calls),2)

    def test_preexisting_halt_stops(self):
        with self.assertRaises(ValueError): self.capture([self.packet(halt=True)])
        self.assertEqual(len(self.calls),1)

    def test_formal_entry_rejects_mode_mix(self):
        result=subprocess.run(['powershell','-NoProfile','-ExecutionPolicy','Bypass','-File',
            str(ROOT/'scripts/test/run_mpu_hil.ps1'),'-TimingSleepReadDiagnostic','awake',
            '-BuildMeta',str(m.build_path('awake')/'build_meta.json'),'-Port','COM6',
            '-Probe','0483:374b:02290191523200213638414B',
            '-TimingCtsLogSaturation','-ConfirmF411','-MotionDisconnected'],cwd=ROOT,
            capture_output=True,timeout=30)
        self.assertNotEqual(result.returncode,0)
        self.assertIn(b'TimingSleepReadDiagnostic requires exclusive',result.stdout+result.stderr)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args();OUTPUT=args.output.resolve();OUTPUT.mkdir(parents=True,exist_ok=False)
    with (OUTPUT/'tests.log').open('x',encoding='utf-8') as stream:
        outcome=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Tests))
    sources=[Path(__file__).resolve(),Path(m.__file__),ROOT/'scripts/test/run_mpu_hil.ps1']
    value=dict(passed=outcome.wasSuccessful(),tests=outcome.testsRun,failures=len(outcome.failures),errors=len(outcome.errors),hardware_access=False,
        inputs={p.relative_to(ROOT).as_posix():hashlib.sha256(p.read_bytes()).hexdigest().upper() for p in sources})
    with (OUTPUT/'result.json').open('x',encoding='utf-8') as stream: json.dump(value,stream,indent=2)
    print(json.dumps(value,indent=2));sys.exit(0 if outcome.wasSuccessful() else 1)
