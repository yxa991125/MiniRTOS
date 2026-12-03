"""Actual non-timing MPU PendSV gate binding; source filenames are not proof."""
import io
from capstone import Cs, CS_ARCH_ARM, CS_MODE_THUMB, CS_MODE_MCLASS
from capstone.arm import ARM_OP_IMM
from elftools.elf.elffile import ELFFile
import app_isolation_image as helper
from timing_calibration import require


def audit(data, *, fault_entry='__wrap___cortexos_memory_fault'):
    require(fault_entry in ('__wrap___cortexos_memory_fault','__cortexos_memory_fault'),
            'reviewed wrapped or direct production fault entry required')
    elf = ELFFile(io.BytesIO(data))
    require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM',
            'ARM ELF32 required for PendSV gate')
    table = elf.get_section_by_name('.symtab')
    require(table is not None, 'PendSV gate symbols required')
    symbols = list(table.iter_symbols())

    def symbol(name):
        found = [s for s in symbols if s.name == name and isinstance(s['st_shndx'], int)]
        require(len(found) == 1 and found[0]['st_size'] > 0, 'PendSV gate symbol: '+name)
        return found[0]

    decoder = Cs(CS_ARCH_ARM, CS_MODE_THUMB | CS_MODE_MCLASS)
    decoder.detail = True

    def code(name):
        s = symbol(name)
        at = s['st_value'] & ~1
        return list(decoder.disasm(helper.bytes_at(elf, at, s['st_size'], execute=True), at))

    validator = symbol('__cortexos_validate_outgoing')['st_value'] & ~1
    instructions = code('PendSV')
    expected = [
        ('mrs','r0, psp'), ('isb','sy'), ('mrs','r2, control'), ('orr','r2, r2, #2'),
        ('tst.w','lr, #0x10'), ('it','eq'), ('orreq','r2, r2, #4'), ('mov','r1, lr'),
        ('mrs','r3, primask'), ('cpsid','i'),
        ('push.w','{r0, r1, r2, r3, r4, r5, r6, r7, r8, sb, sl, fp, ip, lr}')]
    require([(i.mnemonic, i.op_str) for i in instructions[:11]] == expected,
            'missing actual MPU pre-save gate/MSP scratch prefix')
    call = instructions[11]
    require(call.mnemonic == 'bl' and len(call.operands) == 1
            and call.operands[0].type == ARM_OP_IMM and call.operands[0].imm == validator,
            'PendSV must call the production outgoing validator before saving')
    require([(i.mnemonic, i.op_str) for i in instructions[12:13]] == [('cmp','r0, #1')]
            and instructions[13].mnemonic == 'beq', 'validated-only save branch required')
    save_at = instructions[13].operands[0].imm
    require(save_at == instructions[22].address and instructions[22].mnemonic == 'pop.w'
            and instructions[22].op_str == expected[-1][1], 'save must restore complete MSP scratch')
    require((instructions[14].mnemonic,instructions[14].op_str) == ('cmp','r0, #2')
            and instructions[15].mnemonic == 'beq' and instructions[15].operands[0].imm > save_at
            and instructions[18].mnemonic == 'ldr' and instructions[18].op_str.startswith('r2, [pc, #')
            and (instructions[20].mnemonic,instructions[20].op_str) == ('isb','sy'),
            'rejection fallthrough/discard classification changed')
    fault_targets = [s['st_value'] & ~1 for s in symbols if s.name == fault_entry]
    require(len(fault_targets) == 1 and instructions[21].mnemonic == 'b.w'
            and instructions[21].operands[0].imm == fault_targets[0]
            and [(i.mnemonic,i.op_str) for i in instructions[16:18]] == [('ldr','r0, [sp]'),('ldr','r1, [sp, #4]')]
            and (instructions[19].mnemonic,instructions[19].op_str) == ('msr','msp, r2'),
            'rejection must keep authentic PSP/EXC_RETURN and use trusted MSP')
    require(not any(i.mnemonic.startswith('v') for i in code('__cortexos_validate_outgoing')),
            'outgoing validation entry contains FP instructions')
    return dict(pendsv=instructions[0].address, validator=validator, gate_call=call.address,
                save_start=save_at, scratch_bytes=56, production_pre_save_gate=True)
