"""Actual native IRQ ELF descriptor, vectors, shared assembly and DWARF binding."""
import io
import struct
from capstone import Cs, CS_ARCH_ARM, CS_MODE_THUMB, CS_MODE_LITTLE_ENDIAN, CS_MODE_MCLASS
from capstone.arm import ARM_OP_IMM
from elftools.elf.elffile import ELFFile
import app_isolation_image as helper
from timing_calibration import require


def audit(data,variant):
    from context_probe_image import DOMAINS, CASES
    require(type(variant) is int and 5<=variant<=8,'native IRQ variant required')
    elf=ELFFile(io.BytesIO(data))
    require(elf.elfclass==32 and elf.little_endian and elf['e_machine']=='EM_ARM'
            and elf['e_type']=='ET_EXEC' and elf.has_dwarf_info(),'ARM executable/DWARF required')
    table=elf.get_section_by_name('.symtab');require(table is not None,'symbols required')
    symbols=list(table.iter_symbols())
    def symbol(name,size=None):
        found=[s for s in symbols if s.name==name and isinstance(s['st_shndx'],int)]
        require(len(found)==1 and (size is None or found[0]['st_size']==size),'unique symbol/size: '+name)
        return found[0]
    def addr(name):return symbol(name)['st_value']&~1
    decoder=Cs(CS_ARCH_ARM,CS_MODE_THUMB|CS_MODE_LITTLE_ENDIAN|CS_MODE_MCLASS);decoder.detail=True
    def code(name):
        s=symbol(name);require(s['st_size']>0,'bounded code required')
        return list(decoder.disasm(helper.bytes_at(elf,addr(name),s['st_size'],execute=True),addr(name)))
    def targets(name):
        return [i.operands[0].imm for i in code(name) if i.mnemonic in ('bl','b.w','b')
                and len(i.operands)==1 and i.operands[0].type==ARM_OP_IMM]
    identity=elf.get_section_by_name('.cortexos.identity')
    expected=struct.pack('<8I',0x43584944,1,32,1,15,variant,7,0)
    require(identity is not None and identity['sh_size']==32 and identity['sh_addralign']==4
            and identity['sh_flags'] in (2,0x200002) and identity.data()==expected
            and helper.bytes_at(elf,identity['sh_addr'],32)==expected,'native role15 identity')
    descriptor=symbol('CONTEXT_SPEC',128)
    words=struct.unpack('<32I',helper.bytes_at(elf,descriptor['st_value'],128))
    require(words[:8]==(0x43584943,1,variant,2,360,512,6,64) and words[21:]==(0,)*11,'IRQ descriptor shape')
    rows=tuple(tuple(words[8+i*4:12+i*4]) for i in range(2))
    require(rows==DOMAINS[:2],'native arenas changed')
    require(words[16:18]==(addr('__nested_fp_entry')|1,addr('__nested_basic_entry')|1),'shared raw actors not bound')
    runtime={}
    for label,at,size,name in [('proof',words[18],2052,'NATIVE_IRQ_RESULT'),
            ('record',words[19],76,None),('packet',words[20],120,'NATIVE_IRQ_PACKET')]:
        matches=[s for s in symbols if s['st_value']==at and s['st_size']==size
                 and s['st_info']['type']=='STT_OBJECT' and isinstance(s['st_shndx'],int)
                 and (s.name==name if name else '5fault6RECORD17h' in s.name)]
        require(len(matches)==1 and at%4==0 and 0x20000000<=at<=0x20010000-size,'bound object: '+label)
        section=elf.get_section(matches[0]['st_shndx'])
        require(section['sh_flags']&7==3 and section['sh_addr']<=at and at+size<=section['sh_addr']+section['sh_size'],'kernel object section')
        runtime[label]=dict(address=at,bytes=size,symbol=matches[0].name)
    for label,suffix,size in [('tick','5TICKS17h',4),('trace','14TRACE_COUNTERS17h',36)]:
        matches=[s for s in symbols if suffix in s.name and s['st_size']==size and s['st_info']['type']=='STT_OBJECT']
        require(len(matches)==1 and 0x20000000<=matches[0]['st_value']<=0x20010000-size,'fixed runtime counter')
        runtime[label]=dict(address=matches[0]['st_value'],bytes=size,symbol=matches[0].name)
    spans=sorted((v['address'],v['address']+v['bytes']) for v in runtime.values())
    require(all(a<=b for (_,a),(b,_) in zip(spans,spans[1:])),'objects overlap')
    types={};variables=[]
    for cu in elf.get_dwarf_info().iter_CUs():
        for die in cu.iter_DIEs():
            name=die.attributes.get('DW_AT_name')
            if die.tag=='DW_TAG_structure_type' and name:
                types.setdefault(name.value,[]).append(die)
            if die.tag=='DW_TAG_variable' and name: variables.append(die)
    state_fields={'initial':(0,32),'initial_fp':(32,132),'actual':(164,32),'actual_fp':(196,132),
                  'rounds':(328,4),'irq_seen':(332,4),'control':(336,4),'status':(340,4),'forged':(344,4),
                  'padding':(348,4),'initial_control':(352,4),'argument':(356,4)}
    state_types=[d for d in types.get(b'State',[]) if helper.type_bytes(d)==360]
    require(bool(state_types) and all(all(helper.typed_field(d,(n,))==v for n,v in state_fields.items()) for d in state_types),'actual shared State DWARF')
    packet_types=types.get(b'Packet',[])
    require(bool(packet_types) and all(helper.type_bytes(d)==120
            and helper.typed_field(d,('fp_after',))==(36,68)
            and helper.typed_field(d,('expected_count',))==(116,4) for d in packet_types),'actual Packet DWARF')
    for label in ('proof','record'):
        obj=runtime[label];location=b'\x03'+struct.pack('<I',obj['address'])
        ds=[d for d in variables if d.attributes['DW_AT_name'].value==obj['symbol'].encode()
            or label=='record' and d.attributes['DW_AT_name'].value==b'RECORD']
        ds=[d for d in ds if d.attributes.get('DW_AT_location') and bytes(d.attributes['DW_AT_location'].value)==location]
        require(len(ds)==1,'unique published object DWARF')
        dtype=ds[0].get_DIE_from_attribute('DW_AT_type')
        require(helper.type_bytes(dtype)==obj['bytes'] and helper.typed_field(dtype,('status',))==(0,4)
                and helper.typed_field(dtype,('words',))==(4,obj['bytes']-4),'typed publication layout')
    vectors=struct.unpack('<55I',helper.bytes_at(elf,0x08000000,55*4))
    require(vectors[15]==addr('__wrap_SysTick')|1 and vectors[22]==addr('EXTI0')|1,'real SysTick/EXTI0 vectors')
    require(targets('__wrap_SysTick').count(addr('SysTick'))==1,'wrapper must call production SysTick exactly once')
    require(targets('EXTI0')==[addr('__nested_irq_observe')],'real IRQ capture entry')
    require(any(i.mnemonic=='svc' and i.op_str=='#0' for i in code('__nested_fp_entry'))
            and any(i.mnemonic=='svc' and i.op_str=='#1' for i in code('__nested_basic_entry')),'actual actor SVC0/SVC1 paths')
    require(not any(i.mnemonic.startswith('v') for i in code('__nested_basic_entry')),'basic actor contains FP')
    exercise=helper.bytes_at(elf,addr('__nested_exercise'),symbol('__nested_exercise')['st_size'],execute=True)
    require(b'\x40\x23' in exercise,'native IRQ6 pending mask instruction missing')
    for name,bank,total in [('fp_gpr_bank',0x41000000,8),('basic_gpr_bank',0x52000000,8),
                            ('task_fp_bank',0x3F100000,32),('kernel_fp_bank',0x71000000,16),('irq_noise_bank',0x99000000,16)]:
        actual=struct.unpack('<'+'I'*total,helper.bytes_at(elf,addr(name),4*total))
        require(actual==tuple(bank+i*0x10101 for i in range(total)),'shared pattern bank')
    return dict(variant=variant,case=CASES[variant-1],count=2,rows=rows,runtime=runtime,
        descriptor_address=descriptor['st_value'],vectors={'pendsv':vectors[14],'systick':vectors[15],'irq':vectors[22]},
        resume_range=[addr('__nested_resume_begin'),addr('__nested_resume_end')],
        hardware_access=False,context_verified=False)
