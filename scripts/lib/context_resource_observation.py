"""Fixed after-terminal stack reads for already budgeted native context fixtures."""
import io
import json
from pathlib import Path
import re
import struct

from elftools.elf.elffile import ELFFile
import context_probe_image as image
import reference_resources as reference
from timing_calibration import require

PROTOCOL='native-context-stack-observation-v1'
NATIVE_PAIR_STATUS='two-native-context-static-observation-prerequisites-v2'
NATIVE_IRQ_STATUS='eight-native-IRQ-static-observation-prerequisites-v2'


def prepare(plan,evidence_path,root):
    root=Path(root).resolve()
    evidence_path=Path(evidence_path).resolve()
    index=json.loads(evidence_path.read_text(encoding='utf-8'))
    native_pair=index['status']==NATIVE_PAIR_STATUS
    native_irq=index['status']==NATIVE_IRQ_STATUS
    require(index['status'] in ('ten-native-context-static-observation-prerequisites',NATIVE_PAIR_STATUS,NATIVE_IRQ_STATUS)
        and index['hardware_access'] is False and index['runtime_margin_accepted'] is False
        and index['complete_goal'] is False,'conditional context resource prerequisite required')
    if native_pair:
        require(index['schema']==2 and len(index['completed'])==2
            and {(r['profile'],r['case']) for r in index['completed']}==
                {('debug','fp-context'),('release','fp-context')},'one exact mixed-context pair')
    if native_irq:
        expected={(p,c) for p in ('debug','release') for c in
            ('irq-basic-aligned','irq-basic-padded','irq-fp-aligned','irq-fp-padded')}
        require(index['schema']==2 and len(index['completed'])==8
            and {(r['profile'],r['case']) for r in index['completed']}==expected,'eight exact current IRQ resource entries')
    pins={evidence_path.relative_to(root).as_posix():image.sha(evidence_path.read_bytes())}
    for name,digest in index['inputs'].items():
        source=(root/name).resolve()
        require(source.is_relative_to(root) and image.sha(source.read_bytes())==digest,'context resource input drift: '+name)
        pins[name]=digest
    external=index.get('external_inputs',{}) if native_pair or native_irq else {}
    for name,digest in external.items():
        source=Path(name).resolve()
        require(Path(name).is_absolute() and not source.is_relative_to(root)
            and image.sha(source.read_bytes())==digest,'recorded external tool dependency drift')
    bindings=index.get('historical_bindings',{})
    if native_pair:
        require(set(bindings)=={'scripts/lib/context_resource_observation.py'},'only this host reader may be rebound')
        archived=bindings['scripts/lib/context_resource_observation.py']
        require(archived.startswith('runs/') and archived.endswith('/before/scripts/lib/context_resource_observation.py')
            and archived in pins,'preserved reader version must be explicitly pinned')
    elif native_irq:
        require(bindings=={},'current IRQ dependencies must already name their exact preserved versions')
    else:
        require(set(bindings)=={'scripts/test/run_mpu_hil.ps1'} and bindings['scripts/test/run_mpu_hil.ps1']==
            'runs/mpu-native-fp-resource/20261103-v1/source-current/scripts/test/run_mpu_hil.ps1',
            'only the retained old formal entry version may differ from current tooling')
    history={}
    for name in index['proof_seals']:
        require(name in pins,'resource prerequisite seal must be pinned')
        sealed=json.loads((root/name).read_text(encoding='utf-8'))
        for path,digest in sealed['inputs'].items():
            actual=bindings.get(path,path)
            source=(root/actual).resolve()
            if native_pair or native_irq:
                require((source.is_relative_to(root) and actual in pins and pins[actual]==digest)
                    or (not source.is_relative_to(root) and actual==path and external.get(actual)==digest),
                    'every historical dependency must retain its exact pinned version')
            require(image.sha(source.read_bytes())==digest,'sealed context resource dependency drift: '+path)
            require(actual not in history or history[actual]==digest,'conflicting sealed dependency')
            history[actual]=digest
    rows=[r for r in index['completed'] if (r['profile'],r['case'],r['elf_sha256'])==
        (plan['profile'],plan['inspection']['case'],plan['firmware_sha256'])]
    require(len(rows)==1,'one exact current ELF/profile/case resource prerequisite')
    row=rows[0]
    variant=plan['inspection']['variant']
    if native_pair:
        require(variant==1 and plan['inspection'].get('idle_window',{}).get('required_rounds')==64,
            'only the explicit native mixed Idle-window fixture')
    if native_irq:
        require(variant in (5,6,7,8),'only the four native IRQ variants in the current IRQ dataset')
    require(variant in (1,5,6,7,8) and (variant!=1 or plan['inspection'].get('trusted_mixed')),
        'only supported mixed-FP or four native IRQ fixtures')
    require(type(row['msp_static_bound']) is int and 0<row['msp_static_bound']<=8192,'original MSP capacity')
    source=row['static_source']
    require(source in history and source in pins and pins[source]==history[source],
        'selected lifecycle record must be part of the sealed prerequisite')
    lifecycle=json.loads((root/source).read_text(encoding='utf-8'))
    require(lifecycle['profile']==row['profile'] and lifecycle['elf_sha256']==row['elf_sha256']
        and lifecycle['composition']['conditional_lifecycle_MSP_bytes']==row['msp_static_bound'],
        'selected budget must equal its actual sealed lifecycle proof, not merely fit capacity')
    if variant==1:
        psp_source=row['psp_static_source'] if native_pair else 'runs/mpu-native-fp-resource/20261103-v1/review-result-v2.json'
        require(psp_source in history and psp_source in pins and pins[psp_source]==history[psp_source],
            'sealed mixed PSP proof required')
        found=[p for p in json.loads((root/psp_source).read_text(encoding='utf-8'))['profiles']
            if (p['profile'],p['elf_sha256'])==(row['profile'],row['elf_sha256'])]
        require(len(found)==1,'one exact mixed PSP proof')
        p=found[0]
        if native_pair:
            require(p['basic_actor_PSP_bytes']==76,'complete basic actor frame')
        expected_psp=dict(FPONE=p['protected_FP_PSP_bytes'],FPTWO=p['protected_FP_PSP_bytes'],
            BASIC=76,TRUSTED=p['trusted_FP_PSP_bytes'])
    else:
        psp_source=row.get('psp_static_source') if native_irq else 'runs/mpu-native-fp-resource/20261103-v1/IRQ-PSP-result.json'
        require(type(psp_source) is str and not Path(psp_source).is_absolute(),'relative sealed IRQ PSP source required')
        require(psp_source in history and psp_source in pins and pins[psp_source]==history[psp_source],
            'sealed IRQ PSP proof required')
        found=[p for p in json.loads((root/psp_source).read_text(encoding='utf-8'))['profiles']
            if (p['profile'],p['case'],p['elf_sha256'])==(row['profile'],row['case'],row['elf_sha256'])]
        require(len(found)==1,'one exact IRQ PSP proof')
        expected_psp=dict(FPONE=found[0]['actors'][0]['conditional_PSP_bytes'],
            FPTWO=found[0]['actors'][1]['conditional_PSP_bytes'])
    require(row['psp_static_bounds']==expected_psp,'selected PSP budgets equal the exact sealed proofs')
    path=root/row['elf']
    require(image.sha(path.read_bytes())==plan['firmware_sha256'],'resource geometry exact ELF')
    elf=ELFFile(io.BytesIO(path.read_bytes()))
    symbols=list(elf.get_section_by_name('.symtab').iter_symbols())
    def scalar(name,size,predicate=lambda s:True):
        found=[s for s in symbols if name(s.name) and predicate(s)]
        require(len(found)==1 and found[0]['st_size']==size,'unique exact-size resource symbol')
        s=found[0]
        require(isinstance(s['st_shndx'],int),'resource section required')
        section=elf.get_section(s['st_shndx'])
        require(section['sh_flags']&7==3 and s['st_value']%4==0
            and 0x20000000<=s['st_value']<=0x20010000-max(size,4),'fixed kernel resource range')
        return s['st_value']
    for name,value in (('_stack_end',0x2001e000),('_stack_start',0x20020000)):
        found=[s for s in symbols if s.name==name and s['st_shndx']=='SHN_ABS']
        require(len(found)==1 and found[0]['st_value']==value,'original linked MSP geometry')
    cookie=scalar(lambda n:n=='__cortexos_msp_paint_cookie',0)
    idle=scalar(lambda n:'9scheduler10IDLE_STACK' in n,512)
    idle_bound=None
    if native_pair:
        idle_source=row['idle_static_source']
        require(idle_source in history and idle_source in pins and pins[idle_source]==history[idle_source],
            'sealed exact native Idle proof required')
        idle_proof=json.loads((root/idle_source).read_text(encoding='utf-8'))
        budget=idle_proof['budget']
        require((idle_proof['profile'],idle_proof['elf_sha256'])==(row['profile'],row['elf_sha256'])
            and idle_proof['hardware_access'] is False and idle_proof['new_CPU_runs']==0,
            'same candidate static Idle proof')
        require(type(budget['ordinary_bytes']) is int and budget['ordinary_bytes']>=0
            and budget['basic_frame_bytes']==76 and budget['extended_frame_bytes']==212
            and budget['basic_PSP_bytes']==budget['ordinary_bytes']+76
            and budget['stack_bytes']==512 and budget['conservative_PSP_bytes']==budget['ordinary_bytes']+212
            and budget['runtime_margin_accepted'] is False and budget['physical_microsecond_cost_accepted'] is False,
            'complete conditional Idle software/hardware/padding arithmetic')
        idle_bound=row['idle_static_bound']
        require(type(idle_bound) is int and 0<idle_bound<=512 and idle_bound==budget['conservative_PSP_bytes'],
            'selected Idle budget equals the sealed conservative proof')
    stacks=[dict(name='IDLE',address=idle,bytes=512,pattern=0xa5a5f00d,static_bound=idle_bound)]
    for i,label in enumerate(('FPONE','FPTWO','BASIC')[:plan['inspection']['count']]):
        start,size=image.DOMAINS[i][2:]
        bound=row['psp_static_bounds'].get(label)
        require(type(bound) is int and 0<bound<=size-32,'actual protected PSP budget within original usable stack')
        stacks.append(dict(name=label,address=start+32,bytes=size-32,pattern=0xa5a5f00d,static_bound=bound))
    if variant==1:
        mixed=plan['inspection']['runtime']['mixed_stack']
        require(mixed['bytes']==2048 and 0<row['psp_static_bounds']['TRUSTED']<=2048,'actual trusted stack budget')
        stacks.append(dict(name='TRUSTED',address=mixed['address'],bytes=2048,pattern=0xa5a5f00d,
            static_bound=row['psp_static_bounds']['TRUSTED']))
    require(set(row['psp_static_bounds'])=={s['name'] for s in stacks if s['name']!='IDLE'},'no missing or extra PSP budget')
    ranges=[('COOKIE',cookie,4),('TICKS',plan['inspection']['runtime']['tick']['address'],4),('MSP',0x2001e000,8192)]
    ranges += [(s['name'],s['address'],s['bytes']) for s in stacks]
    ordered=sorted((at,at+size) for _,at,size in ranges)
    require(all(a<b and a%4==b%4==0 for a,b in ordered)
        and all(a[1]<=b[0] for a,b in zip(ordered,ordered[1:])),'disjoint aligned fixed memory spans')
    return dict(protocol=PROTOCOL,ranges=ranges,stacks=stacks,msp_static_bound=row['msp_static_bound'],
        msp_reserved_sentinel_bytes=128 if variant>=5 else 0,msp_paint=0xa55ab007,
        msp_reserved_sentinel=0x1a2b3c4d,inputs=pins,historical_inputs=history,static_source=row['static_source'],
        full_resource_accepted=False,runtime_margin_accepted=False,physical_microsecond_cost_accepted=False)


