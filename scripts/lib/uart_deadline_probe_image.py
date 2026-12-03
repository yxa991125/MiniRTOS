"""Offline binding of the native USART deadline fixture, never hardware acceptance."""
import io
import json
from pathlib import Path
import struct
from capstone import Cs, CS_ARCH_ARM, CS_MODE_THUMB, CS_MODE_MCLASS, CS_MODE_LITTLE_ENDIAN
from capstone.arm import ARM_OP_IMM
from elftools.elf.elffile import ELFFile
import app_isolation_image as image
import app_isolation_observation as objects
from timing_calibration import require
from timing_calibration_image import sha

CASES = ('read-before', 'read-at', 'read-after', 'write-before', 'write-at', 'write-after',
         'rx-ready-before', 'rx-ready-at', 'rx-ready-after', 'tx-ready-before', 'tx-ready-at', 'tx-ready-after')

def expected_sources(root):
    names = {'Cargo.toml', 'Cargo.lock', 'build.rs', '.cargo/config.toml', 'scripts/config/board_profiles.json',
             'scripts/lib/board_profiles.ps1', 'scripts/build/build_board.ps1', 'scripts/lib/mpu_layout_report.ps1',
             'scripts/lib/stack_audit.py', 'scripts/lib/stack_audit_requirements.txt', 'scripts/lib/firmware_identity.ps1',
             'tests/qemu_mpu/src/uart_deadline_case.rs'}
    for directory in ('src', 'tests/fixtures/uart_deadline_probe'):
        names.update(p.relative_to(root).as_posix() for p in (root / directory).rglob('*') if p.is_file())
    names.update(p.relative_to(root).as_posix() for p in (root / 'memory').iterdir() if p.is_file())
    return names

def audit(data, variant):
    require(type(variant) is int and 1 <= variant <= 12, 'native UART variant')
    elf = ELFFile(io.BytesIO(data)); table = elf.get_section_by_name('.symtab')
    require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM' and
            elf['e_type'] == 'ET_EXEC' and table is not None and elf.has_dwarf_info(), 'ARM ELF32 symbols/DWARF')
    symbols = list(table.iter_symbols())
    def symbol(name, size=None):
        found = [s for s in symbols if s.name == name and isinstance(s['st_shndx'], int)]
        require(len(found) == 1 and (size is None or found[0]['st_size'] == size), 'bound symbol: ' + name)
        return found[0]
    def function(name):
        s = symbol(name); require(s['st_info']['type'] == 'STT_FUNC', 'function: ' + name)
        image.bytes_at(elf, s['st_value'] & ~1, s['st_size'], execute=True)
        return s
    def object_at(name, size):
        s = symbol(name, size); section = elf.get_section(s['st_shndx'])
        require(s['st_info']['type'] == 'STT_OBJECT' and section['sh_flags'] & 7 == 3 and
                0x20000000 <= s['st_value'] <= 0x20010000 - size, 'owned kernel data: ' + name)
        return s['st_value']
    identity = elf.get_section_by_name('.cortexos.identity')
    expected = struct.pack('<8I', 0x43584944, 1, 32, 1, 17, variant, 7, 0)
    require(identity is not None and identity.data() == expected and identity['sh_size'] == 32 and
            identity['sh_addralign'] == 4 and identity['sh_flags'] in (2, 0x200002) and
            image.bytes_at(elf, identity['sh_addr'], 32) == expected, 'separate native UART identity')
    descriptor = symbol('UART_DEADLINE_SPEC', 128)
    section = elf.get_section(descriptor['st_shndx'])
    # Ignore non-access flags such as MERGE/STRINGS/GNU_RETAIN, not WRITE/EXEC.
    require(section['sh_flags'] & 7 == 2, 'read-only non-executable descriptor')
    words = struct.unpack('<32I', image.bytes_at(elf, descriptor['st_value'], 128))
    require(words[:8] == (0x43585544, 1, variant, 64, 20, 1, 2, 0), 'native UART descriptor protocol')
    require(words[8:13] == (0x20018000, 8192, 0x20019000, 4096, 0) and
            words[17] == 0x20018008 and words[18:] == (0,) * 14, 'native UART domain/state/reserved')
    proof = object_at('UART_DEADLINE_RESULT', 260)
    backing = object_at('UART_DEADLINE_BLOCKER_STACK', 2048)
    require(backing % 8 == 0 and words[15] == proof, 'aligned blocker storage/result pointer')
    runtime = objects.runtime_layout(data)
    require(words[16] == runtime['record']['address'], 'production first-fault publisher')
    matches = []
    for cu in elf.get_dwarf_info().iter_CUs():
        for die in cu.iter_DIEs():
            if die.tag == 'DW_TAG_structure_type' and die.attributes.get('DW_AT_name') and die.attributes['DW_AT_name'].value == b'State':
                children = [c for c in die.iter_children() if c.tag == 'DW_TAG_member' and c.attributes.get('DW_AT_name')]
                if {c.attributes['DW_AT_name'].value for c in children} == {
                        b'hardware_ready', b'returned', b'status', b'value', b'recovered', b'control', b'psp', b'data'}:
                    require(image.type_bytes(die) == 540, 'actual private State capacity')
                    for n, field in enumerate(('hardware_ready', 'returned', 'status', 'value', 'recovered', 'control', 'psp')):
                        require(image.typed_field(die, (field,)) == (n * 4, 4), 'native atomic state offset')
                    require(image.typed_field(die, ('data',)) == (28, 512), 'private transfer buffer offset')
                    matches.append(die.offset)
    require(matches and words[17] + 540 <= words[10], 'private State DWARF/layout missing')
    for address, suffix in zip(words[13:15], ('5actor17h', '7blocker17h')):
        found = [s for s in symbols if s['st_info']['type'] == 'STT_FUNC' and suffix in s.name and s['st_value'] == address]
        require(len(found) == 1 and address & 1, 'bound fixture actor/blocker')
        image.bytes_at(elf, address & ~1, found[0]['st_size'], execute=True)
    vector = struct.unpack('<55I', image.bytes_at(elf, 0x08000000, 55 * 4))
    require(vector[0] == 0x20020000, 'original exception stack top')
    for index, name in ((11, 'SVCall'), (14, 'PendSV'), (15, 'SysTick'), (22, 'EXTI0'), (54, 'USART2')):
        require(vector[index] == function(name)['st_value'] | 1, 'real handler vector: ' + name)
    decoder = Cs(CS_ARCH_ARM, CS_MODE_THUMB | CS_MODE_MCLASS | CS_MODE_LITTLE_ENDIAN); decoder.detail = True
    def targets(name):
        s = function(name); start = s['st_value'] & ~1
        return [i.operands[0].imm for i in decoder.disasm(image.bytes_at(elf, start, s['st_size'], execute=True), start)
                if i.mnemonic in ('bl', 'b', 'b.w') and len(i.operands) == 1 and i.operands[0].type == ARM_OP_IMM]
    wrapper = function('__wrap___cortexos_syscall')['st_value'] & ~1
    real = function('__cortexos_syscall')['st_value'] & ~1
    call_sites = targets('__wrap___cortexos_syscall').count(real)
    # LLVM duplicates the source's single unconditional call into two branch
    # blocks in release. Static site count is not a per-invocation call count.
    require(wrapper in targets('SVCall') and call_sites in (1, 2), 'actual production SVC interception')
    require(not any('cortex_m_semihosting' in s.name or 'task5probe' in s.name or 'uart_io' in s.name
                    for s in symbols if s['st_info']['type'] == 'STT_FUNC'), 'no semihosting/prototype/test UART provider')
    sections = [section for section in elf.iter_sections()
                if section['sh_flags'] & 3 == 3 and 0x20000000 <= section['sh_addr'] < 0x20010000]
    require(all(section['sh_addr'] + section['sh_size'] <= 0x20010000 for section in sections), 'kernel section extent')
    static = sum(section['sh_size'] for section in sections)
    require(static < 65536, 'kernel static RAM capacity')
    import context_save_gate
    save_gate=context_save_gate.audit(data,fault_entry='__cortexos_memory_fault')
    return dict(variant=variant, case=CASES[variant - 1], descriptor_address=descriptor['st_value'],save_gate=save_gate,
                proof_address=proof, proof_bytes=260, state_address=words[17], state_bytes=540,
                blocker_stack_address=backing, blocker_stack_bytes=2048, runtime=runtime,
                vectors={name: vector[index] for index, name in ((11, 'svc'), (14, 'pendsv'), (15, 'systick'), (22, 'deferred'), (54, 'uart'))},
                kernel_static_bytes=static, real_svc_static_call_sites=call_sites,
                descriptor_flags=section['sh_flags'], hardware_access=False, physical_verified=False, complete_goal=False)

