"""Formal after-terminal resource observation; reuse native context HIL ownership."""
import argparse
from datetime import datetime
from pathlib import Path
import re
from uuid import uuid4

import app_isolation_hil as shared
import context_probe_hil as context
import context_probe_image as image
import context_resource_observation as resource
import timing_hil as common
from timing_calibration import require

ROOT=common.ROOT


class Backend(context.Backend):
    def preflight(self):
        super().preflight()
        history=self.plan['resource_observation']['historical_inputs']
        for name,digest in history.items():
            self.pins[str((ROOT/name).resolve())]=digest
        common.write_json(self.run/'historical-inputs.json',history)

    def prepare_plan(self):
        plan=image.prepare(self.args.build_meta,ROOT)
        plan['resource_observation']=resource.prepare(plan,self.args.resource_evidence,ROOT)
        plan['inputs'].update(plan['resource_observation']['inputs'])
        for name in ('scripts/test/run_mpu_hil.ps1','scripts/lib/context_resource_hil.py',
            'scripts/lib/context_resource_observation.py','scripts/lib/context_probe_hil.py',
            'scripts/lib/context_probe.py','scripts/lib/app_isolation_hil.py','scripts/lib/app_isolation_serial.ps1',
            'scripts/lib/reference_resources.py'):
            plan['inputs'][name]=image.sha((ROOT/name).read_bytes())
        # The existing nonhalting context observation and all of its timing limits stay unchanged.
        plan['sampling']=dict(samples=3,settle_ns=1_000_000_000,period_ns=5_500_000_000,
            max_read_ns=1_000_000_000,total_ns=16_000_000_000,min_span_ns=10_000_000_000)
        return plan

    def observe(self,diagnostic=False):
        result=super().observe(diagnostic)
        require(self.serial is not None and self.serial.process.poll() is None,'same live owned context collector')
        tick=result['samples'][-1]['observation']['tick']
        script=self.run/'context-stack-read.tcl'
        script.write_text(resource.script(self.plan['resource_observation'],common.observer_config(self.args.probe)),encoding='ascii')
        self.pins[str(script.resolve())]=image.sha(script.read_bytes())
        self.board_state='context-terminal-resource-read-started'
        try:
            out,err=self.invoke('context-stack-read',[self.args.openocd,'-s',self.args.openocd_scripts,'-f',script],30)
            text=out+'\n'+err
            require(text.count('CONTEXT_RESTORED_AND_RESUMED')==1,'context resource halt cleanup unverified')
            self.board_state='context-resource-debug-restored-resumed'
            observed=resource.decode(text,self.plan,tick)
            common.write_json(self.run/'stack-observation.json',observed)
            result['stack_observation']=observed
            return result
        except Exception:
            text='\n'.join(p.read_text(encoding='utf-8',errors='replace') for p in
                (self.run/'context-stack-read.stdout.log',self.run/'context-stack-read.stderr.log') if p.exists())
            if text.count('CONTEXT_RESTORED_AND_RESUMED')==1:
                self.board_state='context-resource-read-failed-debug-restore-reported'
            elif text.count('CONTEXT_FREEZE_ORIGINAL=00000000')==1 and not self.process_tree_unknown:
                cleanup=self.run/'context-stack-cleanup.tcl'
                cleanup.write_text(common.observer_config(self.args.probe)+
                    'mww 0xE0042008 0\nset restored [lindex [read_memory 0xE0042008 32 1] 0]\nresume\n'
                    'if {$restored != 0} { error {Context cleanup failed} }\necho CONTEXT_FAILURE_CLEANED_AND_RESUMED\nshutdown\n',encoding='ascii')
                self.pins[str(cleanup.resolve())]=image.sha(cleanup.read_bytes())
                try:
                    out,err=self.invoke('context-stack-cleanup',[self.args.openocd,'-s',self.args.openocd_scripts,'-f',cleanup],15)
                    if 'CONTEXT_FAILURE_CLEANED_AND_RESUMED' in out+err:
                        self.board_state='context-resource-read-failed-cleaned-resumed'
                except Exception as failure:
                    common.write_json(self.run/'context-stack-cleanup-error.json',dict(error=repr(failure)))
            raise


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','resource-evidence','openocd','openocd-scripts','probe-rs','powershell'):
        parser.add_argument('--'+name,type=Path,required=True)
    for name in ('probe','port'):
        parser.add_argument('--'+name,required=True)
    parser.add_argument('--confirmed-f411',action='store_true')
    parser.add_argument('--motion-disconnected',action='store_true')
    args=parser.parse_args()
    run=ROOT/'runs/mpu-context-resource-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    backend=Backend(args,run)
    ram,serial,error,cleanup=None,None,None,None
    try:
        ram=common.sequence(backend,args.confirmed_f411,args.motion_disconnected)
    except Exception as failure:
        error=repr(failure)
    finally:
        if (run/'observer.command.json').exists() and not (run/'observer.result.json').exists():
            backend.process_tree_unknown=True
        if backend.serial is not None:
            try:
                serial=backend.serial.close()
            except Exception as failure:
                cleanup=repr(failure)
        try:
            shared.check_pins(backend.pins)
        except Exception as failure:
            cleanup=repr(failure)
        passed=ram is not None and serial is not None and error is None and cleanup is None and not backend.process_tree_unknown
        common.write_json(run/'result.json',dict(status='passed' if passed else 'failed',error=error,cleanup_error=cleanup,
            hardware_access=backend.hardware_access,board_state=backend.board_state,process_tree_unknown=backend.process_tree_unknown,
            context_fixture_verified=passed,stack_observation_verified=passed,normal_app_restored=False,
            ram_observation=ram,serial=serial,full_resource_accepted=False,runtime_margin_accepted=False,
            physical_microsecond_cost_accepted=False,complete_goal=False))
        print('Artifacts:',run,flush=True)
    return 0 if passed else 2


if __name__=='__main__':
    raise SystemExit(main())
