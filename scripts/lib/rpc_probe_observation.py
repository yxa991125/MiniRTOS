"""Exact CD25 RPC stage observations; offline preparation and pure checks only."""
import io
import json
from pathlib import Path
import re
import struct
import sys
from types import FunctionType

from elftools.dwarf.dwarf_expr import DWARFExprParser
from elftools.elf.elffile import ELFFile
import app_isolation_image as typed
import app_isolation_observation as base
import core_probe_hil as core
from reference_backpressure import INNER
from reference_backpressure_event import variants
from timing_calibration import parse_values,require
from timing_calibration_image import sha
import timing_reference_capture as restore

ROOT = Path(__file__).resolve().parents[2]
RPC_SHA = 'CD25A943D25B2D583DB37CD8E812B0F7730F3CC330F9C86A2042134935370087'
PROTOCOL = 'existing-RPC-stage-hil-v1'
RESOURCE = 'runs/mpu-n10-rpc-native/20261111-v1/resource-review.json'
RESOURCE_SEAL = 'runs/mpu-n10-rpc-native/20261111-v1/final-closeout.json'
RESOURCE_SEAL_SHA = '47A7DBD67697B3F3194D9A97361652C3B681989D204FE6930CABC8CED8B6F898'
CHANNEL_FIELDS = dict(depth=(0,4),max_payload=(4,4),head=(16,4),len=(20,4),
    high_water=(24,4),sent=(28,4),received=(32,4),dropped=(36,4),saturated=(40,1),mailbox=(41,1))


