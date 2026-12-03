"""Extract queue fixture identity/layout and stack evidence; never grants HIL admission."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
from elftools.elf.elffile import ELFFile


def inspect(image, variant):
    raw = image.read_bytes()
    elf = ELFFile(io.BytesIO(raw))
    symbols = {s.name: s for s in elf.get_section_by_name('.symtab').iter_symbols()}
    identity = elf.get_section_by_name('.cortexos.identity')
    import struct
    words = struct.unpack('<8I', identity.data())
    expected = ['coarse', 'fine', 'control'].index(variant) + 1
    if words != (0x43584944, 1, 32, 1, 18, expected, 7, 0):
        raise ValueError('wrong board, role or variant')
    bank = symbols['CORTEXOS_QUEUE_COST']
    if bank['st_size'] != 1100 or bank['st_value'] & 3 or not 0x20000000 <= bank['st_value'] < 0x20010000 - 1100:
        raise ValueError('fixture bank size/range')
    stage = symbols.get('CORTEXOS_SVC_STAGES')
    if bool(stage) != (variant != 'control') or stage and stage['st_size'] != 992:
        raise ValueError('stage instrumentation variant mismatch')
    if variant == 'control' and any('stages7enabled' in n for n in symbols):
        raise ValueError('stage implementation retained in control')
    if '_stack_start' not in symbols or '_stack_end' not in symbols:
        raise ValueError('missing exception-stack bounds')
    bounds = sorted([symbols['_stack_start']['st_value'], symbols['_stack_end']['st_value']])
    if bounds != [0x2001e000, 0x20020000]:
        raise ValueError('exception stack layout changed')
    ram = [(s.name, s['sh_addr'], s['sh_size']) for s in elf.iter_sections()
           if s['sh_flags'] & 2 and s['sh_size'] and 0x20000000 <= s['sh_addr'] < 0x20010000]
    if any(a + n > 0x20010000 for _, a, n in ram):
        raise ValueError('kernel RAM overlap')
    return dict(variant=variant, image_sha256=hashlib.sha256(raw).hexdigest().upper(),
                identity=list(words), fixture_bank=dict(address=bank['st_value'], bytes=1100),
                stage_bank=None if stage is None else dict(address=stage['st_value'], bytes=992),
                kernel_sections=ram, kernel_section_bytes=sum(n for _, _, n in ram),
                exception_stack=bounds, structural_checks_passed=True,
                stack_budget_admitted=False, hardware_performance_accepted=False)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('image', type=Path)
    p.add_argument('variant', choices=['coarse', 'fine', 'control'])
    p.add_argument('output', type=Path)
    p.add_argument('--nm', required=True)
    a = p.parse_args()
    a.output.mkdir(exist_ok=False)
    report = inspect(a.image, a.variant)
    output = subprocess.check_output([a.nm, '-C', str(a.image)], text=True)
    (a.output / 'nm.txt').write_text(output, encoding='utf-8')
    labels = {}
    for at, kind, name in re.findall(r'(?m)^([0-9a-fA-F]+) ([tTwW]) (.+)$', output):
        labels.setdefault(str(int(at, 16) & ~1), []).append(name)
    roots = [dict(name=s, symbol=s) for s in ['Reset','main','SVCall','SysTick','PendSV',
             'USART2','TIM5','EXTI0','__cortexos_svc_marker','__cortexos_syscall','__cortexos_memory_fault']]
    roots += [dict(name=name, address=int(at)) for at, names in labels.items() for name in names
              if name in ['CortexOS::queue_cost_fixture::register','CortexOS::queue_cost_fixture::commit']
              or name.startswith('CortexOS::queue_cost_fixture::actor')
              or name.startswith('CortexOS::task::image::enter_static')]
    label_rows = [dict(address=int(at), kind='T', name=name) for at, names in labels.items() for name in names]
    for name, data in [('structure.json', report), ('labels.json', label_rows), ('roots.json', roots)]:
        with (a.output / name).open('x', encoding='utf-8') as f: json.dump(data, f, indent=2)
    print(json.dumps(report))
