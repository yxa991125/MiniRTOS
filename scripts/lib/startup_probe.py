"""Fixed startup snapshot decoder and independent commit/stop validation."""
import re
import time
import app_isolation_observation as base
from startup_probe_image import REASONS
from timing_calibration import parse_values,require

LIVE=(('systick',0xE000E010,2),('nvic_enable',0xE000E100,3),('nvic_active',0xE000E300,3),
      ('priorities',0xE000ED18,3),('irq6',0xE000E404,1),('irq38',0xE000E424,1))
def spans(plan):
    result=[]
    for name,v in plan['inspection']['runtime'].items():
        at,size=v['address'],v['bytes'];require(type(at) is int and type(size) is int and 0x20000000<=at<=0x20010000-size,'kernel runtime span')
        require(size==1 or size%4==0 and at%4==0,'typed runtime alignment')
        result.append((name,at&~3,(1 if size==1 else size//4)))
    for i,row in enumerate(plan['inspection']['rows']):
        result += [('head'+str(i),row[0],2),('frame'+str(i),row[2]+row[3]-72,18)]
    return result+list(base.LIVE)+list(LIVE)
def command(plan):return 'list '+' '.join(f'{{*}}[read_memory 0x{at:08x} 32 {n}]' for _,at,n in spans(plan))
def decode(raw,plan):
    words=parse_values(raw);require(len(words)==sum(n for _,_,n in spans(plan)),'complete startup snapshot');value={};cursor=0
    for name,_,n in spans(plan):value[name]=words[cursor:cursor+n];cursor+=n
    return value
def scalar(value,plan,name):
    obj=plan['inspection']['runtime'][name];return (value[name][0]>>((obj['address']&3)*8))&255 if obj['bytes']==1 else value[name][0]
def validate(value,plan):
    spec=plan['inspection'];v=spec['variant'];negative=v!=1;reason=REASONS[v-1]
    require(set(value)=={n for n,_,_ in spans(plan)},'startup field set')
    for name,_,n in spans(plan):require(type(value[name]) is list and len(value[name])==n and all(type(w) is int and 0<=w<2**32 for w in value[name]),'startup field: '+name)
    aliases={}
    for name,at,n in spans(plan):
        if name not in spec['runtime']:continue
        for i,word in enumerate(value[name]):
            address=at+4*i;require(address not in aliases or aliases[address]==word,'contradictory aliased kernel reads');aliases[address]=word
    require(value['proof'][0]==2,'incomplete startup publication');w=value['proof'][1:]
    require(w[:8]==[0x43585352,1,v,0,int(negative),reason,reason,int(negative)] and w[10]==1
            and w[15:22]==[5,0,1500,0,0,1,4] and w[23]==4 and w[27:29]==[0,0]
            and w[30:32]==[1,2 if negative else 3] and w[288:]==[0]*32,'startup terminal proof header')
    require(value['record']==[0]*19 and value['cfsr']==[0,0] and value['mpu_type']==[0x800,5]
            and value['debug_cr']==[0,0] and value['optcr'][0]&32 and value['rcc_csr'][0]&((1<<29)|(1<<30))==0
            and value['dhcsr'][0]&((1<<19)|(1<<17)|2)==0,'MPU/fault/watchdog/debug hardware state')
    require(scalar(value,plan,'enabled')==scalar(value,plan,'feeds')==0
            and scalar(value,plan,'reset_reason')==spec['runtime']['reset_reason']['software_value'],'monitor reset/watchdog state')
    require(value['trace'][0]==4 and value['trace'][1]==w[22] and scalar(value,plan,'tick')==w[13]
            and scalar(value,plan,'pid')==w[14] and 0x2001E000<w[25]<=0x20020000 and w[25]%8==0,'actual scheduler/tick/MSP state')
    before,mutated,after=w[32:64],w[64:96],w[96:128]
    expected=[0,0,0xF0,4,83999,0,0,0x10000000,0xF0F00000,0x70000,0x200,0,64,64,0,0,0,0,
              before[18],before[19],before[20],(1<<28)|(1<<26),0x20,0,before[24],0,0,0,4,0,0xF00000,0]
    require(before==expected and before[24] in (0,4),'real reference prepared configuration')
    changed=list(before)
    mutations={2:(0,1),3:(1,1),4:(2,0x80),5:(7,0x80000000),6:(3,5),7:(3,6),8:(4,83998),9:(3,0),10:(13,320)}
    if negative:at,new=mutations[v];changed[at]=new
    require(mutated==changed,'actual unique native late mutation')
    require(w[128:136]==w[136:144],'published headers changed during handoff')
    for i,row in enumerate(spec['rows']):
        require(w[128+2*i:130+2*i]==[spec['entries'][i],row[4]] and value['head'+str(i)]==w[136+2*i:138+2*i],'typed header/entry/state')
        initial=w[144+18*i:162+18*i]
        require(initial[:10]==[0]*8+[3,0xFFFFFFFD] and initial[10:15]==[row[0],0,0,0,0]
                and initial[15]&1 and initial[16]&1 and 0x08000001<=initial[15]<=0x0807FFFF
                and 0x08000001<=initial[16]<=0x0807FFFF and initial[17]==0x01000000,'actual initial basic task frame')
        require(value['frame'+str(i)]==w[216+18*i:234+18*i],'live frame differs from terminal copy')
    if negative:
        require(w[8:10]==[0,before[24]] and w[11:15]==[int(v==3),0x80 if v==4 else 0xF0,0,1]
                and w[22]==w[24]==w[26]==0 and w[29]==mutated[3]
                and value['trace']==[4]+[0]*8,'arm did not fail before tick/switch/activation')
        require(scalar(value,plan,'phase')==1 and scalar(value,plan,'armed')==scalar(value,plan,'boot_pending')==0,'selected but not armed phase')
        final=list(mutated);final[0]=1
        require(after==final and w[144:216]==w[216:288],'read-only commit/actual arm changed policy/pending/headers/frames')
    else:
        require(w[8]==15 and w[9]&~5==0 and w[11:13]==[0,0] and w[13]>=64 and w[14]<5
                and w[22]>=4 and w[24]==1 and w[29]==7 and scalar(value,plan,'phase')==3
                and scalar(value,plan,'armed')==1 and scalar(value,plan,'boot_pending')==0,'positive real bootstrap/runtime missing')
    require(value['icsr'][0]&0x1ff==(0 if negative else 15)
            and value['systick'][0]&7==w[29] and value['systick'][1]==mutated[4]
            and value['nvic_enable']==mutated[12:15] and value['nvic_active']==[0,0,0]
            and value['priorities']==mutated[6:9] and (value['irq6'][0]>>16)&255==0x20
            and (value['irq38'][0]>>16)&255==0,'live interrupt/clock state differs from actual mutation')
    if negative:require(value['icsr'][0]&((1<<28)|(1<<26))==(1<<28)|(1<<26),'old core pending requests lost')
    return dict(variant=v,case=spec['case'],late_arm_rejected=negative,positive_boot=not negative,
        reason=reason,tick=w[13],switches=w[22],actual_roles=4,watchdog_disabled=True,
        published_headers_preserved=True,initial_frames_preserved=negative,complete_goal=False)
def collect(reader,plan,emit,clock_ns=time.perf_counter_ns,sleep=time.sleep,resolution_ns=1):
    require(type(resolution_ns) is int and 0<resolution_ns<=1_000_000,'host clock resolution')
    request=command(plan);start=clock_ns();records=[];previous=None;first_after=None
    stable=list(plan['inspection']['runtime'])+['head'+str(i) for i in range(4)]+['frame'+str(i) for i in range(4)]
    for index in range(3):
        try:
            due=start+1_000_000_000+index*base.PERIOD_NS;now=clock_ns()
            require(now>=(records[-1]['after_ns'] if records else start),'backward clock')
            if now<due:sleep((due-now)/1e9)
            before=clock_ns();raw=reader._exchange(request);after=clock_ns()
            emit(dict(index=index,before_ns=before,after_ns=after,request=request,raw_hex=raw.hex()))
            require(due<=before<=after and after-before+2*resolution_ns<=base.READ_NS and after-start+2*resolution_ns<=base.TOTAL_NS,'startup observation deadline')
            value=decode(raw,plan);result=validate(value,plan)
            if previous is not None:
                require(all(value[n]==previous[n] for n in stable) and value['dhcsr'][0]&(1<<25)==0,'state progressed or reset after terminal stop')
            else:first_after=after
            previous=value;records.append(dict(before_ns=before,after_ns=after,observation=result))
        except Exception as error:
            reader.failed=True;emit(dict(index=index,error=str(error),partial_raw_hex=getattr(reader,'last_raw',b'').hex()));raise
    span=records[-1]['before_ns']-first_after-2*resolution_ns;require(span>=base.MIN_SPAN_NS,'insufficient stable startup stop')
    return dict(status='startup-ram-observation-only',samples=records,conservative_pc_span_ns=span,
                startup_verified=False,serial_verified=False,complete_goal=False)
def validate_serial(raw,plan):
    require(type(raw) is bytes and 0<len(raw)<=65536 and all(b in (10,13) or 32<=b<127 for b in raw),'strict startup serial bytes')
    data=raw.replace(b'\r\n',b'\n');marker=b'boot ok (F411)\nreset=software\n'
    require(b'\r' not in data and data.count(marker)==1,'fresh software reset admission')
    at=data.index(marker);lines=data[at:].decode('ascii').split('\n');spec=plan['inspection'];vectors=spec['vectors']
    require(len(lines)==8 and lines[-1]=='' and lines[:2]==['boot ok (F411)','reset=software'],'complete startup terminal records')
    match=re.fullmatch(r'MSP=0x([0-9a-f]{8}) PSP=0x00000000 VTOR=0x00000000',lines[2])
    require(match is not None and 0x2001E000<int(match[1],16)<=0x20020000 and int(match[1],16)%8==0,'native boot MSP')
    require(lines[3]==f"VEC PendSV=0x{vectors['pendsv']:08x} SysTick=0x{vectors['systick']:08x}" and lines[4]=='cpu=84000000Hz'
            and lines[5]==f"STARTUP_NATIVE_ARMED variant={spec['variant']} actors=4 watchdog=false"
            and lines[6]==f"STARTUP_NATIVE_RESULT 0 reason={spec['reason']}",'actual native vectors/terminal result')
    return dict(serial_verified=True,pre_admission_bytes=at,watchdog_disabled=True,startup_case=spec['case'])
