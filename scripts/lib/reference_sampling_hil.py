"""Explicit run_mpu_hil ordinary sampling observation; no flashing or task writes."""
import argparse
from datetime import datetime,timezone
import json
from pathlib import Path
import socket
import subprocess
import sys
import time
from uuid import uuid4

import reference_sampling as sampling
import reference_watchdog_hil as ordinary
from timing_calibration import require

common=ordinary.common
ROOT=common.ROOT


def prepare(meta_path,root=ROOT):
    # Reuse exact-image/current-source admission; no loss transaction is used.
    base=ordinary.prepare(meta_path,'member-heartbeat-loss',root)
    data=(Path(meta_path).resolve().parent/'CortexOS.elf').read_bytes()
    return dict(fixture_protocol=sampling.PROTOCOL,profile='release',firmware_sha256=base['firmware_sha256'],
        inputs=base['inputs'],observation_plan=sampling.geometry(data),boot_vectors_line=base['boot_vectors_line'],
        serial_hard_seconds=90,flashed=False,physical_timing_accepted=False,complete_goal=False)


class Reader(common.clock.ReadOnlyTcl):
    def __init__(self,connection,backend,elf_sha256=ordinary.w.ELF_SHA256):
        super().__init__(connection);self.backend=backend
        self.request=sampling.command(elf_sha256)
    def _exchange(self,command):
        b=self.backend
        require(command==self.request,'only fixed sampling reads are permitted')
        require(b.observer_process is not None and b.observer_process.poll() is None
            and b.serial is not None and b.serial.process is not None and b.serial.process.poll() is None,
            'owned observation processes must both be live')
        return super()._exchange(command)
    def read_observation(self):return self._exchange(self.request)


class Backend(ordinary.Backend):
    def prepare_plan(self):return prepare(self.args.build_meta)
    validate_serial=staticmethod(sampling.validate_serial)
    def flash(self):raise ValueError('sampling observation never flashes')
    def observe(self):
        with socket.socket() as reservation:
            reservation.bind(('127.0.0.1',0));port=reservation.getsockname()[1]
        ready='SAMPLING_OBSERVER_READY_'+uuid4().hex
        script=self.run/'observer.tcl'
        script.write_text(common.observer_config(self.args.probe,port)+'echo '+ready+'\n',encoding='ascii')
        self.pins[str(script.resolve())]=common.image.sha(script.read_bytes())
        args=[str(self.args.openocd),'-s',str(self.args.openocd_scripts),'-f',str(script)]
        common.write_json(self.run/'observer.command.json',dict(arguments=args,startup_seconds=10))
        p=None
        try:
            with (self.run/'observer.stdout.log').open('xb') as out,(self.run/'observer.stderr.log').open('xb') as err:
                p=subprocess.Popen(args,cwd=ROOT,stdout=out,stderr=err,creationflags=subprocess.CREATE_NO_WINDOW)
                self.observer_process=p;deadline=time.perf_counter()+10;connection=None
                while time.perf_counter()<deadline:
                    require(p.poll() is None,'sampling observer exited before ready')
                    text=''.join((self.run/('observer.'+name+'.log')).read_text(encoding='utf-8',errors='replace') for name in ('stdout','stderr'))
                    if ready in text:connection=socket.create_connection(('127.0.0.1',port),timeout=1);break
                    time.sleep(.05)
                require(connection is not None,'sampling observer startup deadline')
                with connection,(self.run/'observations.jsonl').open('x',encoding='utf-8') as journal:
                    def emit(value):journal.write(json.dumps(value)+'\n');journal.flush()
                    self.live_reader=Reader(connection,self,self.plan['firmware_sha256'])
                    result=sampling.collect(self.live_reader,emit)
                    common.write_json(self.run/'sampling-observation.json',result)
                    return result
        finally:
            if p is not None:
                error=None
                try:
                    if p.poll() is None:p.terminate()
                    try:p.wait(timeout=5)
                    except subprocess.TimeoutExpired:p.kill();p.wait(timeout=5)
                except (OSError,subprocess.SubprocessError) as failure:error=repr(failure)
                self.process_tree_unknown |= p.poll() is None or error is not None
                common.write_json(self.run/'observer.result.json',dict(pid=p.pid,exit_code=p.returncode,
                    cleanup_error=error,owned_process_stopped=p.poll() is not None,termination_outside_observations=True))
                require(not self.process_tree_unknown,'sampling observer termination unverified')
    def warm_smoke(self):
        super().warm_smoke()
        self.board_state='ordinary-sampling-Flash-matched-warm-smoke-passed'


def sequence(b,confirmed,disconnected):
    require(confirmed is True and disconnected is True,'standing independent F411 authorization required')
    b.preflight();b.identify();b.precondition('before-precondition');b.readback_stage('before-readback');b.reset()
    result=b.observe();serial=b.serial.close()
    require(serial and serial['serial_verified'] is True and result['status']=='ordinary-five-task-sampling-rounds-observed',
        'sampling and serial evidence incomplete')
    b.precondition('after-precondition');b.readback_stage('after-readback');b.warm_smoke()
    for path,digest in b.pins.items():require(common.image.sha(Path(path).read_bytes())==digest,'sampling input changed')
    return result,serial


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','openocd','openocd-scripts','probe-rs','powershell'):parser.add_argument('--'+name,type=Path,required=True)
    for name in ('probe','port'):parser.add_argument('--'+name,required=True)
    for name in ('confirmed-f411','motion-disconnected'):parser.add_argument('--'+name,action='store_true')
    args=parser.parse_args()
    run=ROOT/'runs/mpu-reference-sampling-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6]);run.mkdir(parents=True)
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
        payload=dict(status='ordinary-five-task-sampling-verified' if passed else 'failed',protocol=sampling.PROTOCOL,
            error=error,cleanup_error=cleanup,observation=result,serial=serial,hardware_access=b.hardware_access,flashed=False,
            initial_software_reset_attempted=b.reset_attempted,initial_software_reset_verified=b.reset_verified,
            normal_recovery_verified=passed,board_state=b.board_state,process_tree_unknown=b.process_tree_unknown,
            physical_timing_accepted=False,N13_accepted=False,complete_goal=False,finished_utc=datetime.now(timezone.utc).isoformat())
        common.write_json(run/'execution-inputs.json',b.pins)
        common.write_json(run/'result.json',payload);print(json.dumps(payload,indent=2));print('Artifacts:',run)
    return 0 if passed else 2


if __name__=='__main__':raise SystemExit(main())
