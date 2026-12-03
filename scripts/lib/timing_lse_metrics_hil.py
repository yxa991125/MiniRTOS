"""Exact normal-load timing with an owned polling or native-IRQ reference."""
import argparse
from datetime import datetime,timezone
from fractions import Fraction
import json
from pathlib import Path
import re
import struct
import time
import sys
from uuid import uuid4

import timing_hil as h
import timing_lse_transaction as tx
import timing_lse_window as burst
import timing_retained_sources as retained_sources

ROOT=h.ROOT
if __name__ == '__main__':
    # Exact-pair extensions must inherit this collector, not a second import
    # of the same classes when the formal CLI invokes this file directly.
    sys.modules['timing_lse_metrics_hil'] = sys.modules[__name__]
IMAGE='BE567178D20CBAB87AA705E4010142F14B2FFC15E8FA37172A11EFD23FE7C701'
NORMAL='2D452689E68BF45514EAC63A27FB16DC6341BF1DBE292F7674888F840B8F0CAD'
META='runs/build/20261116_235955_6cc07c_f411-nucleo_release_protected-reference-timing/build_meta.json'
RESTORE='runs/build/20261117_000057_24da89_f411-nucleo_release_protected-reference/build_meta.json'


class Control:
    """Finite owned sampler commands, distinct from the passive metric reader."""
    def __init__(self,connection,emit):
        h.clock.require(connection.getpeername()[0] in ('127.0.0.1','::1'),'local owned observer required')
        self.connection,self.emit,self.failed=connection,emit,False

    def call(self,label,command):
        h.clock.require(not self.failed,'failed LSE transport cannot retry')
        raw=b'';start=time.perf_counter_ns();deadline=time.monotonic()+1
        try:
            self.connection.settimeout(1)
            self.connection.sendall(command.encode('ascii')+b'\x1a')
            while True:
                left=deadline-time.monotonic();h.clock.require(left>0,'LSE RPC deadline')
                self.connection.settimeout(left);chunk=self.connection.recv(4096)
                h.clock.require(bool(chunk),'LSE RPC closed');raw+=chunk
                h.clock.require(len(raw)<=16385,'LSE RPC size')
                if b'\x1a' in raw:
                    h.clock.require(raw.endswith(b'\x1a') and raw.count(b'\x1a')==1,'LSE RPC framing')
                    return raw[:-1]
        except (OSError,ValueError):self.failed=True;raise
        finally:self.emit(dict(event='lse-command',label=label,before_ns=start,
            after_ns=time.perf_counter_ns(),command=command,raw_hex=raw.hex(),failed=self.failed))


class Load(h.metrics_load.NormalLoad):
    def __init__(self,backend,reader,emit):
        super().__init__(backend);self.reader=reader;self.emit=emit;self.next_due=0

    def observe_window(self,window):
        finished=super().observe_window(window)
        if window['phase']==2 and self.started is not None and time.monotonic()>=self.next_due:
            self.backend.sample_reference(self.reader,self.emit)
            self.next_due=time.monotonic()+20
        return finished


