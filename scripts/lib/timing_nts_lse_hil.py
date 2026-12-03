"""Route 1 multi-operator NTS/LSE brackets; offline planning never opens a device."""
import argparse
from fractions import Fraction
import json
from pathlib import Path
import subprocess
import time

from timing_lse_serial_hil import Route1SerialIrqBackend
import timing_lse_metrics_hil as retained
import timing_lse_prepared_readout as readout
import timing_network_reference as network

ROOT, c, metrics = retained.ROOT, retained.h.clock, retained.h.metrics
IMAGE = Route1SerialIrqBackend.image_sha
DEFAULT_HOSTS = ('nts.time.nl','time.cloudflare.com','virginia.time.system76.com')
rational = network.rational


def exact(value):
    if type(value) is dict:
        c.require(set(value) == {'numerator','denominator'} and all(type(v) is int for v in value.values())
                  and value['denominator'] > 0, 'invalid exact rational')
        return Fraction(value['numerator'],value['denominator'])
    c.require(type(value) in (int,Fraction), 'exact integer/Fraction required')
    return Fraction(value)


def integer(value, minimum=0):
    c.require(type(value) is int and value >= minimum, 'invalid nonnegative integer')
    return value


def signature(words):
    value = metrics.clock_signature(words)
    # Only the firmware-owned TIM5/PWR gates change on verified release.
    value['enable'] = [value['enable'][0] & ~(readout.tx.TIMER | readout.tx.PWR)]
    return value


def coverage(frozen):
    c.require(frozen['firmware_sha256'] == IMAGE and frozen['window']['phase'] == 4
              and frozen['window']['invalid'] == 0 and frozen['prepared_release_verified'] is True
              and frozen['halted_double_copy_verified'] is True, 'unverified frozen Route 1 readout')
    bracket = frozen['lse_counter_bracket']
    c.require(all(bracket[k] is True for k in ('cold_prefix_covered','full_metric_window_covered','same_run_reference')),
              'LSE does not cover cold prefix/full metric window')
    ref = frozen['lse_irq_reference']
    c.require(ref['protocol'] == 'lse-irq-record-v2' and ref['record_integrity_verified'] is True, 'LSE record not verified')
    raw = ref['raw']
    c.require(raw['error'] == 0 and 0 < integer(raw['minimum_interval_ticks']) <= integer(raw['maximum_interval_ticks']),
              'invalid capture extrema')
    return bracket,raw


