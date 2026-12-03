"""Fixed nonhalting N13 reads and loss/reset evidence; no device discovery."""
import re
import time

import app_isolation_observation as native
import reference_watchdog as w
import reference_watchdog_capture as capture
from timing_calibration import require, parse_values, uint
from reference_fault_observation import fields, number

PROTOCOL='reference-watchdog-loss-observation-v1'
STARTUP_BOUNDARY_IMAGE='DB745BF0D112CF386859E16C932BF43227C6C7AA7583916B72AB95ECD0FF9349'
STARTUP_BOUNDARY_IMAGES=frozenset((STARTUP_BOUNDARY_IMAGE,
    capture.CLOSEOUT_IMAGE,
    '43BA35DEE6C6FFFE0B84FE9F4CD1FB884373D89A6B37A2835BA0F80D0758B2E6'))
READS=[('reason_before',0x20006e30,8,2),('tick_before',0x20006e64,32,1),
       ('feeds_before',0x20006e68,32,1)]
READS += [('member%d'%pid,capture.TASKS+4+pid*capture.STRIDE+116,32,4) for pid in range(1,5)]
READS += [('record',536893924,32,1),('dhcsr',0xe000edf0,32,1),
          ('debug',0xe0042004,32,2),('fault',0xe000ed28,32,2),('trace',536899264,32,9),
          ('feeds_after',0x20006e68,32,1),('tick_after',0x20006e64,32,1),('reason_after',0x20006e30,8,2)]
POLL_SECONDS=.05
LOSS_LIMIT_SECONDS=8
RECOVERY_LIMIT_SECONDS=20
POST_PERIOD_SECONDS=5.5


def reads(elf_sha256=w.ELF_SHA256):
    selected=capture.reads(elf_sha256)
    if elf_sha256 != capture.CLOSEOUT_IMAGE: return READS
    addresses=dict(reason_before=0x20006e38,reason_after=0x20006e38,
        tick_before=selected['ticks'][0],tick_after=selected['ticks'][0],
        feeds_before=selected['feeds'][0],feeds_after=selected['feeds'][0],record=0x200059ec,trace=0x20006ec8)
    addresses.update({'member%d'%p:selected['tasks'][0]+4+p*capture.STRIDE+116 for p in range(1,5)})
    return [(name,addresses.get(name,at),width,count) for name,at,width,count in READS]


def geometry(data):
    require(type(data) is bytes and w.sha(data) in w.IMAGE_SITES,'exact bound ordinary Release required')
    runtime=native.runtime_layout(data,watchdog=True)
    selected=reads(w.sha(data));at={name:address for name,address,_,_ in selected}
    require({k:runtime[k]['address'] for k in ('record','trace','tick','feeds','enabled','reset_reason')}==
        dict(record=at['record'],trace=at['trace'],tick=at['tick_before'],feeds=at['feeds_before'],
             enabled=at['reason_before']+1,reset_reason=at['reason_before']), 'native observation addresses differ')
    require(runtime['reset_reason']['software_value']==3 and runtime['reset_reason']['iwdg_value']==4,
            'native reset reason encoding differs')
    require(runtime['trace']['indices']['task_creates']==0 and runtime['trace']['indices']['task_deletes']==5,
            'native trace encoding differs')
    return dict(protocol=PROTOCOL,reads=[list(row) for row in selected],
                firmware_sha256=w.sha(data),hardware_entry_ready=False)