class Backend(h.MetricsBackend):
    irq_capture=False
    image_sha=IMAGE
    normal_sha=NORMAL
    meta_path=META
    restore_path=RESTORE

    def __init__(self,args,run):
        super().__init__(args,run)
        self.power_attempted=self.lse_attempted=self.timer_attempted=False
        self.before=None;self.pwr_before=None;self.last_tick=None;self.samples=[]
        self.reset_confirmed=False;self.load=None;self.control=None

    def prepare_measurement_plan(self):
        return super().prepare_plan()

    def prepare_plan(self):
        h.clock.require(self.args.probe=='0483:374b:02290191523200213638414B' and self.args.port=='COM6',
            'explicit known independent F411 endpoint required')
        h.clock.require(self.args.build_meta.resolve()==ROOT/self.meta_path,'exact measurement receipt required')
        h.clock.require(self.args.restore_meta.resolve()==ROOT/self.restore_path,'exact ordinary restore receipt required')
        plan=self.prepare_measurement_plan()
        h.clock.require(plan['firmware_sha256']==self.image_sha and plan['profile']=='release','exact measurement Release required')
        normal_meta=json.loads(self.args.restore_meta.read_text(encoding='utf-8-sig'))
        h.clock.require(normal_meta['firmware_sha256']==self.normal_sha and normal_meta['mode']=='protected-reference'
            and normal_meta['status']=='passed' and normal_meta['profile']=='release','ordinary restore identity')
        normal_dir=self.args.restore_meta.resolve().parent
        h.clock.require(h.image.sha((normal_dir/'CortexOS.elf').read_bytes())==self.normal_sha,'ordinary restore image')
        extra=[self.args.restore_meta.resolve(),normal_dir/'source_hashes.json',normal_dir/'CortexOS.elf']
        for row in json.loads((normal_dir/'source_hashes.json').read_text(encoding='utf-8-sig')):
            path=retained_sources.resolve(ROOT,row['path'],getattr(self.args,'retained_serial_sources',False))
            h.clock.require(h.image.sha(path.read_bytes())==row['sha256'].upper(),'ordinary input drift')
            extra.append(path)
        extra.extend(ROOT/name for name in ('scripts/lib/timing_lse_metrics_hil.py',
            'scripts/lib/timing_lse_transaction.py','scripts/lib/timing_lse_window.py',
            'scripts/test/run_app_smoke.ps1','scripts/lib/app_test_image.ps1','scripts/lib/app_serial.ps1',
            'scripts/lib/app_framing.ps1'))
        if self.irq_capture:
            extra.append(ROOT/'scripts/lib/timing_lse_irq.py')
        for path in extra:plan['inputs'][path.relative_to(ROOT).as_posix()]=h.image.sha(path.read_bytes())
        if self.irq_capture:
            plan.update(lse_acquisition=dict(protocol='lse-native-irq-load-v1',periods=1024,
                automatic_retries=0,changes_cpu_code=False,reference_error_ppm=None,
                counter_alias_excluded=False,capture_freshness_verified=False,
                full_metric_window_covered=False,cold_prefix_covered=False,
                frequency_floor_hz=None,timing_performance_accepted=False))
        else:
            plan.update(lse_reference=dict(protocol=burst.PROTOCOL,periods=1024,interval_seconds=20,
                captures=129,automatic_retries=0,changes_cpu_code=False,reference_error_ppm=None))
        return plan

    def preflight(self):
        if getattr(self.args,'retained_serial_sources',False):
            h.clock.require(type(self).__name__=='SerialIrqBackend','retained source backend mismatch')
            retained_sources.validate_selection(ROOT,self.args.build_meta)
            retained_sources.validate_selection(ROOT,self.args.restore_meta)
        self.verify_archives()
        self.pins[str(Path(sys.executable).resolve())]=h.image.sha(Path(sys.executable).read_bytes())
        super().preflight()

    def verify_archives(self):
        evidence=json.loads(self.args.budget_evidence.read_text(encoding='utf-8-sig'))
        sources=evidence.get('archival_inputs')
        h.clock.require(type(sources) is dict and bool(sources),'retained native resource input manifest required')
        for name,sha in sources.items():
            path=retained_sources.resolve(ROOT,name,getattr(self.args,'retained_serial_sources',False),archival_tool=True)
            h.clock.require(h.image.sha(path.read_bytes())==sha,'archived native resource changed: '+name)

    def verify_pins(self):
        for path,sha in self.pins.items():
            h.clock.require(h.image.sha(Path(path).read_bytes())==sha,'LSE input/tool changed: '+path)

    def check_link_stop(self):
        texts=[]
        for name in ('observer.stdout.log','observer.stderr.log'):
            path=self.run/name
            if path.exists():texts.append(path.read_text(encoding='utf-8',errors='replace'))
        journal=self.run/'observations.jsonl'
        if journal.exists():
            for line in journal.read_text(encoding='utf-8').splitlines():
                event=json.loads(line)
                if event.get('raw_hex'):texts.append(bytes.fromhex(event['raw_hex']).decode('ascii',errors='replace'))
        h.clock.require(not any('JtagNoDeviceConnected' in text for text in texts),
            'unexplained SWD disconnect: stop without another device connection')

    def reset(self):
        super().reset();self.reset_confirmed=True

    def snapshot(self,label):
        value=tx.parse_query(self.control.call(label,tx.query_script(irq_capture=self.irq_capture)),
            irq_capture=self.irq_capture)
        tx.running(value,irq_capture=self.irq_capture)
        if self.last_tick is not None:
            h.clock.require((value['tick']-self.last_tick)&0xffffffff<=200_000_000,'LSE epoch reversed or stale')
        self.last_tick=value['tick'];return value

    def acquire(self,reader,emit):
        self.control=Control(reader.connection,emit)
        words=reader.read(self.plan['addresses']);h.clock.validate_words(words)
        header=h.metrics.window(reader.read_metric('window'),self.plan)
        h.clock.require(header['phase']==2,'LSE setup requires active native capture')
        self.before=self.snapshot('before');tx.validate_before(self.before,words,irq_capture=self.irq_capture)
        if self.before['enable']&tx.PWR:self.pwr_before=self.before['pwr']
        h.write_json(self.run/'lse-before.json',dict(query=self.before,clock=words,window=header,
            firmware_sha256=self.image_sha,token=uuid4().hex))
        h.write_json(self.run/'lse-power-intent.json',dict(before=self.before,write='PWREN only'))
        self.power_attempted=True
        value=tx.parse_query(self.control.call('acquire-power',tx.power_script(self.before,irq_capture=self.irq_capture)),
            irq_capture=self.irq_capture)
        self.pwr_before=value['pwr'];self.last_tick=value['tick']
        h.clock.require(value['enable']==self.before['enable']|tx.PWR and value['bdcr']==0,'power acquisition differs')
        h.write_json(self.run/'lse-power-acquired.json',dict(query=value,pwr_before=self.pwr_before))
        h.write_json(self.run/'lse-start-intent.json',dict(pwr_before=self.pwr_before,write='DBP and LSEON only'))
        self.lse_attempted=True
        value=tx.parse_query(self.control.call('enable-lse',tx.enable_script(self.before,self.pwr_before,self.last_tick,
            irq_capture=self.irq_capture)),irq_capture=self.irq_capture)
        deadline=time.monotonic()+6
        while True:
            tx.validate_owned(value,self.before,self.pwr_before,timer=False,irq_capture=self.irq_capture);self.last_tick=value['tick']
            if value['bdcr']==3:break
            h.clock.require(time.monotonic()<deadline,'LSE startup deadline')
            time.sleep(.01);value=self.snapshot('lse-ready-poll')
        h.write_json(self.run/'lse-timer-intent.json',dict(before=self.before,pwr_before=self.pwr_before,
            configuration=tx.configuration(self.irq_capture),last_tick=self.last_tick))
        self.timer_attempted=True
        value=tx.parse_query(self.control.call('configure-timer',tx.configure_script(self.before,self.pwr_before,self.last_tick,
            irq_capture=self.irq_capture)),irq_capture=self.irq_capture)
        tx.validate_owned(value,self.before,self.pwr_before,timer=True,irq_capture=self.irq_capture);self.last_tick=value['tick']
        h.write_json(self.run/'lse-acquired.json',dict(query=value))
        if self.irq_capture:
            h.write_json(self.run/'lse-arm-intent.json',dict(firmware_sha256=self.image_sha,
                last_tick=self.last_tick,write_order=['DIER=16','CCER=4096']))
            value=tx.parse_query(self.control.call('arm-native-irq',
                tx.arm_script(self.before,self.pwr_before,self.last_tick,self.plan)),irq_capture=True)
            tx.validate_owned(value,self.before,self.pwr_before,timer=True,irq_capture=True,capture_state='armed')
            self.last_tick=value['tick']
            h.write_json(self.run/'lse-armed.json',dict(query=value,full_metric_window_covered=False))

    def sample_reference(self,reader,emit):
        index=len(self.samples)
        before=h.metrics.window(reader.read_metric('window'),self.plan)
        a=self.snapshot('reference-before');tx.validate_owned(a,self.before,self.pwr_before,timer=True)
        raw=self.control.call('capture-'+str(index),burst.capture_script())
        (self.run/f'lse-burst-{index}.raw').write_bytes(raw)
        value=burst.parse(raw.decode('ascii'))
        h.write_json(self.run/f'lse-burst-{index}.json',value)
        h.clock.require(value['protocol']==burst.PROTOCOL,'unexpected running LSE capture protocol')
        h.clock.require(value['complete'],'LSE burst failed: '+str(value['failure']))
        after=h.metrics.window(reader.read_metric('window'),self.plan)
        b=self.snapshot('reference-after');tx.validate_owned(b,self.before,self.pwr_before,timer=True)
        h.clock.require(before['phase']==after['phase']==2 and before['end_lo']==after['end_lo']
            and before['end_hi']==after['end_hi'],'reference left the active native window')
        value.update(source_clock_verified=True,same_workload_window_verified=True,
            before=before,after=after,tim2_before=a['tick'],tim2_after=b['tick'])
        self.samples.append(value)
        h.write_json(self.run/f'lse-burst-{index}.bound.json',value)

    def capture(self,reader,emit,diagnostic):
        h.clock.require(not diagnostic,'LSE metrics does not accept read diagnostics')
        self.acquire(reader,emit)
        if self.irq_capture:
            return self.capture_irq(reader,emit)
        self.load=Load(self,reader,emit)
        try:
            value=h.metrics.collect(reader,self.plan,emit,load=self.load)
            value['normal_load']=self.load.finish()
            h.clock.require(bool(self.samples),'no same-window reference captures')
            self.verify_archives()
            value['lse_reference']=dict(captures=self.samples,
                minimum_observed_nominal_timer_hz=str(min(Fraction(s['nominal_reference_timer_hz']) for s in self.samples)),
                reference_error_ppm=None,frequency_floor_hz=None,physical_calibration_verified=False)
            return 'frozen-metrics.json',value
        finally:self.load.close()

    def capture_irq(self,reader,emit):
        # The CPU owns CCR4 acknowledgement. The host only reads the frozen
        # record; late arming does not establish coverage of cold SVC samples.
        self.load=self.irq_load(reader,emit)
        try:
            value=h.metrics.collect(reader,self.plan,emit,load=self.load)
            self.finish_irq_load(value)
            reference=value['lse_irq_reference']
            h.clock.require(reference['record_integrity_verified'] is True,'native reference record incomplete')
            stopped=self.snapshot('native-stopped')
            tx.validate_owned(stopped,self.before,self.pwr_before,timer=True,irq_capture=True,capture_state='stopped')
            h.clock.require((stopped['irq_pending1']|stopped['irq_active1'])&tx.IRQ_BIT==0,
                'native TIM5 stop still pending or active')
            self.verify_archives()
            value['lse_acquisition']=dict(self.plan['lse_acquisition'],native_stop_verified=True,
                reference_windows=reference['raw']['windows'],capture_count=reference['raw']['captures'])
            h.write_json(self.run/'lse-native-stopped.json',dict(query=stopped))
            return 'frozen-metrics.json',value
        except Exception as error:
            self.load.failure=self.load.failure or str(error)
            if getattr(error,'invalid_window_payload',None) is not None:
                self.load.close()
                self.save_invalid_window(reader,emit,error)
            raise
        finally:self.load.close()

    def irq_load(self,reader=None,emit=None):
        return h.metrics_load.NormalLoad(self)

    def finish_irq_load(self,value):
        value['normal_load']=self.load.finish()

    def restore_fields(self):
        if not self.power_attempted:return dict(attempted=False,restored=True)
        self.check_link_stop()
        h.clock.require(not self.process_tree_unknown,'cannot clean LSE after unknown process tree')
        observer=json.loads((self.run/'observer.result.json').read_text(encoding='utf-8'))
        h.clock.require(observer['owned_process_stopped'] and (self.load is None or self.load.closed),'LSE observer/load still live')
        self.verify_pins()
        script=self.run/'lse-cleanup.tcl'
        text=h.observer_config(self.args.probe)+tx.cleanup_script(self.before,self.pwr_before,self.last_tick,
            power_attempted=True,lse_attempted=self.lse_attempted,timer_attempted=self.timer_attempted,
            irq_capture=self.irq_capture)+'shutdown\n'
        script.write_text(text,encoding='ascii');self.pins[str(script)]=h.image.sha(script.read_bytes())
        out,err=self.invoke('lse-cleanup',[self.args.openocd,'-s',self.args.openocd_scripts,'-f',script],20)
        h.clock.require((out+err).count('LSE_FIELDS_RESTORED')==1,'missing LSE restoration receipt')
        return dict(attempted=True,restored=True)

    def restore_normal(self):
        self.check_link_stop()
        self.verify_pins()
        original=self.run
        self.run=original/'restore-endpoints';self.run.mkdir()
        try:self.identify()
        finally:self.run=original
        elf=self.args.restore_meta.parent/'CortexOS.elf'
        self.invoke('normal-flash',[self.args.powershell,'-NoProfile','-NonInteractive','-ExecutionPolicy','RemoteSigned',
            '-File',ROOT/'scripts/build/flash_board.ps1','-Board','f411-nucleo','-Image',elf,'-Probe',self.args.probe,'-Speed','1800'],180)
        self.readback_image(elf.read_bytes(),'normal-')
        out,_=self.invoke('normal-smoke',[self.args.powershell,'-NoProfile','-NonInteractive','-ExecutionPolicy','RemoteSigned',
            '-File',ROOT/'scripts/test/run_app_smoke.ps1','-Board','f411-nucleo','-Mode','protected-reference',
            '-BuildMeta',self.args.restore_meta,'-Port',self.args.port,'-Probe',self.args.probe,'-ProbeSpeed','1800',
            '-ResetBeforeCapture','-RequireBootBanner'],90)
        matches=re.findall(r'(?m)^smoke ok:\s*([^\r\n]+)',out);h.clock.require(len(matches)==1,'ordinary smoke receipt')
        folder=Path(matches[0].strip()).resolve();folder.relative_to(ROOT/'runs/smoke')
        summary=json.loads((folder/'summary.json').read_text(encoding='utf-8-sig'))
        h.clock.require(summary['firmware_sha256']==self.normal_sha and summary['boot_seen'] and summary['protocol_passed']
            and summary['commands_sent']==summary['commands_passed']==5 and summary['commands_failed']==0,'ordinary restore failed')
        return dict(normal_app_restored=True,directory=folder.relative_to(ROOT).as_posix())


