"""Explicit ordinary F411 N13 loss mode of run_mpu_hil.ps1. No flashing."""
import argparse
from datetime import datetime,timezone
import json
from pathlib import Path
import re
import socket
import struct
import subprocess
import sys
import time
from uuid import uuid4

import app_isolation_hil as isolation
import app_isolation_observation as sources
import reference_watchdog as w
import reference_watchdog_capture as capture
import reference_watchdog_transaction as transaction
import reference_watchdog_observation as observation
import timing_hil as common
from timing_calibration import require

ROOT=common.ROOT
PROTOCOL='reference-watchdog-loss-hil-v1'
read=lambda p:json.loads(Path(p).read_text(encoding='utf-8-sig'))


def reset_script(probe,sp,pc):
    script=common.probe_fixture.reset_config(probe,common.observer_config(probe),sp,pc)
    require(script.count('\nresume\n')==1,'reviewed reset resume boundary required')
    # DFSR is sticky debug status, separate from the preserved CFSR/HFSR.
    before_resume='''
set dfsr [lindex [read_memory 0xE000ED30 32 1] 0]
if {($dfsr & 0xFFFFFFF4) != 0} {error {Unexpected reset debug cause}}
mww 0xE000ED30 $dfsr
if {[lindex [read_memory 0xE000ED30 32 1] 0] != 0} {error {Reset debug cause clear failed}}
echo WATCHDOG_RESET_DFSR_CLEARED=0
resume
'''
    return script.replace('\nresume\n',before_resume)


def prepare(meta_path,case,root=ROOT):
    require(case in w.SITES,'explicit member or manager loss required')
    root=Path(root).resolve();path=Path(meta_path).resolve();inputs={}
    def bind(path,expected=None):
        path=Path(path).resolve();name=path.relative_to(root).as_posix();data=path.read_bytes()
        digest=common.image.sha(data)
        require(expected is None or digest==expected.upper(),'source changed: '+name)
        inputs[name]=digest;return data
    meta=json.loads(bind(path).decode('utf-8-sig'));folder=path.parent
    require(meta['status']=='passed' and type(meta['exit_code']) is int and meta['exit_code']==0
            and meta['runnable'] is True and meta['flash_allowed'] is True,'passed runnable receipt required')
    require(tuple(meta[k] for k in ('board','feature','chip','target','mode','profile'))==
        ('f411-nucleo','board-f411-nucleo','STM32F411RETx','thumbv7em-none-eabihf','protected-reference','release'),
        'ordinary F411 reference Release required')
    require(all(meta[k] is None for k in ('timing_stage','timing_case','mpu_case','app_actor','fault_case')),
            'no diagnostic or dedicated fixture permitted')
    require(Path(meta['output_dir']).resolve()==folder and Path(meta['snapshot']).resolve()==folder/'CortexOS.elf',
            'formal receipt must own archived ELF')
    require(type(meta['firmware_sha256']) is str and meta['firmware_sha256'] in w.IMAGE_SITES,
            'exact bound ordinary Release receipt required')
    data=bind(folder/'CortexOS.elf',meta['firmware_sha256'])
    bind(folder/'CortexOS.map',meta['map_sha256'])
    manifest=json.loads(bind(folder/'source_hashes.json').decode('utf-8-sig'));seen=set()
    inventory_size = 161 if meta['firmware_sha256'] == \
        '43BA35DEE6C6FFFE0B84FE9F4CD1FB884373D89A6B37A2835BA0F80D0758B2E6' else 156
    if meta['firmware_sha256'] == capture.CLOSEOUT_IMAGE: inventory_size = 168
    require(type(manifest) is list and len(manifest)==inventory_size,'complete ordinary source inventory required')
    for row in manifest:
        name=row['path']
        require(type(name) is str and not Path(name).is_absolute() and '..' not in Path(name).parts,'invalid source path')
        normalized=(root/name).resolve().relative_to(root).as_posix().casefold()
        require(normalized not in seen,'duplicate normalized source')
        seen.add(normalized);bind(root/name,row['sha256'])
    expected={n.casefold() for n in sources.expected_sources(root) if not n.startswith('tests/fixtures/app_isolation_probe/')}
    require(seen==expected,'missing/unexpected compiled input')
    native=capture.geometry(data,case);live=observation.geometry(data)
    _,loads=common.flash_geometry(data);vectors=struct.unpack('<16I',loads[0][1][:64])
    # Capture all local Python dependencies before the first possible device action.
    for module in tuple(sys.modules.values()):
        name=getattr(module,'__file__',None)
        if name and Path(name).resolve().is_relative_to(root/'scripts') and Path(name).suffix=='.py':bind(name)
    for name in ('scripts/test/run_mpu_hil.ps1','scripts/lib/app_isolation_serial.ps1',
                 'scripts/test/run_app_smoke.ps1','scripts/lib/app_test_image.ps1','scripts/lib/app_serial.ps1',
                 'scripts/lib/app_framing.ps1'):
        bind(root/name)
    return dict(fixture_protocol=PROTOCOL,profile='release',firmware_sha256=meta['firmware_sha256'],inputs=inputs,
        case=case,native_plan=native,observation_plan=live,
        boot_vectors_line='VEC PendSV=0x%08x SysTick=0x%08x'%(vectors[14],vectors[15]),
        normal_watchdog_ms=1500,heartbeat_ms=1000,baseline_host_seconds=5,
        loss_host_seconds=8,post_warmup_host_seconds=20,serial_hard_seconds=90,
        flashed=False,physical_timing_accepted=False,complete_goal=False)


