"""Fixed ordinary F411 CTS transaction generator; transport belongs to formal HIL."""
from pathlib import Path
import io
import re

from capstone import Cs, CS_ARCH_ARM, CS_MODE_THUMB, CS_MODE_MCLASS
from capstone.arm import ARM_OP_IMM
from elftools.elf.elffile import ELFFile

import reference_cts as c

ROOT = Path(__file__).resolve().parents[2]
TICKS = 0x20006e64
IDLE_SITE = 0x080140ee
IDLE_COMPARATOR = (IDLE_SITE & 0x1ffffffc) | 0x80000001
IDLE_SITES = {c.ELF_SHA256: IDLE_SITE,
    'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69': 0x08013fe6,
    'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303': 0x08014308}
REGISTERS = dict(moder=0x40020000, otyper=0x40020004, pupdr=0x4002000c,
    afrl=0x40020020, lckr=0x4002001c, exti_imr=0x40013c00, exti_emr=0x40013c04,
    exti_rtsr=0x40013c08, exti_ftsr=0x40013c0c, cr1=0x4000440c, cr2=0x40004410,
    cr3=0x40004414, sr=0x40004400)
DEBUG = dict(dhcsr=0xe000edf0, freeze=0xe0042008, fpb=0xe0002000,
             cfsr=0xe000ed28, hfsr=0xe000ed2c)
PRELUDE = r'''
proc cts_read {address count} {
    set words [read_memory $address 32 $count]
    if {[llength $words] != $count} {error {Incomplete fixed read}}
    foreach word $words {
        if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $word] || $word < 0 || $word > 0xFFFFFFFF} {
            error {Invalid fixed word}
        }
    }
    return $words
}
proc cts_word {address} {return [lindex [cts_read $address 1] 0]}
'''


def query_script():
    lines = [PRELUDE, 'set cts_query "CTS_QUERY_BEGIN\\n"']
    for name, address in DEBUG.items():
        lines.append('append cts_query "CTS_DEBUG_%s=[cts_word 0x%08X]\\n"' % (name, address))
    lines.append('append cts_query "CTS_COMPARATORS=[cts_read 0xE0002008 6]\\n"')
    for name, address in REGISTERS.items():
        lines.append('append cts_query "CTS_QUERY_%s=[cts_word 0x%08X]\\n"' % (name, address))
    lines += ['append cts_query "CTS_QUERY_END\\n"', 'set cts_query']
    return '\n'.join(lines).replace('\\n', '\n')


def number(token):
    c.require(type(token) is str and re.fullmatch(r'0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8}', token),
              'canonical numeric word required')
    return c.word(int(token, 16 if token.startswith('0x') else 10))


def idle_geometry(data):
    digest = c.sha(data)
    c.require(digest in IDLE_SITES, 'exact bound ordinary Release required')
    site = IDLE_SITES[digest]
    elf = ELFFile(io.BytesIO(data))
    symbols = list(elf.get_section_by_name('.symtab').iter_symbols())
    idle = [s for s in symbols if '9scheduler9idle_task' in s.name and s['st_info']['type'] == 'STT_FUNC']
    wfi = [s for s in symbols if s.name == '__wfi' and s['st_info']['type'] == 'STT_FUNC']
    c.require(len(idle) == len(wfi) == 1 and idle[0]['st_size'] == 32 and wfi[0]['st_size'] == 4,
              'native Idle/WFI functions differ')
    def code(symbol):
        section = elf.get_section(symbol['st_shndx'])
        c.require(section['sh_flags'] & 7 == 6, 'executable Flash function required')
        start = (symbol['st_value'] & ~1)-section['sh_addr']
        return section.data()[start:start+symbol['st_size']]
    c.require(code(wfi[0]) == b'\x30\xbf\x70\x47', 'actual shared WFI wrapper differs')
    decoder = Cs(CS_ARCH_ARM, CS_MODE_THUMB | CS_MODE_MCLASS)
    decoder.detail = True
    instructions = list(decoder.disasm(code(idle[0]), idle[0]['st_value'] & ~1))
    sites = [i for i in instructions if i.mnemonic == 'bl' and len(i.operands) == 1
             and i.operands[0].type == ARM_OP_IMM and i.operands[0].imm == wfi[0]['st_value'] & ~1]
    c.require(sum(i.size for i in instructions) == 32 and len(sites) == 1 and sites[0].address == site,
              'unique actual Idle-specific callsite required')
    return dict(elf_sha256=digest, pc=site, comparator=(site & 0x1ffffffc) | (0x80000001 if site & 2 else 0x40000001),
                shared_wfi_pc=wfi[0]['st_value'] & ~1, bytes=bytes(sites[0].bytes).hex(), wait_ms=1000)