class IrqBackend(Backend):
    irq_capture=True
    image_sha='89ED31A43CCE9EFA05600D28A58872EA755FA26AA72B658EDB78412AF678A6F2'
    normal_sha='9F488E17A04E5B4B085E354CDAEFDEABF91C6AD5A7E8705B1292B076DB56AA68'
    meta_path='runs/build/20261117_030716_0042c1_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path='runs/build/20261117_031019_438863_f411-nucleo_release_protected-reference/build_meta.json'

    def prepare_measurement_plan(self):
        h.validate_metrics_options(self.args)
        h.clock.require(self.args.metrics and self.args.metrics_load=='normal','IRQ reference requires normal metrics')
        plan=h.metrics_image.prepare(self.args.build_meta,ROOT,self.args.budget_evidence,lse_reference=True)
        plan['load']=h.metrics_load.specification()
        return plan

    def save_invalid_window(self,reader,emit,error):
        super().save_invalid_window(reader,emit,error)
        header=getattr(error,'invalid_window_payload',None)
        if header is None:return
        record=dict(firmware_sha256=self.image_sha,window_hex=header.hex(),
            copies=[],stable=False,reference_terminal=False,original_error=str(error),
            metrics_readout_verified=False,timing_performance_accepted=False,measurement_retry=False)
        start=time.perf_counter_ns()
        try:
            for index in range(2):
                data=reader.read_metric('lse')
                record['copies'].append(dict(payload_hex=data.hex()))
                emit(dict(event='invalid-lse-read',copy=index,payload_hex=data.hex(),
                    raw_hex=getattr(reader,'last_raw',b'').hex(),chunks=getattr(reader,'last_chunks',[])))
                h.clock.require(type(data) is bytes and len(data)==60,'invalid LSE diagnostic payload')
                fields=(h.metrics.lse_irq.FIELDS_V2
                    if self.plan.get('lse_irq_reference', {}).get('protocol') == h.metrics.lse_irq.PROTOCOL_V2
                    else h.metrics.lse_irq.FIELDS)
                values=dict(zip(fields,struct.unpack('<15I',data)))
                record['copies'][-1]['words']=values
            record['stable']=record['copies'][0]['payload_hex']==record['copies'][1]['payload_hex']
            publication=record['copies'][0]['words']['publication']
            record['reference_terminal']=record['stable'] and (publication==2 or bool(publication&0x80000000))
            h.clock.require(reader.read_metric('window')==header,'failed window changed during LSE diagnostic')
            record['window_stable']=True
            h.clock.require(time.perf_counter_ns()-start<=h.clock.TOTAL_NS,'LSE diagnostic deadline')
        except Exception as diagnostic_error:
            record['diagnostic_error']=str(diagnostic_error)
            record['reference_terminal']=False
        record['elapsed_ns']=time.perf_counter_ns()-start
        h.write_json(self.run/'lse-invalid-record.json',record)