class Reader(common.clock.ReadOnlyTcl):
    def __init__(self,connection,backend,elf_sha256=w.ELF_SHA256):
        super().__init__(connection);self.backend=backend;self.transacted=False
        self.request=observation.command(elf_sha256)
    def check(self):
        b=self.backend
        require(b.observer_process is not None and b.observer_process.poll() is None
                and b.serial is not None and b.serial.process is not None and b.serial.process.poll() is None,
                'owned observer and serial collector must both be live')
    def read_observation(self):
        self.check()
        return self._exchange(self.request)
    def transact(self):
        self.check();require(not self.failed and not self.transacted,'single transaction; no replay')
        self.transacted=True;b=self.backend;script=b.stimulus_script
        (b.run/'transaction.request.bin').write_bytes(script.encode('ascii')+b'\x1a')
        deadline=time.perf_counter()+10;self.last_raw=b''
        try:
            self.connection.sendall(script.encode('ascii')+b'\x1a')
            while True:
                left=deadline-time.perf_counter();require(left>0,'owned transaction timeout')
                self.connection.settimeout(left);part=self.connection.recv(8192)
                require(part,'transaction connection closed');self.last_raw+=part
                require(len(self.last_raw)<=16385,'transaction receipt too large')
                if b'\x1a' in self.last_raw:
                    require(self.last_raw.endswith(b'\x1a') and self.last_raw.count(b'\x1a')==1,'bad transaction framing')
                    return self.last_raw[:-1].decode('ascii')
        except (OSError,ValueError,UnicodeError):self.failed=True;raise
        finally:(b.run/'transaction.response.bin').write_bytes(self.last_raw)