def parse_query(text):
    c.require(type(text) is str and len(text) < 4096, 'bounded query required')
    labels = [*('CTS_DEBUG_'+n for n in DEBUG), 'CTS_COMPARATORS', *('CTS_QUERY_'+n for n in REGISTERS)]
    lines = text.splitlines()
    c.require(len(lines) == len(labels)+2 and lines[0] == 'CTS_QUERY_BEGIN'
              and lines[-1] == 'CTS_QUERY_END', 'complete unique query required')
    result = {}
    for label, line in zip(labels, lines[1:-1]):
        c.require(line.startswith(label+'='), 'query missing/reordered/duplicated')
        tokens = line[len(label)+1:].split(' ')
        c.require(len(tokens) == (6 if label == 'CTS_COMPARATORS' else 1), 'query width differs')
        result[label] = [number(t) for t in tokens]
    query = dict(registers={n: result['CTS_QUERY_'+n][0] for n in REGISTERS},
                 debug={n: result['CTS_DEBUG_'+n][0] for n in DEBUG}, comparators=result['CTS_COMPARATORS'])
    validate_query(query)
    return query


def validate_query(query):
    c.require(type(query) is dict and set(query) == {'registers', 'debug', 'comparators'}, 'fixed query shape required')
    c.register_receipt(query['registers'], '0'*32, c.ELF_SHA256)
    debug = query['debug']
    c.require(type(debug) is dict and set(debug) == set(DEBUG), 'fixed debug set required')
    for value in debug.values():
        c.word(value)
    c.require(debug['dhcsr'] & ((1 << 17) | (1 << 19) | (1 << 25)) == 0
              and debug['freeze'] == debug['cfsr'] == debug['hfsr'] == 0,
              'preexisting halt/freeze/reset/fault')
    fpb = debug['fpb']
    c.require(fpb >> 28 == 0 and (fpb >> 4) & 15 == 6 and (fpb >> 12) & 7 == 0
              and type(query['comparators']) is list and len(query['comparators']) == 6
              and all(type(v) is int and v == 0 for v in query['comparators']), 'FPB not exclusively empty')


def owner_text(query, token):
    validate_query(query)
    receipt = c.register_receipt(query['registers'], token, c.ELF_SHA256)
    words = [receipt['original'][n] for n in REGISTERS]+[query['debug'][n] for n in DEBUG]
    return 'reference-cts-owned-v2|'+token+'|'+'|'.join('%08X' % v for v in words)