def runtime_layout(data):
    require(sha(data)==RPC_SHA,'exact CD25 RPC image required')
    elf = ELFFile(io.BytesIO(data))
    require(elf.get_section_by_name('.cortexos.identity').data()==
            struct.pack('<8I',0x43584944,1,32,1,4,8,7,0),'RPC role4/variant8 identity required')
    symbols = list(elf.get_section_by_name('.symtab').iter_symbols())
    dwarf = elf.get_dwarf_info()
    dies = [d for cu in dwarf.iter_CUs() for d in cu.iter_DIEs()]
    spans,owners,options = [],{},{}
    def span(label,address,size):
        require(type(size) is int and size>0 and size%4==0 and address%4==0
                and (0x20000000<=address<=0x20020000-size),'invalid fixed RAM observation')
        spans.append([label,address,32,size//4])
    def owner(label,fragment,size):
        matches = [s for s in symbols if fragment in s.name and s['st_info']['type']=='STT_OBJECT']
        require(len(matches)==1,'unique kernel owner required: '+label)
        symbol = matches[0]
        variables = [d for d in dies if d.tag=='DW_TAG_variable' and d.attributes.get('DW_AT_linkage_name')
                     and d.attributes['DW_AT_linkage_name'].value.decode()==symbol.name]
        require(len(variables)==1,'unique kernel owner type required: '+label)
        variable = variables[0]
        dtype = variable.get_DIE_from_attribute('DW_AT_type')
        require(typed.type_bytes(dtype)==symbol['st_size']==size,'kernel owner size differs')
        address = base.location_piece(DWARFExprParser(dwarf.structs).parse_expr(
            variable.attributes['DW_AT_location'].value),size,0,size)
        section = elf.get_section(symbol['st_shndx'])
        require(address==symbol['st_value'] and section['sh_flags']&7==3
                and section['sh_addr']<=address<=section['sh_addr']+section['sh_size']-size
                and 0x20000000<=address<=0x20010000-size,'owner outside kernel RAM')
        owners[label] = dict(address=address,bytes=size,symbol=symbol.name,type_die=dtype.offset)
        borrow = typed.typed_field(dtype,('inner','value','borrow','value','value'))
        require(borrow==(0,4),'unexpected RefCell borrow layout')
        span(label+'_borrow',address,4)
        return address,dtype
    def field(address,dtype,label,path,size):
        offset,actual = typed.typed_field(dtype,path)
        require(actual==size and 0<=offset<=typed.type_bytes(dtype)-size,'field extent differs: '+label)
        span(label,address+offset,size)
        return base.field_type(dtype,path)
    def optional(address,dtype,label,path,extent,stride,discr,none):
        array = field(address,dtype,label,path,extent)
        require(array.tag=='DW_TAG_array_type','native array required')
        item = array.get_DIE_from_attribute('DW_AT_type')
        actual,choices = variants(item)
        require(typed.type_bytes(item)==stride and tuple(actual)==discr
                and set(choices)=={'None','Some'} and choices['None']['tag']==none
                and choices['Some']['tag'] is None,'native Option representation differs: '+label)
        options[label] = dict(stride=stride,discriminant=list(discr),none=none,count=extent//stride)
        return item,choices
    address,dtype = owner('channels','10protection8channels5STATE',13268)
    array = base.field_type(dtype,INNER+('bank','channels'))
    offset,size = typed.typed_field(dtype,INNER+('bank','channels'))
    item = array.get_DIE_from_attribute('DW_AT_type')
    discr,choices = variants(item)
    require(size==704 and typed.type_bytes(item)==44 and tuple(discr)==(41,1)
            and choices['None']['tag']==2 and choices['Some']['tag'] is None,'channel Option differs')
    some = choices['Some']
    at,_ = typed.typed_field(some['die'],('__0',))
    payload = base.field_type(some['die'],('__0',))
    require({name:(some['offset']+at+typed.typed_field(payload,(name,))[0],
                   typed.typed_field(payload,(name,))[1]) for name in CHANNEL_FIELDS}==CHANNEL_FIELDS,
            'channel counter fields differ')
    span('request',address+offset,44); span('reply',address+offset+44,44)
    optional(address,dtype,'calls',INNER+('rpc','calls'),128,16,(12,1),4)
    field(address,dtype,'sequence',INNER+('rpc','sequence'),4)
    field(address,dtype,'stale',INNER+('stale_replies',),4)
    optional(address,dtype,'sending',INNER+('sending',),160,20,(16,1),2)
    optional(address,dtype,'receiving',INNER+('receiving',),224,28,(25,1),2)
    address,dtype = owner('waits','10protection5WAITS',252)
    wait_offset,wait_table_bytes = typed.typed_field(dtype,INNER)
    require((wait_offset,wait_table_bytes)==(4,248),'WaitTable payload/RefCell extent differs')
    optional(address,dtype,'pending',INNER+('pending',),224,28,(0,4),2)
    stats = field(address,dtype,'wait_stats',INNER+('stats',),20)
    stat_offsets = {name:typed.typed_field(stats,(name,)) for name in ('started','granted','timed_out','cancelled','failed')}
    require(set(stat_offsets.values())=={(i*4,4) for i in range(5)},'wait stats field layout differs')
    address,dtype = owner('copies','10protection6COPIES',4100)
    field(address,dtype,'copies',INNER,4096)
    entries = {}
    for role,type_name,namespace,arena,capacity,field_name,size,prefix in (
        ('server','SenderPrivate','cnc_state',0x20010000,24576,'bridge_sequence',4,'6server17'),
        ('client','CommandPrivate','app_state',0x20018000,4096,'incoming',200,'6client17'),
        ('peer','HealthPrivate','app_state',0x2001A000,4096,'output',512,'4peer17')):
        structs = [d for d in dies if d.tag=='DW_TAG_structure_type' and d.attributes.get('DW_AT_name')
                   and d.attributes['DW_AT_name'].value.decode()==type_name]
        shapes = {(typed.type_bytes(d),typed.typed_field(d,(field_name,))) for d in structs}
        require(len(shapes)==1,'unique private task shape required')
        state_bytes,(offset,actual) = shapes.pop()
        require(actual==size and 0<=offset<=state_bytes-size and state_bytes+8<=capacity,'private state out of arena')
        headers = [d for d in dies if d.tag=='DW_TAG_structure_type' and d.attributes.get('DW_AT_name')
                   and d.attributes['DW_AT_name'].value.decode()=='Bootstrap<CortexOS::'+namespace+'::'+type_name+'>']
        require(len(headers)==1 and typed.type_bytes(headers[0])==8,'unique Bootstrap shape required')
        fields = {m.attributes['DW_AT_name'].value.decode():m for m in headers[0].iter_children()
                  if m.tag=='DW_TAG_member' and m.attributes.get('DW_AT_name')}
        require(set(fields)=={'entry','state'} and fields['entry'].attributes['DW_AT_data_member_location'].value==0
                and fields['state'].attributes['DW_AT_data_member_location'].value==4
                and all(m.get_DIE_from_attribute('DW_AT_type').tag=='DW_TAG_pointer_type'
                        and m.cu['address_size']==4 for m in fields.values()),'32-bit Bootstrap pointers required')
        pointee = fields['state'].get_DIE_from_attribute('DW_AT_type').get_DIE_from_attribute('DW_AT_type')
        require(pointee.attributes['DW_AT_name'].value.decode()==type_name,'Bootstrap pointee differs')
        functions = [s for s in symbols if '5probe9rpc_probe'+prefix in s.name and s['st_info']['type']=='STT_FUNC']
        require(len(functions)==1,'unique diagnostic entry required: '+role)
        entries[role] = dict(entry=functions[0]['st_value']|1,state=arena+8,type=type_name)
        span(role+'_header',arena,8)
        span(role+'_value',arena+8+offset,4 if role=='server' else 12)
    common = base.runtime_layout(data)
    all_spans = [[name,row['address'],8 if row['bytes']==1 else 32,row['bytes'] if row['bytes']==1 else row['bytes']//4]
                 for name,row in common.items()]
    all_spans += spans+[[name,address,32,count] for name,address,count in base.LIVE]
    ranges = sorted((a,a+(bits//8)*count) for _,a,bits,count in all_spans)
    require(len({s[0] for s in all_spans})==len(all_spans) and all(e<=s for (_,e),(s,_) in zip(ranges,ranges[1:])),
            'duplicate or overlapping read spans')
    require(sum(count for _,_,_,count in all_spans)<1600,'observation exceeds fixed read budget')
    return dict(spans=all_spans,owners=owners,options=options,entries=entries,common=common,
                wait_indices={name:offset//4 for name,(offset,_) in stat_offsets.items()},wait_table_bytes=wait_table_bytes)


def normal_restore(meta_path,root):
    # Same strict restore checks, rebound only to the current byte-identical 43E build.
    scope = dict(restore.__dict__,
        NORMAL='runs/build/20261111_010550_a5b5fd_f411-nucleo_release_protected-reference',
        NORMAL_META_SHA='5AA9709C9886088877DF35E986F4FEFE21147FC6FE5B4BAFCC330D3BBD15CA6F',
        NORMAL_SOURCES_SHA='80BEE4268BB7687DAF2D10406D73AD213F7C62EAADE082DC2A350FAC3A752E4B')
    return FunctionType(restore.restore_plan.__code__,scope)(meta_path,root)


def prepare(meta_path,normal_meta,root=ROOT):
    root,path = Path(root).resolve(),Path(meta_path).resolve()
    pins = {}
    def bind(path,expected=None):
        path = Path(path).resolve()
        name = path.relative_to(root).as_posix()
        raw = path.read_bytes()
        require(expected is None or sha(raw)==expected,'input changed: '+name)
        pins[name]=sha(raw)
        return raw
    meta = json.loads(bind(path).decode('utf-8-sig'))
    require(meta.get('status')=='passed' and type(meta.get('exit_code')) is int and meta['exit_code']==0
            and meta.get('runnable') is True and meta.get('flash_allowed') is True,'passed runnable build required')
    require(tuple(meta.get(k) for k in ('board','feature','chip','target','mode','profile','mpu_case'))==
            ('f411-nucleo','board-f411-nucleo','STM32F411RETx','thumbv7em-none-eabihf','mpu-probe','release','rpc'),
            'exact Release RPC selection required')
    require(all(meta.get(k) is None for k in ('timing_stage','timing_case','app_actor','fault_case')),'mixed fixture selection')
    require(Path(meta['output_dir']).resolve()==path.parent and Path(meta['snapshot']).resolve()==path.parent/'CortexOS.elf',
            'build receipt must own archived ELF')
    data = bind(path.parent/'CortexOS.elf',RPC_SHA)
    require(meta['firmware_sha256']==RPC_SHA,'build image hash mismatch')
    bind(path.parent/'CortexOS.map',meta['map_sha256'])
    manifest = json.loads(bind(path.parent/'source_hashes.json').decode('utf-8-sig'))
    seen = set()
    for row in manifest:
        source = (root/row['path']).resolve()
        require(source.is_relative_to(root) and source not in seen,'invalid/duplicate source inventory')
        seen.add(source); bind(source,row['sha256'])
    expected = {root/name for name in base.expected_sources(root) if not name.startswith('tests/fixtures/app_isolation_probe/')}
    require(seen==expected,'incomplete/unexpected compiled source inventory')
    seal = json.loads(bind(root/RESOURCE_SEAL,RESOURCE_SEAL_SHA).decode('utf-8-sig'))
    resource = json.loads(bind(root/RESOURCE,seal['files'][RESOURCE]).decode('utf-8-sig'))
    require(resource.get('status')=='dedicated-RPC-resource-bounds-reviewed' and resource.get('elf_sha256')==RPC_SHA
            and resource.get('complete_call_chain_review') is True and resource.get('unresolved_sites')==[]
            and resource.get('composed_MSP_bytes')==7592 and resource.get('MSP_capacity_bytes')==8192,
            'exact RPC resource proof required')
    require([r['composed_bytes'] for r in resource.get('PSP',[])]==[500,644,348,268,268,284],
            'five protected PSP and trusted Idle proofs required')
    for name,digest in resource['inputs'].items(): bind(root/name,digest)
    runtime = runtime_layout(data)
    normal = normal_restore(normal_meta,root)
    pins.update(normal['inputs'])
    for module in tuple(sys.modules.values()):
        name = getattr(module,'__file__',None)
        if name and Path(name).resolve().is_relative_to(root/'scripts') and Path(name).suffix=='.py': bind(name)
    for name in ('scripts/test/run_mpu_hil.ps1','scripts/lib/app_isolation_serial.ps1',
                 'scripts/test/run_app_smoke.ps1','scripts/lib/app_test_image.ps1','scripts/lib/app_serial.ps1','scripts/lib/app_framing.ps1'):
        bind(root/name)
    return dict(fixture_protocol=PROTOCOL,firmware_sha256=RPC_SHA,profile='release',inputs=pins,
        layout=resource['layout'],runtime=runtime,normal_restore=normal,compiled_sources=len(manifest),
        boot_vectors_line=resource['layout']['boot_vectors_line'],resource_review=RESOURCE,
        dedicated_resource_accepted=True,full_resource_accepted=False,
        sampling=dict(terminal_wait_seconds=10,stable_samples=2,separation_seconds=0.1))


def command(runtime):
    return 'list '+' '.join(f'{{*}}[read_memory 0x{at:08x} {bits} {count}]' for _,at,bits,count in runtime['spans'])


def decode(raw,runtime):
    values,result,offset = parse_values(raw),{},0
    require(len(values)==sum(s[3] for s in runtime['spans']),'incomplete/extra RPC snapshot')
    for label,_,bits,count in runtime['spans']:
        part=values[offset:offset+count]; offset+=count
        require(all(v<1<<bits for v in part),'field width mismatch')
        result[label]=part
    return result


def validate(snapshot,plan):
    runtime = plan['runtime']
    require(set(snapshot)=={s[0] for s in runtime['spans']},'RPC snapshot fields differ')
    for name,_,bits,count in runtime['spans']:
        require(type(snapshot[name]) is list and len(snapshot[name])==count
                and all(type(v) is int and 0<=v<1<<bits for v in snapshot[name]),'invalid field shape: '+name)
    def raw(name): return struct.pack('<'+'I'*len(snapshot[name]),*snapshot[name])
    require(snapshot['record']==[0]*19,'unexpected fault record')
    require(snapshot['mpu_type']==[8<<8,5] and snapshot['icsr'][0]&0x1ff==11,'real MPU and terminal SVC required')
    require(snapshot['dhcsr'][0]&((1<<19)|(1<<18)|(1<<17)|2)==0,'halted/locked/sleeping core')
    require(snapshot['cfsr']==[0,0] and snapshot['debug_cr']==[0,0]
            and snapshot['optcr'][0]&(1<<5),'fault/debug/watchdog configuration differs')
    require(snapshot['enabled']==snapshot['feeds']==[0]
            and snapshot['reset_reason']==[runtime['common']['reset_reason']['software_value']]
            and snapshot['rcc_csr'][0]&((1<<29)|(1<<30))==0,'watchdog/reset epoch differs')
    for label in ('channels_borrow','waits_borrow','copies_borrow'): require(snapshot[label]==[0],'live owner borrow: '+label)
    require(not any(snapshot['copies']),'pending copies not cleared')
    for label,shape in runtime['options'].items():
        data = raw(label); offset,width = shape['discriminant']
        require(all(int.from_bytes(data[i*shape['stride']+offset:i*shape['stride']+offset+width],'little')==shape['none']
                    for i in range(shape['count'])),'live/pending route remains: '+label)
    channels = {}
    for label,depth,mailbox,high,sent in (('request',8,0,8,17),('reply',2,1,2,7)):
        data = raw(label)
        fields={name:int.from_bytes(data[offset:offset+width],'little') for name,(offset,width) in CHANNEL_FIELDS.items()}
        require(fields==dict(depth=depth,max_payload=192,head=fields['head'],len=0,high_water=high,
            sent=sent,received=sent,dropped=0,saturated=0,mailbox=mailbox) and fields['head']<depth,
            'incorrect commit/dispatch/consume counters: '+label)
        channels[label]=fields
    require(snapshot['sequence']==[19] and snapshot['stale']==[26],'identity or stale-reply ledger differs')
    for role,entry in runtime['entries'].items():
        require(snapshot[role+'_header']==[entry['entry'],entry['state']],'private state/header binding differs: '+role)
    require(snapshot['server_value']==[17],'private server execution counter differs')
    require(snapshot['client_value']==[19,4,17],'final client consumption packet differs')
    require(snapshot['peer_value']==[6,4,int.from_bytes(b'peer','little')],'second client private reply differs')
    stats={name:snapshot['wait_stats'][index] for name,index in runtime['wait_indices'].items()}
    require(stats['started']==stats['granted']+stats['timed_out']+stats['cancelled']+stats['failed']
            and stats['granted']>0 and stats['timed_out']==11 and stats['cancelled']==0 and stats['failed']==1,
            'wait completion conservation or forced deadlines differ')
    indices=runtime['common']['trace']['indices']
    require(snapshot['trace'][indices['task_creates']]==5 and snapshot['trace'][indices['task_deletes']]==0
            and snapshot['trace'][indices['context_switches']]>0 and snapshot['tick'][0]>0,'task/tick/switch progress missing')
    return dict(status='passed',stages=dict(transport=dict(committed=channels['request']['sent'],dispatched=channels['request']['received']),
        execution=dict(private_server_count=17),consumption=dict(reply_sent=7,reply_consumed=7,client_last_id=19,peer_id=6)),
        stale_replies=26,wait_stats=stats,context_switches=snapshot['trace'][indices['context_switches']],
        pending=0,copies_cleared=True,per_request_timestamp_trace=False,physical_timing_accepted=False)


def validate_serial(raw,plan):
    result=core.validate_serial(raw,plan)
    text=raw.decode('ascii')
    stale=re.findall(r'^MPU_RPC_STATS stale_replies=(\d+)\r?$',text,re.M)
    rows=re.findall(r'^MPU_WAIT_STATS started=(\d+) granted=(\d+) timed_out=(\d+) cancelled=(\d+) pending=(\d+) table_bytes=(\d+) switches=(\d+) failed=(\d+)\r?$',text,re.M)
    require(len(stale)==len(rows)==1 and text.count('MPU_RPC_STATS')==text.count('MPU_WAIT_STATS')==1,'unique RPC/wait serial receipts required')
    values=list(map(int,rows[0])); require(all(0<=v<=0xffffffff for v in values),'serial counter overflow')
    a,g,t,c,p,b,s,f=values
    require(stale==['26'] and a==g+t+c+f and t==11 and c==p==0 and b==plan['runtime']['wait_table_bytes'] and f==1 and g>0 and s>0,
            'RPC terminal serial ledger differs')
    require(text.index('MPU_RPC_STATS')<text.index('MPU_WAIT_STATS')<text.index('MPU_PROBE_RESULT 0'),'serial terminal order differs')
    result.update(stale_replies=26,wait_stats=dict(started=a,granted=g,timed_out=t,cancelled=c,failed=f),context_switches=s,pending=p)
    return result


def cross_check(observed,serial):
    require(observed['status']==serial['status']=='passed' and observed['wait_stats']==serial['wait_stats']
            and observed['stale_replies']==serial['stale_replies']
            and observed['context_switches']==serial['context_switches'],'RAM and serial terminal ledgers disagree')
    return dict(status='passed',distinct_stage_owners=True,stages=observed['stages'],pending=0,
                private_copies_only=True,per_request_timestamp_trace=False,physical_timing_accepted=False)
