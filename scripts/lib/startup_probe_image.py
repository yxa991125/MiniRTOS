"""Exact source/ELF/DWARF binding for the isolated four-image commit fixture."""
import io
import json
from pathlib import Path
import struct
from capstone import Cs,CS_ARCH_ARM,CS_MODE_THUMB,CS_MODE_MCLASS,CS_MODE_LITTLE_ENDIAN
from capstone.arm import ARM_OP_IMM
from elftools.elf.elffile import ELFFile
from elftools.dwarf.dwarf_expr import DWARFExprParser
import app_isolation_image as image
import app_isolation_observation as objects
from timing_calibration import require
from timing_calibration_image import sha

CASES=('normal','late-primask','late-faultmask','late-basepri','late-svc','late-counter','late-interrupt','late-reload','late-source','late-irq')
REASONS=(0,1,1,1,2,3,3,4,4,5)

def expected_sources(root):
    names={'Cargo.toml','Cargo.lock','build.rs','.cargo/config.toml','scripts/config/board_profiles.json',
        'scripts/lib/board_profiles.ps1','scripts/build/build_board.ps1','scripts/lib/mpu_layout_report.ps1',
        'scripts/lib/stack_audit.py','scripts/lib/stack_audit_requirements.txt','scripts/lib/firmware_identity.ps1'}
    for directory in ('src','tests/fixtures/startup_probe'):
        names.update(p.relative_to(root).as_posix() for p in (root/directory).rglob('*') if p.is_file())
    names.update(p.relative_to(root).as_posix() for p in (root/'memory').iterdir() if p.is_file())
    return names

def audit(data,variant):
    require(type(variant) is int and 1<=variant<=10,'unknown startup variant')
    elf=ELFFile(io.BytesIO(data));table=elf.get_section_by_name('.symtab')
    require(elf.elfclass==32 and elf.little_endian and elf['e_machine']=='EM_ARM' and elf['e_type']=='ET_EXEC'
            and elf.has_dwarf_info() and table is not None,'ARM executable/symbols/DWARF required')
    symbols=list(table.iter_symbols())
    def symbol(name,size=None):
        found=[s for s in symbols if s.name==name and isinstance(s['st_shndx'],int)]
        require(len(found)==1 and (size is None or found[0]['st_size']==size),'defined object/code: '+name)
        return found[0]
    def addr(name):return symbol(name)['st_value']&~1
    identity=elf.get_section_by_name('.cortexos.identity');expected=struct.pack('<8I',0x43584944,1,32,1,16,variant,7,0)
    require(identity is not None and identity['sh_size']==32 and identity['sh_addralign']==4
            and identity['sh_flags'] in (2,0x200002) and identity.data()==expected
            and image.bytes_at(elf,identity['sh_addr'],32)==expected,'separate startup identity')
    spec=symbol('STARTUP_SPEC',160);words=struct.unpack('<40I',image.bytes_at(elf,spec['st_value'],160))
    require(words[:8]==(0x43585350,1,variant,4,320,32,0,10),'startup descriptor identity/shape/watchdog')
    rows=[list(words[8+6*i:14+6*i]) for i in range(4)]
    runtime=objects.runtime_layout(data)
    require(words[37]==runtime['record']['address'],'descriptor fault publisher mismatch')
    variables=[d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
               if d.tag=='DW_TAG_variable' and d.attributes.get('DW_AT_name') and d.attributes.get('DW_AT_location')]
    parser=DWARFExprParser(elf.get_dwarf_info().structs)
    def variable(label,name,size,suffix=None):
        found=[d for d in variables if d.attributes['DW_AT_name'].value==name.encode()
            and (suffix is None or suffix in d.attributes.get('DW_AT_linkage_name').value.decode())]
        require(len(found)==1,'unique typed runtime: '+name)
        d=found[0];dtype=d.get_DIE_from_attribute('DW_AT_type');require(image.type_bytes(dtype)==size,'runtime type extent')
        at=objects.location_piece(parser.parse_expr(d.attributes['DW_AT_location'].value),size,0,size)
        linkage=d.attributes.get('DW_AT_linkage_name')
        linkage=linkage.value.decode() if linkage else name
        matches=[s for s in symbols if (s.name==linkage or s.name.startswith(linkage+'.'))
                 and s['st_value']<=at and at+size<=s['st_value']+s['st_size'] and isinstance(s['st_shndx'],int)]
        require(len(matches)==1 and matches[0]['st_info']['type']=='STT_OBJECT'
                and 0x20000000<=at<=0x20010000-size,'bound kernel runtime object')
        section=elf.get_section(matches[0]['st_shndx']);require(section['sh_flags']&7==3,'RW/nonexecuting kernel object')
        runtime[label]=dict(address=at,bytes=size,symbol=matches[0].name)
        return dtype
    dtype=variable('proof','STARTUP_RESULT',1284)
    require(words[36]==runtime['proof']['address'] and image.typed_field(dtype,('status',))==(0,4)
            and image.typed_field(dtype,('words',))==(4,1280),'typed complete publication')
    for label,name,size,suffix in [('phase','PHASE',1,'7startup5PHASE'),('armed','SCHED_STARTED',1,'9scheduler13SCHED_STARTED'),
        ('boot_pending','BOOT_PENDING',1,'9scheduler12BOOT_PENDING'),('pid','CURRENT_PID',4,'9scheduler11CURRENT_PID')]:
        variable(label,name,size,suffix)
    types={}
    for cu in elf.get_dwarf_info().iter_CUs():
        for d in cu.iter_DIEs():
            if d.tag=='DW_TAG_structure_type' and d.attributes.get('DW_AT_name'):
                types.setdefault(d.attributes['DW_AT_name'].value.decode(),[]).append(d)
    entries=[]
    for i,(row,name,worker) in enumerate(zip(rows,('CommandPrivate','RxPrivate','TxPrivate','HealthPrivate'),('command','rx','tx','health'))):
        require(tuple(row[:4])==image.LAYOUT[i] and row[4]==row[0]+8 and row[4]+row[5]<=row[2],'reference layout unchanged')
        require(types.get(name) and all(image.type_bytes(d)==row[5] for d in types[name]),'actual private type size')
        matches=[s for s in symbols if f'13reference_app{len(worker)}{worker}17h' in s.name and s['st_info']['type']=='STT_FUNC']
        require(len(matches)==1 and words[32+i]==matches[0]['st_value'] and words[32+i]&1,'real static worker entry')
        image.bytes_at(elf,words[32+i]&~1,matches[0]['st_size'],execute=True);entries.append(words[32+i])
    decoder=Cs(CS_ARCH_ARM,CS_MODE_THUMB|CS_MODE_MCLASS|CS_MODE_LITTLE_ENDIAN);decoder.detail=True
    def targets(s):
        code=list(decoder.disasm(image.bytes_at(elf,s['st_value']&~1,s['st_size'],execute=True),s['st_value']&~1))
        return [i.operands[0].imm for i in code if i.mnemonic in ('bl','b.w','b') and len(i.operands)==1 and i.operands[0].type==ARM_OP_IMM]
    commit=symbol('__startup_probe_commit');require(words[38]==commit['st_value'],'explicit trusted intercept')
    real=[s for s in symbols if '11kernel_impl14start_prepared17h' in s.name and s['st_info']['type']=='STT_FUNC']
    require(len(real)==1 and words[39]==real[0]['st_value'],'real production start address')
    scheduler=[s for s in symbols if '9scheduler14start_prepared17h' in s.name and s['st_info']['type']=='STT_FUNC']
    require(len(scheduler)==1 and targets(real[0])[-1:]==[scheduler[0]['st_value']&~1],'real scheduler handoff')
    run=[s for s in symbols if '17protected_startup3run17h' in s.name and s['st_info']['type']=='STT_FUNC']
    require(len(run)==1 and (commit['st_value']&~1) in targets(run[0]),'real protected startup run does not call intercept')
    vectors=struct.unpack('<16I',image.bytes_at(elf,0x08000000,64))
    require(vectors[15]==addr('__wrap_SysTick')|1 and targets(symbol('__wrap_SysTick')).count(addr('SysTick'))==1,'production SysTick wrapper')
    import context_save_gate
    save_gate=context_save_gate.audit(data,fault_entry='__cortexos_memory_fault')
    return dict(variant=variant,case=CASES[variant-1],reason=REASONS[variant-1],rows=rows,entries=entries,save_gate=save_gate,
        runtime=runtime,vectors={'pendsv':vectors[14],'systick':vectors[15]},descriptor_address=spec['st_value'],
        commit_address=words[38],real_start_address=words[39],hardware_access=False,startup_verified=False)

