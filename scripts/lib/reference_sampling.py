"""Exact ordinary Release sampling-bank reads and logical round observations."""
import io
import re
import struct
import time

import app_isolation_image as typed
from app_isolation_observation import field_type
from elftools.elf.elffile import ELFFile
import reference_watchdog_observation as ordinary
from timing_calibration import require, parse_values

PROTOCOL='reference-sampling-observation-v1'
BANK=0x20005CBC
BANK_BYTES=196
SIZES=(128,1016,504,504,1016)
READS=[('bank_before',BANK,32,49),*ordinary.READS,('bank_after',BANK,32,49)]
POLL_SECONDS=.05
WARMUP_TICKS=15000
OBSERVE_TICKS=10000
HOST_LIMIT_SECONDS=40


def reads(elf_sha256=ordinary.w.ELF_SHA256):
    core=ordinary.reads(elf_sha256)
    bank=0x20005cc4 if elf_sha256 == ordinary.capture.CLOSEOUT_IMAGE else BANK
    return [('bank_before',bank,32,49),*core,('bank_after',bank,32,49)]


def geometry(data):
    base=ordinary.geometry(data)
    selected=reads(base['firmware_sha256']);bank_address=selected[0][1]
    elf=ELFFile(io.BytesIO(data))
    owners=[s for s in elf.get_section_by_name('.symtab').iter_symbols()
        if '9scheduler13STACK_SAMPLES17' in s.name and s['st_info']['type']=='STT_OBJECT']
    require(len(owners)==1 and owners[0]['st_value']==bank_address and owners[0]['st_size']==BANK_BYTES,
            'exact ordinary sampling bank required')
    owner=owners[0]
    variables=[d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
        if d.tag=='DW_TAG_variable' and d.attributes.get('DW_AT_linkage_name')
        and d.attributes['DW_AT_linkage_name'].value.decode()==owner.name]
    require(len(variables)==1 and bytes(variables[0].attributes['DW_AT_location'].value)==b'\x03'+struct.pack('<I',bank_address),
            'sampling DWARF owner address differs')
    bank=variables[0].get_DIE_from_attribute('DW_AT_type');path=('inner','value','value','value')
    array=field_type(bank,path);sample=array.get_DIE_from_attribute('DW_AT_type')
    require(typed.type_bytes(bank)==196 and typed.typed_field(bank,path)==(4,192)
        and typed.typed_field(bank,('inner','value','borrow','value','value'))==(0,4)
        and array.tag=='DW_TAG_array_type' and typed.type_bytes(sample)==24,'sampling bank type differs')
    fields={name:typed.typed_field(sample,(name,)) for name in ('total','free','cursor','passes','tick','valid','saturated')}
    require(fields==dict(total=(0,4),free=(4,4),cursor=(8,4),passes=(12,4),tick=(16,4),valid=(20,1),saturated=(21,1)),
            'sampling scalar layout differs')
    section=elf.get_section(owner['st_shndx'])
    require(section['sh_flags']&7==3 and 0x20000000<=bank_address<=0x20010000-BANK_BYTES,'sampling owner not kernel data')
    return dict(protocol=PROTOCOL,firmware_sha256=base['firmware_sha256'],bank_address=bank_address,bank_bytes=BANK_BYTES,
        stride=24,slots=8,active_pids=list(range(5)),usable_words=list(SIZES),reads=[list(r) for r in selected],
        warmup_ticks=WARMUP_TICKS,observation_ticks=OBSERVE_TICKS,host_limit_seconds=HOST_LIMIT_SECONDS,
        hardware_entry_ready=False,physical_timing_accepted=False)


