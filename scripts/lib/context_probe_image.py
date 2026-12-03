"""Actual ELF binding for the isolated F411 FP fixture; no device operations."""
import io
import json
from pathlib import Path
import struct

from capstone import Cs, CS_ARCH_ARM, CS_MODE_THUMB, CS_MODE_LITTLE_ENDIAN, CS_MODE_MCLASS
from capstone.arm import ARM_OP_IMM
from capstone import arm
from elftools.elf.elffile import ELFFile
import app_isolation_image as elf_helpers
from timing_calibration import require
from timing_calibration_image import sha

CASES = ('fp-context', 'fp-denied', 'fp-revoked', 'irq-policy',
         'irq-basic-aligned','irq-basic-padded','irq-fp-aligned','irq-fp-padded',
         'pendsv-legal','pendsv-outside-stack')
DOMAINS = ((0x20010000, 32768, 0x20016000, 8192),
           (0x20018000, 8192, 0x20019000, 4096),
           (0x2001A000, 8192, 0x2001B000, 4096))


def same_observation_binding(current, archived):
    """Compare validated bindings, normalizing only tuple/JSON-array spelling.

    This is not permission to reuse a sample: callers must separately validate
    both plans, the original raw evidence and every file-backed Flash byte.
    """
    keys = ('inspection', 'fixture_protocol')
    for plan in (current, archived):
        if (type(plan) is not dict or type(plan.get('inspection')) is not dict
                or not plan['inspection'] or type(plan.get('fixture_protocol')) is not str
                or not plan['fixture_protocol']):
            return False
    try:
        encoded = [json.dumps({key: plan[key] for key in keys}, sort_keys=True,
                              separators=(',', ':'), allow_nan=False)
                   for plan in (current, archived)]
    except (TypeError, ValueError):
        return False
    return encoded[0] == encoded[1]


def variant_for(case):
    require(case in CASES, 'unknown context case')
    return CASES.index(case) + 1


