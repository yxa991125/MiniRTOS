"""Owned, bounded F411 transport for the exact queue-cost diagnostic images."""
import importlib.util
import io
import json
from pathlib import Path
import re
import socket
import subprocess
import time
from contextlib import contextmanager

from elftools.elf.elffile import ELFFile
import queue_cost_admission as a

ROOT = a.ROOT
MI_SOURCE = ROOT/'runs/svc-stage-hil/20261120-v1/capture_clock.py'
RUN_SECONDS = 135


def configure_regions(mi):
    # GDB switches from the target map to a manual map after the first mem command.
    for lower,upper in [(0x08000000,0x08080000),(0x20000000,0x20020000),
                        (0xe0002000,0xe0002020),(0xe000e100,0xe000e10c),
                        (0xe000ed00,0xe000ee00),(0xe0042000,0xe004200c)]:
        mi.console(f'mem {lower:#x} {upper:#x} rw')


@contextmanager
def endpoint_lock(path):
    import msvcrt
    path.parent.mkdir(parents=True,exist_ok=True)
    with path.open('a+b') as stream:
        stream.seek(0,2)
        if stream.tell()==0:
            stream.write(b'0');stream.flush()
        stream.seek(0)
        msvcrt.locking(stream.fileno(),msvcrt.LK_NBLCK,1)
        try:
            yield
        finally:
            stream.seek(0)
            msvcrt.locking(stream.fileno(),msvcrt.LK_UNLCK,1)


def stopped_after(mi,command):
    lines=mi.command(command)
    if not any(line.startswith('*stopped') for line in lines):
        mi.stopped()


def check_capture_state(state,window):
    a.require(state['cfsr']==state['hfsr']==0,'CPU fault during condition')
    a.require(state['iser']==[64,262208,0],'IRQ enable set changed')
    a.require(len(window)==32 and window[20]==4 and window[21]==0,
              'original timing window not cleanly frozen')


def save(path, data):
    with path.open('x',encoding='utf-8') as stream:
        json.dump(data,stream,indent=2)


def resume_completed_capture(mi, directory):
    # The watchdog remains active; do not leave a validated capture halted at detach.
    reply = mi.command('-exec-continue')
    acknowledged = any(re.match(r'^\d+\^running(?:,|$)', line) for line in reply)
    stopped = any(line.startswith('*stopped') for line in reply)
    save(directory/'resume-after-capture.json',dict(
        command='-exec-continue',reply=reply,
        resume_request_acknowledged=acknowledged,
        immediate_stop_observed=stopped,cpu_running_independently_verified=False,
        after_frozen_window_and_capture_validation=True))
    a.require(acknowledged and not stopped,'completed capture resume not acknowledged')


def decode_capture(data, stages, variant, selected):
    import sys
    sys.path.insert(0,str(ROOT/'scripts/test'))
    from queue_cost_report import decode, correlate_stages
    result = decode(data,variant)
    a.require(result['case']==selected,'capture is from a different reset/condition')
    if variant != 'control':
        a.require(stages is not None,'missing stage bank')
        result = correlate_stages(result,stages)
    else:
        a.require(stages is None,'control has stage data')
    return result


def execute(backend, selected):
    """First failure stops selection; only owned successfully flashed state is restored."""
    reports, errors = [], []
    restored = False
    try:
        backend.identify()
        backend.flash()
        for index in selected:
            reports.append(backend.capture(index))
    except Exception as error:
        errors.append(repr(error))
    finally:
        try:
            backend.close()
        except Exception as error:
            errors.append('transport-close: '+repr(error))
        if backend.flashed and backend.transport_terminal:
            try:
                backend.restore()
                restored = True
            except Exception as error:
                errors.append('restore: '+repr(error))
    passed = len(reports)==len(selected) and restored and not errors
    return dict(status='passed' if passed else 'failed',reports=reports,errors=errors,
        normal_app_restored=restored,candidate_flashed=backend.flashed,
        hardware_access=backend.hardware_access,performance_acceptance=False)


