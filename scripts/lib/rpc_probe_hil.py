"""Owned CD25 RPC HIL: full Flash, nonhalting stage reads and ordinary restore."""
import argparse
from datetime import datetime,timezone
from pathlib import Path
import time
from uuid import uuid4

import app_isolation_hil as shared
import core_probe_hil as core
import rpc_probe_observation as observation
import timing_calibration as clock
import timing_hil as common

ROOT = common.ROOT


class FixedReader(clock.ReadOnlyTcl):
    def __init__(self,connection,runtime):
        super().__init__(connection)
        self.request=observation.command(runtime)

    def _exchange(self,command):
        clock.require(command==self.request,'RPC reader accepts only the prepared memory-read plan')
        return super()._exchange(command)


class Backend(core.Backend):
    def prepare_plan(self):
        return observation.prepare(self.args.build_meta,self.args.restore_build_meta,ROOT)

    validate_serial = staticmethod(observation.validate_serial)

    def make_reader(self,connection):
        return FixedReader(connection,self.plan['runtime'])

    def observe(self,diagnostic=False):
        clock.require(not diagnostic and self.epoch_verified and self.serial is not None
            and self.serial.process.poll() is None,'verified epoch and live owned serial collector required')
        deadline=time.monotonic()+self.plan['sampling']['terminal_wait_seconds']
        while time.monotonic()<deadline:
            clock.require(self.serial.process.poll() is None,'RPC serial collector exited before terminal result')
            raw=(self.run/'serial.capture.bin').read_bytes()
            clock.require(len(raw)<=65536,'RPC serial capture exceeded bound')
            if b'MPU_PROBE_RESULT ' in raw and raw.endswith(b'\n'):
                common.write_json(self.run/'terminal-before-observation.json',observation.validate_serial(raw,self.plan))
                return common.Backend.observe(self,diagnostic=False)
            time.sleep(0.02)
        raise ValueError('RPC terminal-result deadline; no memory observation or retry')

    def capture(self,reader,emit,diagnostic):
        clock.require(not diagnostic and self.serial.process.poll() is None,'live collector required')
        previous=None
        result=None
        for index in range(self.plan['sampling']['stable_samples']):
            raw=reader._exchange(reader.request)
            emit(dict(sample=index,kind='raw',raw_ascii=raw.decode('ascii'),host_monotonic_ns=time.monotonic_ns()))
            snapshot=observation.decode(raw,self.plan['runtime'])
            result=observation.validate(snapshot,self.plan)
            emit(dict(sample=index,kind='decoded',snapshot=snapshot,result=result))
            # DHCSR read-to-clear sticky retire/reset evidence is not task state.
            stable={**snapshot,'dhcsr':[snapshot['dhcsr'][0]&~((1<<25)|(1<<24))]}
            if previous is not None: clock.require(stable==previous,'RPC terminal state changed across observations')
            previous=stable
            if index+1<self.plan['sampling']['stable_samples']:
                time.sleep(self.plan['sampling']['separation_seconds'])
        result.update(stable_samples=self.plan['sampling']['stable_samples'],nonhalting_memory_reads=True)
        return 'rpc-stages.json',result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','restore-build-meta','openocd','openocd-scripts','probe-rs','powershell'):
        parser.add_argument('--'+name,type=Path,required=True)
    for name in ('probe','port'): parser.add_argument('--'+name,required=True)
    parser.add_argument('--confirmed-f411',action='store_true')
    parser.add_argument('--motion-disconnected',action='store_true')
    args=parser.parse_args()
    run=ROOT/'runs/mpu-rpc-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    backend=Backend(args,run)
    error=serial=observed=restored=combined=None
    cleanup=[]
    try:
        observed=common.sequence(backend,args.confirmed_f411,args.motion_disconnected)
    except Exception as failure:
        error=repr(failure)
    finally:
        if backend.serial is not None:
            try: serial=backend.serial.close()
            except Exception as failure: cleanup.append(dict(stage='serial-close',error=repr(failure)))
        if error is None and serial is not None and observed is not None:
            try: combined=observation.cross_check(observed,serial)
            except Exception as failure: cleanup.append(dict(stage='cross-check',error=repr(failure)))
        if getattr(backend,'epoch_verified',False) and not backend.process_tree_unknown and backend.serial is not None:
            process=backend.serial.process
            if process is not None and process.poll() is not None and backend.serial.closed:
                try: restored=backend.restore_normal()
                except Exception as failure: cleanup.append(dict(stage='normal-restore',error=repr(failure)))
        try: shared.check_pins(backend.pins)
        except Exception as failure: cleanup.append(dict(stage='input-recheck',error=repr(failure)))
        passed=error is None and not cleanup and combined is not None and restored is not None and not backend.process_tree_unknown
        common.write_json(run/'result.json',dict(status='passed' if passed else 'failed',protocol=observation.PROTOCOL,
            error=error,cleanup_errors=cleanup,serial=serial,observation=observed,stage_cross_check=combined,
            restoration=restored,hardware_access=backend.hardware_access,process_tree_unknown=backend.process_tree_unknown,
            board_state=backend.board_state,dedicated_resource_accepted=bool(backend.plan and backend.plan.get('dedicated_resource_accepted')),
            N10_accepted=False,full_resource_accepted=False,timing_accepted=False,complete_goal=False,
            finished_utc=datetime.now(timezone.utc).isoformat()))
        print('Artifacts:',run)
    return 0 if passed else 2


if __name__=='__main__': raise SystemExit(main())
