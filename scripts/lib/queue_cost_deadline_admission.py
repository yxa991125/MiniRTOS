"""Exact common-deadline queue fixture admission; historical admission stays intact."""
import io
from pathlib import Path
import struct

from elftools.elf.elffile import ELFFile
from queue_cost_admission import ROOT, FROZEN, require, sha, read_json, check_meta, check_resources

CASES = {
    'coarse': ('A1', '20261124_153407_153f95_f411-nucleo_release_queue-cost-probe',
               '7BAE7C63EB33BFDC5ED1E043B87711296D196C5DB7D6F701566E16C620946CB6'),
    'fine': ('A2', '20261124_153425_a04199_f411-nucleo_release_queue-cost-probe',
             'AFFBE97A8C755CFF12AF17B23B64FA6969A455C54B519471E68C705F5E80F9D0'),
    'control': ('B1', '20261124_153442_e791f9_f411-nucleo_release_queue-cost-probe',
                '606EEA8134AC75A19C9831FC7A43DA27C0F80176BD5221BFEDF8DD42F8ABCDD6'),
}
BASE = 'runs/queue-cost/20261124-deadline-resource/'
PROOFS = {
    BASE+'composition-result.json': '9DC8C906E4C698A39806D2971D61CA58A2885E22FF2CF0F26189D93F84769238',
    BASE+'resource-integrity.json': 'E0FEBD27669226FE2CB694648BD1C3703CC1DB596BF5E3958F92CF73E3BE4CC9',
    BASE+'irq-lifetime.json': '951BC6DC0D910ED9D569150D592A2D0118999251E79C0B47CDB805988A5DFDBC',
}


def accepts(path):
    return Path(path).resolve() in [(ROOT/'runs/build'/d/'build_meta.json').resolve() for _,d,_ in CASES.values()]


def preflight(build_meta):
    build_meta = Path(build_meta).resolve()
    require(accepts(build_meta), 'exact common-deadline fixture required')
    variant, = [v for v,(_,d,_) in CASES.items() if build_meta == (ROOT/'runs/build'/d/'build_meta.json').resolve()]
    label, _, digest = CASES[variant]
    meta = read_json(build_meta)
    check_meta(meta, variant, digest)
    image = build_meta.parent/'CortexOS.elf'
    require(sha(image) == digest and Path(meta['snapshot']).resolve() == image, 'ELF identity changed')
    manifest = build_meta.parent/'source_hashes.json'
    sources = read_json(manifest)
    require(len(sources) == 165 and len({r['path'] for r in sources}) == 165, 'source manifest cardinality')
    inputs = {image: digest, build_meta: sha(build_meta), manifest: sha(manifest)}
    for item in sources:
        path = (ROOT/item['path']).resolve()
        require(path.is_relative_to(ROOT) and sha(path) == item['sha256'].upper(), 'source changed: '+str(path))
        inputs[path] = item['sha256'].upper()
    for path, digest_goal in FROZEN.items():
        require(sha(ROOT/path) == digest_goal, 'frozen Goal changed')
        inputs[ROOT/path] = digest_goal
    proofs = []
    for path, expected in PROOFS.items():
        require(sha(ROOT/path) == expected, 'resource proof changed: '+path)
        inputs[ROOT/path] = expected
        proofs.append(read_json(ROOT/path))
    composition, seal, irq_proof = proofs
    require(all(p['status'] == 'PASS' for p in proofs), 'incomplete resource proof')
    for relative, entry in seal['files'].items():
        path = (ROOT/relative).resolve()
        require(path.is_relative_to(ROOT) and path.stat().st_size == entry['bytes']
                and sha(path) == entry['sha256'], 'sealed resource input changed: '+relative)
        inputs[path] = entry['sha256']
    for path in [build_meta, manifest, image, *build_meta.parent.glob('*.map')]:
        require(path.relative_to(ROOT).as_posix() in seal['files'], 'candidate not sealed: '+str(path))
    row, = [r for r in composition['candidates'] if r['image'] == label]
    irq, = [r for r in irq_proof['candidates'] if r['image'] == label]
    check_resources(row, irq, label, digest)
    elf = ELFFile(io.BytesIO(image.read_bytes()))
    require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM', 'wrong architecture')
    identity = struct.unpack('<8I', elf.get_section_by_name('.cortexos.identity').data())
    require(identity == (0x43584944,1,32,1,18,('coarse','fine','control').index(variant)+1,7,0), 'native identity mismatch')
    symbols = {s.name:s for s in elf.get_section_by_name('.symtab').iter_symbols()}
    bank = symbols['CORTEXOS_QUEUE_COST']
    require(bank['st_size'] == 1100 and bank['st_value'] % 4 == 0
            and 0x20000000 <= bank['st_value'] <= 0x20010000-1100, 'queue bank layout')
    stage = symbols.get('CORTEXOS_SVC_STAGES')
    require(bool(stage) == (variant != 'control') and (not stage or stage['st_size'] == 992), 'stage bank layout')
    require(symbols['_stack_end']['st_value'] == 0x2001e000
            and symbols['_stack_start']['st_value'] == 0x20020000, 'MSP bounds changed')
    inputs[Path(__file__).resolve()] = sha(Path(__file__))
    return dict(status='diagnostic-resource-admitted', variant=variant, label=label,
        elf=str(image), elf_sha256=digest, resources=row, enabled_irqs=irq['enabled_irqs'],
        bank=dict(address=bank['st_value'],bytes=1100),
        stage_bank=None if not stage else dict(address=stage['st_value'],bytes=992),
        entry=dict(reset=symbols['Reset']['st_value'] & ~1, main=symbols['main']['st_value'] & ~1),
        frozen_goals=FROZEN, inputs={str(p):d for p,d in inputs.items()},
        scope='Three exact common-deadline diagnostic Release candidates only',
        performance_acceptance=False, formal_reference_budget_accepted=False,
        device_execution_authorized=False, hardware_access=False)