class PublisherIrqBackend(IrqBackend):
    image_sha='A71087A368F8D4726F67D80E36ECBBB24A35D1ED2AB6C26CA47392D31386796F'
    meta_path='runs/build/20261117_074908_f4d3f1_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path='runs/build/20261117_075702_325f41_f411-nucleo_release_protected-reference/build_meta.json'

    def prepare_plan(self):
        plan=super().prepare_plan()
        if getattr(self.args,'metrics_cts',False):
            h.clock.require(self.image_sha in h.metrics_cts.transaction.IRQ_IMAGES
                and self.args.normal_build_meta.resolve()==ROOT/self.restore_path,
                'native-reference CTS requires its exact image and ordinary restore')
            plan['cts_load']=h.metrics_cts.specification(self.image_sha)
            normal=self.args.restore_meta.resolve()
            plan['normal_restore']=dict(meta=str(normal),image=str(normal.parent/'CortexOS.elf'),
                firmware_sha256=self.normal_sha)
        return plan

    def prepare_measurement_plan(self):
        h.validate_metrics_options(self.args)
        mode=self.args.metrics_load
        h.clock.require(self.args.metrics and mode in ('normal','errors','pressure'),
            'publisher IRQ capture requires a declared existing serial load')
        options = dict(lse_reference=True)
        if getattr(self.args,'retained_serial_sources',False):
            options['retained_serial_sources'] = True
        plan=h.metrics_image.prepare(self.args.build_meta,ROOT,self.args.budget_evidence,**options)
        plan['load']={'normal':h.metrics_load.specification,'errors':h.metrics_load.errors.specification,
            'pressure':h.metrics_load.pressure.specification}[mode]()
        return plan

    def irq_load(self,reader=None,emit=None):
        if getattr(self.args,'metrics_cts',False):
            self.cts_load=h.metrics_cts.Load(self,reader,emit)
            return self.cts_load
        return {'normal':h.metrics_load.NormalLoad,'errors':h.metrics_load.ErrorLoad,
            'pressure':h.metrics_load.PressureLoad}[self.args.metrics_load](self)

    def finish_irq_load(self,value):
        mode=self.args.metrics_load
        value[mode+'_load']=self.load.finish()
        if mode=='pressure':
            value['pressure_assessment']=h.metrics_load.pressure.assess_capture(value)

    def cleanup_cts_after_observer(self):
        load=getattr(self,'cts_load',None)
        if load is not None and not load.restored and load.owner.exists():
            self.check_link_stop()
        super().cleanup_cts_after_observer()

    def restore_normal(self):
        if getattr(self.args,'metrics_cts',False):
            load=getattr(self,'cts_load',None)
            h.clock.require(load is None or (load.closed and (load.restored or not load.owner.exists())),
                'ordinary restore requires terminal owned CTS state')
        return super().restore_normal()


