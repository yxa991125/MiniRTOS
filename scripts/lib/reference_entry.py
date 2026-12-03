"""Fixed ordinary-image first-entry plans and bounded OpenOCD capture decoding."""
import io
import json
from pathlib import Path
import re
import struct

from elftools.elf.elffile import ELFFile
import app_isolation_image as typed
from app_isolation_observation import expected_sources
from reference_resources import geometry, number
from timing_calibration import require, uint
from timing_calibration_image import sha

PROTOCOL = 'ordinary-reference-first-entry-v2'
LAYOUT_FILE = 'runs/mpu-n02-guard-init/20261101-v1/layout.json'
LAYOUT_HASH = '6FE82650104E941BDB4A73AE4BA21BE980460F799A10EF3A939451EDF9B545C3'
IMAGES = {
    'D9A7E8AF1ECE61F555891CB754C600B34269CC034A1D4AFD7A6D58B6311599C9': 'debug',
    'CFFDF5D4F34302DEDF7373BED67253716CC53C1620BFFE857D023615B2B4B2B2': 'release',
}
STATE_SEED = 0xA5A5A5A5
GUARD_SEED = 0x47554152
REGISTERS = ('pc', 'msp', 'psp', 'control', 'xPSR', 'basepri', 'primask', 'faultmask', 'r0', 'lr')
TYPES = ('CommandPrivate', 'RxPrivate', 'TxPrivate', 'HealthPrivate')
SIZES = (908, 276, 516, 624)
ENTRIES = {'debug': (0x0801A4F1, 0x0801A397, 0x0801A40D, 0x0801A47B),
           'release': (0x08002367, 0x0800225B, 0x080022B9, 0x0800230B)}


