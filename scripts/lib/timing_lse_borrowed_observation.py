"""One post-window stopped-read diagnostic; never a formal load measurement."""
from pathlib import Path
import struct
import time

from timing_lse_borrowed_hil import BorrowedIrqBackend
import timing_lse_metrics_hil as retained
import timing_lse_prepared_readout as readout
from timing_lse_read_observation import packet_command

c=retained.h.clock
WAIT_SECONDS=135


def decode_clock(raw,addresses,*,halted):
    values=c.parse_values(raw)
    c.require(len(values)==sum(n for _,_,n in c.spans(addresses))+3,'diagnostic clock packet length')
    words=c.parse_words(' '.join(map(str,values[3:])).encode('ascii'),addresses)
    try:
        c.validate_words(words,halted=halted)
        valid,error=True,None
    except ValueError as failure:
        valid,error=False,str(failure)
    return dict(dhcsr=values[0],dbgmcu_cr=values[1],rcc_csr=values[2],words=words,
                clock_record_valid=valid,validation_error=error)


def packet(plan):
    labels=['window','prepared','lse']
    descriptors=[plan['metrics']['window'],plan['lse_prepared'],plan['lse_irq_reference']]
    commands=[f'[read_memory 0x{r["address"]:08x} 32 {r["bytes"]//4}]' for r in descriptors]
    banks='concat '+' '.join(commands)
    script=('set live [lindex [read_memory 0xe000edf0 32 1] 0]; '
        'if {($live & 0x020A0000) != 0} {error BORROWED_OBSERVER_FOREIGN_STATE}; '
        'set stop_code [catch {halt; wait_halt 100; set observed_clock ['+packet_command(plan['addresses'])+']; '
        'set observed_first ['+banks+']; set observed_second ['+banks+']; '
        'set observed_packet [concat $observed_clock $observed_first $observed_second]} stop_error]; '
        'set resume_code [catch {resume} resume_error]; '
        'if {$stop_code} {error $stop_error}; if {$resume_code} {error $resume_error}; set observed_packet')
    return script,list(zip(labels,descriptors))


class BorrowedReadObservationBackend(BorrowedIrqBackend):
    def prepare_plan(self):
        c.require(self.args.read_observation and self.args.irq_capture
                  and self.args.metrics_load=='normal' and not self.args.metrics_cts,
                  'exclusive borrowed-LSE read observation required')
        plan=super().prepare_plan()
        for path in (Path(__file__).resolve(),Path(__file__).with_name('timing_lse_read_observation.py').resolve()):
            plan['inputs'][path.relative_to(retained.ROOT).as_posix()]=retained.h.image.sha(path.read_bytes())
        plan['read_observation']=dict(performance_samples=0,load_executed=False,
            wait_before_halt_seconds=WAIT_SECONDS,halt_wait_ms=100,
            writes='one halt/resume only',automatic_retries=0)
        return plan

    def capture(self,reader,emit,diagnostic):
        control=retained.Control(reader.connection,emit)
        addresses=self.plan['addresses']
        before=decode_clock(control.call('running-read',packet_command(addresses)),addresses,halted=False)
        retained.h.write_json(self.run/'running-read.json',before)
        c.require(before['dhcsr'] & (1<<17)==0,'foreign pre-existing halt')
        emit(dict(event='post-window-wait-start',seconds=WAIT_SECONDS,host_ns=time.perf_counter_ns()))
        time.sleep(WAIT_SECONDS)
        command,descriptors=packet(self.plan)
        retained.h.write_json(self.run/'read-observation-intent.json',dict(
            action='single post-wait halt/read/resume',performance_samples=0,load_executed=False))
        raw=control.call('halted-read',command)
        values=c.parse_values(raw)
        clock_words=sum(n for _,_,n in c.spans(addresses))+3
        banks_words=sum(r['bytes']//4 for _,r in descriptors)
        c.require(len(values)==clock_words+2*banks_words,'post-window diagnostic packet length')
        stopped=decode_clock(' '.join(map(str,values[:clock_words])).encode(),addresses,halted=True)
        copies=[]
        for copy_index in range(2):
            cursor=clock_words+copy_index*banks_words
            bank={}
            for label,row in descriptors:
                count=row['bytes']//4
                bank[label]=struct.pack('<'+'I'*count,*values[cursor:cursor+count])
                cursor+=count
            copies.append(bank)
        raw_result=dict(diagnostic_only=True,performance_samples=0,load_executed=False,
            running=before,halted=stopped,copies=[{k:v.hex() for k,v in row.items()} for row in copies])
        retained.h.write_json(self.run/'post-window-raw.json',raw_result)
        c.require(stopped['clock_record_valid'],'halted clock validation failed')
        c.require(stopped['dbgmcu_cr']==before['dbgmcu_cr'],'debug configuration changed')
        c.require(copies[0]==copies[1],'post-window records changed while halted')
        window=retained.h.metrics.window(copies[0]['window'],self.plan)
        c.require(window['phase']==4,'diagnostic did not reach FROZEN')
        prepared=readout.prepared.evaluate(copies[0]['prepared'],self.plan['lse_prepared'])
        reference=retained.h.metrics.lse_irq.evaluate(copies[0]['lse'],self.plan['lse_irq_reference'])
        bracket=readout.associate(prepared,reference,window)
        return 'read-observation.json',dict(raw_result,clock_read_valid_after_halt=True,
            frozen_window=window,prepared=prepared,lse=reference,counter_bracket=bracket,
            physical_calibration_verified=False,timing_performance_accepted=False,
            no_clock_or_debug_configuration_writes=True)
