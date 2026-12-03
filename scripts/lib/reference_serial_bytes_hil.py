"""One explicit byte/line diagnostic on the fixed ordinary B8F candidate."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
from uuid import uuid4

import reference_resource_hil as original
import serial_byte_replay

ROOT=original.ROOT
require=original.require
ELF_SHA='B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69'


class Backend(original.Backend):
    SERIAL_BYTE_DIAGNOSTIC=True

    def prepare_plan(self):
        plan=super().prepare_plan()
        require(plan['profile']=='release' and plan['firmware_sha256']==ELF_SHA,
                'byte diagnostic requires exact current ordinary B8F Release')
        self.load_id=self.run.name+'-bytes'
        self.load_directory=ROOT/'runs/soak'/self.load_id
        require(not self.load_directory.exists(),'byte diagnostic load directory already exists')
        for name in ('scripts/lib/reference_serial_bytes_hil.py','scripts/lib/serial_byte_replay.py',
                     'scripts/lib/app_serial_bytes.cs'):
            plan['inputs'][name]=original.common.image.sha((ROOT/name).read_bytes())
        plan.update(diagnostic_only=True,serial_byte_protocol='serial-byte-diagnostic-v1')
        original.common.write_json(self.run/'load-location.json',dict(directory=self.load_directory.relative_to(ROOT).as_posix(),diagnostic_only=True))
        return plan

    def load_arguments(self):
        return ['-CaptureSerialBytes','-RunId',self.load_id]

    def read_resources(self):
        raise ValueError('Byte diagnostic cannot collect or accept resource watermarks')


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','resource-budget','resource-evidence','openocd','openocd-scripts','probe-rs','powershell'):
        parser.add_argument('--'+name,type=Path,required=True)
    parser.add_argument('--probe',required=True);parser.add_argument('--port',required=True)
    parser.add_argument('--confirmed-f411',action='store_true');parser.add_argument('--motion-disconnected',action='store_true')
    args=parser.parse_args()
    run=ROOT/'runs/mpu-serial-byte-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    backend=Backend(args,run)
    result=dict(status='incomplete',diagnostic_only=True,started_utc=datetime.now(timezone.utc).isoformat(),
                full_resource_accepted=False,timing_performance_accepted=False,goal_complete=False)
    code=1
    try:
        require(args.confirmed_f411 and args.motion_disconnected,'explicit known-board selection required')
        backend.preflight();backend.identify();backend.readback();backend.load()
        result.update(status='byte-diagnostic-load-completed',elf_sha256=backend.plan['firmware_sha256'])
        code=0
    except Exception as error:
        result.update(status='failed',error=str(error))
    finally:
        folder=getattr(backend,'load_directory',None)
        if folder is not None and not backend.process_tree_unknown and (folder/'byte-capture.json').exists():
            try:
                replay=serial_byte_replay.replay(folder)
                original.common.write_json(run/'byte-replay.json',replay)
                result.update(raw_byte_line_correspondence_verified=True,raw_bytes=replay['bytes'],raw_chunks=replay['chunks'])
            except Exception as error:
                result.update(status='failed',byte_replay_error=str(error));code=1
        elif code==0:
            result.update(status='failed',byte_replay_error='missing byte capture summary');code=1
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(),hardware_access=backend.hardware_access,
            board_state=backend.board_state,process_tree_unknown=backend.process_tree_unknown,
            flashed=False,reset=False,MSP_observation_reached=False,
            load_directory=folder.relative_to(ROOT).as_posix() if folder is not None else None)
        original.common.write_json(run/'result.json',result)
        print(json.dumps(result,indent=2));print('Artifacts:',run)
    return code


if __name__=='__main__':raise SystemExit(main())