class Backend:
    def __init__(self,args,plan,out):
        self.args,self.plan,self.out=args,plan,out
        self.resource=plan['resource_admission']
        self.flashed,self.hardware_access,self.transport_terminal=False,False,True
        self.mi,self.server,self.server_log=None,None,None
        self.inputs=dict(self.resource['inputs'])
        for path in [Path(__file__),MI_SOURCE,Path(args.gdb),Path(args.probe_rs),Path(args.powershell),
                     ROOT/'scripts/build/flash_board.ps1',ROOT/'scripts/test/run_app_smoke.ps1',
                     ROOT/'scripts/test/run_mpu_hil.ps1',ROOT/'scripts/lib/queue_cost_hil.py',
                     ROOT/'scripts/lib/queue_cost_admission.py',ROOT/'scripts/test/queue_cost_report.py',
                     ROOT/'scripts/test/svc_stage_report.py',
                     Path(plan['restore']['build_meta']),Path(plan['restore']['elf']).parent/'source_hashes.json',
                     *sorted((ROOT/'scripts/lib').glob('*.ps1')),
                     ROOT/'scripts/config/board_profiles.json']:
            self.inputs[str(path.resolve())]=a.sha(path)
        self.inputs[plan['restore']['elf']]=plan['restore']['elf_sha256']
        save(out/'transport-inputs.json',self.inputs)

    def unchanged(self):
        for path,digest in self.inputs.items():
            a.require(a.sha(path)==digest,'input changed: '+path)

    def run(self,name,command,timeout=120):
        self.unchanged()
        command=[str(part) for part in command]
        save(self.out/(name+'.command.json'),dict(command=command,timeout=timeout))
        with (self.out/(name+'.log')).open('x',encoding='utf-8') as stream:
            try:
                completed=subprocess.run(command,cwd=ROOT,stdout=stream,stderr=subprocess.STDOUT,text=True,timeout=timeout)
            except subprocess.TimeoutExpired:
                # A timed-out wrapper may still own a child transport. Do not compete with it.
                self.transport_terminal=False
                self.wrapper_timeout=True
                save(self.out/(name+'.exit.json'),dict(timeout=True,child_termination_unknown=True))
                raise
        save(self.out/(name+'.exit.json'),dict(exit_code=completed.returncode))
        a.require(completed.returncode==0,name+' failed; no retry')
        return (self.out/(name+'.log')).read_text('utf-8-sig')

    def ps(self,command):
        return [self.args.powershell,'-NoProfile','-Command',command]

    def identify(self):
        text=self.run('foreign-processes',self.ps(
            "Get-CimInstance Win32_Process -Filter \"Name='probe-rs.exe' OR Name='openocd.exe' OR Name='arm-none-eabi-gdb.exe' OR Name='STM32_Programmer_CLI.exe'\" | Select-Object ProcessId,Name | ConvertTo-Json -Compress"),20)
        a.require(not text.strip(),'another debugger is running; leave it untouched')
        self.run('probe-version',[self.args.probe_rs,'--version'],20)
        self.run('gdb-version',[self.args.gdb,'--version'],20)
        self.run('powershell-version',self.ps('$PSVersionTable | ConvertTo-Json -Compress'),20)
        text=self.run('probe-list',[self.args.probe_rs,'list'],20)
        a.require(text.count(self.args.probe)==1,'authorized probe not uniquely enumerated')
        text=self.run('serial-port',self.ps(
            "Get-CimInstance Win32_SerialPort -Filter \"DeviceID='COM6'\" | Select-Object DeviceID,PNPDeviceID | ConvertTo-Json -Compress"),20)
        port=json.loads(text)
        a.require(type(port) is dict and port['DeviceID']=='COM6'
            and 'VID_0483&PID_374B' in port['PNPDeviceID'].upper(),'authorized VCP not found')

    def flash(self):
        self.hardware_access=True
        self.run('flash-fixture',[self.args.powershell,'-NoProfile','-ExecutionPolicy','RemoteSigned','-File',
            'scripts/build/flash_board.ps1','-Board','f411-nucleo','-Image',self.resource['elf'],
            '-Speed','0','-Probe',self.args.probe])
        self.flashed=True
        save(self.out/'flashed.json',dict(elf_sha256=self.resource['elf_sha256'],verified_download=True))

    def open(self,directory):
        a.require(self.mi is None and self.server is None,'previous transport still owned')
        self.transport_terminal=False
        spec=importlib.util.spec_from_file_location('queue_prior_mi',MI_SOURCE)
        module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
        module.GDB=self.args.gdb
        with socket.socket() as sock:
            sock.bind(('127.0.0.1',0));port=sock.getsockname()[1]
        self.server_log=(directory/'server.log').open('x',encoding='utf-8')
        command=[str(self.args.probe_rs),'gdb','--chip','STM32F411RETx','--protocol','swd','--probe',self.args.probe,
                 '--reset-halt','--gdb-connection-string',f'127.0.0.1:{port}']
        self.server=subprocess.Popen(command,cwd=ROOT,stdout=self.server_log,stderr=subprocess.STDOUT)
        save(directory/'owned-process.json',dict(pid=self.server.pid,command=command))
        time.sleep(2)
        a.require(self.server.poll() is None,'owned probe server exited')
        self.mi=module.MI(directory/'mi.log')
        self.mi.command('-gdb-set pagination off')
        self.mi.command('-gdb-set mi-async on')
        self.mi.command('-gdb-set architecture armv7e-m')
        self.mi.command(f'-target-select remote 127.0.0.1:{port}')
        configure_regions(self.mi)

    def capture(self,index):
        self.unchanged()
        directory=self.out/f'case-{index:02d}'
        directory.mkdir(exist_ok=False)
        print(f'Capturing {self.resource["variant"]} case {index}: eight calls, {RUN_SECONDS} s uninterrupted window',flush=True)
        self.open(directory)
        mi=self.mi
        a.require(mi.value('$pc')==self.resource['entry']['reset'] and mi.value('$xpsr')&511==0,
                  'not stopped at fresh Reset')
        # No comparator or debugger freeze setting is borrowed from another session.
        freeze=mi.value('*(unsigned int*)0xe0042008')
        a.require(freeze==0,'pre-existing peripheral debug freeze')
        fp=mi.value('*(unsigned int*)0xe0002000')
        a.require(((fp>>4)&15)==6 and ((fp>>28)&15)==0,'unsupported FPB layout')
        a.require(all(mi.value(f'*(unsigned int*){0xe0002008+4*j:#x}')==0 for j in range(6)),
                  'foreign breakpoint comparator')
        entry=self.resource['entry']['main']
        save(directory/'breakpoint-owner.json',dict(original_fpb_control=fp,main=entry,
            comparators_before=[0]*6,probe_server_pid=self.server.pid))
        mi.console(f'hbreak *{entry:#x}')
        stopped_after(mi,'-exec-continue')
        a.require(mi.value('$pc')==entry and mi.value('$xpsr')&511==0,'selection did not stop at main')
        bank=self.resource['bank']['address']
        a.require(mi.value(f'*(unsigned int*){bank:#x}')==0xffffffff
            and mi.value(f'*(unsigned int*){bank+4:#x}')==0
            and mi.value(f'*(unsigned int*){bank+8:#x}')==0,'fixture already started')
        mi.console(f'set {{unsigned int}}{bank:#x} = {index}')
        a.require(mi.value(f'*(unsigned int*){bank:#x}')==index,'selection write mismatch')
        mi.console('delete breakpoints')
        a.require(all(mi.value(f'*(unsigned int*){0xe0002008+4*j:#x}')==0 for j in range(6)),
                  'owned breakpoint not removed')
        mi.console(f'set {{unsigned int}}0xe0002000 = {(fp&1)|2}')
        a.require(mi.value('*(unsigned int*)0xe0002000')==fp,'FPB control not restored')
        save(directory/'armed.json',dict(case=index,pc=entry,selection_address=bank,
            demcr_before_initialize=mi.value('*(unsigned int*)0xe000edfc'),
            only_task_ram_write='dedicated boot selector before timing initialization',run_seconds=RUN_SECONDS))
        mi.command('-exec-continue')
        started=time.monotonic()
        time.sleep(RUN_SECONDS)
        stopped_after(mi,'-exec-interrupt')
        elapsed=time.monotonic()-started
        elf=ELFFile(io.BytesIO(Path(self.resource['elf']).read_bytes()))
        symbols={s.name:s for s in elf.get_section_by_name('.symtab').iter_symbols()}
        blobs={}
        for name,symbol in sorted(symbols.items()):
            if name=='CORTEXOS_QUEUE_COST' or name=='CORTEXOS_SVC_STAGES' or name.startswith(('CORTEXOS_TIMING_','CORTEXOS_LSE_')):
                address,size=symbol['st_value'],symbol['st_size']
                a.require(size>0 and 0x20000000<=address<=0x20010000-size,'capture bank outside kernel RAM')
                data=mi.memory(address,size)
                with (directory/(name+'.bin')).open('xb') as stream:stream.write(data)
                blobs[name]=data
        state=dict(pc=mi.value('$pc'),xpsr=mi.value('$xpsr'),
            demcr_after_window=mi.value('*(unsigned int*)0xe000edfc'),
            cfsr=mi.value('*(unsigned int*)0xe000ed28'),hfsr=mi.value('*(unsigned int*)0xe000ed2c'),
            iser=[mi.value(f'*(unsigned int*){0xe000e100+4*j:#x}') for j in range(3)],
            elapsed_host_seconds=elapsed)
        save(directory/'stopped.json',state)
        # Preserve the full banks before applying any result assertion.
        window=blobs['CORTEXOS_TIMING_WINDOW']
        check_capture_state(state,window)
        report=decode_capture(blobs['CORTEXOS_QUEUE_COST'],blobs.get('CORTEXOS_SVC_STAGES'),
                              self.resource['variant'],index)
        report.update(window_frozen=True,lse_reference_claimed=False,halt_after_fixed_window=True)
        save(directory/'report.json',report)
        resume_completed_capture(mi,directory)
        self.finish_capture(directory)
        self.unchanged()
        print(f'Captured {self.resource["variant"]} case {index}: eight records passed',flush=True)
        return dict(case=index,report=str(directory/'report.json'),calls=8)

    def finish_capture(self,directory):
        self.close()

    def close(self):
        # These are process objects created here, never names or stale PID files.
        errors=[]
        if self.mi is not None:
            try:self.mi.close()
            except Exception as error:errors.append(error)
            if self.mi.p.poll() is None:
                self.transport_terminal=False
                raise RuntimeError('owned GDB still live; restoration withheld')
            self.mi=None
        if self.server is not None:
            if self.server.poll() is None:
                self.server.terminate();self.server.wait(timeout=15)
            a.require(self.server.poll() is not None,'owned probe server still live')
            self.server=None
        if self.server_log is not None:
            self.server_log.close();self.server_log=None
        self.transport_terminal=not getattr(self,'wrapper_timeout',False)
        if errors:raise RuntimeError(str(errors))

    def restore(self):
        a.require(self.transport_terminal,'live transport prevents restoration')
        self.run('restore-normal',[self.args.powershell,'-NoProfile','-ExecutionPolicy','RemoteSigned','-File',
            'scripts/build/flash_board.ps1','-Board','f411-nucleo','-Image',self.plan['restore']['elf'],
            '-Speed','0','-Probe',self.args.probe,'-ResetAfter'])
        self.run('restore-smoke',[self.args.powershell,'-NoProfile','-ExecutionPolicy','RemoteSigned','-File',
            'scripts/test/run_app_smoke.ps1','-Board','f411-nucleo','-Port',self.args.port,'-Probe',self.args.probe,
            '-ProbeSpeed','0','-Mode','protected-reference','-BuildMeta',self.plan['restore']['build_meta'],
            '-ResetBeforeCapture','-RequireBootBanner'],timeout=90)