def audit(data, variant):
    require(type(variant) is int and 1 <= variant <= 10, 'unknown context variant')
    import context_save_gate
    gate = context_save_gate.audit(data)
    if variant >= 9:
        import context_boundary_image
        result = context_boundary_image.audit(data,variant)
        result['save_gate'] = gate
        return result
    if variant >= 5:
        import context_irq_image
        result = context_irq_image.audit(data,variant)
        result['save_gate'] = gate
        return result
    elf = ELFFile(io.BytesIO(data))
    require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM'
            and elf['e_type'] == 'ET_EXEC' and elf.has_dwarf_info(), 'ARM executable/DWARF required')
    table = elf.get_section_by_name('.symtab')
    require(table is not None, 'symbols required')
    symbols = list(table.iter_symbols())
    get = lambda name: [s for s in symbols if s.name == name]

    def symbol(name, size=None):
        found = get(name)
        require(len(found) == 1 and isinstance(found[0]['st_shndx'], int), 'unique defined symbol required: ' + name)
        s = found[0]
        require(size is None or s['st_size'] == size, 'symbol size: ' + name)
        return s

    def address(name): return symbol(name)['st_value'] & ~1
    def code(name, size=None):
        s = symbol(name)
        count = s['st_size'] if size is None else size
        require(count > 0, 'instruction extent required')
        return list(decoder.disasm(elf_helpers.bytes_at(elf, address(name), count, execute=True), address(name)))

    decoder = Cs(CS_ARCH_ARM, CS_MODE_THUMB | CS_MODE_LITTLE_ENDIAN | CS_MODE_MCLASS)
    decoder.detail = True
    def targets(instructions):
        return [i.operands[0].imm for i in instructions if i.mnemonic in ('bl', 'b.w', 'b')
                and len(i.operands) == 1 and i.operands[0].type == ARM_OP_IMM]

    identity = elf.get_section_by_name('.cortexos.identity')
    expected = struct.pack('<8I', 0x43584944, 1, 32, 1, 15, variant, 7, 0)
    require(identity is not None and identity['sh_size'] == 32 and identity['sh_addralign'] == 4
            and identity['sh_flags'] in (2, 0x200002) and identity.data() == expected
            and elf_helpers.bytes_at(elf, identity['sh_addr'], 32) == expected, 'role15 context identity required')
    spec_symbol = symbol('CONTEXT_SPEC', 128)
    require(spec_symbol['st_info']['type'] == 'STT_OBJECT', 'descriptor object required')
    words = struct.unpack('<32I', elf_helpers.bytes_at(elf, spec_symbol['st_value'], 128))
    count = 1 if variant == 2 else 3
    require(words[:8] == (0x43584350, 1, variant, count, 300, 256, 0, 64)
            and (words[25] != 0 if variant == 4 else words[25] == 0)
            and (words[26] != 0 if variant == 1 else words[26] == 0) and words[27:] == (0,) * 5,
            'descriptor identity/shape/watchdog changed')
    rows = tuple(tuple(words[8 + i*4:12 + i*4]) for i in range(3))
    require(rows == DOMAINS, 'fixture arenas/stacks changed')
    for i, name in enumerate(('__fp_first_entry', '__fp_second_entry', '__fp_basic_entry')):
        entry = words[20+i]
        require(entry & 1 and 0x08000000 <= entry <= 0x0807FFFD, 'Thumb entry required')
        branch = list(decoder.disasm(elf_helpers.bytes_at(elf, entry & ~1, 4, execute=True), entry & ~1))
        require(len(branch) == 1 and branch[0].size == 4 and targets(branch) == [address(name)], 'raw entry wrapper changed')
    runtime = {}
    objects = [('proof', words[23], 1028, 'CONTEXT_RESULT'), ('record', words[24], 76, None)]
    if variant == 4: objects.append(('policy',words[25],516,'CONTEXT_POLICY_RESULT'))
    if variant == 1:
        objects += [('mixed', words[26], 212, 'MIXED_STATE'),
                    ('mixed_stack', symbol('MIXED_STACK', 2048)['st_value'], 2048, 'MIXED_STACK')]
    for label, at, size, name in objects:
        found = [s for s in symbols if s['st_value'] == at and s['st_size'] == size
                 and s['st_info']['type'] == 'STT_OBJECT' and isinstance(s['st_shndx'], int)
                 and (s.name == name if name else '5fault6RECORD17h' in s.name)]
        require(len(found) == 1 and at % 4 == 0 and 0x20000000 <= at <= 0x20010000-size, 'bound kernel object required: ' + label)
        section = elf.get_section(found[0]['st_shndx'])
        require(section['sh_flags'] & 7 == 3 and section['sh_addr'] <= at
                and at+size <= section['sh_addr']+section['sh_size'], 'writable non-executable object required')
        runtime[label] = dict(address=at, bytes=size, symbol=found[0].name)
    for label, suffix, size in (('tick', '5TICKS17h', 4), ('trace', '14TRACE_COUNTERS17h', 36)):
        found = [s for s in symbols if suffix in s.name and s['st_size'] == size and s['st_info']['type'] == 'STT_OBJECT']
        require(len(found) == 1 and 0x20000000 <= found[0]['st_value'] <= 0x20010000-size, 'fixed runtime counter required')
        runtime[label] = dict(address=found[0]['st_value'], bytes=size, symbol=found[0].name)
    spans = sorted((v['address'], v['address']+v['bytes']) for v in runtime.values())
    require(all(end <= start for (_, end), (start, _) in zip(spans, spans[1:])), 'runtime objects overlap')

    types = []
    variables = []
    for unit in elf.get_dwarf_info().iter_CUs():
        for die in unit.iter_DIEs():
            if die.tag == 'DW_TAG_structure_type' and die.attributes.get('DW_AT_name'):
                parent = die.get_parent()
                if die.attributes['DW_AT_name'].value == b'State' and parent.attributes.get('DW_AT_name') \
                        and parent.attributes['DW_AT_name'].value == b'contract': types.append(die)
            if die.tag == 'DW_TAG_variable' and die.attributes.get('DW_AT_name'):
                variables.append(die)
    fields = {'initial':(0,132), 'actual':(132,132), 'rounds':(264,4), 'mismatches':(268,4),
              'before':(272,4), 'after':(276,4), 'status':(280,4), 'initialized':(284,4),
              'role':(288,4), 'go':(292,4), 'waiting':(296,4)}
    require(bool(types) and all(elf_helpers.type_bytes(d) == 300 and all(elf_helpers.typed_field(d, (n,)) == v
            for n, v in fields.items()) for d in types), 'actual State DWARF layout differs from shared assembly')
    names = [('proof', b'CONTEXT_RESULT'), ('record', b'RECORD')]
    if variant == 4: names.append(('policy',b'CONTEXT_POLICY_RESULT'))
    for label, name in names:
        at, size = runtime[label]['address'], runtime[label]['bytes']
        ds = [d for d in variables if d.attributes['DW_AT_name'].value == name
              and d.attributes.get('DW_AT_location') and bytes(d.attributes['DW_AT_location'].value) == b'\x03'+struct.pack('<I', at)]
        require(len(ds) == 1, 'unique DWARF object/address required: ' + label)
        d = ds[0].get_DIE_from_attribute('DW_AT_type')
        require(elf_helpers.type_bytes(d) == size and elf_helpers.typed_field(d, ('status',)) == (0,4)
                and elf_helpers.typed_field(d, ('words',)) == (4,size-4), 'published Store DWARF layout')

    trusted_mixed = None
    if variant == 1:
        at = runtime['mixed']['address']
        candidates = [d for d in variables if d.attributes['DW_AT_name'].value == b'MIXED_STATE'
                      and d.attributes.get('DW_AT_location') and bytes(d.attributes['DW_AT_location'].value) == b'\x03'+struct.pack('<I', at)]
        require(len(candidates) == 1, 'unique mixed state DWARF/address required')
        dtype = candidates[0].get_DIE_from_attribute('DW_AT_type')
        require(elf_helpers.type_bytes(dtype) == 212 and all(elf_helpers.typed_field(dtype, (name,)) == expected
                for name, expected in {'words':(0,48), 'gpr':(48,32), 'fp':(80,132)}.items()), 'mixed state layout differs')
        require(runtime['mixed_stack']['address'] % 8 == 0, 'trusted PSP stack alignment')
        require(targets(code('PendSV')).count(address('__wrap___cortexos_switch_context')) == 1,
                'real PendSV must reach mixed context wrapper')
        require(targets(code('__wrap___cortexos_switch_context')).count(address('__cortexos_switch_context')) == 1,
                'mixed wrapper must call production switch exactly once')
        entry = code('__mixed_entry_raw')
        gpr_bank = {getattr(arm, 'ARM_REG_R'+str(i)) for i in range(4,12)}
        fp_bank = {getattr(arm, 'ARM_REG_S'+str(i)) for i in range(32)}
        registers = lambda ins: {operand.reg for operand in ins.operands if operand.type == arm.ARM_OP_REG}
        require(any(i.mnemonic == 'vldmia' and fp_bank <= registers(i) for i in entry)
                and any(i.mnemonic == 'vstmia' and fp_bank <= registers(i) for i in entry)
                and any(i.mnemonic.startswith('ldm') and gpr_bank <= registers(i) for i in entry)
                and any(i.mnemonic.startswith('stm') and gpr_bank <= registers(i) for i in entry), 'complete raw GPR/FP banks required')
        require(targets(entry).count(address('__mixed_cycle')) == 1, 'capture must reach trusted cycle verifier')
        begin, end = address('__mixed_spin_begin'), address('__mixed_spin_end')
        require(address('__mixed_entry_raw') < begin < end < address('__mixed_entry_raw') + symbol('__mixed_entry_raw')['st_size'],
                'raw preemption range outside entry')
        require(struct.unpack('<8I', elf_helpers.bytes_at(elf, address('__mixed_gpr_bank'), 32)) ==
                tuple(0x77000000+i*0x10101 for i in range(8)), 'trusted GPR bank changed')
        require(struct.unpack('<33I', elf_helpers.bytes_at(elf, address('__mixed_fp_bank'), 132)) ==
                tuple(0x66000000+i*0x10101 for i in range(32))+(0x00C00002,), 'trusted FP bank changed')
        trusted_mixed = dict(pid=4, rounds=64, state_bytes=212, stack_bytes=2048,
                             raw_spin_begin=begin, raw_spin_end=end,
                             switch_wrapper=address('__wrap___cortexos_switch_context'))

    vectors = struct.unpack('<16I', elf_helpers.bytes_at(elf, 0x08000000, 64))
    require(vectors[15] == address('__wrap_SysTick') | 1, 'SysTick vector did not bind the explicit wrapper')
    require(targets(code('__wrap_SysTick')).count(address('SysTick')) == 1, 'wrapper must call real production SysTick')
    require(targets(code('__wrap___cortexos_memory_fault')).count(address('__cortexos_memory_fault')) == 1,
            'fault wrapper must reach real production publisher')
    for index, name in ((3,'HardFault'), (4,'MemoryManagement'), (5,'BusFault'), (6,'UsageFault')):
        require(vectors[index] == address(name) | 1 and targets(code(name))[-1:] == [address('__wrap___cortexos_memory_fault')],
                'real exception vector/wrapper binding required')
    base = address('__fp_seed_and_start')
    idle_window = None
    sleep_bytes = 16
    if get('__fp_idle_ms'):
        require(variant == 1 and trusted_mixed is not None, 'Idle window only belongs to the mixed native fixture')
        constant = symbol('__fp_idle_ms', 4)
        section = elf.get_section(constant['st_shndx'])
        require(section.name == '.rodata' and section['sh_flags'] & 3 == 2
                and struct.unpack('<I', elf_helpers.bytes_at(elf, constant['st_value'], 4)) == (10,),
                'exact read-only bounded Idle sleep value')
        sleep_bytes = 26
        sleep = code('sleep_one', sleep_bytes)
        require(len(sleep) == 11, 'complete native Idle-window sleep body')
        def literal_pointer(ins, register):
            require(ins.id == arm.ARM_INS_LDR and len(ins.operands) == 2
                    and ins.operands[0].type == arm.ARM_OP_REG and ins.operands[0].reg == register
                    and ins.operands[1].type == arm.ARM_OP_MEM and ins.operands[1].mem.base == arm.ARM_REG_PC,
                    'actual fixed request literal load')
            at = ((ins.address + 4) & ~3) + ins.operands[1].mem.disp
            return struct.unpack('<I', elf_helpers.bytes_at(elf, at, 4))[0]
        require(literal_pointer(sleep[0], arm.ARM_REG_R0) == 0x43580102
                and literal_pointer(sleep[1], arm.ARM_REG_R1) == 0xc0010700,
                'same versioned ClockSleep operation and granted handle')
        short = literal_pointer(sleep[2], arm.ARM_REG_R2)
        require(struct.unpack('<I', elf_helpers.bytes_at(elf, short, 4)) == (1,), 'original initial one-ms sleeps')
        load, compare, condition, long = sleep[3:7]
        require(load.id == arm.ARM_INS_LDR and load.operands[0].reg == arm.ARM_REG_R3
                and load.operands[1].type == arm.ARM_OP_MEM and load.operands[1].mem.base == arm.ARM_REG_R4
                and load.operands[1].mem.index == 0 and load.operands[1].mem.disp == 264,
                'load the actual private State.rounds field')
        require(compare.id == arm.ARM_INS_CMP and compare.operands[0].reg == arm.ARM_REG_R3
                and compare.operands[1].type == arm.ARM_OP_IMM and compare.operands[1].imm == 63
                and condition.mnemonic == 'it' and condition.op_str == 'hs'
                and long.cc == arm.ARM_CC_HS and literal_pointer(long, arm.ARM_REG_R2) == constant['st_value'],
                'long sleep only after sixty-three completed captures, before the sixty-fourth')
        require([(i.mnemonic, i.op_str) for i in sleep[7:]] == [
            ('movs','r3, #4'),('svc','#1'),('str.w','r0, [r4, #0x118]'),('bx','lr')],
            'unchanged actual SVC, result location and return ABI')
        require(not any(arm.ARM_REG_SP in i.regs_access()[1] or arm.ARM_REG_LR in i.regs_access()[1]
                        or i.mnemonic.startswith('v') for i in sleep if i.address != sleep[8].address),
                'all software instructions preserve stack, LR and FP; the exact existing SVC has separate hardware effects')
        idle_window = dict(after_completed_rounds=63,required_rounds=64,short_sleep_ms=1,long_sleep_ms=10,
                           sleep_address=address('sleep_one'),sleep_bytes=sleep_bytes,
                           delay_address=constant['st_value'],body_sha256=sha(elf_helpers.bytes_at(elf,address('sleep_one'),sleep_bytes)),
                           same_controlled_SVC=True,software_stack_delta_bytes=0,
                           original_SVC_hardware_frame_separate=True)
    noise_offset = 194 + (10 if idle_window else 0)
    offsets = {'__fp_first_entry':16, '__fp_second_entry':28, 'capture_first':52,
               'fp_loop':80, '__fp_basic_entry':138, 'sleep_one':178, '__fp_irq_noise':noise_offset}
    require(all(address(name) == base+offset for name, offset in offsets.items()), 'shared raw assembly geometry changed')
    for offset, raw in ((2,'b0ec200a'), (54,'a0ec200a'), (92,'b0ec200a'), (110,'a0ec200a'), (noise_offset+2,'b0ec100a')):
        require(elf_helpers.bytes_at(elf, base+offset, 4, execute=True) == bytes.fromhex(raw), 'complete FP register-bank instruction changed')
    require(targets(code('__fp_seed_and_start',16))[-1:] == [address('__fp_trusted_start')], 'trusted seed must enter checked startup')
    require(not any(i.mnemonic.startswith('v') for i in code('__fp_basic_entry',40)), 'basic task must contain no FP instruction')
    require(any(i.mnemonic == 'svc' and i.op_str == '#1' for i in code('sleep_one',sleep_bytes)), 'actual SVC1 blocking path required')
    for name, bank, total in (('first_bank',0x11000000,33), ('second_bank',0x55000000,33), ('boot_bank',0x99000000,32)):
        values = struct.unpack('<'+'I'*total, elf_helpers.bytes_at(elf,address(name),total*4))
        require(values[:32] == tuple(bank+i*0x10101 for i in range(32)), 'independent FP register pattern bank changed')
        if total == 33: require(values[32] == (0x00400001 if name == 'first_bank' else 0x00800010), 'FPSCR pattern changed')
    result = dict(variant=variant, case=CASES[variant-1], count=count, rows=rows, runtime=runtime,
        descriptor_address=spec_symbol['st_value'], fault_pc=base+54,
        vectors={'pendsv':vectors[14], 'systick':vectors[15]}, shared_assembly_base=base,
        hardware_access=False, context_verified=False)
    result['save_gate'] = gate
    if trusted_mixed is not None: result['trusted_mixed'] = trusted_mixed
    if idle_window is not None: result['idle_window'] = idle_window
    return result