def script(resource,config):
    require(resource['protocol']==PROTOCOL,'fixed resource protocol')
    ranges=' '.join('{%s 0x%08X %d}'%tuple(row) for row in resource['ranges'])
    return config+'\nset context_ranges {'+ranges+'}\n'+'''
set prior [lindex [read_memory 0xE0042008 32 1] 0]
echo [format "CONTEXT_FREEZE_ORIGINAL=%08X" $prior]
if {$prior != 0} { error "Unexpected preexisting debug freeze" }
set result [catch {
    mww 0xE0042008 0x1800
    halt
    wait_halt 1000
    echo "CONTEXT_REGISTERS=[get_reg -force {pc msp psp control xPSR}]"
    for {set pass 1} {$pass <= 2} {incr pass} {
        foreach span $context_ranges {
            set label [lindex $span 0]
            set end [expr {[lindex $span 1] + [lindex $span 2]}]
            for {set address [lindex $span 1]} {$address < $end} {incr address 256} {
                set count [expr {($end - $address) / 4}]
                if {$count > 64} { set count 64 }
                set words [read_memory $address 32 $count]
                if {[llength $words] != $count} { error "Incomplete context resource read" }
                echo [format "CONTEXT_%s_%d_%08X=%s" $label $pass $address $words]
            }
        }
    }
    echo CONTEXT_WORD_READ_COMPLETE
} failure]
mww 0xE0042008 $prior
set restored [lindex [read_memory 0xE0042008 32 1] 0]
echo [format "CONTEXT_FREEZE_RESTORED=%08X" $restored]
resume
if {$restored != $prior} { error "Context debug freeze restore mismatch" }
echo CONTEXT_RESTORED_AND_RESUMED
if {$result} { error $failure }
shutdown
'''