def prepare(meta_path,root):
    root=Path(root).resolve();path=Path(meta_path).resolve();meta=json.loads(path.read_text(encoding='utf-8-sig'))
    require(meta['status']=='passed' and type(meta['exit_code']) is int and meta['exit_code']==0 and meta['runnable'] is True
            and meta['flash_allowed'] is True and (meta['board'],meta['feature'],meta['chip'],meta['target'],meta['mode'])==
            ('f411-nucleo','board-f411-nucleo','STM32F411RETx','thumbv7em-none-eabihf','startup-probe')
            and meta['profile'] in ('debug','release') and meta['startup_case'] in CASES
            and meta['mpu_case'] is None and meta['timing_case'] is None and meta['timing_stage'] is None and meta['timing_verified'] is False,'explicit passed startup receipt')
    require(Path(meta['snapshot']).resolve()==path.parent/'CortexOS.elf' and Path(meta['output_dir']).resolve()==path.parent,'owned archived image')
    manifest=path.parent/'source_hashes.json';inputs={p.relative_to(root).as_posix():sha(p.read_bytes()) for p in (path,manifest)};seen=set()
    for row in json.loads(manifest.read_text(encoding='utf-8-sig')):
        name=row['path'];require(type(name) is str and not Path(name).is_absolute() and '..' not in Path(name).parts,'source name')
        p=(root/name).resolve();name=p.relative_to(root).as_posix();require(name.casefold() not in seen,'duplicate source')
        digest=sha(p.read_bytes());require(digest==row['sha256'],'source changed: '+name);inputs[name]=digest;seen.add(name.casefold())
    require(seen=={n.casefold() for n in expected_sources(root)},'complete source inventory required')
    elf=path.parent/'CortexOS.elf';data=elf.read_bytes();require(sha(data)==meta['firmware_sha256'],'ELF hash mismatch')
    inputs[elf.relative_to(root).as_posix()]=sha(data);inspection=audit(data,CASES.index(meta['startup_case'])+1)
    for name in ('scripts/lib/context_save_gate.py','scripts/lib/startup_probe_image.py','scripts/lib/startup_probe.py','scripts/lib/app_isolation_image.py',
                 'scripts/lib/app_isolation_observation.py','scripts/lib/timing_calibration.py'):
        inputs[name]=sha((root/name).read_bytes())
    return dict(schema=1,fixture_protocol='f411-startup-commit-v1',inspection=inspection,profile=meta['profile'],
        firmware_sha256=sha(data),inputs=inputs,hardware_access=False,complete_goal=False)