class Backend(isolation.Backend):
    def __init__(self,args,run):
        super().__init__(args,run)
        self.token=uuid4().hex;self.owner=run/'watchdog.owned'
        self.observer_process=None;self.transaction_released=False
        self.transaction_settled=False
        self.reset_attempted=False;self.reset_verified=False
        self.stimulus_script=None;self.live_reader=None
    def prepare_plan(self):
        plan=prepare(self.args.build_meta,self.args.watchdog_loss)
        board=next(b for b in read(ROOT/'scripts/config/board_profiles.json')['boards'] if b['name']=='f411-nucleo')
        require(board['baud']==115200 and board['supports']['protected_reference'] is True,'ordinary F411 reference capability/baud required')
        return plan
    validate_serial=staticmethod(observation.validate_serial)
    def flash(self):raise ValueError('watchdog observation never flashes')
    def precondition(self,name):
        script=common.observer_config(self.args.probe)+'''
set words [concat [read_memory 0xE000EDF0 32 1] [read_memory 0xE0042004 32 1] [read_memory 0xE0042008 32 1] [read_memory 0xE000ED28 32 1] [read_memory 0xE000ED2C 32 1] [read_memory 0xE0002000 32 1] [read_memory 0xE0002008 32 1] [read_memory 0xE000200C 32 1] [read_memory 0xE0002010 32 1] [read_memory 0xE0002014 32 1] [read_memory 0xE0002018 32 1] [read_memory 0xE000201C 32 1] [read_memory 0x40023C14 32 1]]
echo WATCHDOG_PRECONDITION=$words
shutdown
'''
        path=self.run/(name+'.tcl');path.write_text(script,encoding='ascii')
        self.pins[str(path.resolve())]=common.image.sha(path.read_bytes())
        out,err=self.invoke(name,[self.args.openocd,'-s',self.args.openocd_scripts,'-f',path],15)
        text=out+'\n'+err
        values=re.findall(r'(?m)^WATCHDOG_PRECONDITION=([^\r\n]+)$',text)
        require(len(values)==1 and not re.search(r'(?im)^Error:',text),'precondition output missing/error')
        words=common.clock.parse_values(values[0].encode('ascii'))
        require(len(words)==13 and words[0]&((1<<17)|(1<<19))==0 and words[1:5]==[0]*4
                and words[5] in (608,609) and words[6:12]==[0]*6 and words[12]&(1<<5),
                'preexisting halt/fault/debug ownership or hardware IWDG option')
        common.write_json(self.run/(name+'.json'),dict(words=words,option_bytes_modified=False))
    def readback_stage(self,name):
        folder=self.run/name;folder.mkdir()
        child=common.Backend(self.args,folder);child.data=self.data;child.pins=self.pins.copy()
        try:child.readback()
        finally:
            self.process_tree_unknown |= child.process_tree_unknown
            self.pins.update(child.pins)
    def reset(self):
        self.serial=self.make_serial_collector();self.serial.start()
        _,loads=common.flash_geometry(self.data);sp,pc=struct.unpack('<II',loads[0][1][:8])
        script=reset_script(self.args.probe,sp,pc)
        path=self.run/'watchdog-reset.tcl';path.write_text(script,encoding='ascii')
        self.pins[str(path.resolve())]=common.image.sha(path.read_bytes())
        self.serial.arm()
        self.reset_attempted=True
        out,err=self.invoke('watchdog-reset',[self.args.openocd,'-s',self.args.openocd_scripts,'-f',path],15)
        require((out+'\n'+err).splitlines().count('FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED')==1
                and (out+'\n'+err).splitlines().count('WATCHDOG_RESET_DFSR_CLEARED=0')==1
                and not re.search(r'(?im)^Error:',out+'\n'+err),'normal reset/vector/debug restore failed')
        self.board_state='ordinary-software-epoch-started'
        self.reset_verified=True
    def capture(self,reader,emit):
        start=time.perf_counter();previous=None
        while True:
            require(time.perf_counter()-start<5,'normal watchdog baseline deadline')
            raw=reader.read_observation();emit(dict(phase='baseline',raw_hex=raw.hex()))
            s=observation.decode(raw)
            if observation.healthy(s,3) and s['tick_before'][0]>=500 and s['feeds_after'][0]>=2:
                if previous and observation._forward(previous['tick_after'][0],s['tick_before'][0],True) and observation._forward(
                        previous['feeds_after'][0],s['feeds_before'][0],True):break
                previous=s
            time.sleep(.05)
        for path,digest in self.pins.items():require(common.image.sha(Path(path).read_bytes())==digest,'input changed before stimulus')
        text=reader.transact()
        self.transaction_released=text.splitlines().count('WD_CLEANUP=committed-running')==1 and text.splitlines().count('WD_STATUS=ok')==1
        self.transaction_settled=self.transaction_released or (text.startswith('WD_TRANSACTION=1\nWD_CASE='+self.plan['case']+'\nWD_TOKEN='+self.token+'\n')
            and text.splitlines().count('WD_CLEANUP=restored-resumed')==1 and text.splitlines().count('WD_STATUS=failed')==1)
        parsed=transaction.parse(text,self.plan['native_plan'],self.token)
        common.write_json(self.run/'transaction.json',parsed)
        result=observation.collect(reader,parsed,emit)
        common.write_json(self.run/'loss-observation.json',result)
        return result
    def observe(self):
        with socket.socket() as reservation:
            reservation.bind(('127.0.0.1',0));port=reservation.getsockname()[1]
        ready='WATCHDOG_OBSERVER_READY_'+uuid4().hex
        script=self.run/'observer.tcl'
        script.write_text(common.observer_config(self.args.probe,port)+'echo '+ready+'\n',encoding='ascii')
        self.pins[str(script.resolve())]=common.image.sha(script.read_bytes())
        self.stimulus_script=transaction.transaction_script(self.plan['native_plan'],self.token,self.owner)
        with (self.run/'transaction.tcl').open('x',encoding='ascii',newline='\n') as stream:stream.write(self.stimulus_script)
        self.pins[str((self.run/'transaction.tcl').resolve())]=common.image.sha((self.run/'transaction.tcl').read_bytes())
        args=[str(self.args.openocd),'-s',str(self.args.openocd_scripts),'-f',str(script)]
        common.write_json(self.run/'observer.command.json',dict(arguments=args,startup_seconds=10))
        p=None
        try:
            with (self.run/'observer.stdout.log').open('xb') as out,(self.run/'observer.stderr.log').open('xb') as err:
                p=subprocess.Popen(args,cwd=ROOT,stdout=out,stderr=err,creationflags=subprocess.CREATE_NO_WINDOW)
                self.observer_process=p;deadline=time.perf_counter()+10;connection=None
                while time.perf_counter()<deadline:
                    require(p.poll() is None,'observer exited before ready')
                    text=''.join((self.run/('observer.'+name+'.log')).read_text(encoding='utf-8',errors='replace') for name in ('stdout','stderr'))
                    if ready in text:connection=socket.create_connection(('127.0.0.1',port),timeout=1);break
                    time.sleep(.05)
                require(connection is not None,'observer startup deadline')
                with connection,(self.run/'observations.jsonl').open('x',encoding='utf-8') as journal:
                    def emit(value):journal.write(json.dumps(value)+'\n');journal.flush()
                    self.live_reader=Reader(connection,self,self.plan['firmware_sha256'])
                    return self.capture(self.live_reader,emit)
        finally:
            if p is not None:
                cleanup_error=None
                try:
                    if p.poll() is None:p.terminate()
                    try:p.wait(timeout=5)
                    except subprocess.TimeoutExpired:p.kill();p.wait(timeout=5)
                except (OSError,subprocess.SubprocessError) as failure:cleanup_error=repr(failure)
                finally:
                    self.process_tree_unknown |= p.poll() is None or cleanup_error is not None
                    common.write_json(self.run/'observer.result.json',dict(pid=p.pid,exit_code=p.returncode,cleanup_error=cleanup_error,
                        owned_process_stopped=p.poll() is not None,termination_outside_observations=True))
                require(not self.process_tree_unknown,'observer termination unverified; device cleanup refused')
            if self.owner.exists() and not self.transaction_settled and not self.process_tree_unknown:
                self.cleanup_transaction()
    def cleanup_transaction(self):
        require(self.observer_process is not None and self.observer_process.poll() is not None,
                'original owned observer must be authoritatively terminal before cleanup')
        path=self.run/'transaction-cleanup.tcl'
        script=common.observer_config(self.args.probe)+transaction.cleanup_script(self.plan['native_plan'],self.token,self.owner)
        script+='\necho WATCHDOG_CLEANUP=$wd_cleanup_result\nshutdown\n'
        path.write_text(script,encoding='ascii');self.pins[str(path.resolve())]=common.image.sha(path.read_bytes())
        out,err=self.invoke('transaction-cleanup',[self.args.openocd,'-s',self.args.openocd_scripts,'-f',path],15)
        require(any((out+'\n'+err).splitlines().count('WATCHDOG_CLEANUP='+status)==1 for status in ('restored-resumed','committed-running')),
                'owned transaction cleanup not confirmed')
    def warm_smoke(self):
        out,_=self.invoke('warm-smoke',[self.args.powershell,'-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File',
            ROOT/'scripts/test/run_app_smoke.ps1','-Board','f411-nucleo','-Port',self.args.port,'-Probe',self.args.probe,
            '-Mode','protected-reference','-BuildMeta',self.args.build_meta,'-BaudRate','115200','-ReadTimeoutMs','3000',
            '-StartupWindowMs','2500'],60)
        paths=re.findall(r'(?m)^smoke ok:\s*(.+)$',out);require(len(paths)==1,'one warm smoke required')
        folder=Path(paths[0].strip()).resolve();require(folder.is_relative_to(ROOT/'runs/smoke'),'warm result outside formal root')
        summary,meta=read(folder/'summary.json'),read(folder/'smoke_meta.json')
        require(summary['firmware_sha256']==self.plan['firmware_sha256'] and summary['mode']=='protected-reference' and summary['protocol_passed'] is True
                and summary['commands_sent']==summary['commands_passed']==5 and summary['commands_failed']==0
                and summary['flash_completed'] is False and meta['reset_before_capture'] is False and meta['flash'] is False
                and meta['status']=='protocol-completed','warm APP failed or was reset/flashed')
        common.write_json(self.run/'warm-smoke.json',dict(directory=folder.relative_to(ROOT).as_posix(),
            summary_sha256=common.image.sha((folder/'summary.json').read_bytes()),meta_sha256=common.image.sha((folder/'smoke_meta.json').read_bytes())))
        self.board_state='ordinary-APP-after-IWDG-Flash-matched-warm-smoke-passed'


