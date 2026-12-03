"""Exact Release queue-cost fixture resource admission; no device operations."""
import hashlib
import io
import json
from pathlib import Path
import struct

from elftools.elf.elffile import ELFFile

ROOT = Path(__file__).resolve().parents[2]
CASES = {
    'coarse': ('A1', '20261120_204749_9bdfd8_f411-nucleo_release_queue-cost-probe',
               '7DD7D413C6CCF1913D3693B94352F8011089328C14AE7C8BF61AB1D64F36C198'),
    'fine': ('A2', '20261120_204620_089007_f411-nucleo_release_queue-cost-probe',
             'D3E6CF6552677E840D204CD594A34BD6D9D33DFEEAE298BD870696462E8D62B2'),
    'control': ('B1', '20261120_210912_ac2b3f_f411-nucleo_release_queue-cost-probe',
                '76C248E958C5F5F19816DF8C1E44CCAEDFF7D37EB661C859419C7430CF84D429'),
}
PROOFS = {
    'runs/queue-cost/20261123-idle-resource/composition-result.json':
        '723BE128BBE8639B2AEC3FE67B2FD550DCC3E0E0D4609DC5ECE52444E416F407',
    'runs/queue-cost/20261123-idle-resource/integrity.json':
        'B9E9CA84DA9F66D1E2DF9677BCFB9861E8FFADFC8061F64835E175CE68DE1A1D',
    'runs/queue-cost/20261123-hil-preflight/irq-lifetime.json':
        '17F83E1BF9D18A877753B345F65D01F6327C166394A56DDDF51EF33E18EBE773',
}
FROZEN = {
    'docs/dev/MPU_IMPLEMENTATION_TODO.md': 'AAC6FDF5AB667808B582E00A122D1A7C8C75138DE1B732078CDDF7A6A0AA8885',
    'docs/dev/MPU_NATIVE_ARCHITECTURE.md': '24F5FF02A0FCB9CA506AF9C344BC78F34AA05F304B32C2A1D4802B0BE62227AC',
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest().upper()


def read_json(path):
    return json.loads(Path(path).read_bytes())


def check_meta(meta, variant, digest):
    require(meta.get('board') == 'f411-nucleo' and meta.get('profile') == 'release'
            and meta.get('mode') == 'queue-cost-probe' and meta.get('status') == 'passed',
            'dedicated passed F411 Release queue-cost build required')
    require(meta.get('queue_cost_variant') == variant and meta.get('firmware_sha256') == digest,
            'candidate variant/digest mismatch')
    require(meta.get('svc_envelope') is True and meta.get('lse_reference') is True
            and meta.get('svc_stages') is (variant != 'control'), 'instrumentation selection mismatch')
    require(meta.get('runnable') is True and meta.get('flash_allowed') is True
            and meta.get('timing_verified') is False, 'invalid candidate mode')
    require(all(meta.get(k) is None for k in ('timing_stage','mpu_case','timing_case','app_actor','fault_case')),
            'mixed firmware selection')


def check_resources(row, irq, label, digest):
    require(row['image'] == irq['image'] == label and row['elf_sha256'] == irq['elf_sha256'] == digest,
            'resource candidate mismatch')
    require(row['static_capacity_passed'] is True and row['kernel_capacity'] == 65536
            and 0 < row['kernel_bytes'] < 65536, 'kernel RAM capacity')
    msp = row['msp']
    require(msp['capacity'] == 8192 and msp['assembly_reserve'] == 104
            and msp['hardware_frame_count'] == 11 and msp['bytes_per_extended_aligned_frame'] == 108,
            'MSP coverage changed')
    require(msp['upper'] == msp['software_sum']+104+11*108 < 8192
            and msp['margin'] == 8192-msp['upper'], 'MSP total mismatch')
    require(len(row['tasks']) == 5 and [t['slot'] for t in row['tasks']] == list(range(5)), 'task set mismatch')
    for task in [*row['tasks'], row['idle']]:
        capacity = task.get('stack_capacity', task.get('capacity'))
        software = task.get('software_bytes', task.get('software'))
        require(task['context_reserve'] == 212 and task['total'] == software+212 < capacity,
                'PSP capacity or context mismatch')
        require(task['margin'] == capacity-task['total'], 'PSP margin mismatch')
    require(irq['enabled_irqs'] == [6,38,50] and irq['iser'] == [64,262208,0], 'IRQ lifetime mismatch')


def preflight(build_meta):
    build_meta = Path(build_meta).resolve()
    variant, = [v for v,(_,directory,_) in CASES.items()
                if build_meta == (ROOT/'runs/build'/directory/'build_meta.json').resolve()]
    label, directory, digest = CASES[variant]
    meta = read_json(build_meta)
    check_meta(meta, variant, digest)
    image = build_meta.parent/'CortexOS.elf'
    require(sha(image) == digest, 'ELF changed')
    require(Path(meta['snapshot']).resolve() == image, 'snapshot path mismatch')
    inputs = {image: digest, build_meta: sha(build_meta)}
    manifest = build_meta.parent/'source_hashes.json'
    sources = read_json(manifest)
    require(len(sources) == 165, 'source manifest cardinality')
    inputs[manifest] = sha(manifest)
    for item in sources:
        path = (ROOT/item['path']).resolve()
        require(path.is_relative_to(ROOT) and sha(path) == item['sha256'].upper(), 'source changed: '+str(path))
        inputs[path] = item['sha256'].upper()
    for path,d in FROZEN.items():
        require(sha(ROOT/path) == d, 'frozen Goal changed')
        inputs[ROOT/path] = d
    proofs = []
    for path,d in PROOFS.items():
        require(sha(ROOT/path) == d, 'resource proof changed: '+path)
        inputs[ROOT/path] = d
        proofs.append(read_json(ROOT/path))
    composition, seal, irq_proof = proofs
    require(all(p['status'] == 'PASS' for p in proofs), 'incomplete static proof')
    prior_path = 'runs/queue-cost/20261123-rpc-closure/integrity.json'
    require(sha(ROOT/prior_path) == seal['files'][prior_path]['sha256'], 'prior seal changed')
    prior = read_json(ROOT/prior_path)
    for path in [build_meta, manifest, image, *build_meta.parent.glob('*.map')]:
        relative = path.relative_to(ROOT).as_posix()
        require(relative in prior['files'] and sha(path) == prior['files'][relative]['sha256'],
                'candidate artifact differs from reviewed baseline: '+relative)
        inputs[path] = prior['files'][relative]['sha256']
    inputs[ROOT/prior_path] = sha(ROOT/prior_path)
    # Documentation is a historical snapshot, not an executable admission input.
    for path,d in composition['evidence'].items():
        require(sha(ROOT/path) == d, 'checker or evidence changed: '+path)
        inputs[ROOT/path] = d
    for path,d in irq_proof['sources'].items():
        require(sha(ROOT/path) == d, 'IRQ source changed')
        inputs[ROOT/path] = d
    irq_script = ROOT/'runs/queue-cost/20261123-hil-preflight/irq_lifetime.py'
    require(sha(irq_script) == irq_proof['checker_sha256'], 'IRQ checker changed')
    inputs[irq_script] = irq_proof['checker_sha256']
    row, = [r for r in composition['candidates'] if r['image'] == label]
    irq, = [r for r in irq_proof['candidates'] if r['image'] == label]
    check_resources(row, irq, label, digest)
    data = image.read_bytes()
    elf = ELFFile(io.BytesIO(data))
    require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM', 'wrong architecture')
    words = struct.unpack('<8I', elf.get_section_by_name('.cortexos.identity').data())
    require(words == (0x43584944,1,32,1,18,('coarse','fine','control').index(variant)+1,7,0),
            'native identity mismatch')
    symbols = {s.name:s for s in elf.get_section_by_name('.symtab').iter_symbols()}
    bank = symbols['CORTEXOS_QUEUE_COST']
    require(bank['st_size'] == 1100 and bank['st_value'] % 4 == 0
            and 0x20000000 <= bank['st_value'] <= 0x20010000-1100, 'queue bank layout')
    stage = symbols.get('CORTEXOS_SVC_STAGES')
    require(bool(stage) == (variant != 'control') and (not stage or stage['st_size'] == 992), 'stage bank layout')
    require(symbols['_stack_end']['st_value'] == 0x2001e000
            and symbols['_stack_start']['st_value'] == 0x20020000, 'MSP bounds changed')
    return dict(status='diagnostic-resource-admitted', variant=variant, label=label,
        elf=str(image), elf_sha256=digest, resources=row, enabled_irqs=irq['enabled_irqs'],
        bank=dict(address=bank['st_value'],bytes=1100),
        stage_bank=None if not stage else dict(address=stage['st_value'],bytes=992),
        entry=dict(reset=symbols['Reset']['st_value'] & ~1, main=symbols['main']['st_value'] & ~1),
        frozen_goals=FROZEN, inputs={str(p):d for p,d in inputs.items()},
        scope='Three exact queue-cost diagnostic Release candidates only',
        performance_acceptance=False, formal_reference_budget_accepted=False,
        device_execution_authorized=False, hardware_access=False)