def evaluate_nts_lse_bracket(hosts, frozen, frozen_clocks, *, capture_endpoint_error_ticks=4, in_run_lse_ppm=500):
    endpoint = integer(capture_endpoint_error_ticks)
    drift = Fraction(integer(in_run_lse_ppm),1_000_000)
    c.require(drift < 1, 'LSE drift exceeds bound')
    bracket,raw = coverage(frozen)
    c.require(raw['minimum_interval_ticks'] > endpoint, 'capture error exceeds interval')
    c.require(type(hosts) is list and len(hosts) >= 2 and len(frozen_clocks) == 2, 'multiple hosts and double frozen clocks required')
    names = [row['host'].lower().rstrip('.') for row in hosts]
    c.require(len(set(names)) == len(names) and all('.' in n for n in names), 'distinct DNS hosts required')
    for words in frozen_clocks:
        c.validate_words(words,halted=True)
    baseline, capture_deadline, bands, results = None, None, [], []
    for host in hosts:
        c.require(len(host['events']) == 6, 'A1/N1/B1/A2/N2/B2 required')
        a1,n1,b1,a2,n2,b2 = host['events']
        audits = [a1,b1,a2,b2]
        counts = [network.audit(a) for a in audits]
        for a in audits:
            sig = metrics.clock_signature(a['words'])
            if baseline is None:
                baseline = sig
            c.require(sig == baseline and all(signature(a['words']) == signature(w) for w in frozen_clocks), 'clock signature changed')
            for window in (a['window_before'],a['window_after']):
                deadline = window['end_lo'] | window['end_hi'] << 32
                if capture_deadline is None:
                    capture_deadline = deadline
                c.require(window['phase'] == 2 and window['invalid'] == 0
                          and deadline == capture_deadline
                          and capture_deadline <= integer(bracket['window_end_tick']) <= capture_deadline + 1_000_000,
                          'bracket outside CAPTURE/deadline changed')
        c.require(integer(bracket['first_tim2_tick']) < counts[0] < counts[1] < counts[2] < counts[3]
                  < capture_deadline <= integer(bracket['window_end_tick']) <= integer(bracket['last_tim2_tick']), 'TIM2 bracket outside LSE/window')
        packets = []
        for a,n,b in ((a1,n1,b1),(a2,n2,b2)):
            c.require(n['aead_verified'] is True and n['uid_verified'] is True, 'NTS AEAD/UID unverified')
            c.require(a['after_ns'] <= integer(n['send_ns']) < integer(n['receive_ns']) <= b['before_ns']
                      and n['receive_ns']-n['send_ns'] <= 3_000_000_000, 'NTS exchange not enclosed by SWD reads')
            r,t,e = (exact(n[k]) for k in ('receive','transmit','distance'))
            c.require(0 < r <= t and 0 <= e <= 3, 'invalid NTS timestamps/error distance')
            packets.append((r,t,e))
        c.require(b1['after_ns'] < a2['before_ns'] and n1['request_hex'] != n2['request_hex'], 'reversed/replayed NTS rounds')
        (r1,t1,e1),(r2,t2,e2) = packets
        dmax,dmin = t2-r1+e1+e2, r2-t1-e1-e2
        low_count,high_count = counts[2]-counts[1]-1, counts[3]-counts[0]+1
        c.require(0 < dmin <= dmax and low_count > 0, 'inconclusive bracket')
        low,high = 84*Fraction(low_count)/dmax,84*Fraction(high_count)/dmin
        c.require(0 < low <= high and low <= 100_000_000, 'invalid CPU mean band')
        lse_low = 8*low/((raw['maximum_interval_ticks']+endpoint)*(1+drift))
        lse_high = 8*high/((raw['minimum_interval_ticks']-endpoint)*(1-drift))
        bands.append((low,high,lse_low))
        results.append(dict(host=host['host'],aead_verified=True,cpu_mean_low=rational(low),cpu_mean_high=rational(high),
                            lse_low_cal=rational(lse_low),lse_high_cal=rational(lse_high)))
    c.require(max(b[0] for b in bands) <= min(b[1] for b in bands), 'non-overlapping multi-operator NTS bounds')
    return dict(protocol='n22-nts-lse-bracket-v1',firmware_sha256=IMAGE,hosts=results,
        f_lse_low_cal_hz=rational(min(b[2] for b in bands)),nts_multi_operator_verified=True,
        cpu_overlap_low=rational(max(b[0] for b in bands)),cpu_overlap_high=rational(min(b[1] for b in bands)),
        capture_endpoint_error_ticks=endpoint,in_run_lse_ppm=in_run_lse_ppm,
        traceability_kind='multi-operator-nts-rfc8915-bracket-plus-rm0383-crystal-stability',
        local_calibrated_instrument_used=False,reference_error_independently_verified=False,
        crystal_stability_is_assumption=True,timing_performance_accepted=False,
        evidence=dict(hosts=hosts,frozen=frozen,frozen_clocks=frozen_clocks))