def prepare(meta_path, root):
    root, meta_path = Path(root).resolve(), Path(meta_path).resolve()
    inputs = {}

    def bind(path, expected=None):
        path = Path(path).resolve()
        name = path.relative_to(root).as_posix()
        raw = path.read_bytes()
        digest = sha(raw)
        require(expected is None or digest == expected.upper(), 'input changed: '+name)
        inputs[name] = digest
        return raw

    meta = json.loads(bind(meta_path).decode('utf-8-sig'))
    folder = meta_path.parent
    require(meta['status'] == 'passed' and type(meta['exit_code']) is int and meta['exit_code'] == 0
            and meta['runnable'] is True and meta['flash_allowed'] is True, 'passed runnable receipt required')
    require((meta['board'], meta['feature'], meta['chip'], meta['target'], meta['mode']) ==
            ('f411-nucleo', 'board-f411-nucleo', 'STM32F411RETx', 'thumbv7em-none-eabihf', 'protected-reference'),
            'ordinary F411 reference receipt required')
    require(all(meta[k] is None for k in ('timing_stage', 'mpu_case', 'timing_case', 'app_actor', 'fault_case'))
            and meta['timing_verified'] is False, 'no dedicated fixture or timing profile permitted')
    require(Path(meta['output_dir']).resolve() == folder
            and Path(meta['snapshot']).resolve() == folder/'CortexOS.elf', 'receipt must own archived ELF')
    data = bind(folder/'CortexOS.elf', meta['firmware_sha256'])
    digest = sha(data)
    require(IMAGES.get(digest) == meta['profile'], 'only the reviewed ordinary candidates are permitted')
    manifest = json.loads(bind(folder/'source_hashes.json').decode('utf-8-sig'))
    require(type(manifest) is list and manifest, 'source inventory required')
    seen = set()
    for row in manifest:
        name = row['path']
        require(type(name) is str and name and not Path(name).is_absolute()
                and '..' not in Path(name).parts, 'invalid source path')
        normalized = (root/name).resolve().relative_to(root).as_posix()
        require(normalized.casefold() not in seen, 'duplicate source path')
        seen.add(normalized.casefold())
        bind(root/name, row['sha256'])
    ordinary_sources = {p.casefold() for p in expected_sources(root)
                        if not p.startswith('tests/fixtures/app_isolation_probe/')}
    require(seen == ordinary_sources, 'incomplete formal source manifest')
    # This also checks the actual ordinary identity and linker MSP/PSP geometry.
    geometry(data)
    layout = json.loads(bind(root/LAYOUT_FILE, LAYOUT_HASH).decode('utf-8-sig'))
    profiles = [r for r in layout['profiles'] if r['profile'] == meta['profile'] and r['elf_sha256'] == digest]
    require(len(profiles) == 1, 'unique audited layout required')
    elf = ELFFile(io.BytesIO(data))
    symbols = list(elf.get_section_by_name('.symtab').iter_symbols())
    dies = [d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
            if d.tag == 'DW_TAG_structure_type' and 'DW_AT_name' in d.attributes]
    rows = []
    for index, role in enumerate(typed.ACTORS[:4]):
        audited = profiles[0]['rows'][index]
        arena, size, stack, stack_size = typed.LAYOUT[index]
        require(audited['role'] == role and audited['state_type'] == TYPES[index]
                and audited['state_bytes'] == SIZES[index] and audited['zero_valid_fields']['zero_valid'] is True
                and (audited['arena_address'], audited['arena_bytes'], audited['guard_address'],
                     audited['guard_bytes'], audited['state_address'], audited['usable_stack_address'],
                     audited['usable_stack_bytes']) == (arena, size, stack, 32, arena+8, stack+32, stack_size-32),
                'audited ordinary layout differs')
        matches = [d for d in dies if d.attributes['DW_AT_name'].value == TYPES[index].encode()]
        require(matches and all(typed.type_bytes(d) == SIZES[index] for d in matches), 'actual DWARF state size differs')
        matches = [s for s in symbols if f'13reference_app{len(role)}{role}17h' in s.name]
        require(len(matches) == 1, 'unique real ordinary entry required: '+role)
        symbol = matches[0]
        entry, count = symbol['st_value'], symbol['st_size']
        require(symbol['st_info']['type'] == 'STT_FUNC' and entry & 1 and count > 0, 'invalid ordinary entry symbol')
        typed.bytes_at(elf, entry & ~1, count, execute=True)
        rows.append(dict(role=role, entry=entry, breakpoint_pc=entry & ~1, symbol=symbol.name,
                         arena=arena, state=arena+8, state_bytes=SIZES[index],
                         stack_start=stack+32, stack_end=stack+stack_size, guard=stack, guard_bytes=32))
    sp, pc = struct.unpack('<2I', typed.bytes_at(elf, 0x08000000, 8))
    require(sp == 0x20020000 and pc & 1, 'ordinary reset vectors differ')
    typed.bytes_at(elf, pc & ~1, 2, execute=True)
    for name in ('scripts/lib/reference_entry.py', 'scripts/lib/reference_entry_hil.py',
                 'scripts/lib/reference_resources.py', 'scripts/lib/app_isolation_image.py',
                 'scripts/lib/app_isolation_observation.py'):
        bind(root/name)
    return dict(schema=2, fixture_protocol=PROTOCOL, profile=meta['profile'], firmware_sha256=digest,
                inputs=inputs, entries=rows, reset_sp=sp, reset_pc=pc, debugger_interference=True,
                initialization_challenge=dict(state_word=STATE_SEED, guard_word=GUARD_SEED, guard_words=8),
                timing_performance_accepted=False, full_resource_accepted=False, complete_goal=False)


def validate_plan(plan):
    require(plan['fixture_protocol'] == PROTOCOL and IMAGES.get(plan['firmware_sha256']) == plan['profile'],
            'reviewed first-entry plan required')
    require(plan['schema'] == 2 and plan['initialization_challenge'] ==
            dict(state_word=STATE_SEED, guard_word=GUARD_SEED, guard_words=8), 'fixed initialization challenge required')
    require(plan['reset_sp'] == 0x20020000 and plan['reset_pc'] == 0x08000199, 'invalid reset vectors')
    require(len(plan['entries']) == 4, 'four real entries required')
    for index, row in enumerate(plan['entries']):
        arena, _, stack, count = typed.LAYOUT[index]
        require(row['role'] == typed.ACTORS[index] and row['arena'] == arena and row['state'] == arena+8
                and row['state_bytes'] == SIZES[index] and row['stack_start'] == stack+32
                and row['stack_end'] == stack+count and row['guard'] == stack and row['guard_bytes'] == 32,
                'fixed state/stack range differs')
        entry = uint(row['entry'])
        require(entry == ENTRIES[plan['profile']][index] and row['breakpoint_pc'] == entry & ~1,
                'invalid breakpoint address')
    require(len({r['entry'] for r in plan['entries']}) == 4, 'entry alias not permitted')


