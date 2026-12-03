"""Reject a retained bad prefix and modified good ELF; never runs firmware."""
import argparse
import io
import json
from pathlib import Path
import struct
from elftools.elf.elffile import ELFFile
from check_svc_stage_entry import check


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('good', type=Path)
    p.add_argument('bad', type=Path)
    p.add_argument('output', type=Path)
    args = p.parse_args()
    image = args.good.read_bytes()
    good = check(image)
    mutations = {'retained_bad_prefix': args.bad.read_bytes()}
    elf = ELFFile(io.BytesIO(image))
    section = next(s for s in elf.iter_sections() if s['sh_addr'] <= good['reload_address'] < s['sh_addr'] + s['sh_size'])
    offset = section['sh_offset'] + good['reload_address'] - section['sh_addr']
    for name,halfword in [('live_lr', 0x4671), ('wrong_stack_slot', 0x9900)]:
        changed = bytearray(image)
        struct.pack_into('<H', changed, offset, halfword)
        mutations[name] = changed
    rejected = {}
    for name,data in mutations.items():
        try:
            check(data)
        except ValueError as e:
            rejected[name] = str(e)
        else:
            raise AssertionError(f'{name} was not rejected')
    report = dict(good=good, rejected=rejected, hardware_execution=False)
    with args.output.open('x', encoding='utf-8') as f:
        json.dump(report, f, indent=2)
    print(json.dumps(report))