class NTSLSEBackend(Route1SerialIrqBackend):
    def prepare_measurement_plan(self):
        return retained.h.metrics_image.prepare(self.args.build_meta,ROOT,self.args.budget_evidence,lse_reference=True)

    def prepare_plan(self):
        plan = super().prepare_plan()
        self.args.hosts = [h.lower() for h in self.args.hosts]
        c.require(2 <= len(set(self.args.hosts)) == len(self.args.hosts) <= 3, 'two or three distinct NTS hosts required')
        c.require(60 <= self.args.separation_sec <= 95, 'separation must fit 120-second window')
        plan.pop('serial_window')
        plan['prepared_readout'].update(protocol='firmware-lse-frozen-readout-v1',live_window_admission=True,serial_window_admission=False)
        plan['nts_calibration'] = dict(hosts=self.args.hosts,separation_sec=self.args.separation_sec,calibration_only=True)
        for name in ('timing_nts_client.py','timing_nts_lse_hil.py'):
            path = Path(__file__).parent/name
            plan['inputs'][path.relative_to(ROOT).as_posix()] = retained.h.image.sha(path.read_bytes())
        return plan

    def client(self,mode,index,round_index=0):
        self.verify_pins()
        session = self.run/('nts-session-'+str(index)+'.json')
        command = [str(self.args.nts_python),'-B',str(Path(__file__).with_name('timing_nts_client.py')),'--mode',mode]
        command += ['--host',self.args.hosts[index],'--output',str(session)] if mode == 'ke' else ['--session',str(session),'--cookie-index',str(round_index)]
        value = subprocess.run(command,capture_output=True,text=True,timeout=7 if mode == 'ke' else 5)
        c.require(value.returncode == 0, f'nts {mode} failed: {value.stderr.strip()}')
        return json.loads(session.read_text('utf-8') if mode == 'ke' else value.stdout)

    def prefetch_sessions(self):
        self.sessions = [self.client('ke',i) for i in range(len(self.args.hosts))]
        c.require(all(s['host'].lower() == h.lower() and s['tls_version'] == 'TLSv1.3'
                      for h,s in zip(self.args.hosts,self.sessions)), 'NTS session host/TLS mismatch')

    def capture(self,reader,emit,diagnostic):
        c.require(not diagnostic, 'NTS calibration is not a read diagnostic')
        c.require(len(self.sessions) == len(self.args.hosts), 'prefetched NTS sessions required')
        self.control = retained.Control(reader.connection,emit)
        quantum, start = c.host_clock()['resolution_ns'],time.perf_counter_ns()
        self.verify_pins()
        def window():
            raw = reader.read_metric('window')
            value = metrics.window(raw,self.plan)
            emit(dict(event='nts-window',payload_hex=raw.hex(),host_ns=time.perf_counter_ns()))
            return raw,value
        while True:
            _,value = window()
            if value['phase'] == 2:
                break
            c.require(value['phase'] < 2 and time.perf_counter_ns()-start < 12_000_000_000, 'CAPTURE startup deadline')
            time.sleep(0.25)
        deadline_tick = value['end_lo'] | value['end_hi'] << 32
        def audit():
            _,before_window = window()
            before = time.perf_counter_ns()
            words = reader.read(self.plan['addresses'])
            after = time.perf_counter_ns()
            _,after_window = window()
            result = dict(words=words,raw_before_ns=before,raw_after_ns=after,before_ns=before-quantum,
                after_ns=after+quantum,host_resolution_ns=quantum,window_before=before_window,window_after=after_window)
            count = network.audit(result)
            c.require(all(w['phase'] == 2 and (w['end_lo'] | w['end_hi'] << 32) == deadline_tick
                          for w in (before_window,after_window)) and count < deadline_tick, 'NTS bracket left CAPTURE')
            emit(dict(event='nts-clock',**result))
            return result
        hosts = [dict(host=h,events=[]) for h in self.args.hosts]
        round_start = time.perf_counter_ns()
        initial = audit()
        c.require(network.audit(initial)+(self.args.separation_sec+len(hosts)*5+2)*1_000_000 < deadline_tick,
                  'insufficient remaining CAPTURE for both rounds')
        for round_index in range(2):
            if round_index:
                while time.perf_counter_ns() < round_start+self.args.separation_sec*1_000_000_000:
                    time.sleep(1)
            for index,host in enumerate(hosts):
                a = audit()
                c.require(network.audit(a)+5_000_000 < deadline_tick, 'query cannot fit before deadline')
                n = self.client('query',index,round_index)
                b = audit()
                host['events'].extend((a,n,b))
                emit(dict(event='nts-exchange',host=host['host'],round=round_index,**n))
        while True:
            header,value = window()
            if value['phase'] == 4:
                ref = reader.read_metric('lse')
                pub = metrics.lse_irq.publication(ref,self.plan['lse_irq_reference'])
                c.require(pub != 0, 'LSE reference never started before freeze')
                if pub == 2:
                    break
            c.require(time.perf_counter_ns()-start < 135_000_000_000, 'FROZEN deadline')
            time.sleep(0.25)
        clocks = []
        def snapshot_emit(event):
            emit(event)
            if event['event'] == 'prepared-clock':
                clocks.append(event['words'])
        frozen = readout.snapshot(reader,self.plan,snapshot_emit,header,initial['words'],self.control)
        self.prepared_release_verified = frozen['prepared_release_verified']
        self.verify_archives()
        return 'nts-lse-capture.json',evaluate_nts_lse_bracket(hosts,frozen,clocks)