def sequence(b,confirmed,disconnected):
    require(confirmed is True and disconnected is True,'standing independent F411 authorization required')
    b.preflight();b.identify();b.precondition('before-precondition');b.readback_stage('before-readback');b.reset()
    result=b.observe()
    serial=b.serial.close()
    require(serial and serial['serial_verified'] is True and result['loss_stop_observed'] is True
            and result['IWDG_reset_reason_observed'] is True,'loss/reset/serial evidence incomplete')
    b.precondition('after-precondition');b.readback_stage('after-readback');b.warm_smoke()
    for path,digest in b.pins.items():require(common.image.sha(Path(path).read_bytes())==digest,'source changed before acceptance')
    return result,serial


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','openocd','openocd-scripts','probe-rs','powershell'):parser.add_argument('--'+name,type=Path,required=True)
    for name in ('probe','port'):parser.add_argument('--'+name,required=True)
    parser.add_argument('--watchdog-loss',choices=tuple(w.SITES),required=True)
    for name in ('confirmed-f411','motion-disconnected'):parser.add_argument('--'+name,action='store_true')
    args=parser.parse_args();run=ROOT/'runs/mpu-reference-watchdog-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6]);run.mkdir(parents=True)
    b=Backend(args,run);error=None;cleanup=None;result=None;serial=None
    try:result,serial=sequence(b,args.confirmed_f411,args.motion_disconnected)
    except Exception as failure:error=repr(failure)
    finally:
        if b.serial is not None and not b.serial.closed:
            try:b.serial.close()
            except Exception as failure:cleanup=repr(failure)
        if b.live_reader and b.live_reader.last_raw and error:
            common.write_json(run/'last-transport-reply.json',dict(raw_hex=b.live_reader.last_raw.hex(),failed=b.live_reader.failed))
        passed=error is None and cleanup is None and result is not None and serial is not None and not b.process_tree_unknown
        payload=dict(status='ordinary-loss-IWDG-recovery-verified' if passed else 'failed',protocol=PROTOCOL,case=args.watchdog_loss,
            error=error,cleanup_error=cleanup,observation=result,serial=serial,hardware_access=b.hardware_access,flashed=False,
            initial_software_reset_attempted=b.reset_attempted,initial_software_reset_verified=b.reset_verified,
            watchdog_reset_verified=passed,normal_recovery_verified=passed,board_state=b.board_state,
            process_tree_unknown=b.process_tree_unknown,physical_timing_accepted=False,N13_accepted=False,complete_goal=False,
            finished_utc=datetime.now(timezone.utc).isoformat())
        common.write_json(run/'execution-inputs.json',b.pins)
        common.write_json(run/'result.json',payload);print(json.dumps(payload,indent=2));print('Artifacts:',run)
    return 0 if passed else 2


if __name__=='__main__':raise SystemExit(main())