def _common(query, token, owner_path, elf_sha256=c.ELF_SHA256):
    c.require(elf_sha256 in IDLE_SITES, 'bound CTS cleanup image required')
    site = IDLE_SITES[elf_sha256]
    text = owner_text(query, token)
    path = Path(owner_path).resolve()
    c.require(path.is_relative_to(ROOT/'runs') and path.name == 'cts.owned'
              and not any(ch in path.as_posix() for ch in '{}\r\n\x00'), 'fixed run owner path required')
    receipt = c.register_receipt(query['registers'], token, c.ELF_SHA256)
    lines = [PRELUDE, 'set cts_owner_path {%s}' % path.as_posix(), 'set cts_owner_text {%s}' % text]
    for table, values in (('cts_original', query['registers']), ('cts_target', receipt['target']),
                           ('cts_addresses', REGISTERS)):
        lines.append('array set %s {%s}' % (table, ' '.join('%s 0x%08X' % (n, v) for n, v in values.items())))
    lines.append('set cts_original_fpb 0x%08X' % query['debug']['fpb'])
    lines.append('set cts_site 0x%08X\nset cts_comparator 0x%08X' %
                 (site, (site & 0x1ffffffc) | (0x80000001 if site & 2 else 0x40000001)))
    return '\n'.join(lines)+r'''
proc cts_debug_owned {} {
    global cts_original_fpb cts_comparator
    set fpb [cts_word 0xE0002000]
    if {$fpb != $cts_original_fpb && $fpb != ($cts_original_fpb | 1)} {error {Foreign FPB control}}
    set count 0
    set index 0
    foreach word [cts_read 0xE0002008 6] {
        if {$index == 0 && $word == $cts_comparator} {incr count} elseif {$word != 0} {error {Foreign FPB comparator}}
        incr index
    }
    if {$count > 1} {error {Duplicate owned FPB comparator}}
    set freeze [cts_word 0xE0042008]
    if {$freeze != 0 && $freeze != 0x1800} {error {Foreign freeze state}}
    return $count
}
proc cts_file_owned {} {
    global cts_owner_path cts_owner_text
    set file [open $cts_owner_path r]
    set content [read $file]
    close $file
    if {$content ne "$cts_owner_text\n"} {error {Foreign owner receipt}}
}
proc cts_config_owned {} {
    global cts_original cts_target cts_addresses
    foreach name {moder pupdr afrl cr3} {
        set value [cts_word $cts_addresses($name)]
        if {$value != $cts_original($name) && $value != $cts_target($name)} {error {Foreign GPIO/CTS state}}
    }
    foreach name {otyper lckr exti_imr exti_emr exti_rtsr exti_ftsr cr1 cr2} {
        set value [cts_word $cts_addresses($name)]
        set expected $cts_original($name)
        if {$name eq "cr1"} {set value [expr {$value & ~0x80}]; set expected [expr {$expected & ~0x80}]}
        if {$value != $expected} {error {Foreign configuration state}}
    }
}
proc cts_remove_breakpoint {} {
    global cts_original_fpb
    if {[cts_debug_owned] == 1} {mww 0xE0002008 0}
    if {[cts_debug_owned] != 0} {error {Owned breakpoint not removed}}
    mww 0xE0002000 [expr {($cts_original_fpb & 1) | 2}]
    if {[cts_word 0xE0002000] != $cts_original_fpb} {error {FPB enable not restored}}
}
proc cts_acquire {} {
    global cts_site cts_comparator
    if {[cts_debug_owned] != 0} {error {Acquisition requires an empty FPB}}
    mww 0xE0002008 $cts_comparator
    mww 0xE0002000 3
    if {[cts_debug_owned] != 1 || ([cts_word 0xE0002000] & 1) == 0} {error {Idle breakpoint not installed}}
    wait_halt 1000
    set regs [get_reg -force {pc}]
    if {[llength $regs] != 2 || ![dict exists $regs pc]} {error {Missing capture PC}}
    set pc [dict get $regs pc]
    if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $pc] || $pc != $cts_site} {
        error {Idle breakpoint PC differs}
    }
    cts_remove_breakpoint
    return $pc
}
proc cts_leave {} {
    global cts_original_fpb
    if {[cts_debug_owned] != 0 || [cts_word 0xE0002000] != $cts_original_fpb} {error {FPB not restored before resume}}
    mww 0xE0042008 0
    if {[cts_word 0xE0042008] != 0} {error {Freeze restore failed}}
    if {([cts_word 0xE000EDF0] & 0x20000) != 0} {resume}
    if {([cts_word 0xE000EDF0] & 0x20000) != 0} {error {CPU remains halted}}
}
proc cts_cleanup {} {
    global cts_original cts_target cts_addresses
    cts_file_owned
    cts_debug_owned
    cts_config_owned
    mww 0xE0042008 0x1800
    if {[cts_word 0xE0042008] != 0x1800} {error {Cleanup freeze failed}}
    if {([cts_word 0xE000EDF0] & 0x20000) == 0} {halt; wait_halt 1000}
    cts_config_owned
    cts_remove_breakpoint
    foreach name {cr3 sr moder pupdr afrl} {
        set value [expr {$name eq "sr" ? 0x160 : $cts_original($name)}]
        mww $cts_addresses($name) $value
        if {$name ne "sr" && [cts_word $cts_addresses($name)] != $value} {error {Register restore failed}}
    }
    if {([cts_word 0x40004400] & 0x200) != 0} {error {CTS flag not cleared}}
    cts_leave
}
'''


def arm_script(query, token, owner_path, layout):
    script = _common(query, token, owner_path, layout['elf_sha256'])
    return script+r'''
set cts_owned 0
set cts_result ""
set cts_failed [catch {
    if {[cts_debug_owned] != 0 || [cts_word 0xE0002000] != $cts_original_fpb} {error {Preexisting FPB state}}
    if {[cts_word 0xE0042008] != 0 || ([cts_word 0xE000EDF0] & 0x20A0000) != 0} {
        error {CPU/freeze no longer unowned and running}
    }
    foreach name [array names cts_addresses] {
        set value [cts_word $cts_addresses($name)]
        if {$name eq "cr1"} {set value [expr {$value & ~0x80}];set expected [expr {$cts_original($name) & ~0x80}]} else {
            set expected $cts_original($name)
        }
        if {$name eq "sr"} {
            if {($value & 0x20F) != 0} {error {Preexisting CTS/error}}
        } elseif {$value != $expected} {error {Configuration changed before ownership}}
    }
    set file [open $cts_owner_path {WRONLY CREAT EXCL}]
    puts $file $cts_owner_text
    close $file
    set cts_owned 1
    mww 0xE0042008 0x1800
    if {[cts_word 0xE0042008] != 0x1800} {error {Freeze not installed}}
    set cts_capture_pc [cts_acquire]
''' + c.snapshot_script(layout)+r'''
    set cts_before $cts_payload
    set cts_tick [cts_word 0x20006E64]
    foreach name {afrl pupdr moder cr3} {
        mww $cts_addresses($name) $cts_target($name)
        if {[cts_word $cts_addresses($name)] != $cts_target($name)} {error {Arm register readback differs}}
    }
    if {([cts_word 0x40020010] & 1) == 0} {error {PA0 CTS input not high}}
    cts_leave
    append cts_result "CTS_PHASE=arm\nCTS_TICK=$cts_tick\nCTS_CAPTURE_PC=$cts_capture_pc\n$cts_before"
    append cts_result "CTS_STATUS=ok\nCTS_CLEANUP=held-running\n"
} cts_error]
if {$cts_failed} {
    append cts_result "CTS_STATUS=failed\nCTS_ERROR=[string map [list "\n" " " "\r" " "] $cts_error]\n"
    if {$cts_owned && ![catch {cts_cleanup} cts_cleanup_error]} {
        append cts_result "CTS_CLEANUP=restored-resumed\n"
    } else {append cts_result "CTS_CLEANUP=unverified-or-not-owned\n"}
}
set cts_result
'''