def execute_live(backend,confirmed_f411,motion_disconnected):
    result = None
    try:
        c.require(confirmed_f411 is True and motion_disconnected is True, 'current safety confirmation required')
        backend.preflight()
        backend.prefetch_sessions()
        backend.identify()
        backend.flash()
        backend.readback()
        backend.reset()
        result = backend.observe()
        return result
    finally:
        if backend.hardware_access:
            restoration = backend.restore_normal()
            c.require(restoration['normal_app_restored'] is True, 'ordinary APP restoration failed')
            if result is not None:
                result['normal_app_restored'] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--offline-plan',action='store_true')
    parser.add_argument('--hosts',nargs='+',default=list(DEFAULT_HOSTS))
    parser.add_argument('--separation-sec',type=int,default=85)
    parser.add_argument('--nts-python',type=Path,default=Path('D:/Code/Anaconda3/python.exe'))
    parser.add_argument('--run-dir',type=Path)
    parser.add_argument('--output',type=Path)
    for name in ('openocd','openocd-scripts','probe-rs','powershell'):
        parser.add_argument('--'+name,type=Path)
    parser.add_argument('--confirmed-f411',action='store_true')
    parser.add_argument('--motion-disconnected',action='store_true')
    args = parser.parse_args()
    args.build_meta,args.restore_meta,args.budget_evidence = (ROOT/p for p in (NTSLSEBackend.meta_path,NTSLSEBackend.restore_path,NTSLSEBackend.budget_path))
    args.probe,args.port = '0483:374b:02290191523200213638414B','COM6'
    args.metrics,args.metrics_load,args.normal_build_meta = True,'none',None
    args.timing_protocol,args.read_latency_diagnostic = 'full-v1',False
    backend = NTSLSEBackend(args,args.run_dir)
    if args.offline_plan:
        backend.verify_archives()
        result = dict(status='offline-image-plan-verified',hardware_access=False,network_access=False,plan=backend.prepare_plan())
    else:
        c.require(args.run_dir is not None and all(getattr(args,n) is not None for n in ('openocd','openocd_scripts','probe_rs','powershell')),
                  'live mode requires run directory and explicit tool paths')
        args.run_dir.mkdir(parents=True,exist_ok=False)
        result = execute_live(backend,args.confirmed_f411,args.motion_disconnected)
        retained.h.write_json(args.run_dir/'nts-lse-calibration.json',result)
    text = json.dumps(result,indent=2)
    if args.output:
        args.output.write_text(text+'\n',encoding='utf-8')
    else:
        print(text)


if __name__ == '__main__':
    main()
