"""Independent interpretation of the native IRQ frame matrix, never device I/O."""
import app_isolation_observation as base
from timing_calibration import require
from context_probe_image import DOMAINS

LIVE=[('nvic_enable',0xE000E100,3),('nvic_active',0xE000E300,3),('core_priorities',0xE000ED18,3),
      ('demcr',0xE000EDFC,1),('ccr',0xE000ED14,1),('irq6_priority',0xE000E404,1),('irq38_priority',0xE000E424,1)]

def spans(plan):
    result=[]
    for name,v in plan['inspection']['runtime'].items():
        at,size=v['address'],v['bytes']
        require(type(at) is int and type(size) is int and at%4==size%4==0
                and 0x20000000<=at<=0x20010000-size,'fixed kernel IRQ read span')
        result.append((name,at,size//4))
    return result+[('state0',DOMAINS[0][0],90),('state1',DOMAINS[1][0],90),('guard',0x2001E000,32)]+list(base.LIVE)+LIVE+[
        ('cpacr',0xE000ED88,1),('fpccr',0xE000EF34,1),('fpdscr',0xE000EF3C,1)]

def validate(value,plan):
    spec=plan['inspection'];index=spec['variant']-5;floating=bool(index&2);padding=(index&1)*4;size=104 if floating else 32
    require(set(value)=={n for n,_,_ in spans(plan)},'IRQ snapshot field set')
    for name,_,count in spans(plan):
        require(type(value[name]) is list and len(value[name])==count and all(type(w) is int and 0<=w<2**32 for w in value[name]),'IRQ word/shape: '+name)
    require(value['proof'][0]==2,'unpublished IRQ result');w=value['proof'][1:]
    require(w[:4]==[0x43584952,1,spec['variant'],0] and 64<=w[4]<10000 and w[5]==15
            and w[6]&~5==0 and w[7:12]==[1,0,0,2,3] and w[18:22]==[1,index,0,0]
            and w[29:32]==[1,6,4] and w[380:]==[0]*132,'IRQ result/stop header')
    require(all(v>=64 for v in w[12:16]) and w[16]>=1,'missing repeated resumes/real pre-first-instruction pending IRQ')
    require(value['tick']==[w[4]] and value['trace'][0]==2 and value['trace'][1]>=128
            and value['trace'][2]>=128 and value['trace'][5]==0,'production scheduling trace')
    require(value['record']==[0]*19 and value['mpu_type']==[0x800,5] and value['cfsr']==[0,0]
            and value['fpdscr']==[0] and value['fpccr'][0]&0xC0000001==0x80000000
            and w[23]&0xC0000001==0x80000000,'actual MPU/FP/fault state')
    require(value['dhcsr'][0]&((1<<19)|(1<<17)|2)==0 and value['debug_cr']==[0,0]
            and value['optcr'][0]&(1<<5) and value['rcc_csr'][0]&((1<<29)|(1<<30))==0
            and value['icsr'][0]&0x1ff==15,'halt/reset/watchdog/exception mismatch')
    require(value['nvic_enable']==[64,64,0] and value['nvic_active']==[0,0,0]
            and value['core_priorities']==[0,0x10000000,0xF0F00000]
            and value['demcr'][0]&(15<<16)==0 and value['ccr'][0]&0x203==0x200
            and (value['irq6_priority'][0]>>16)&255==0x20 and (value['irq38_priority'][0]>>16)&255==0,'native reference interrupt policy')
    require(w[26]==0 and w[27]&(15<<16)==0 and w[28]&0x203==0x200
            and w[22]&0xF00000 in (0x500000,0xF00000) and value['cpacr'][0]==w[22],'published IRQ/FP policy')
    require(0x2001E080<=w[25]<=0x20020000 and value['guard']==[0x1A2B3C4D]*32
            and w[272:304]==value['guard'],'MSP bounds/sentinel')
    packet=w[32:62];first=w[62:92]
    # nPRIV describes Thread mode, not Handler privilege. IPSR proves Handler;
    # SPSEL must read0, and the assembly handoff must restore the whole CONTROL.
    require(packet==value['packet'] and w[6]==packet[8] and first[8]&~5==0
            and packet[7]>=128 and packet[28]==packet[7]*2
            and packet[29]==packet[7] and first[7]==first[29]==1 and first[28]==2
            and first[26:28]==[1,1],'packet/current/pending initial handoff')
    for p,frame in [(packet,w[328:354]),(first,w[354:380])]:
        before,after,sp,exc,xpsr,active,exception=p[:7]
        require(before==after and sp%8==0 and 0x2001E080<=sp<=0x20020000-size-padding
                and before-sp==size+padding and before%8==padding
                and exc==(0xFFFFFFE1 if floating else 0xFFFFFFF1) and active==64 and exception==22,'real IRQ MSP/EXC_RETURN/IPSR/IABR geometry')
        require(frame[0]==spec['runtime']['packet']['address'] and frame[1]==index
                and frame[6]%2==0 and spec['resume_range'][0]<=frame[6]<=spec['resume_range'][1]
                and frame[7]==xpsr and xpsr&0x1ff==15 and xpsr&(1<<24)
                and bool(xpsr&(1<<9))==bool(padding),'interrupted SysTick frame/padding/PC')
        if floating:
            require(frame[8:24]==[0x71000000+i*0x10101 for i in range(16)] and frame[24]==0x00C00002
                    and p[9:26]==frame[8:25],'nested FP frame and restored bank')
        else:require(frame[8:]==[0]*18 and p[9:26]==[0]*17,'basic MSP must not fake FP capture')
    for role in range(2):
        state=value['state'+str(role)];control=7 if role==0 else 3;at=92+90*role
        require(w[at:at+90]==state and state[:41]==[0]*41 and state[82]==w[12+role]>=64
                and state[83]==w[14+role] and state[84:90]==[control,0,0xffffffff,0x80000000|padding,control,DOMAINS[role][0]],'private actor initial/control/denied SVC0/state')
        require(state[41:49]==[(0x41000000 if role==0 else 0x52000000)+i*0x10101 for i in range(8)],'R4-R11 private pattern')
        require(state[49:82]==([0x3F100000+i*0x10101 for i in range(32)]+[0x00400001] if role==0 else [0]*33),'S0-S31/FPSCR private pattern')
        check_psp(w[304+role*8:312+role*8],role,padding,True)
    check_psp(w[320:328],0,0,False)
    return dict(variant=spec['variant'],actual_roles=2,tick=w[4],expected_exception=15,
        minimum_rounds=min(w[12:14]),real_nested_irq=True,irq_number=6,implemented_priority_bits=4,
        handler_frame_bytes=size,padding_bytes=padding,nested_count=packet[7],handler_denials=packet[28],
        pre_first_instruction_irq=True,full_gpr_fp_patterns=True,full_stack_budget_accepted=False)

def check_psp(row,role,padding,initialized):
    sp,size,xpsr,pad,init,pid,cpacr,parent=row
    stack,n=DOMAINS[role][2:]
    require(size==(104 if role==0 else 32) and stack+32<=sp<=stack+n-size-padding and sp%8==0
            and xpsr&0x1ff==0 and xpsr&(1<<24) and bool(xpsr&(1<<9))==bool(padding)
            and pad==padding and init==int(initialized) and pid==role+1 and parent==1
            and cpacr==(0xF00000 if role==0 else 0x500000),'initial/runtime PSP frame classification')
