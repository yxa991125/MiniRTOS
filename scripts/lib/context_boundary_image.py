"""ELF/DWARF binding for the native test-owned basic-frame boundary pair."""
import io
import struct
from capstone import Cs, CS_ARCH_ARM, CS_MODE_THUMB, CS_MODE_MCLASS, arm
from elftools.elf.elffile import ELFFile
import app_isolation_image as helper
from timing_calibration import require

STATE, FRAME, PREFIX, SENTINEL = 0x20011000, 0x20012040, 0x20012018, 0xA55A17E0


def audit(data, variant):
    from context_probe_image import CASES, DOMAINS
    require(type(variant) is int and variant in (9,10), 'native boundary variant required')
    elf = ELFFile(io.BytesIO(data))
    require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM'
            and elf['e_type'] == 'ET_EXEC' and elf.has_dwarf_info(), 'ARM executable/DWARF required')
    table = elf.get_section_by_name('.symtab')
    require(table is not None, 'symbols required')
    symbols = list(table.iter_symbols())

    def symbol(name, size=None):
        found = [s for s in symbols if s.name == name and isinstance(s['st_shndx'],int)]
        require(len(found) == 1 and (size is None or found[0]['st_size'] == size), 'unique symbol/size: '+name)
        return found[0]

    def address(name): return symbol(name)['st_value'] & ~1
    decoder = Cs(CS_ARCH_ARM, CS_MODE_THUMB | CS_MODE_MCLASS)
    decoder.detail = True

    def code(name):
        s = symbol(name)
        require(s['st_size'] > 0, 'bounded instructions required')
        return list(decoder.disasm(helper.bytes_at(elf,address(name),s['st_size'],execute=True),address(name)))

    conditional = ('beq','bne','bhs','blo','bmi','bpl','bvs','bvc','bhi','bls','bge','blt','bgt','ble','cbz','cbnz')

    def targets(name):
        return [i.operands[0].imm for i in code(name) if (i.mnemonic in ('bl','b','b.w') or i.mnemonic.removesuffix('.w') in conditional)
                and len(i.operands) == 1 and i.operands[0].type == arm.ARM_OP_IMM]

    identity = elf.get_section_by_name('.cortexos.identity')
    expected = struct.pack('<8I',0x43584944,1,32,1,15,variant,7,0)
    require(identity is not None and identity['sh_size'] == 32 and identity['sh_addralign'] == 4
            and identity['sh_flags'] in (2,0x200002) and identity.data() == expected
            and helper.bytes_at(elf,identity['sh_addr'],32) == expected, 'native role15 identity')
    descriptor = symbol('CONTEXT_SPEC',128)
    w = struct.unpack('<32I',helper.bytes_at(elf,descriptor['st_value'],128))
    require(w[:8] == (0x43584350,1,variant,1,64,256,0,2)
            and w[25:27] == (0,0) and w[27:] == (STATE,FRAME,PREFIX,SENTINEL,10),
            'boundary descriptor identity/shape/island')
    rows = tuple(tuple(w[8+i*4:12+i*4]) for i in range(3))
    require(rows == DOMAINS and STATE+64 <= PREFIX and PREFIX+40 == FRAME
            and rows[0][0] <= STATE and FRAME+32 < rows[0][2], 'test island ownership/nonoverlap')
    actors = [s for s in symbols if '8boundary5actor17h' in s.name and s['st_info']['type'] == 'STT_FUNC']
    require(len(actors) == 1 and w[20:23] == (actors[0]['st_value'],)*3
            and actors[0]['st_value'] & 1, 'naked actor entry required')
    actor = actors[0]
    entry = code(actor.name)
    begin, end = address('__native_boundary_loop'), address('__native_boundary_done')
    require((begin,end,actor['st_size']) == ((actor['st_value']&~1)+44,(actor['st_value']&~1)+74,78),
            'fixed naked actor progress geometry')
    names = ('r4','r5','r6','r7','r8','sb','sl','fp')
    for i, (instruction, reg) in enumerate(zip(entry[:8],names)):
        require(instruction.mnemonic in ('ldr','ldr.w') and len(instruction.operands) == 2
                and instruction.reg_name(instruction.operands[0].reg) == reg
                and instruction.operands[1].type == arm.ARM_OP_MEM
                and instruction.operands[1].mem.base == arm.ARM_REG_PC, 'complete GPR literal seeds')
        literal = ((instruction.address+4)&~3)+instruction.operands[1].mem.disp
        require(struct.unpack('<I',helper.bytes_at(elf,literal,4))[0] == 0x44440004+i, 'independent GPR seed')
    require([(i.mnemonic,i.op_str) for i in entry[8:10]] == [('cmp','r0, #0xa'),('bne',f'#{hex((actor["st_value"]&~1)+32)}')]
            and (entry[11].mnemonic,entry[11].op_str) == ('mov','sp, r1'), 'variant10 task-side SP stimulus')
    for index, reg, value in ((10,'r1',FRAME+32),(12,'r0',STATE)):
        i = entry[index]
        require(i.mnemonic == 'ldr' and i.reg_name(i.operands[0].reg) == reg
                and i.operands[1].type == arm.ARM_OP_MEM and i.operands[1].mem.base == arm.ARM_REG_PC,
                'constant task-owned island literal')
        at = ((i.address+4)&~3)+i.operands[1].mem.disp
        require(struct.unpack('<I',helper.bytes_at(elf,at,4))[0] == value, 'island literal changed')
    require(not any(i.mnemonic.startswith('v') for i in entry)
            and any(i.mnemonic.startswith('stm') and i.op_str == 'r1!, {r4, r5, r6, r7, r8, sb, sl, fp}' for i in entry)
            and (entry[-1].address,entry[-1].mnemonic,entry[-1].operands[0].imm) == (end,'b.w',end),
            'complete task-side integer capture and terminal progress loop')
    require([(i.mnemonic,i.op_str) for i in entry[13:]] == [
        ('mrs','r1, control'),('str','r1, [r0, #0x30]'),('movs','r1, #1'),('str','r1, [r0]'),
        ('ldr','r1, [r0, #4]'),('cmp','r1, #1'),('bne.w',f'#{hex(begin)}'),
        ('add.w','r1, r0, #8'),('stm.w','r1!, {r4, r5, r6, r7, r8, sb, sl, fp}'),
        ('mrs','r2, control'),('str','r2, [r0, #0x28]'),('mov','r2, sp'),
        ('str','r2, [r0, #0x2c]'),('movs','r1, #2'),('str','r1, [r0]'),('b.w',f'#{hex(end)}')],
        'actual task progress/control/SP/full-bank capture sequence')

    runtime = {}
    objects = [('proof',w[23],1028,'CONTEXT_RESULT'),('record',w[24],76,None)]
    for label, at, size, name in objects:
        found = [s for s in symbols if s['st_value'] == at and s['st_size'] == size
                 and s['st_info']['type'] == 'STT_OBJECT' and isinstance(s['st_shndx'],int)
                 and (s.name == name if name else '5fault6RECORD17h' in s.name)]
        require(len(found) == 1 and at%4 == 0 and 0x20000000 <= at <= 0x20010000-size, 'bound kernel object: '+label)
        section = elf.get_section(found[0]['st_shndx'])
        require(section['sh_flags'] & 7 == 3 and section['sh_addr'] <= at
                and at+size <= section['sh_addr']+section['sh_size'], 'writable non-executable object')
        runtime[label] = dict(address=at,bytes=size,symbol=found[0].name)
    for label, suffix, size in (('tick','5TICKS17h',4),('trace','14TRACE_COUNTERS17h',36)):
        found = [s for s in symbols if suffix in s.name and s['st_size'] == size and s['st_info']['type'] == 'STT_OBJECT']
        require(len(found) == 1 and 0x20000000 <= found[0]['st_value'] <= 0x20010000-size, 'bound runtime counter')
        runtime[label] = dict(address=found[0]['st_value'],bytes=size,symbol=found[0].name)
    spans = sorted((v['address'],v['address']+v['bytes']) for v in runtime.values())
    require(all(a <= b for (_,a),(b,_) in zip(spans,spans[1:])), 'kernel objects overlap')
    variables, noreturns = [], set()
    for cu in elf.get_dwarf_info().iter_CUs():
        for d in cu.iter_DIEs():
            if d.tag == 'DW_TAG_variable' and d.attributes.get('DW_AT_name'): variables.append(d)
            if d.tag == 'DW_TAG_subprogram' and d.attributes.get('DW_AT_noreturn') and d.attributes['DW_AT_noreturn'].value:
                if d.attributes.get('DW_AT_low_pc'): noreturns.add(d.attributes['DW_AT_low_pc'].value & ~1)
    for label, name in (('proof',b'CONTEXT_RESULT'),('record',b'RECORD')):
        obj = runtime[label]
        found = [d for d in variables if d.attributes['DW_AT_name'].value == name
                 and d.attributes.get('DW_AT_location') and bytes(d.attributes['DW_AT_location'].value)
                 == b'\x03'+struct.pack('<I',obj['address'])]
        require(len(found) == 1, 'unique publication DWARF address')
        dtype = found[0].get_DIE_from_attribute('DW_AT_type')
        require(helper.type_bytes(dtype) == obj['bytes'] and helper.typed_field(dtype,('status',)) == (0,4)
                and helper.typed_field(dtype,('words',)) == (4,obj['bytes']-4), 'publication DWARF layout')
    vectors = struct.unpack('<16I',helper.bytes_at(elf,0x08000000,64))
    require(vectors[14] == address('PendSV')|1 and vectors[15] == address('__wrap_SysTick')|1
            and targets('__wrap_SysTick').count(address('SysTick')) == 1, 'actual PendSV/production SysTick vectors')
    require(targets('PendSV').count(address('__wrap___cortexos_switch_context')) == 1
            and targets('__wrap___cortexos_memory_fault').count(address('__cortexos_memory_fault')) == 1,
            'real save/switch/fault publisher bindings')
    # LLVM may duplicate one source call as a tail call on the unarmed path.
    # Count calls per possible local CFG path, not just textual BL occurrences.
    wrapper = code('__wrap___cortexos_switch_context')
    by_address = {i.address:i for i in wrapper}
    target = address('__cortexos_switch_context')
    require(target in targets('__wrap___cortexos_switch_context'), 'real switch call required')
    work, seen = [(wrapper[0].address,0)], set()
    while work:
        at, calls = work.pop()
        if (at,calls) in seen: continue
        seen.add((at,calls))
        require(at in by_address, f'wrapper branch outside bounded instructions: 0x{at:08x}')
        i = by_address[at]
        direct = i.operands[-1].imm if i.operands and i.operands[-1].type == arm.ARM_OP_IMM else None
        if direct == target and i.mnemonic.removesuffix('.w') in conditional:
            require(calls == 0, 'conditional tail call can execute switch twice')
            work.append((at+i.size,calls))
            continue
        is_switch = direct == target and i.mnemonic in ('bl','b','b.w')
        calls += int(is_switch)
        require(calls <= 1, 'wrapper can execute the production switch twice')
        if i.mnemonic == 'bl' and direct in noreturns: continue
        if is_switch and i.mnemonic != 'bl': continue
        if i.mnemonic == 'bx' or i.mnemonic.startswith('pop') and 'pc' in i.op_str or i.mnemonic in ('udf','bkpt'): continue
        if i.mnemonic in ('b','b.w'):
            if direct in by_address: work.append((direct,calls))
            else:
                require(any(s['st_info']['type']=='STT_FUNC' and s['st_value']&~1==direct for s in symbols),
                        'wrapper tail branch has no defined function')
        elif i.mnemonic.removesuffix('.w') in conditional:
            work += [(direct,calls),(at+i.size,calls)]
        else: work.append((at+i.size,calls))
    for index,name in ((3,'HardFault'),(4,'MemoryManagement'),(5,'BusFault'),(6,'UsageFault')):
        require(vectors[index] == address(name)|1 and targets(name)[-1:] == [address('__wrap___cortexos_memory_fault')],
                'real fault vectors required')
    return dict(variant=variant,case=CASES[variant-1],count=1,rows=rows,runtime=runtime,
                descriptor_address=descriptor['st_value'],entry=actor['st_value'],
                resume_range=[begin,end],island=dict(state=STATE,frame=FRAME,prefix=PREFIX,sentinel=SENTINEL,words=10),
                vectors=dict(pendsv=vectors[14],systick=vectors[15]),hardware_access=False,context_verified=False)