class WitnessIrqBackend(PublisherIrqBackend):
    witness_protocol='svc-envelope-witness-v1'
    image_sha='0F14A29F947A98B928C88DA33AE3BF1A8631C541F5BB6CFB204F6ECCB9354FD0'
    meta_path='runs/build/20261117_110704_88a63e_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path='runs/build/20261117_110943_68363c_f411-nucleo_release_protected-reference/build_meta.json'

    def prepare_plan(self):
        plan=super().prepare_plan()
        witness=plan.get('svc_envelope_witness')
        h.clock.require(type(witness) is dict and witness.get('protocol')==self.witness_protocol
            and witness.get('bytes')==32, 'exact typed maximum witness required')
        return plan


class DeferredIrqBackend(WitnessIrqBackend):
    image_sha='4925AFF66A2303252CE0B8DBD73A9245AAC8C9092DA1A5332B9FB22A1FAF5DD7'
    meta_path='runs/build/20261117_142422_baf021_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path='runs/build/20261117_151637_655c85_f411-nucleo_release_protected-reference/build_meta.json'

    def prepare_plan(self):
        plan=super().prepare_plan()
        deferred=plan.get('svc_deferred')
        h.clock.require(type(deferred) is dict and deferred.get('protocol')=='svc-deferred-v1'
            and deferred.get('bytes')==36 and deferred.get('field_offsets')=={'pending':0,'maximum':32},
            'exact typed deferred SVC record required')
        return plan