class PersistentBackend(Backend):
    """Keep one owned probe/GDB pair; reset between validated complete conditions."""

    def open(self,directory):
        if not getattr(self,'session_started',False):
            super().open(directory)
            self.session_started=True
            self.session_directory=directory
            self.previous_capture=None
            return
        a.require(self.previous_capture is not None,'previous capture not validated')
        a.require(self.mi is not None and self.server is not None
            and self.mi.p.poll() is None and self.server.poll() is None,
            'persistent transport lost; do not reconnect')
        save(directory/'session-reuse.json',dict(
            previous_capture=str(self.previous_capture),
            shared_logs=str(self.session_directory),probe_server_pid=self.server.pid,
            gdb_pid=self.mi.p.pid,reset_command='monitor reset halt'))
        self.previous_capture=None
        stopped_after(self.mi,'-exec-interrupt')
        reply=self.mi.console('monitor reset halt')
        # probe-rs may return an MI success even when its reset operation failed.
        output=''.join(json.loads(line[1:]) for line in reply if line.startswith(('~"','@"')))
        save(directory/'reset-reply.json',dict(reply=reply,console_output=output))
        a.require('Target halted' in output.splitlines()
            and not any('error' in line.lower() for line in output.splitlines()),
            'persistent reset did not confirm target halt')
        self.mi.console('maintenance flush register-cache')
        state=dict(pc=self.mi.value('$pc'),xpsr=self.mi.value('$xpsr'),register_cache_flushed=True)
        save(directory/'fresh-reset.json',state)
        a.require(state['pc']==self.resource['entry']['reset'] and state['xpsr']&511==0,
            'persistent reset did not reach fresh Reset')

    def finish_capture(self,directory):
        a.require(self.mi is not None and self.server is not None
            and self.mi.p.poll() is None and self.server.poll() is None,
            'persistent transport lost after capture')
        self.previous_capture=directory
        save(directory/'session-retained.json',dict(
            probe_server_pid=self.server.pid,gdb_pid=self.mi.p.pid,
            shared_logs=str(self.session_directory),cleanup_at_batch_exit=True))