def command(elf_sha256=ordinary.w.ELF_SHA256):
    if elf_sha256 == ordinary.capture.CLOSEOUT_IMAGE:
        return 'concat '+' '.join('[read_memory 0x%08X %d 1]'%(at+index*(width//8),width)
            for _,at,width,count in reads(elf_sha256) for index in range(count))
    return 'concat '+' '.join('[read_memory 0x%08X %d %d]'%(at,width,count) for _,at,width,count in reads(elf_sha256))


def decode(raw):
    words=parse_values(raw)
    require(len(words)==sum(n for _,_,_,n in READS),'missing/extra fixed sampling words')
    groups={};offset=0
    for name,_,width,count in READS:
        values=words[offset:offset+count];offset+=count
        require(all(type(n) is int and 0<=n<1<<width for n in values),'sampling scalar width')
        groups[name]=values
    core=ordinary.decode(' '.join(str(n) for name,_,_,_ in ordinary.READS for n in groups[name]).encode('ascii'))
    require(core['reason_before'][0]!=4 and core['reason_after'][0]!=4,'unexpected IWDG epoch during sampling')
    if not core['complete']: return dict(phase='startup-unaccepted',core=core)
    require(ordinary.healthy(core,3),'normal members/feed not healthy')
    if groups['bank_before']!=groups['bank_after'] or groups['bank_before'][0]!=0:
        return dict(phase='changing-bank-unaccepted',core=core)
    bank=struct.pack('<49I',*groups['bank_before']);rows=[]
    for pid in range(8):
        at=4+24*pid
        total,free,cursor,passes,tick=struct.unpack_from('<5I',bank,at)
        valid,saturated=bank[at+20:at+22]
        require(valid in (0,1) and saturated in (0,1),'invalid native sampling boolean')
        if pid>=5:
            require((total,free,cursor,passes,tick,valid,saturated)==(0,0,0,0,0,0,0),'unused sampling slot changed')
            continue
        age=(core['tick_after'][0]-tick)&0xffffffff
        require(total==SIZES[pid] and free<=total and cursor<=free and valid==1 and saturated==0
            and 0<passes<0xffffffff and age<0x80000000,'invalid active sampling record')
        rows.append(dict(pid=pid,total=total,free=free,cursor=cursor,passes=passes,tick=tick,age=age))
    return dict(phase='coherent',core=core,samples=rows)


class Trace:
    def __init__(self):
        self.previous=None;self.start=None;self.count=0;self.skipped=0
        self.intervals=[[] for _ in range(5)];self.skipped_passes=[0]*5
        self.max_age=[0]*5;self.cursor_progress=[0]*5
    def consume(self,s):
        if s['phase']!='coherent': self.skipped+=1;return False
        core=s['core'];tick=core['tick_after'][0]
        if self.previous:
            require(ordinary._forward(self.previous['core']['tick_after'][0],core['tick_before'][0]),'sampling tick regressed')
            require(ordinary._forward(self.previous['core']['feeds_after'][0],core['feeds_before'][0]),'sampling feed regressed')
        if tick<WARMUP_TICKS: return False
        require(all(r['age']<=10000 for r in s['samples']),'stale post-warmup sampling round')
        if self.start is None:self.start=tick
        if self.previous:
            for a,b in zip(self.previous['samples'],s['samples']):
                pid=b['pid'];dp=(b['passes']-a['passes'])&0xffffffff
                require(dp<0x80000000 and b['free']<=a['free'],'pass reset or recovered low watermark')
                if dp:
                    dt=(b['tick']-a['tick'])&0xffffffff
                    require(0<dt<0x80000000,'completed sampling tick did not advance')
                    if dp==1:self.intervals[pid].append(dt)
                    else:self.skipped_passes[pid]+=dp-1
                else:
                    require(b['tick']==a['tick'] and b['free']==a['free'] and b['cursor']>=a['cursor'],
                            'partial pass changed completed state')
                    self.cursor_progress[pid]+=int(b['cursor']>a['cursor'])
        self.previous=s;self.count+=1
        for r in s['samples']:self.max_age[r['pid']]=max(self.max_age[r['pid']],r['age'])
        return ((tick-self.start)&0xffffffff)>=OBSERVE_TICKS and all(len(v)>=2 for v in self.intervals)
    def result(self):
        require(self.previous is not None and self.start is not None and self.count>=2
            and ((self.previous['core']['tick_after'][0]-self.start)&0xffffffff)>=OBSERVE_TICKS
            and all(len(v)>=2 for v in self.intervals),'incomplete per-task sampling interval observations')
        return dict(status='ordinary-five-task-sampling-rounds-observed',coherent_observations=self.count,
            unaccepted_observations=self.skipped,start_tick=self.start,end_tick=self.previous['core']['tick_after'][0],
            per_task=[dict(pid=p,consecutive_completion_intervals=len(self.intervals[p]),
                complete_round_interval_ticks=[min(self.intervals[p]),max(self.intervals[p])],
                individual_passes_not_observed=self.skipped_passes[p],max_complete_age_ticks=self.max_age[p],
                cursor_advances_observed=self.cursor_progress[p],last=self.previous['samples'][p]) for p in range(5)],
            nonhalting_fixed_reads=True,physical_timing_accepted=False,N13_accepted=False,complete_goal=False)


def collect(reader,emit,clock=time.perf_counter,sleep=time.sleep):
    trace=Trace();start=clock();index=0
    while True:
        require(clock()-start<HOST_LIMIT_SECONDS,'bounded sampling observation incomplete')
        before=clock();raw=reader.read_observation();after=clock()
        emit(dict(index=index,before=before,after=after,raw_hex=raw.hex()));index+=1
        require(0<=after-before<1,'fixed sampling transport exceeded one second')
        sample=decode(raw)
        emit(dict(index=index-1,phase=sample['phase']))
        if trace.consume(sample):return trace.result()
        sleep(POLL_SECONDS)


def validate_serial(raw,plan):
    require(type(raw) is bytes and 0<len(raw)<=65536,'bounded sampling serial required')
    marker=b'boot ok (F411)\nreset=software\n'
    require(raw.count(marker)==1,'one ordinary software boot required')
    offset=raw.index(marker);wire=raw[offset:].splitlines(keepends=True)
    require(len(wire)>=5 and all(b in (10,13) or 32<=b<127 for b in raw[offset:]),'corrupt boot/business bytes')
    lines=[r.rstrip(b'\r\n').decode('ascii') for r in wire]
    require(all(wire[i]==lines[i].encode()+b'\n' for i in range(5)),'native boot LF framing')
    match=re.fullmatch(r'MSP=0x([0-9a-f]{8}) PSP=0x00000000 VTOR=0x00000000',lines[2])
    require(match and 0x2001e000<int(match[1],16)<=0x20020000 and int(match[1],16)%8==0
        and lines[3]==plan['boot_vectors_line'] and lines[4]=='cpu=84000000Hz','native sampling boot differs')
    health=[];samples=0;pending=None
    for row,line in zip(wire[5:],lines[5:]):
        require(row==line.encode()+b'\r\n','business record CRLF framing')
        if line.startswith('health:'):
            keys=('uptime','reset','wd','feeds','live','hb','stale','stack_warn','rx','tx','rxov','txov','rxerr','txerr','txrec','line_drop','cmd_drop','queue')
            r=ordinary.fields(line,'health:',keys)
            require(r['reset']=='software' and r['wd']=='true','unexpected reset or disabled watchdog')
            for key in keys:
                if key not in ('reset','wd'):r[key]=ordinary.number(r[key],'ms' if key=='uptime' else '')
            require(r['live']==5 and r['hb']==4 and r['queue']<=8 and r['feeds']>0
                and all(r[k]==0 for k in ('stale','stack_warn','rxov','txov','rxerr','txerr','txrec','line_drop','cmd_drop')),'unhealthy ordinary sampling log')
            require(pending is None,'missing sample record')
            if health:require(r['uptime']>health[-1]['uptime'] and r['feeds']>health[-1]['feeds'],'health not progressing')
            health.append(r);pending=r
        elif line.startswith('health_sample:'):
            require(pending is not None,'duplicate/unpaired sample record')
            r=ordinary.fields(line,'health_sample:',('known','unknown','stale','oldest_age','steps','log_drop'))
            require(tuple(ordinary.number(r[k]) for k in ('known','unknown','stale','steps','log_drop'))==(5,0,0,8,0)
                and ordinary.number(r['oldest_age'],'ms')<=10000,'incomplete/stale normal sampling')
            samples+=int(pending['uptime']>=WARMUP_TICKS);pending=None
        else:require(line.startswith(('diag:','health_task ')),'unexpected boot/fault/protocol line')
    require(pending is None and len(health)>=2 and samples>=2,'incomplete ordinary sampling serial')
    return dict(status='ordinary-sampling-serial-verified',health_records=len(health),post_warmup_samples=samples,
        pre_admission_bytes=offset,serial_verified=True,physical_timing_accepted=False)
