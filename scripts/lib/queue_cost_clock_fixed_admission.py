"""Exact clock-fixed queue fixture admission; historical admission stays intact."""
import io
from pathlib import Path
import struct

from elftools.elf.elffile import ELFFile
from queue_cost_admission import ROOT, FROZEN, require, sha, read_json, check_meta, check_resources

CASES = {
    'coarse': ('A1', '20261123_193802_bd7de0_f411-nucleo_release_queue-cost-probe',
               '9C85519E54026EA5E34DC71FC4FEF9BD1775F3442351A7852C2AC167C585B1B7'),
    'fine': ('A2', '20261123_193816_04dada_f411-nucleo_release_queue-cost-probe',
             '7E2A42BD5CB49791CAD2CA27AEA992728A3459D2A98320C704AEC0EDA120D484'),
    'control': ('B1', '20261123_193655_32cc8c_f411-nucleo_release_queue-cost-probe',
                '4995CD988C2ADEA9A0A645E89B003DA6EB5C6731A361D2C78DBC411FED54A5E4'),
}
BASE = 'runs/queue-cost/20261123-clock-fix/'
PROOFS = {
    BASE+'composition-result.json': '3766568393C53B6855CCE8AC924C9F027ABDED6FE6BF82FD27773BD9DD7B92DC',
    BASE+'resource-integrity.json': '04B596A9ADAC8121249E54C4EB3406677D63A38BBBC6D29D1FD52091C91A5962',
    BASE+'irq-lifetime.json': 'C7E5C808A418D30A9FE041BD94733ACD58A19EAB4BA89A83806E818A84359E6E',
}


def accepts(path):
    return Path(path).resolve() in [(ROOT/'runs/build'/d/'build_meta.json').resolve() for _,d,_ in CASES.values()]


def preflight(build_meta):
    build_meta = Path(build_meta).resolve()
    require(accepts(build_meta), 'exact clock-fixed fixture required')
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
        scope='Three exact clock-fixed diagnostic Release candidates only',
        performance_acceptance=False, formal_reference_budget_accepted=False,
        device_execution_authorized=False, hardware_access=False)