def prepare(meta_path, root):
    root = Path(root).resolve(); path = Path(meta_path).resolve()
    meta = json.loads(path.read_text(encoding='utf-8-sig'))
    require(meta['status'] == 'passed' and type(meta['exit_code']) is int and meta['exit_code'] == 0 and
            meta['runnable'] is True and meta['flash_allowed'] is True and
            (meta['board'], meta['feature'], meta['chip'], meta['target'], meta['mode']) ==
            ('f411-nucleo', 'board-f411-nucleo', 'STM32F411RETx', 'thumbv7em-none-eabihf', 'uart-deadline-probe') and
            meta['profile'] in ('debug', 'release') and meta['uart_deadline_case'] in CASES and
            meta['mpu_case'] is None and meta['timing_case'] is None and meta['timing_verified'] is False,
            'explicit passed native UART build receipt')
    require(Path(meta['snapshot']).resolve() == path.parent / 'CortexOS.elf' and
            Path(meta['output_dir']).resolve() == path.parent, 'owned archived image')
    manifest = path.parent / 'source_hashes.json'
    inputs = {p.relative_to(root).as_posix(): sha(p.read_bytes()) for p in (path, manifest)}; seen = set()
    for row in json.loads(manifest.read_text(encoding='utf-8-sig')):
        name = row['path']; require(type(name) is str and not Path(name).is_absolute() and '..' not in Path(name).parts, 'source path')
        p = (root / name).resolve(); name = p.relative_to(root).as_posix()
        require(name.casefold() not in seen and sha(p.read_bytes()) == row['sha256'], 'source changed/duplicate: ' + name)
        inputs[name] = row['sha256']; seen.add(name.casefold())
    require(seen == {n.casefold() for n in expected_sources(root)}, 'complete native UART source inventory')
    elf = path.parent / 'CortexOS.elf'; data = elf.read_bytes()
    require(sha(data) == meta['firmware_sha256'], 'ELF hash mismatch')
    inputs[elf.relative_to(root).as_posix()] = sha(data)
    for name in ('scripts/lib/context_save_gate.py','scripts/lib/uart_deadline_probe_image.py',
                 'scripts/lib/app_isolation_image.py','scripts/lib/app_isolation_observation.py',
                 'scripts/lib/timing_calibration.py'):
        inputs[name] = sha((root/name).read_bytes())
    return dict(schema=1, fixture_protocol='f411-uart-deadline-v1', profile=meta['profile'],
                inspection=audit(data, CASES.index(meta['uart_deadline_case']) + 1),
                firmware_sha256=sha(data), inputs=inputs, hardware_access=False, physical_verified=False, complete_goal=False)