def finish_script(query, token, owner_path, layout):
    return _common(query, token, owner_path, layout['elf_sha256'])+r'''
set cts_result ""
set cts_failed [catch {
    cts_file_owned
    cts_debug_owned
    cts_config_owned
    if {[cts_word 0xE0042008] != 0 || ([cts_word 0xE000EDF0] & 0x20A0000) != 0} {error {Hold debug state changed}}
    foreach name {moder pupdr afrl cr3} {
        if {[cts_word $cts_addresses($name)] != $cts_target($name)} {error {Hold configuration not installed}}
    }
    mww 0xE0042008 0x1800
    if {[cts_word 0xE0042008] != 0x1800} {error {Freeze not installed}}
    set cts_capture_pc [cts_acquire]
''' + c.snapshot_script(layout)+r'''
    set cts_after $cts_payload
    set cts_tick [cts_word 0x20006E64]
    set cts_status [cts_word 0x40004400]
    set cts_idr [cts_word 0x40020010]
    if {($cts_status & 0x80) != 0 || ($cts_idr & 1) == 0} {error {CTS did not hold a pending UART data register}}
    append cts_result "CTS_PHASE=finish\nCTS_TICK=$cts_tick\nCTS_CAPTURE_PC=$cts_capture_pc\nCTS_SR=$cts_status\nCTS_IDR=$cts_idr\n$cts_after"
} cts_error]
set cts_cleanup_failed [catch {cts_cleanup} cts_cleanup_error]
if {$cts_failed || $cts_cleanup_failed} {
    append cts_result "CTS_STATUS=failed\nCTS_ERROR=[string map [list "\n" " " "\r" " "] "$cts_error;$cts_cleanup_error"]\n"
} else {append cts_result "CTS_STATUS=ok\n"}
if {$cts_cleanup_failed} {append cts_result "CTS_CLEANUP=unverified\n"} else {
    append cts_result "CTS_CLEANUP=restored-resumed\n"
}
set cts_result
'''


def cleanup_script(query, token, owner_path, elf_sha256=c.ELF_SHA256):
    return _common(query, token, owner_path, elf_sha256)+'\ncts_cleanup\nset cts_cleanup_result {CTS_CLEANUP=restored-resumed}\n'


def parse_phase(text, phase, elf_sha256=c.ELF_SHA256):
    c.require(elf_sha256 in IDLE_SITES, 'bound CTS observation image required')
    site = IDLE_SITES[elf_sha256]
    c.require(phase in ('arm', 'finish') and type(text) is str and len(text) < 8192, 'fixed bounded phase required')
    lines = text.splitlines()
    extra = 2 if phase == 'finish' else 0
    c.require(len(lines) == 15+extra and lines[0] == 'CTS_PHASE='+phase
              and lines[-2] == 'CTS_STATUS=ok'
              and lines[-1] == 'CTS_CLEANUP='+('held-running' if phase == 'arm' else 'restored-resumed'),
              'incomplete/failed CTS phase or cleanup')
    c.require(lines[1].startswith('CTS_TICK='), 'missing target tick')
    tick = number(lines[1].split('=', 1)[1])
    c.require(lines[2].startswith('CTS_CAPTURE_PC=') and number(lines[2][15:]) == site, 'capture site differs')
    if phase == 'finish':
        c.require(lines[3].startswith('CTS_SR=') and lines[4].startswith('CTS_IDR='), 'missing hardware hold observations')
        status, idr = number(lines[3][7:]), number(lines[4][8:])
        c.require(status & 0x80 == 0 and status & 0xf == 0 and idr & 1 != 0, 'pending TX/CTS or error state differs')
    channels = c.parse_snapshot('\n'.join(lines[3+extra:-2])+'\n')
    return dict(tick=tick, capture_pc=site, channels=channels, hardware_verified=False)
