"""Retain offline runner regressions and exact-image plans in a new evidence directory."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import zipfile

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'scripts/lib'))
import queue_cost_deadline_admission as a
import queue_cost_hil as h


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    out=parser.parse_args().output.resolve()
    a.require(out.is_relative_to(ROOT/'runs'),'evidence must be under runs')
    out.mkdir(parents=True,exist_ok=False)
    scripts=['scripts/lib/queue_cost_admission.py','scripts/lib/queue_cost_hil.py',
             'scripts/lib/queue_cost_first_stop.py','scripts/test/run_queue_cost_first_stop_tests.py',
             'scripts/lib/queue_cost_clock_fixed_admission.py',
             'scripts/lib/queue_cost_deadline_admission.py',
             'scripts/lib/queue_cost_transport.py','scripts/lib/queue_cost_clock_startup.py',
             'scripts/test/run_queue_clock_startup_tests.py','scripts/test/run_mpu_hil.ps1',
             'scripts/test/run_app_smoke.ps1','scripts/test/run_app_smoke_probe_speed_tests.ps1',
             'scripts/test/run_queue_cost_transport_tests.py','scripts/test/run_queue_cost_admission_tests.py',
             'scripts/test/run_queue_cost_persistent_tests.py',
             'scripts/test/queue_cost_report.py','scripts/test/svc_stage_report.py',
             'scripts/test/run_queue_cost_report_tests.py','scripts/test/run_svc_stage_report_tests.py',
             'scripts/test/run_queue_cost_regression.py']
    hashes={s:a.sha(ROOT/s) for s in scripts}
    with zipfile.ZipFile(out/'checker-source.zip','x',compression=zipfile.ZIP_DEFLATED) as archive:
        for name in scripts:archive.write(ROOT/name,name)
    records=[]
    def run(name,command):
        with (out/(name+'.log')).open('x',encoding='utf-8') as stream:
            result=subprocess.run(command,cwd=ROOT,stdout=stream,stderr=subprocess.STDOUT,text=True,timeout=90)
        record=dict(name=name,command=command,exit_code=result.returncode)
        with (out/(name+'.json')).open('x',encoding='utf-8') as stream:json.dump(record,stream,indent=2)
        records.append(record)
        a.require(result.returncode==0,name+' failed')
    for script in ['run_queue_cost_persistent_tests.py','run_queue_cost_first_stop_tests.py','run_queue_clock_startup_tests.py','run_queue_cost_transport_tests.py','run_queue_cost_admission_tests.py',
                   'run_queue_cost_report_tests.py','run_svc_stage_report_tests.py']:
        run(script[:-3],[sys.executable,'-B',str(ROOT/'scripts/test'/script),'-v'])
    run('probe-speed',['powershell.exe','-NoProfile','-ExecutionPolicy','RemoteSigned','-File',
        str(ROOT/'scripts/test/run_app_smoke_probe_speed_tests.ps1')])
    for variant,(_,directory,_) in a.CASES.items():
        run('formal-'+variant,['powershell.exe','-NoProfile','-ExecutionPolicy','RemoteSigned',
            '-File',str(ROOT/'scripts/test/run_mpu_hil.ps1'),'-BuildMeta',str(ROOT/'runs/build'/directory/'build_meta.json'),
            '-Port','COM6','-Probe',h.PROBE,'-ConfirmF411','-MotionDisconnected','-QueueCostProbe',
            '-QueueCostOfflinePlan','-QueueCostCases','0,6,17,28','-QueueCostRestoreBuildMeta',
            str(h.RESTORE/'build_meta.json'),'-Python',sys.executable])
    a.require(all(a.sha(ROOT/p)==d for p,d in hashes.items()),'runner changed during regression')
    a.require(all(a.sha(ROOT/p)==d for p,d in a.FROZEN.items()),'frozen document changed')
    with (out/'checks.json').open('x',encoding='utf-8') as stream:
        json.dump(dict(status='PASS',checks=records,sources=hashes,frozen=a.FROZEN,
            hardware_access=False,synthetic_transport_tests_not_cpu_evidence=True),stream,indent=2)
    print(json.dumps(dict(status='PASS',checks=len(records),hardware_access=False,output=str(out))))


if __name__=='__main__':main()