def scan(raw,pattern):
    require(type(raw) is bytes and len(raw)>0 and len(raw)%4==0,'complete nonempty word-aligned stack')
    words=struct.unpack('<'+'I'*(len(raw)//4),raw)
    free=next((i for i,w in enumerate(words) if w!=pattern),len(words))
    return dict(bytes=len(raw),paint_prefix_free_bytes=4*free,observed_used_lower_bound_bytes=len(raw)-4*free,
        watermark_is_lower_bound_not_WCET=True,canary_collisions_not_excluded=True)


def decode(text,plan,terminal_tick):
    require(not re.search(r'(?im)^Error:',text),'OpenOCD error during context resources')
    resource=plan['resource_observation']
    require(resource['protocol']==PROTOCOL,'context resource protocol mismatch')
    for marker in ('CONTEXT_FREEZE_ORIGINAL=00000000','CONTEXT_FREEZE_RESTORED=00000000',
        'CONTEXT_WORD_READ_COMPLETE','CONTEXT_RESTORED_AND_RESUMED'):
        require(text.count(marker)==1,'missing/duplicate resource completion or debug restoration')
    rows=re.findall(r'(?m)^CONTEXT_REGISTERS=([^\r\n]+)',text)
    require(len(rows)==1,'one actual halted register snapshot')
    tokens=rows[0].split()
    require(len(tokens)==10 and set(tokens[::2])=={'pc','msp','psp','control','xPSR'},'complete unique register keys')
    regs={k:reference.number(v) for k,v in zip(tokens[::2],tokens[1::2])}
    require(0x08000000<=regs['pc']<0x08080000 and regs['xPSR']&0x1000000
        and regs['xPSR']&511==15 and regs['control']&~5==0,'actual terminal SysTick context')
    require(0x2001e000+resource['msp_reserved_sentinel_bytes']<=regs['msp']<=0x20020000
        and regs['msp']%4==regs['psp']%4==0
        and any(s['address']<=regs['psp']<=s['address']+s['bytes'] for s in resource['stacks']),
        'actual registered stack pointers')
    chunks=re.findall(r'(?m)^CONTEXT_([A-Z]+)_([12])_([0-9A-F]{8})=([^\r\n]+)',text)
    expected=[(label,str(p),at+off,min(256,size-off)//4) for p in (1,2)
        for label,at,size in resource['ranges'] for off in range(0,size,256)]
    require(len(chunks)==len(expected),'missing/extra stack chunks')
    blobs={}
    for (label,p,at,payload),(wanted,pass_id,address,count) in zip(chunks,expected):
        require((label,p,int(at,16))==(wanted,pass_id,address),'reordered/duplicate/foreign stack chunk')
        words=payload.split()
        require(len(words)==count,'incomplete resource chunk')
        blobs.setdefault((label,p),bytearray()).extend(b''.join(struct.pack('<I',reference.number(w)) for w in words))
    memory={}
    for label,_,size in resource['ranges']:
        a,b=bytes(blobs[(label,'1')]),bytes(blobs[(label,'2')])
        require(len(a)==size and a==b,'halted stack copies disagree')
        memory[label]=a
    require(struct.unpack('<I',memory['COOKIE'])[0]==0x4d535031,'actual startup MSP painting cookie')
    require(struct.unpack('<I',memory['TICKS'])[0]==terminal_tick,'resource scan not associated with validated terminal workload')
    reserved=resource['msp_reserved_sentinel_bytes']
    require(memory['MSP'][:reserved]==struct.pack('<I',resource['msp_reserved_sentinel'])*(reserved//4),
        'IRQ test-owned bottom sentinel modified')
    msp=scan(memory['MSP'][reserved:],resource['msp_paint'])
    msp.update(reserved_test_sentinel_bytes=reserved,total_capacity_bytes=8192,
        static_bound_bytes=resource['msp_static_bound'],static_difference_bytes=8192-resource['msp_static_bound'],
        observed_free_above_reserved_sentinel_bytes=msp['paint_prefix_free_bytes'])
    require(0<msp['observed_used_lower_bound_bytes']<=resource['msp_static_bound'],'observed MSP exceeds conditional static envelope')
    stacks=[]
    for s in resource['stacks']:
        result=dict(name=s['name'],address=s['address'],**scan(memory[s['name']],s['pattern']),static_bound_bytes=s['static_bound'])
        require(result['observed_used_lower_bound_bytes']>0,'created stack has no initialization or workload evidence')
        if s['static_bound'] is not None:
            require(result['observed_used_lower_bound_bytes']<=s['static_bound'],'observed PSP exceeds its static envelope')
        result['static_comparison_available']=s['static_bound'] is not None
        stacks.append(result)
    return dict(protocol=PROTOCOL,registers=regs,terminal_tick=terminal_tick,msp=msp,stacks=stacks,
        read_copies=2,debug_freeze_restored=True,halt_after_terminal_only=True,canary_repainted=False,
        Idle_static_bound_missing=any(s['name']=='IDLE' and s['static_bound'] is None for s in resource['stacks']),
        runtime_margin_accepted=False,full_resource_accepted=False,
        physical_microsecond_cost_accepted=False,complete_goal=False)