def command(plan):
    validate_plan(plan)
    rows = ' '.join('{%s %d %d %d %d %d %d %d %d}' % (r['role'], r['breakpoint_pc'], r['arena'], r['state'],
                    r['state_bytes'], r['stack_start'], r['stack_end'], r['guard'], r['guard_bytes'])
                    for r in plan['entries'])
    return ('set en_rows {%s}\nset en_reset_pc %d\nset en_reset_sp %d\n' %
            (rows, plan['reset_pc'] & ~1, plan['reset_sp'])) + r'''
set en_owned 0
set en_pending {}
set en_ok [catch {
    set en_freeze [lindex [read_memory 0xE0042008 32 1] 0]
    set en_debug [lindex [read_memory 0xE0042004 32 1] 0]
    set en_fpb [lindex [read_memory 0xE0002000 32 1] 0]
    set en_comps [read_memory 0xE0002008 32 6]
    set en_before [lindex [read_memory 0xE000EDF0 32 1] 0]
    if {$en_freeze != 0 || $en_debug != 0 || ($en_before & 0x20000) != 0} {error {Existing debug/freeze/halt; ownership refused}}
    if {($en_fpb >> 28) != 0 || (($en_fpb >> 4) & 15) != 6 || (($en_fpb >> 12) & 7) != 0 || [llength $en_comps] != 6} {
        error {Unsupported FPB geometry}
    }
    foreach en_word $en_comps {if {$en_word != 0} {error {Preexisting comparator}}}
    echo [format "N02_FPB_ORIGINAL=%08X" $en_fpb]
    echo N02_OWNED=1
    set en_owned 1
    mww 0xE0042008 0x1800
    reset halt
    wait_halt 1000
    set en_vectors [get_reg -force {pc msp}]
    if {([dict get $en_vectors pc] & 0xfffffffe) != $en_reset_pc || [dict get $en_vectors msp] != $en_reset_sp} {
        error {Not halted at actual reset vector}
    }
    echo "N02_RESET=$en_vectors"
    set en_reset_debug [lindex [read_memory 0xE0042004 32 1] 0]
    if {($en_reset_debug & 0xfffffff8) != 0} {error {Unexpected reset debug configuration}}
    mww 0xE0042004 0
    mww 0xE0042008 0x1800
    if {[lindex [read_memory 0xE0042004 32 1] 0] != 0 || [lindex [read_memory 0xE0042008 32 1] 0] != 0x1800} {
        error {Capture debug configuration differs}
    }
    foreach en_row $en_rows {
        set en_role [lindex $en_row 0]
        set en_guard [lindex $en_row 7]
        mww $en_guard 0x47554152 8
        set en_words [read_memory $en_guard 32 8]
        if {[llength $en_words] != 8} {error {Incomplete guard seed readback}}
        foreach en_word $en_words {if {$en_word != 0x47554152} {error {Guard seed readback differs}}}
        echo "N02_SEED_GUARD_$en_role=$en_words"
        set en_start [lindex $en_row 3]
        set en_end [expr {$en_start+[lindex $en_row 4]}]
        for {set en_at $en_start} {$en_at < $en_end} {incr en_at 256} {
            set en_count [expr {($en_end-$en_at)/4}]
            if {$en_count > 64} {set en_count 64}
            mww $en_at 0xA5A5A5A5 $en_count
            set en_words [read_memory $en_at 32 $en_count]
            if {[llength $en_words] != $en_count} {error {Incomplete private seed readback}}
            foreach en_word $en_words {if {$en_word != 0xA5A5A5A5} {error {Private seed readback differs}}}
            echo [format "N02_SEED_STATE_%s_%08X=%s" $en_role $en_at $en_words]
        }
    }
    set en_expected {}
    foreach en_row $en_rows {
        set en_pc [lindex $en_row 1]
        lappend en_pending $en_pc
        bp $en_pc 2 hw
        lappend en_expected [expr {($en_pc & 0x1ffffffc) | 1 | (($en_pc & 2) ? 0x80000000 : 0x40000000)}]
    }
    set en_armed [read_memory 0xE0002008 32 6]
    set en_normalized {}
    foreach en_word $en_armed {lappend en_normalized [expr {$en_word+0}]}
    if {[llength $en_armed] != 6 || [lsort -integer $en_normalized] != [lsort -integer [concat $en_expected {0 0}]] ||
        ([lindex [read_memory 0xE0002000 32 1] 0] & 1) == 0} {error {Four unique hardware breakpoints not armed}}
    echo "N02_ARMED=$en_armed"
    resume
    set en_seen {}
    for {set en_i 0} {$en_i < 4} {incr en_i} {
        wait_halt 10000
        set en_regs [get_reg -force {pc msp psp control xPSR basepri primask faultmask r0 lr}]
        set en_hit [lindex [read_memory 0xE000EDF0 32 1] 0]
        set en_dfsr [lindex [read_memory 0xE000ED30 32 1] 0]
        if {($en_hit & 0x20000) == 0 || ($en_dfsr & 2) == 0} {error {Not a hardware breakpoint halt}}
        set en_match {}
        foreach en_row $en_rows {if {[lindex $en_row 1] == ([dict get $en_regs pc] & 0xfffffffe)} {set en_match $en_row}}
        if {$en_match == {}} {error {Unexpected entry PC}}
        set en_role [lindex $en_match 0]
        if {[lsearch -exact $en_seen $en_role] >= 0} {error {Repeated entry}}
        lappend en_seen $en_role
        echo "N02_REG_$en_role=$en_regs"
        set en_status [list $en_hit $en_dfsr {*}[read_memory 0xE000ED04 32 1] {*}[read_memory 0xE000ED28 32 2] {*}[read_memory 0xE000ED90 32 2]]
        echo "N02_STATUS_$en_role=$en_status"
        set en_arena [lindex $en_match 2]
        set en_start [lindex $en_match 3]
        set en_end [expr {$en_start+[lindex $en_match 4]}]
        set en_psp [dict get $en_regs psp]
        set en_msp [dict get $en_regs msp]
        if {[dict get $en_regs control] != 3 || ([dict get $en_regs xPSR] & 0x1ff) != 0 ||
            ([dict get $en_regs xPSR] & 0x1000000) == 0 || [dict get $en_regs basepri] != 0 ||
            [dict get $en_regs primask] != 0 || [dict get $en_regs faultmask] != 0} {error {Entry permissions differ}}
        if {($en_psp & 7) != 0 || $en_psp <= [lindex $en_match 5] || $en_psp > [lindex $en_match 6] ||
            ($en_msp & 7) != 0 || $en_msp <= 0x2001e000 || $en_msp > 0x20020000} {error {Entry stack outside assigned range}}
        if {[llength $en_status] != 7 || ([lindex $en_status 2] & 0x1ff) != 0 || [lindex $en_status 3] != 0 ||
            [lindex $en_status 4] != 0 || [lindex $en_status 5] != 0x800 || [lindex $en_status 6] != 5} {error {Entry fault/MPU state differs}}
        if {[dict get $en_regs r0] != $en_start} {error {Actual state pointer outside fixed state}}
        set en_header [read_memory $en_arena 32 2]
        echo "N02_HEADER_$en_role=$en_header"
        if {[llength $en_header] != 2 || [lindex $en_header 0] != ([lindex $en_match 1] | 1) ||
            [lindex $en_header 1] != $en_start} {error {Bootstrap header differs}}
        set en_guard [read_memory [lindex $en_match 7] 32 8]
        echo "N02_GUARD_$en_role=$en_guard"
        if {[llength $en_guard] != 8} {error {Incomplete initialized guard}}
        foreach en_word $en_guard {if {$en_word != 0x47554152} {error {Initialization overwrote guard}}}
        for {set en_at $en_start} {$en_at < $en_end} {incr en_at 256} {
            set en_count [expr {($en_end-$en_at)/4}]
            if {$en_count > 64} {set en_count 64}
            set en_words [read_memory $en_at 32 $en_count]
            if {[llength $en_words] != $en_count} {error {Incomplete state chunk}}
            echo [format "N02_STATE_%s_%08X=%s" $en_role $en_at $en_words]
            foreach en_word $en_words {if {$en_word != 0} {error {Private state not zero at first entry}}}
        }
        set en_after [get_reg -force {pc msp psp control xPSR basepri primask faultmask r0 lr}]
        echo "N02_AFTER_$en_role=$en_after"
        foreach en_key {pc msp psp control xPSR basepri primask faultmask r0 lr} {
            if {[dict get $en_regs $en_key] != [dict get $en_after $en_key]} {error {Registers changed while halted}}
        }
        rbp [lindex $en_match 1]
        set en_pending [lreplace $en_pending [lsearch -exact $en_pending [lindex $en_match 1]] [lsearch -exact $en_pending [lindex $en_match 1]]]
        resume
    }
} en_failure]
set en_cleanup [catch {
    if {!$en_owned} {error {No debug ownership}}
    foreach en_pc $en_pending {
        set en_expected [expr {($en_pc & 0x1ffffffc) | 1 | (($en_pc & 2) ? 0x80000000 : 0x40000000)}]
        set en_present 0
        foreach en_word [read_memory 0xE0002008 32 6] {if {$en_word == $en_expected} {set en_present 1}}
        if {$en_present} {catch {rbp $en_pc}}
    }
    set en_comps [read_memory 0xE0002008 32 6]
    if {[llength $en_comps] != 6} {error {Incomplete cleanup read}}
    foreach en_word $en_comps {if {$en_word != 0} {error {Comparator not removed}}}
    mww 0xE0002000 [expr {($en_fpb & 1) | 2}]
    mww 0xE0042004 0
    mww 0xE0042008 0
    if {([lindex [read_memory 0xE0002000 32 1] 0] & 1) != ($en_fpb & 1) ||
        [lindex [read_memory 0xE0042004 32 1] 0] != 0 || [lindex [read_memory 0xE0042008 32 1] 0] != 0} {error {Debug restore failed}}
    if {([lindex [read_memory 0xE000EDF0 32 1] 0] & 0x20000) != 0} {resume}
    if {([lindex [read_memory 0xE000EDF0 32 1] 0] & 0x20000) != 0} {error {CPU remains halted}}
} en_cleanup_error]
if {$en_cleanup} {echo "N02_CLEANUP=unverified"} else {echo N02_CLEANUP=restored-resumed}
if {$en_ok} {echo "N02_ERROR=$en_failure"}
if {$en_cleanup} {echo "N02_CLEANUP_ERROR=$en_cleanup_error"}
if {$en_ok || $en_cleanup} {error {First-entry capture failed}}
echo N02_COMPLETE=1
shutdown
'''


