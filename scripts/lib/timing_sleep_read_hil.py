"""Finite WFI/awake background-read diagnostic; no performance acceptance."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import struct
import time
from uuid import uuid4

import timing_lse_metrics_hil as retained
from timing_lse_clock_fixed import ClockFixedIrqBackend
import timing_sleep_read_image as binding

h = retained.h
ROOT = h.ROOT
RUN_ROOT = ROOT/'runs/queue-cost/20261125-sleep-read-diagnostic'
BUILDS = {
    'wfi': ('20261125_013713_9685e0', '248BD3DEBD5E45BD9A58B26413E9F8855291184C21454E6C2235B4C54AA76AEC'),
    'awake': ('20261125_013750_1cfb12', 'EF4FAB9FFFED1417753FDFC67BA96B4C32316470E28D6881EE7A5BDCF3385718'),
}
RESTORE = 'runs/build/20261125_013831_8c102f_f411-nucleo_release_protected-reference/build_meta.json'
NORMAL = '0082524B2F8B128FE95CE9B4DA16EE4E1713F403C4BE955866EE09B7A2BCC08E'
READS = 8


def build_path(mode):
    return ROOT/('runs/build/'+BUILDS[mode][0]+'_f411-nucleo_release_protected-reference-timing')


def packet(addresses):
    return ('concat [read_memory 0xe000edf0 32 1] [read_memory 0xe0042004 32 1] '
            '[read_memory 0x08000000 32 16] ['+h.clock.read_command(addresses)+'] '
            '[read_memory 0xe000edf0 32 1]')


def decode(raw, addresses, expected_flash, *, halted=False):
    values = h.clock.parse_values(raw)
    count = sum(n for _,_,n in h.clock.spans(addresses))
    h.clock.require(len(values) == count+19,'sleep read packet length')
    words = h.clock.parse_words(' '.join(map(str,values[18:-1])).encode('ascii'),addresses)
    try:
        h.clock.validate_words(words,halted=halted)
        valid, error = True, None
    except ValueError as failure:
        valid, error = False, str(failure)
    return dict(dhcsr_before=values[0],dhcsr_after=values[-1],dbgmcu_cr=values[1],
        sleep_before=bool(values[0] & (1<<18)),sleep_after=bool(values[-1] & (1<<18)),
        halt_before=bool(values[0] & (1<<17)),halt_after=bool(values[-1] & (1<<17)),
        flash_words=values[2:18],flash_matches=values[2:18] == expected_flash,
        words=words,clock_record_valid=valid,validation_error=error)


class SleepReadBackend(ClockFixedIrqBackend):
    normal_sha = NORMAL
    restore_path = RESTORE

    def __init__(self,args,run):
        self.mode = args.sleep_read
        self.meta_path = (build_path(self.mode)/'build_meta.json').relative_to(ROOT).as_posix()
        self.image_sha = BUILDS[self.mode][1]
        super().__init__(args,run)

    def prepare_measurement_plan(self):
        return h.image.prepare(self.args.build_meta,ROOT)

    def prepare_plan(self):
        # Reuse exact board/image/restore/source checks, not formal metric acceptance.
        plan = retained.Backend.prepare_plan(self)
        self.verify_archives()
        for name in ('timing_sleep_read_hil.py','timing_sleep_read_image.py'):
            path = ROOT/'scripts/lib'/name
            plan['inputs'][path.relative_to(ROOT).as_posix()] = h.image.sha(path.read_bytes())
        plan['inputs'][self.args.budget_evidence.relative_to(ROOT).as_posix()] = h.image.sha(self.args.budget_evidence.read_bytes())
        for name,digest in self.proof['inputs'].items(): plan['inputs'][name] = digest
        plan['idle_read_diagnostic'] = dict(mode=self.mode,reads=READS,period_seconds=.2,
            automatic_retries=0,performance_samples=0,load_executed=False,
            register_writes=False,final_halted_control=True)
        return plan

    def verify_archives(self):
        path = self.args.budget_evidence.resolve()
        h.clock.require(path == RUN_ROOT/'admission.json','exact diagnostic admission path required')
        proof = json.loads(path.read_text('utf-8'))
        h.clock.require(proof['status']=='idle-read-static-admitted' and proof['hardware_access'] is False,
                        'diagnostic static admission required')
        h.clock.require(proof['images'] == {k:v[1] for k,v in BUILDS.items()},'diagnostic image pair mismatch')
        h.clock.require(bool(proof['inputs']),'empty diagnostic admission')
        for name,digest in proof['inputs'].items():
            source = (ROOT/name).resolve(); source.relative_to(ROOT)
            h.clock.require(h.image.sha(source.read_bytes()) == digest,'diagnostic evidence changed: '+name)
        raw = {k:(build_path(k)/'CortexOS.elf').read_bytes() for k in BUILDS}
        h.clock.require(all(h.image.sha(raw[k]) == BUILDS[k][1] for k in raw),'diagnostic image changed')
        h.clock.require(binding.pair(raw['wfi'],raw['awake']) == proof['pair'],'diagnostic pair proof differs')
        self.proof = proof

    def make_reader(self,connection):
        return h.Backend.make_reader(self,connection)

    def capture(self,reader,emit,diagnostic):
        control = retained.Control(reader.connection,emit)
        raw = (build_path(self.mode)/'CortexOS.elf').read_bytes()
        vector, = [data[:64] for header,data in binding.loads(raw) if header[1] == 0x08000000]
        expected = list(struct.unpack('<16I',vector))
        addresses = self.plan['addresses']
        records = []
        # Fixed observations, not retries until one succeeds. Transport failure stops.
        for index in range(READS):
            if index: time.sleep(.2)
            row = decode(control.call('running-'+str(index),packet(addresses)),addresses,expected)
            row['index'] = index
            h.write_json(self.run/('running-'+str(index)+'.json'),row)
            h.clock.require(not row['halt_before'] and not row['halt_after'],'unexpected halted target')
            if records: h.clock.require(row['dbgmcu_cr']==records[0]['dbgmcu_cr'],'debug configuration changed')
            records.append(row)
        command = ('set code [catch {halt; wait_halt 500; set data ['+packet(addresses)+']} err]; '
            'set resumed [catch {resume} resume_error]; if {$code} {error $err}; '
            'if {$resumed} {error $resume_error}; set data')
        stopped = decode(control.call('halted-control',command),addresses,expected,halted=True)
        h.write_json(self.run/'halted-control.json',stopped)
        h.clock.require(stopped['halt_before'] and stopped['halt_after'],'halted control did not halt')
        h.clock.require(stopped['dbgmcu_cr']==records[0]['dbgmcu_cr'],'halt changed debug configuration')
        return 'sleep-read.json',dict(diagnostic_only=True,mode=self.mode,records=records,
            halted=stopped,performance_samples=0,timing_performance_accepted=False,
            valid_running_reads=sum(r['flash_matches'] and r['clock_record_valid'] for r in records),
            halted_control_valid=stopped['flash_matches'] and stopped['clock_record_valid'])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','restore-meta','budget-evidence','openocd','openocd-scripts','probe-rs','powershell'):
        parser.add_argument('--'+name,required=True,type=Path)
    parser.add_argument('--probe',required=True)
    parser.add_argument('--port',required=True)
    parser.add_argument('--sleep-read',choices=tuple(BUILDS),required=True)
    parser.add_argument('--cube-programmer',type=Path)
    parser.add_argument('--offline-plan',action='store_true')
    args = parser.parse_args()
    args.build_meta,args.restore_meta,args.budget_evidence = (p.resolve() for p in (args.build_meta,args.restore_meta,args.budget_evidence))
    args.metrics,args.metrics_load,args.metrics_cts = True,'normal',False
    args.timing_protocol,args.normal_build_meta = 'full-v1',None
    run = ROOT/'runs/mpu-lse-load-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    backend_type = SleepReadBackend
    if args.cube_programmer:
        from timing_sleep_read_vendor import VendorSleepReadBackend
        backend_type = VendorSleepReadBackend
    backend = backend_type(args,run)
    result = dict(status='incomplete',diagnostic_only=True,performance_samples=0,
                  timing_performance_accepted=False,normal_app_restored=False,mode=args.sleep_read)
    try:
        if args.offline_plan:
            backend.preflight()
            result['status'] = 'offline-plan-checked'
        else:
            value = h.sequence(backend,True,True)
            result.update(status='sleep-read-recorded',valid_running_reads=value['valid_running_reads'],
                          halted_control_valid=value['halted_control_valid'])
    except Exception as error: result.update(status='failed',error=str(error))
    finally:
        result['hardware_access'] = backend.hardware_access
        try:
            if backend.reset_confirmed and not backend.process_tree_unknown:
                result['normal_restore'] = backend.restore_normal()
                result['normal_app_restored'] = True
        except Exception as error: result.update(status='failed',restore_error=str(error))
        result.update(process_tree_unknown=backend.process_tree_unknown,finished_utc=datetime.now(timezone.utc).isoformat())
        h.write_json(run/'result.json',result)
    print('Artifacts: '+str(run))
    print(json.dumps(result,indent=2))
    return 0 if result['status'] != 'failed' else 1


if __name__ == '__main__': raise SystemExit(main())