def expected_sources(root):
    names = {'Cargo.toml','Cargo.lock','build.rs','.cargo/config.toml','scripts/config/board_profiles.json',
             'scripts/lib/board_profiles.ps1','scripts/build/build_board.ps1','scripts/lib/mpu_layout_report.ps1',
             'scripts/lib/stack_audit.py','scripts/lib/stack_audit_requirements.txt','scripts/lib/firmware_identity.ps1',
             'tests/qemu_mpu/src/fp_fixture.S','tests/qemu_mpu/src/irq_fixture.S','tests/qemu_mpu/src/irq_case.rs'}
    for directory in ('src','tests/fixtures/context_probe'):
        names.update(p.relative_to(root).as_posix() for p in (root/directory).rglob('*') if p.is_file())
    names.update(p.relative_to(root).as_posix() for p in (root/'memory').iterdir() if p.is_file())
    return names


def prepare(meta_path, root):
    root, path = Path(root).resolve(), Path(meta_path).resolve()
    meta = json.loads(path.read_text(encoding='utf-8-sig'))
    require(meta['status'] == 'passed' and type(meta['exit_code']) is int and meta['exit_code'] == 0
            and meta['runnable'] is True and meta['flash_allowed'] is True, 'passed runnable build required')
    require((meta['board'],meta['feature'],meta['chip'],meta['target'],meta['mode']) ==
            ('f411-nucleo','board-f411-nucleo','STM32F411RETx','thumbv7em-none-eabihf','context-probe')
            and meta['profile'] in ('debug','release') and meta['mpu_case'] is None and meta['timing_case'] is None
            and meta['timing_stage'] is None and meta['timing_verified'] is False, 'dedicated context build required')
    require(Path(meta['snapshot']).resolve() == path.parent/'CortexOS.elf'
            and Path(meta['output_dir']).resolve() == path.parent, 'build must own its archived image')
    manifest = path.parent/'source_hashes.json'
    inputs = {p.relative_to(root).as_posix():sha(p.read_bytes()) for p in (path,manifest)}
    seen = set()
    for row in json.loads(manifest.read_text(encoding='utf-8-sig')):
        name = row['path']
        require(type(name) is str and not Path(name).is_absolute() and '..' not in Path(name).parts, 'invalid source path')
        source = (root/name).resolve()
        normalized = source.relative_to(root).as_posix()
        require(normalized.casefold() not in seen, 'duplicate build source')
        digest = sha(source.read_bytes())
        require(digest == row['sha256'].upper(), 'source drift: '+name)
        inputs[normalized] = digest
        seen.add(normalized.casefold())
    require(seen == {n.casefold() for n in expected_sources(root)}, 'source inventory incomplete/unexpected')
    elf = path.parent/'CortexOS.elf'
    data = elf.read_bytes()
    require(sha(data) == meta['firmware_sha256'].upper(), 'firmware hash mismatch')
    inputs[elf.relative_to(root).as_posix()] = sha(data)
    inspection = audit(data, variant_for(meta['context_case']))
    for name in ('scripts/lib/context_probe_image.py','scripts/lib/context_probe.py',
                 'scripts/lib/app_isolation_image.py','scripts/lib/app_isolation_observation.py',
                 'scripts/lib/timing_calibration.py','scripts/lib/context_policy.py',
                 'scripts/lib/context_irq.py','scripts/lib/context_irq_image.py',
                 'scripts/lib/context_boundary.py','scripts/lib/context_boundary_image.py',
                 'scripts/lib/context_save_gate.py'):
        inputs[name] = sha((root/name).read_bytes())
    protocol='f411-pendsv-boundary-v2' if inspection['variant']>=9 else 'f411-fp-context-mixed-v2' if inspection.get('trusted_mixed') else 'f411-irq-context-v1' if inspection['variant']>=5 else 'f411-irq-policy-v1' if inspection['variant']==4 else 'f411-fp-context-v1'
    return dict(schema=1, fixture_protocol=protocol, inspection=inspection,
                firmware_sha256=sha(data), inputs=inputs, profile=meta['profile'], hardware_access=False, complete_goal=False)
