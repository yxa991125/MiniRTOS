"""Exact-image queue-cost HIL planning and bounded device execution."""
import argparse
from datetime import datetime
import io
import json
from pathlib import Path
import struct
import uuid

from elftools.elf.elffile import ELFFile
import queue_cost_admission as admission
import queue_cost_clock_fixed_admission as clock_fixed
import queue_cost_deadline_admission as deadline

ROOT = admission.ROOT
PROBE = '0483:374b:02290191523200213638414B'
RESTORE = ROOT/'runs/build/20261117_192051_a14048_f411-nucleo_release_protected-reference'
RESTORE_SHA = '43BA35DEE6C6FFFE0B84FE9F4CD1FB884373D89A6B37A2835BA0F80D0758B2E6'


def cases(value):
    admission.require(isinstance(value,str) and value and all(s.isdecimal() for s in value.split(',')),
                      'explicit comma-separated cases required')
    result = [int(s) for s in value.split(',')]
    admission.require(len(result) == len(set(result)) and all(0 <= n < 32 for n in result),
                      'duplicate or out-of-range case')
    return result


def restore_plan(path):
    path = Path(path).resolve()
    admission.require(path == RESTORE/'build_meta.json', 'exact retained ordinary restore required')
    meta = admission.read_json(path)
    image = RESTORE/'CortexOS.elf'
    admission.require(meta['mode'] == 'protected-reference' and meta['profile'] == 'release'
        and meta['board'] == 'f411-nucleo' and meta['status'] == 'passed'
        and meta['firmware_sha256'] == RESTORE_SHA and admission.sha(image) == RESTORE_SHA,
        'ordinary restore identity mismatch')
    elf = ELFFile(io.BytesIO(image.read_bytes()))
    identity = struct.unpack('<8I',elf.get_section_by_name('.cortexos.identity').data())
    admission.require(identity == (0x43584944,1,32,1,11,0,3,0), 'ordinary native identity mismatch')
    return dict(build_meta=str(path), elf=str(image), elf_sha256=RESTORE_SHA,
        current_source_match_claimed=False,
        recovery='Verified download followed by fresh serial entry and five-command smoke')


def make_plan(args):
    if not args.offline_plan:
        for name in ('gdb','probe_rs','powershell'):
            value=getattr(args,name,None)
            admission.require(value and Path(value).is_file(),'explicit executable required: '+name)
    admission.require(args.probe == PROBE and args.port == 'COM6', 'fixed authorized endpoint required')
    admission.require(args.confirmed_f411 and args.motion_disconnected, 'standing board authorization flags required')
    selected = cases(args.cases)
    checker = (deadline if deadline.accepts(args.build_meta) else
               clock_fixed if clock_fixed.accepts(args.build_meta) else admission)
    resource = checker.preflight(args.build_meta)
    startup=getattr(args,'clock_startup',False)
    first_stop=getattr(args,'first_stop',False)
    persistent=getattr(args,'persistent_session',False)
    admission.require(sum((startup,first_stop,persistent))<=1, 'diagnostic modes are exclusive')
    if first_stop:
        from queue_cost_first_stop import contract
        admission.require(selected==[22], 'first-stop diagnosis requires only case 22')
        contract(resource)
    if startup:
        from queue_cost_clock_startup import contract
        admission.require(selected==[0],'startup observation requires only case 0')
        contract(resource)
    return dict(status='offline-plan-passed' if args.offline_plan else 'device-plan-passed', protocol='queue-cost-hil-v1',
        cases=selected, calls_per_case=0 if startup or first_stop else 8,
        target_calls=0 if startup or first_stop else 8*len(selected),
        clock_startup_observation=startup,
        first_stop_diagnostic=first_stop,
        persistent_session=persistent,
        resource_admission=resource, restore=restore_plan(args.restore_build_meta),
        hardware_access=False, experiment_executed=False,
        execution_gate='Exact endpoint, unchanged inputs, exclusive transport and first-failure stop',
        condition_protocol=('Single condition 22 diagnostic; boot selector at main; first panic/reset stop '
            'within five seconds; no performance samples; restore ordinary APP' if first_stop else
            'One reset per condition; selection at main before clock initialization; '
            'continuous CPU execution through sampling; read only after completion; first failure stops batch'),
        performance_acceptance=False)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--build-meta',type=Path,required=True)
    p.add_argument('--restore-build-meta',type=Path,required=True)
    p.add_argument('--probe',required=True)
    p.add_argument('--port',required=True)
    p.add_argument('--cases',required=True)
    p.add_argument('--offline-plan',action='store_true')
    p.add_argument('--confirmed-f411',action='store_true')
    p.add_argument('--motion-disconnected',action='store_true')
    p.add_argument('--gdb',type=Path)
    p.add_argument('--probe-rs',type=Path)
    p.add_argument('--powershell',type=Path)
    p.add_argument('--clock-startup',action='store_true')
    p.add_argument('--first-stop',action='store_true')
    p.add_argument('--persistent-session',action='store_true')
    args = p.parse_args()
    result = make_plan(args)
    out = ROOT/'runs/queue-cost-hil'/f'{datetime.now():%Y%m%d-%H%M%S}-{uuid.uuid4().hex[:6]}'
    out.mkdir(parents=True,exist_ok=False)
    result['runner_sha256'] = admission.sha(Path(__file__))
    result['admission_checker_sha256'] = admission.sha(Path(admission.__file__))
    with (out/('offline-plan.json' if args.offline_plan else 'device-plan.json')).open('x',encoding='utf-8') as stream:
        json.dump(result,stream,indent=2)
    if not args.offline_plan:
        import queue_cost_transport as transport
        print(json.dumps(dict(output=str(out),status='device-plan-passed')),flush=True)
        backend=None
        try:
            with transport.endpoint_lock(out.parent/'f411-endpoint.lock'):
                backend_type=transport.Backend
                if args.persistent_session:
                    backend_type=transport.PersistentBackend
                if args.clock_startup:
                    from queue_cost_clock_startup import ClockStartupBackend
                    backend_type=ClockStartupBackend
                if args.first_stop:
                    from queue_cost_first_stop import FirstStopBackend
                    backend_type=FirstStopBackend
                backend=backend_type(args,result,out)
                result=transport.execute(backend,result['cases'])
                result['clock_startup_observation']=args.clock_startup
                result['first_stop_diagnostic']=args.first_stop
                result['persistent_session']=args.persistent_session
        except Exception as error:
            result=dict(status='failed',errors=[repr(error)],
                        hardware_access=bool(backend and backend.hardware_access),
                        normal_app_restored=result.get('normal_app_restored',False),performance_acceptance=False)
        transport.save(out/'result.json',result)
        print(json.dumps(dict(status=result['status'],output=str(out),
            calls=sum(r['calls'] for r in result.get('reports',[])),
            normal_app_restored=result['normal_app_restored'])),flush=True)
        raise SystemExit(0 if result['status']=='passed' else 1)
    print(json.dumps(dict(status=result['status'],output=str(out),variant=result['resource_admission']['variant'],
                         cases=result['cases'],hardware_access=False)))


if __name__ == '__main__':
    main()