def command(elf_sha256=w.ELF_SHA256):
    if elf_sha256 == capture.CLOSEOUT_IMAGE:
        return 'concat '+' '.join('[read_memory 0x%08X %d 1]'%(at+index*(width//8),width)
            for _,at,width,count in reads(elf_sha256) for index in range(count))
    return 'concat '+' '.join('[read_memory 0x%08X %d %d]'%(at,width,count) for _,at,width,count in reads(elf_sha256))


def decode(raw):
    words=parse_values(raw)
    require(len(words)==sum(n for _,_,_,n in READS),'incomplete/extra nonhalting reply')
    result={};offset=0
    for name,_,width,count in READS:
        values=words[offset:offset+count];offset+=count
        for value in values:uint(value,width)
        result[name]=values
    require(result['dhcsr'][0]&((1<<17)|(1<<19))==0 and result['debug']==[0,0],
            'halt/lock/freeze cannot count as task loss')
    require(result['fault']==[0,0] and result['record']==[0],'unexpected CPU fault instead of selected loss')
    before,after=result['reason_before'],result['reason_after']
    require(before[0] in (0,3,4) and after[0] in (0,3,4),'unexpected reset cause')
    require(before[1] in (0,1) and after[1] in (0,1),'invalid watchdog flag')
    result['complete']=before==after and before[0] in (3,4) and before[1]==1
    result['complete'] &= (result['tick_after'][0]-result['tick_before'][0])&0xffffffff < 0x80000000
    for pid in range(1,5):
        row=result['member%d'%pid]
        result['complete'] &= row[1]&255==1 and row[2]==1000
    result['complete'] &= result['trace'][0]==4 and result['trace'][5]==0
    return result


def healthy(s,reason):
    return s['complete'] and s['reason_after']==[reason,1] and s['feeds_after'][0]>0 and all(
        (s['tick_after'][0]-s['member%d'%pid][3])&0xffffffff <=1000 for pid in range(1,5))


def _forward(old,new,strict=False):
    delta=(new-old)&0xffffffff
    return (0<delta if strict else 0<=delta) and delta<0x80000000


class LossTrace:
    def __init__(self,parsed_transaction):
        initial=parsed_transaction['snapshot']
        require(parsed_transaction['debugger_transaction_complete'] is True,'completed owned transaction required')
        self.pid=initial['edit']['pid']
        self.case=initial['edit']['case']
        require((self.case,self.pid) in (('member-heartbeat-loss',2),('health-worker-stall',4)), 'fixed loss scenario required')
        self.members={m['pid']:m for m in initial['members']}
        require(set(self.members)=={1,2,3,4},'actual initial member metadata required')
        self.last=self.members[self.pid]['heartbeat_last_seen_tick']
        self.feeds=initial['feeds']
        self.tick=initial['tick']
        self.anchor=None
        self.loss_proved=False
        self.reset_seen=False
        self.post=None
        self.pre_count=0
        self.transition_count=0

    def consume(self,s):
        if not s['complete']:
            self.transition_count+=1
            return 'startup-or-reset-boundary-unaccepted'
        reason=s['reason_after'][0]
        if reason==4:
            require(self.loss_proved,'IWDG appeared before the selected loss/feed-stop evidence')
            if not healthy(s,4):
                self.transition_count+=1
                return 'post-reset-warmup-unaccepted'
            tick,feeds=s['tick_after'][0],s['feeds_after'][0]
            if self.post:
                require(_forward(self.post['tick_after'][0],tick) and _forward(self.post['feeds_after'][0],feeds),
                        'additional reset or post-reset counter regression')
            self.reset_seen=True;self.post=s
            return 'iwdg-healthy'
        require(not self.reset_seen,'returned to software epoch after IWDG')
        require(_forward(self.tick,s['tick_before'][0]),'software tick regressed after stimulus')
        require(s['member%d'%self.pid][3]==self.last,'selected heartbeat continued after stimulus')
        require(all((s['tick_after'][0]-s['member%d'%pid][3])&0xffffffff<=1000
                    for pid in range(1,5) if pid!=self.pid), 'unselected member became stale')
        self.pre_count+=1
        if self.pid==4:
            require(s['feeds_before'][0]==s['feeds_after'][0]==self.feeds,'feed continued after manager stopped')
            if self.anchor is None:self.anchor=s
            other_progress=any(_forward(self.anchor['member%d'%pid][3],s['member%d'%pid][3],True) for pid in (1,2,3))
            if (s['tick_before'][0]-self.anchor['tick_after'][0])&0xffffffff>=250 and other_progress:
                self.loss_proved=True
        elif (s['tick_before'][0]-self.last)&0xffffffff>1000:
            require(s['feeds_before']==s['feeds_after'],'feed moved during definitely-stale read bracket')
            if self.anchor is None:self.anchor=s
            require(s['feeds_before']==self.anchor['feeds_after'],'feed continued in observed stale interval')
            if (s['tick_before'][0]-self.anchor['tick_after'][0])&0xffffffff>=250 and _forward(
                    self.anchor['member4'][3],s['member4'][3],True):self.loss_proved=True
        self.tick=s['tick_after'][0]
        return 'loss-proved' if self.loss_proved else 'waiting-for-loss'


def collect(reader,transaction,emit,clock=time.perf_counter,sleep=time.sleep):
    trace=LossTrace(transaction)
    start=clock();post_start=None;post_samples=[]
    index=0;interval=None;post_begin_after=None
    def read_one():
        nonlocal index,interval
        before=clock()
        raw=reader.read_observation()
        after=clock()
        interval=(before,after)
        emit(dict(index=index,before=before,after=after,raw_hex=raw.hex()))
        index+=1
        require(0<=after-before<1,'nonhalting read exceeded its fixed transport window')
        sample=decode(raw)
        phase=trace.consume(sample)
        emit(dict(index=index-1,phase=phase,loss_proved=trace.loss_proved))
        return sample
    while not trace.reset_seen:
        require(clock()-start<LOSS_LIMIT_SECONDS,'selected loss or IWDG reset not observed within 8 host seconds')
        sample=read_one()
        if trace.reset_seen:post_start=clock();break
        sleep(POLL_SECONDS)
    while True:
        require(clock()-post_start<RECOVERY_LIMIT_SECONDS,'post-IWDG warmup deadline')
        sample=read_one()
        require(healthy(sample,4),'unexpected unhealthy/reset sample after established IWDG epoch')
        if sample['tick_before'][0]>=15000:
            post_samples.append(sample);post_begin_after=interval[1];break
        sleep(.25)
    for _ in range(2):
        sleep(POST_PERIOD_SECONDS)
        sample=read_one()
        require(healthy(sample,4),'post-IWDG health lost')
        require(_forward(post_samples[-1]['tick_after'][0],sample['tick_before'][0],True)
                and _forward(post_samples[-1]['feeds_after'][0],sample['feeds_before'][0],True), 'post-IWDG tick/feed did not progress')
        post_samples.append(sample)
    resolution=time.get_clock_info('perf_counter').resolution
    require(0<resolution<=.001,'host monotonic clock too coarse')
    post_span=interval[0]-post_begin_after-2*resolution
    require(post_span>=10,'post-reset nonhalting observation span too short')
    return dict(protocol=PROTOCOL,case=trace.case,loss_stop_observed=trace.loss_proved,
        IWDG_reset_reason_observed=trace.reset_seen,pre_reset_samples=trace.pre_count,
        unaccepted_boundary_samples=trace.transition_count,post_samples=post_samples,
        post_tick_span=(post_samples[-1]['tick_before'][0]-post_samples[0]['tick_after'][0])&0xffffffff,
        post_host_span_seconds=post_span,reads=index,halting_after_resume=False,
        watchdog_reset_verified=False,physical_timing_accepted=False,complete_goal=False)


def validate_serial(raw,plan):
    require(type(raw) is bytes and 0<len(raw)<=65536,'bounded serial bytes required')
    marker=b'boot ok (F411)\nreset=software\n'
    require(raw.count(marker)==1,'unique initial software boot required')
    offset=raw.index(marker)
    suffix=raw[offset:]
    require(all(b in (10,13) or 32<=b<127 for b in suffix),'corrupt post-admission serial bytes')
    wire_lines=suffix.splitlines(keepends=True)
    require(suffix.endswith(b'\n'),'truncated serial capture')
    lines=[line.rstrip(b'\r\n').decode('ascii') for line in wire_lines]
    reasons=[];health=[];samples=[];phase=None;i=0;sample_keys=set();last_header=None
    boundary_required=plan.get('firmware_sha256') in STARTUP_BOUNDARY_IMAGES
    boundary_seen=False
    while i<len(lines):
        line=lines[i]
        if line=='':
            require(boundary_required and not boundary_seen and reasons==['software']
                    and wire_lines[i]==b'\n' and i+1<len(lines)
                    and wire_lines[i+1]==b'boot ok (F411)\n', 'unexpected startup record boundary')
            boundary_seen=True;i+=1;continue
        if line=='boot ok (F411)':
            require(not reasons or not boundary_required or boundary_seen,
                    'missing startup record boundary')
            reason='software' if not reasons else 'iwdg'
            require(len(reasons)<2 and i+5<=len(lines) and lines[i+1]=='reset='+reason,'unexpected/extra reset')
            require(all(wire_lines[j]==lines[j].encode('ascii')+b'\n' for j in range(i,i+5)),
                    'native boot requires exact LF framing')
            match=re.fullmatch(r'MSP=0x([0-9a-f]{8}) PSP=0x00000000 VTOR=0x00000000',lines[i+2])
            require(match and 0x2001e000<int(match[1],16)<=0x20020000 and int(match[1],16)%8==0,'invalid boot MSP')
            require(lines[i+3]==plan['boot_vectors_line'] and lines[i+4]=='cpu=84000000Hz','boot vectors/nominal clock differ')
            reasons.append(reason);phase=reason;i+=5;continue
        require(wire_lines[i]==line.encode('ascii')+b'\r\n','business log requires exact CRLF framing')
        if line.startswith('health:'):
            keys=('uptime','reset','wd','feeds','live','hb','stale','stack_warn','rx','tx','rxov','txov','rxerr','txerr','txrec','line_drop','cmd_drop','queue')
            value=fields(line,'health:',keys)
            require(value['reset']==phase and value['wd']=='true','wrong health epoch/watchdog')
            for key in keys:
                if key not in ('reset','wd'):value[key]=number(value[key],'ms' if key=='uptime' else '')
            require(value['live']==5 and value['hb']==4 and value['queue']<=8,'required roles missing')
            require(value['stale']<=4,'invalid stale member count')
            last_header=(phase,value['uptime'])
            require(all(value[key]==0 for key in ('stack_warn','rxov','txov','rxerr','txerr','txrec','line_drop','cmd_drop')),'unexpected health error')
            if phase=='iwdg':
                require(value['stale']==0 and value['feeds']>0,'unhealthy post-IWDG health')
                health.append(value)
        elif line.startswith('health_sample:'):
            value=fields(line,'health_sample:',('known','unknown','stale','oldest_age','steps','log_drop'))
            require(last_header and last_header[0]==phase and last_header not in sample_keys,'missing header or duplicate sample')
            sample_keys.add(last_header)
            require(number(value['known'])+number(value['unknown'])==5 and number(value['stale'])<=5
                    and number(value['steps'])==8 and number(value['log_drop'])==0,'sampling/drop error')
            if phase=='iwdg' and health and health[-1]['uptime']>=15000:
                require((number(value['known']),number(value['unknown']),number(value['stale']))==(5,0,0)
                        and number(value['oldest_age'],'ms')<=10000,'unhealthy post-warmup sample')
                samples.append(value)
        else:require(line.startswith(('diag:','health_task ')),'unexpected fault/protocol output')
        i+=1
    require(reasons==['software','iwdg'] and len(health)>=2 and len(samples)>=2,'incomplete IWDG/recovery serial evidence')
    require(all(b['uptime']>a['uptime'] and b['feeds']>a['feeds'] for a,b in zip(health,health[1:])), 'recovery health not progressing')
    return dict(status='ordinary-software-loss-iwdg-recovery-serial-verified',pre_admission_bytes=offset,
                post_health_records=len(health),post_warmup_samples=len(samples),serial_verified=True,watchdog_reset_verified=False)