class FastpathIrqBackend(DeferredIrqBackend):
    image_sha='F20F66ED177E066EBC03543A5D55B282C6461D7E7E862E3A3E57D7CE6DD165C5'
    meta_path='runs/build/20261117_162206_e0600a_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path='runs/build/20261117_162930_f88add_f411-nucleo_release_protected-reference/build_meta.json'


class SvcNestedIrqBackend(FastpathIrqBackend):
    image_sha='0D0FE4E3E29BD412FE2922C3960365B1E6AB90F6004BEFBA976C7E4C48815886'
    meta_path='runs/build/20261117_173454_f482e9_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path='runs/build/20261117_173533_58d9ad_f411-nucleo_release_protected-reference/build_meta.json'


class FrameLookupIrqBackend(SvcNestedIrqBackend):
    image_sha='6AAA45F0DB7A32132D54EBEA360B7A794FF34062A606758CCE473E548E2ACF77'
    normal_sha='43BA35DEE6C6FFFE0B84FE9F4CD1FB884373D89A6B37A2835BA0F80D0758B2E6'
    meta_path='runs/build/20261117_191949_df6301_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path='runs/build/20261117_192051_a14048_f411-nucleo_release_protected-reference/build_meta.json'


def irq_backend(meta):
    # Receipt selection never accepts arbitrary image hashes or site addresses.
    from timing_lse_clock_fixed import ClockFixedIrqBackend
    from timing_lse_prepared_hil import PreparedIrqBackend
    from timing_lse_borrowed_hil import BorrowedIrqBackend
    from timing_lse_serial_hil import SerialIrqBackend, Route1SerialIrqBackend
    matches=[kind for kind in (IrqBackend,PublisherIrqBackend,WitnessIrqBackend,DeferredIrqBackend,FastpathIrqBackend,SvcNestedIrqBackend,FrameLookupIrqBackend,ClockFixedIrqBackend,PreparedIrqBackend,BorrowedIrqBackend,SerialIrqBackend,Route1SerialIrqBackend)
        if Path(meta).resolve()==ROOT/kind.meta_path]
    h.clock.require(len(matches)==1,'exact reviewed IRQ measurement receipt required')
    return matches[0]


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','restore-meta','budget-evidence','openocd','openocd-scripts','probe-rs','powershell'):
        parser.add_argument('--'+name,required=True,type=Path)
    parser.add_argument('--probe',required=True);parser.add_argument('--port',required=True)
    parser.add_argument('--irq-capture',action='store_true')
    parser.add_argument('--load',choices=('normal','errors','pressure'),default='normal')
    parser.add_argument('--metrics-cts',action='store_true')
    parser.add_argument('--offline-plan',action='store_true')
    parser.add_argument('--retained-serial-sources',action='store_true')
    parser.add_argument('--read-observation',action='store_true')
    parser.add_argument('--transfer-observation',action='store_true')
    parser.add_argument('--dap-observation',action='store_true')
    args=parser.parse_args();args.metrics=True;args.metrics_load=args.load
    args.normal_build_meta=args.restore_meta if args.metrics_cts else None
    args.timing_protocol='full-v1';args.read_latency_diagnostic=False
    kind=irq_backend(args.build_meta) if args.irq_capture else Backend
    run_root=ROOT/'runs/mpu-lse-load-hil'
    if args.offline_plan and kind.__name__=='Route1SerialIrqBackend':
        run_root=(ROOT/kind.budget_path).parent.parent/'offline-plans'
    run=run_root/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    if args.retained_serial_sources:
        h.clock.require(kind.__name__=='SerialIrqBackend' and not any((args.read_observation,
            args.transfer_observation,args.dap_observation)), 'retained sources require exact serial reference backend')
        retained_sources.validate_selection(ROOT,args.build_meta)
        retained_sources.validate_selection(ROOT,args.restore_meta)
    h.clock.require(sum((args.read_observation,args.transfer_observation,args.dap_observation)) <= 1,
                    'exclusive read diagnostic required')
    if args.dap_observation:
        from timing_lse_dap_observation import DapObservationBackend
        h.clock.require(kind.__name__=='ClockFixedIrqBackend','DAP observation requires exact clock-fixed B2')
        kind=DapObservationBackend
    if args.transfer_observation:
        from timing_lse_transfer_observation import TransferObservationBackend
        h.clock.require(kind.__name__=='ClockFixedIrqBackend','transfer observation requires exact clock-fixed B2')
        kind=TransferObservationBackend
    if args.read_observation:
        from timing_lse_read_observation import ReadObservationBackend
        from timing_lse_borrowed_observation import BorrowedReadObservationBackend
        h.clock.require(kind.__name__ in ('ClockFixedIrqBackend','BorrowedIrqBackend'),
                        'read observation requires exact reviewed B2')
        kind=BorrowedReadObservationBackend if kind.__name__=='BorrowedIrqBackend' else ReadObservationBackend
    backend=kind(args,run)
    result=dict(status='incomplete',started_utc=datetime.now(timezone.utc).isoformat(),hardware_access=False,
        physical_calibration_verified=False,timing_performance_accepted=False,complete_goal=False,normal_app_restored=False)
    try:
        h.clock.require(not args.metrics_cts or (args.irq_capture and args.load=='pressure'
            and isinstance(backend,PublisherIrqBackend)), 'CTS requires exact native-reference pressure mode')
        if args.offline_plan:
            backend.preflight()
            result.update(status='offline-plan-checked',hardware_entry_executed=False)
        elif args.transfer_observation or args.dap_observation:
            value=h.sequence(backend,True,True)
            result.update(status='dap-observation-recorded' if args.dap_observation else 'transfer-observation-recorded',diagnostic_only=True,
                performance_samples=0,transfer_records=len(value['records']))
        elif args.read_observation:
            value=h.sequence(backend,True,True)
            result.update(status='read-observation-recorded',diagnostic_only=True,
                performance_samples=0,clock_read_valid_after_halt=value['clock_read_valid_after_halt'])
        else:
            value=h.sequence(backend,True,True)
            mode=args.metrics_load
            result.update(status='native-irq-load-recorded' if args.irq_capture else 'same-window-lse-ratio-observed',
                metrics_readout_verified=value['metrics_readout_verified'],load_class=mode,
                load_observed=value[mode+'_load']['observed'],
                normal_load_observed=mode=='normal' and value['normal_load']['observed'],
                lse_capture_count=value['lse_irq_reference']['raw']['captures'] if args.irq_capture else len(backend.samples))
    except Exception as error:result.update(status='failed',error=str(error))
    finally:
        result['hardware_access']=backend.hardware_access
        try:
            if backend.reset_confirmed and not backend.process_tree_unknown:
                result['lse_cleanup']=backend.restore_fields()
                result['normal_restore']=backend.restore_normal();result['normal_app_restored']=True
        except Exception as error:result.update(status='failed',restore_error=str(error))
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(),process_tree_unknown=backend.process_tree_unknown)
        h.write_json(run/'result.json',result)
    print('Artifacts: '+str(run));print(json.dumps(result,indent=2))
    return int(result['status']=='failed')


if __name__=='__main__':raise SystemExit(main())
