"""Offline CD25 RPC HIL controls. Synthetic RAM/serial are never device evidence."""
from copy import deepcopy
from datetime import datetime
from hashlib import sha256
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import rpc_probe_hil as hil
import rpc_probe_observation as obs
import timing_hil as common

RPC=ROOT/'runs/build/20261111_010411_92db4f_f411-nucleo_release_mpu-probe/build_meta.json'
NORMAL=ROOT/'runs/build/20261111_010550_a5b5fd_f411-nucleo_release_protected-reference/build_meta.json'


def arguments():
    return SimpleNamespace(build_meta=RPC,restore_build_meta=NORMAL,
        probe='0483:374b:02290191523200213638414B',port='COM6',
        openocd=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe'),
        openocd_scripts=Path('D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts'),
        probe_rs=Path('C:/Users/XueAng/.cargo/bin/probe-rs.exe'),
        powershell=Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'))


def model(plan):
    runtime=plan['runtime']
    result={name:[0]*count for name,_,_,count in runtime['spans']}
    result.update(mpu_type=[2048,5],icsr=[11],optcr=[32],tick=[100],
        reset_reason=[runtime['common']['reset_reason']['software_value']],sequence=[19],stale=[26],
        server_value=[17],client_value=[19,4,17],peer_value=[6,4,int.from_bytes(b'peer','little')])
    for name,shape in runtime['options'].items():
        data=bytearray(shape['stride']*shape['count'])
        offset,width=shape['discriminant']
        for index in range(shape['count']):
            at=index*shape['stride']+offset
            data[at:at+width]=shape['none'].to_bytes(width,'little')
        result[name]=list(__import__('struct').unpack('<'+'I'*(len(data)//4),data))
    for label,depth,mailbox,high,sent in (('request',8,0,8,17),('reply',2,1,2,7)):
        data=bytearray(44)
        fields=dict(depth=depth,max_payload=192,head=0,len=0,high_water=high,
            sent=sent,received=sent,dropped=0,saturated=0,mailbox=mailbox)
        for name,(at,width) in obs.CHANNEL_FIELDS.items(): data[at:at+width]=fields[name].to_bytes(width,'little')
        result[label]=list(__import__('struct').unpack('<11I',data))
    for role,row in runtime['entries'].items(): result[role+'_header']=[row['entry'],row['state']]
    for name,value in dict(started=21,granted=9,timed_out=11,cancelled=0,failed=1).items():
        result['wait_stats'][runtime['wait_indices'][name]]=value
    for name,value in dict(task_creates=5,context_switches=57).items():
        result['trace'][runtime['common']['trace']['indices'][name]]=value
    return result


def encode(snapshot,plan):
    return ' '.join(str(value) for name,_,_,_ in plan['runtime']['spans'] for value in snapshot[name]).encode('ascii')


def serial(plan):
    return (plan['boot_vectors_line']+'\r\nMPU_BOOT_TRANSACTION rejected=10 published=5 traces_after_commit=5\r\n'+
        ''.join('MPU_IMAGE domain={domain} state={state} data_capacity={data_capacity} stack={stack}\r\n'.format(**row)
                for row in plan['layout']['image_records'])+
        'MPU_RPC_STATS stale_replies=26\r\nMPU_WAIT_STATS started=21 granted=9 timed_out=11 cancelled=0 pending=0 table_bytes='+
        str(plan['runtime']['wait_table_bytes'])+' switches=57 failed=1\r\nMPU_PROBE_RESULT 0\r\n').encode('ascii')


class Controls(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.plan=obs.prepare(RPC,NORMAL)
        cls.snapshot=model(cls.plan)
        cls.raw=serial(cls.plan)

    def test_current_image_resource_and_restore_receipts(self):
        self.assertEqual(self.plan['compiled_sources'],156)
        self.assertTrue(self.plan['dedicated_resource_accepted'])
        self.assertEqual(self.plan['normal_restore']['meta'],str(NORMAL.resolve()))
        self.assertEqual(self.plan['layout']['flash_loaded_bytes'],130680)

    def test_geometry_refuses_other_ELF(self):
        with self.assertRaises(ValueError): obs.runtime_layout((NORMAL.parent/'CortexOS.elf').read_bytes())

    def test_normal_build_cannot_select_RPC(self):
        with self.assertRaises(ValueError): obs.prepare(NORMAL,NORMAL)

    def test_wrong_resource_seal_refused(self):
        with patch.object(obs,'RESOURCE_SEAL_SHA','0'*64):
            with self.assertRaises(ValueError): obs.prepare(RPC,NORMAL)

    def test_missing_compiled_source_refused(self):
        original=Path.read_bytes
        def read(path):
            raw=original(path)
            return json.dumps(json.loads(raw.decode('utf-8-sig'))[:-1]).encode() if path==RPC.parent/'source_hashes.json' else raw
        with patch.object(Path,'read_bytes',read):
            with self.assertRaises(ValueError): obs.prepare(RPC,NORMAL)

    def test_real_preflight_admits_without_subprocess_or_device(self):
        with tempfile.TemporaryDirectory() as folder:
            backend=hil.Backend(arguments(),Path(folder))
            with patch('subprocess.Popen',side_effect=AssertionError('No device process permitted in offline preflight')):
                backend.preflight()
            self.assertFalse(backend.hardware_access)
            self.assertEqual(backend.board_state,'untouched')
            self.assertTrue((Path(folder)/'plan.json').is_file())

    def test_model_distinct_stages(self):
        result=obs.validate(self.snapshot,self.plan)
        self.assertEqual(result['stages']['transport'],dict(committed=17,dispatched=17))
        self.assertEqual(result['stages']['execution'],dict(private_server_count=17))
        self.assertEqual(result['stages']['consumption']['reply_consumed'],7)

    def test_changed_independent_owner_or_context_refused(self):
        changes=(('server_value',[16]),('client_value',[19,4,16]),('peer_value',[5,4,0]),
                 ('sequence',[18]),('stale',[25]),('channels_borrow',[1]),('waits_borrow',[0xffffffff]),
                 ('copies_borrow',[1]),('mpu_type',[2048,0]),('icsr',[0]),('dhcsr',[2]),
                 ('cfsr',[1,0]),('enabled',[1]),('feeds',[1]),('debug_cr',[0,1]),('optcr',[0]),('rcc_csr',[1<<29]))
        for label,value in changes:
            changed=deepcopy(self.snapshot); changed[label]=value
            with self.subTest(field=label),self.assertRaises(ValueError): obs.validate(changed,self.plan)

    def test_live_call_wait_or_copy_refused(self):
        for label in self.plan['runtime']['options']:
            changed=deepcopy(self.snapshot); changed[label]=[0]*len(changed[label])
            with self.subTest(field=label),self.assertRaises(ValueError): obs.validate(changed,self.plan)
        changed=deepcopy(self.snapshot); changed['copies'][1]=1
        with self.assertRaises(ValueError): obs.validate(changed,self.plan)

    def test_transport_and_mailbox_counters_cannot_substitute_execution(self):
        for label,index,value in (('request',7,16),('request',8,16),('request',6,7),
                                  ('reply',7,6),('reply',8,6),('reply',6,1)):
            changed=deepcopy(self.snapshot); changed[label][index]=value
            with self.subTest(field=label,index=index),self.assertRaises(ValueError): obs.validate(changed,self.plan)

    def test_header_cannot_redirect_private_observation(self):
        changed=deepcopy(self.snapshot); changed['server_header'][1]+=4
        with self.assertRaises(ValueError): obs.validate(changed,self.plan)

    def test_wait_conservation_and_task_progress_required(self):
        changed=deepcopy(self.snapshot); changed['wait_stats'][0]+=1
        with self.assertRaises(ValueError): obs.validate(changed,self.plan)
        changed=deepcopy(self.snapshot); changed['trace']=[0]*9
        with self.assertRaises(ValueError): obs.validate(changed,self.plan)

    def test_snapshot_wire_exact_shape(self):
        raw=encode(self.snapshot,self.plan)
        self.assertEqual(obs.decode(raw,self.plan['runtime']),self.snapshot)
        for bad in (raw+b' 0',raw.rsplit(b' ',1)[0],b'error',b'4294967296',b'\xff',b'0 '*9000):
            with self.subTest(raw_size=len(bad)),self.assertRaises(ValueError): obs.decode(bad,self.plan['runtime'])

    def test_serial_requires_unique_complete_phase_ledger(self):
        self.assertEqual(obs.validate_serial(self.raw,self.plan)['stale_replies'],26)
        for bad in (self.raw.replace(b'stale_replies=26',b'stale_replies=25'),
                    self.raw.replace(b'MPU_WAIT_STATS started=21',b'MPU_WAIT_STATS started=22'),
                    self.raw+b'MPU_PROBE_RESULT 0\r\n',self.raw.replace(b'MPU_RPC_STATS',b'MISSING_RPC'),
                    self.raw.replace(b'MPU_PROBE_RESULT 0',b'MPU_PROBE_RESULT 310'),
                    self.raw.replace(b'switches=57',b'switches=4294967296'),
                    self.raw.replace(b'table_bytes=248',b'table_bytes=252')):
            with self.subTest(raw=bad[-70:]),self.assertRaises(ValueError): obs.validate_serial(bad,self.plan)

    def test_RAM_and_serial_ledgers_must_agree(self):
        observed=obs.validate(self.snapshot,self.plan)
        terminal=obs.validate_serial(self.raw,self.plan)
        self.assertTrue(obs.cross_check(observed,terminal)['distinct_stage_owners'])
        terminal['context_switches']+=1
        with self.assertRaises(ValueError): obs.cross_check(observed,terminal)

    def test_reader_rejects_nonfixed_or_writing_commands(self):
        reader=hil.FixedReader(SimpleNamespace(getpeername=lambda:('127.0.0.1',1234)),self.plan['runtime'])
        for request in ('halt','reset run','mww 0x20000000 0','read_memory 0x20000000 32 1'):
            with self.assertRaises(ValueError): reader._exchange(request)

    def test_capture_preserves_both_raw_receipts_and_stability(self):
        with tempfile.TemporaryDirectory() as folder:
            backend=hil.Backend(arguments(),Path(folder)); backend.plan=self.plan
            backend.serial=SimpleNamespace(process=SimpleNamespace(poll=lambda:None))
            events=[]
            reader=SimpleNamespace(request='fixed',_exchange=lambda _:encode(self.snapshot,self.plan))
            with patch.object(hil.time,'sleep'):
                name,result=backend.capture(reader,events.append,False)
            self.assertEqual((name,result['stable_samples']),('rpc-stages.json',2))
            self.assertEqual(len(events),4)
            changed=deepcopy(self.snapshot); changed['tick'][0]+=1
            values=iter([encode(self.snapshot,self.plan),encode(changed,self.plan)])
            reader._exchange=lambda _:next(values)
            with patch.object(hil.time,'sleep'),self.assertRaises(ValueError): backend.capture(reader,lambda _:None,False)

    def test_unverified_epoch_cannot_start_observation(self):
        with tempfile.TemporaryDirectory() as folder:
            backend=hil.Backend(arguments(),Path(folder)); backend.plan=self.plan; backend.epoch_verified=False
            with self.assertRaises(ValueError): backend.observe()

    def test_formal_RPC_option_is_exclusive_before_backend(self):
        for extra in ('-CoreRestoreBuildMeta missing','-TimingProbe','-ContextProbe','-ResourceEvidence missing'):
            argv=[str(arguments().powershell),'-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File',
                str(ROOT/'scripts/test/run_mpu_hil.ps1'),'-BuildMeta','missing','-RpcRestoreBuildMeta','missing',
                '-Port','COM6','-Probe',arguments().probe,*extra.split()]
            result=subprocess.run(argv,capture_output=True,timeout=15,creationflags=subprocess.CREATE_NO_WINDOW)
            self.assertNotEqual(result.returncode,0)
            self.assertIn(b'RpcRestoreBuildMeta is exclusive',result.stdout+result.stderr)


if __name__=='__main__':
    run=ROOT/'runs/rpc-probe-hil-tests'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    files=[Path(__file__),ROOT/'scripts/lib/rpc_probe_hil.py',ROOT/'scripts/lib/rpc_probe_observation.py',
        ROOT/'scripts/test/run_mpu_hil.ps1',ROOT/'scripts/lib/core_probe_hil.py',ROOT/'scripts/lib/timing_hil.py',
        ROOT/'scripts/lib/app_isolation_hil.py',ROOT/'scripts/lib/app_isolation_serial.ps1',ROOT/'scripts/lib/timing_reference_capture.py']
    pins={p.relative_to(ROOT).as_posix():sha256(p.read_bytes()).hexdigest().upper() for p in files}
    for name in pins:
        target=run/'inputs'/name; target.parent.mkdir(parents=True,exist_ok=True); target.write_bytes((ROOT/name).read_bytes())
    with (run/'tests.log').open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Controls))
    changed=[name for name,digest in pins.items() if sha256((ROOT/name).read_bytes()).hexdigest().upper()!=digest]
    receipt=dict(status='passed' if result.wasSuccessful() and not changed else 'failed',tests=result.testsRun,
        failures=len(result.failures),errors=len(result.errors),sources=pins,changed_sources=changed,
        hardware_access=False,new_CPU_executions=0,synthetic_serial=True,synthetic_RAM=True)
    (run/'result.json').write_text(json.dumps(receipt,indent=2)+'\n',encoding='utf-8')
    print(json.dumps(receipt,indent=2)); print('Artifacts:',run)
    raise SystemExit(0 if receipt['status']=='passed' else 1)
