"""Check the diagnostic pre-call preserves the saved EXC_RETURN (offline ELF)."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import capstone
from capstone import arm
from elftools.elf.elffile import ELFFile


def check(image):
    elf = ELFFile(io.BytesIO(image))
    symbols = list(elf.get_section_by_name('.symtab').iter_symbols())
    marker = next(s for s in symbols if s.name == '__cortexos_svc_marker')
    begin = next(s for s in symbols if '6stages5begin17' in s.name)
    dispatch = next(s for s in symbols if '10protection8envelope8dispatch17' in s.name)
    sec = elf.get_section(marker['st_shndx'])
    address = marker['st_value'] & ~1
    start = address - sec['sh_addr']
    code = sec.data()[start:start + marker['st_size']]
    md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_THUMB | capstone.CS_MODE_MCLASS)
    md.detail = True
    instructions = list(md.disasm(code, address))
    calls = [(i, x.operands[0].imm) for i,x in enumerate(instructions) if x.mnemonic == 'bl']
    if len(calls) < 2 or [x[1] for x in calls[:2]] != [begin['st_value'] & ~1, dispatch['st_value'] & ~1]:
        raise ValueError('entry pre-call or dispatch target changed')
    prefix = instructions[:calls[0][0]]
    if prefix[0].mnemonic != 'push' or [x.reg for x in prefix[0].operands] != [arm.ARM_REG_R4, arm.ARM_REG_LR]:
        raise ValueError('EXC_RETURN is not saved at MSP+4')
    if any(x.mnemonic not in ('ldr', 'push') for x in prefix) or any(x.mnemonic == 'push' for x in prefix[1:]):
        raise ValueError('unknown stack-changing entry prefix')
    between = instructions[calls[0][0]+1:calls[1][0]]
    loads = [x for x in between if x.mnemonic.startswith('ldr') and x.operands[0].reg == arm.ARM_REG_R1]
    if len(loads) != 1:
        raise ValueError('missing authoritative EXC_RETURN reload')
    op = loads[0].operands[1]
    if op.type != arm.ARM_OP_MEM or op.mem.base != arm.ARM_REG_SP or op.mem.disp != 4:
        raise ValueError('EXC_RETURN reload must use saved MSP+4')
    for x in between:
        _, writes = x.regs_access()
        if (arm.ARM_REG_SP in writes or arm.ARM_REG_LR in writes
            or arm.ARM_REG_R1 in writes and x.address != loads[0].address):
            raise ValueError('EXC_RETURN or its stack slot changed before dispatch')
    return dict(status='passed', check='saved-exc-return-after-diagnostic-call',
                elf_sha256=hashlib.sha256(image).hexdigest(),
                reload_address=loads[0].address, hardware_execution=False)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('elf', type=Path)
    p.add_argument('output', type=Path)
    args = p.parse_args()
    result = check(args.elf.read_bytes())
    with args.output.open('x', encoding='utf-8') as f:
        json.dump(result, f, indent=2)
    print(json.dumps(result))