def parse(text, plan):
    validate_plan(plan)
    require(type(text) is str and len(text) < 262144 and not re.search(r'(?im)^Error:', text),
            'invalid/error first-entry transcript')
    lines = [line for line in text.splitlines() if line.startswith('N02_')]
    values = {}
    for line in lines:
        label, value = line.split('=', 1)
        require(label not in values, 'duplicate first-entry record')
        values[label] = value
    positions = {line.split('=', 1)[0]: index for index, line in enumerate(lines)}
    seed_labels = [label for label in positions if label.startswith('N02_SEED_')]
    require('N02_RESET' in positions and 'N02_ARMED' in positions and seed_labels
            and all(positions['N02_RESET'] < positions[label] < positions['N02_ARMED'] for label in seed_labels)
            and all(positions['N02_ARMED'] < index for label, index in positions.items() if label.startswith('N02_REG_')),
            'seed evidence must precede armed task entries and follow verified reset')

    def pop(label):
        require(label in values, 'missing first-entry record: '+label)
        return values.pop(label)

    def words(label):
        return [number(v) for v in pop(label).split()]

    def regs(label, keys):
        tokens = pop(label).split()
        require(len(tokens) == 2*len(keys) and set(tokens[::2]) == set(keys), 'invalid register set')
        return {k:number(v) for k, v in zip(tokens[::2], tokens[1::2])}

    require(pop('N02_OWNED') == '1' and pop('N02_COMPLETE') == '1'
            and pop('N02_CLEANUP') == 'restored-resumed', 'capture or cleanup incomplete')
    fpb = pop('N02_FPB_ORIGINAL')
    require(re.fullmatch('[0-9A-F]{8}', fpb) is not None, 'invalid original FPB')
    fpb = int(fpb, 16)
    require(fpb >> 28 == 0 and (fpb >> 4) & 15 == 6 and (fpb >> 12) & 7 == 0, 'unsupported original FPB')
    vectors = regs('N02_RESET', ('pc', 'msp'))
    require(vectors == dict(pc=plan['reset_pc'] & ~1, msp=plan['reset_sp']), 'reset vector mismatch')
    expected = [(r['breakpoint_pc'] & 0x1ffffffc) | 1 |
                (0x80000000 if r['breakpoint_pc'] & 2 else 0x40000000) for r in plan['entries']]
    require(sorted(words('N02_ARMED')) == sorted(expected+[0, 0]), 'armed comparator mismatch')
    observations = []
    for row in plan['entries']:
        role = row['role']
        require(words('N02_SEED_GUARD_'+role) == [GUARD_SEED]*8, 'guard was not seeded before startup')
        for offset in range(0, row['state_bytes'], 256):
            count = min(256, row['state_bytes']-offset)//4
            require(words('N02_SEED_STATE_%s_%08X' % (role, row['state']+offset)) == [STATE_SEED]*count,
                    'private state was not seeded before startup')
        registers = regs('N02_REG_'+role, REGISTERS)
        require(registers == regs('N02_AFTER_'+role, REGISTERS), 'registers changed during state read')
        require(registers['pc'] == row['breakpoint_pc'] and registers['r0'] == row['state'], 'entry/state mismatch')
        require(registers['control'] == 3 and registers['xPSR'] & 0x1ff == 0 and registers['xPSR'] & (1 << 24)
                and all(registers[k] == 0 for k in ('basepri', 'primask', 'faultmask')), 'not an unmasked unprivileged Thread')
        require(registers['psp'] % 8 == 0 and row['stack_start'] < registers['psp'] <= row['stack_end']
                and registers['msp'] % 8 == 0 and 0x2001e000 < registers['msp'] <= 0x20020000,
                'entry stack outside assigned range')
        status = words('N02_STATUS_'+role)
        require(len(status) == 7 and status[0] & 0x20000 and status[1] & 2 and status[2] & 0x1ff == 0
                and status[3:] == [0, 0, 8 << 8, 5], 'halt/fault/MPU state differs')
        require(words('N02_HEADER_'+role) == [row['entry'], row['state']], 'bootstrap header differs')
        require(words('N02_GUARD_'+role) == [GUARD_SEED]*8, 'initialization overwrote guard')
        state = bytearray()
        for offset in range(0, row['state_bytes'], 256):
            count = min(256, row['state_bytes']-offset)//4
            chunk = words('N02_STATE_%s_%08X' % (role, row['state']+offset))
            require(len(chunk) == count, 'state chunk length differs')
            state.extend(struct.pack('<%dI' % count, *chunk))
        require(not any(state), 'private state not zero at first ordinary entry')
        observations.append(dict(role=role, registers=registers, state_bytes=len(state),
                                 state_sha256=sha(state), zero_initialized=True,
                                 private_nonzero_seed_verified=True, guard_seed_preserved=True))
    require(not values, 'unknown first-entry records')
    return dict(protocol=PROTOCOL, profile=plan['profile'], elf_sha256=plan['firmware_sha256'],
                entries=observations, debugger_interference=True, cpu_resumed=True,
                initialization_challenge_verified=True,
                debug_state_restored=True, performance_sample=False,
                full_resource_accepted=False, complete_goal=False)
