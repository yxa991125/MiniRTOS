"""Offline rules for a fixed F411 CTS observation; no device transport or CLI."""
import io
import re
import struct

from elftools.elf.elffile import ELFFile
from elftools.dwarf.dwarf_expr import DWARFExprParser

import app_isolation_image as typed
from app_isolation_observation import field_type, location_piece
from reference_backpressure import INNER
from reference_backpressure_event import variants
from timing_calibration import require
from timing_calibration_image import sha

ELF_SHA256 = '43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159'
ELF_HASHES = frozenset((ELF_SHA256,
    'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69',
    'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303'))
PROTOCOL = 'reference-cts-offline-v1'
CTSE = 1 << 9
CTS_FLAG = 1 << 9
# RM0383 Rev4 19.6.1: preserve the other rc_w0 bits, not their sampled values.
SR_CLEAR_CTS = (1 << 8) | (1 << 6) | (1 << 5)
MASKS = dict(moder=3, pupdr=3, afrl=15, cr3=CTSE)
BITS = dict(moder=2, pupdr=1, afrl=7, cr3=CTSE)
FIELDS = dict(depth=(0, 4), max_payload=(4, 4), head=(16, 4), len=(20, 4),
              high_water=(24, 4), sent=(28, 4), received=(32, 4), dropped=(36, 4),
              saturated=(40, 1), mailbox=(41, 1))
REGISTER_KEYS = frozenset((*MASKS, 'otyper', 'lckr', 'exti_imr', 'exti_emr',
                          'exti_rtsr', 'exti_ftsr', 'cr1', 'cr2', 'sr'))
CORE_KEYS = frozenset(('dhcsr', 'xpsr', 'primask', 'basepri', 'faultmask'))


def word(value):
    require(type(value) is int and 0 <= value <= 0xffffffff, 'uint32 required')
    return value


def geometry(data):
    digest = sha(data)
    require(digest in ELF_HASHES, 'exact bound ordinary Release required')
    elf = ELFFile(io.BytesIO(data))
    symbols = [s for s in elf.get_section_by_name('.symtab').iter_symbols()
               if '10protection8channels5STATE' in s.name and s['st_info']['type'] == 'STT_OBJECT']
    require(len(symbols) == 1, 'unique channel owner required')
    symbol = symbols[0]
    dwarf = elf.get_dwarf_info()
    variables = [d for cu in dwarf.iter_CUs() for d in cu.iter_DIEs()
        if d.tag == 'DW_TAG_variable' and d.attributes.get('DW_AT_linkage_name')
        and d.attributes['DW_AT_linkage_name'].value.decode() == symbol.name]
    require(len(variables) == 1, 'unique channel owner type required')
    variable = variables[0]
    owner = variable.get_DIE_from_attribute('DW_AT_type')
    size = typed.type_bytes(owner)
    address = location_piece(DWARFExprParser(dwarf.structs).parse_expr(
        variable.attributes['DW_AT_location'].value), size, 0, size)
    section = elf.get_section(symbol['st_shndx'])
    require(address == symbol['st_value'] == 0x20000404 and size == symbol['st_size'] == 13268
            and section['sh_flags'] & 7 == 3, 'fixed kernel owner differs')
    offset, array_bytes = typed.typed_field(owner, INNER+('bank', 'channels'))
    array = field_type(owner, INNER+('bank', 'channels'))
    require(array.tag == 'DW_TAG_array_type', 'native channel array required')
    option = array.get_DIE_from_attribute('DW_AT_type')
    stride = typed.type_bytes(option)
    discriminant, alternatives = variants(option)
    require(set(alternatives) == {'None', 'Some'}, 'native Option shape required')
    some = alternatives['Some']
    payload_offset, _ = typed.typed_field(some['die'], ('__0',))
    payload = field_type(some['die'], ('__0',))
    base = some['offset'] + payload_offset
    fields = {name: (base+typed.typed_field(payload, (name,))[0],
                     typed.typed_field(payload, (name,))[1]) for name in FIELDS}
    borrow = typed.typed_field(owner, ('inner', 'value', 'borrow', 'value', 'value'))
    require(offset == 176 and stride == 44 and array_bytes == 16*stride
            and tuple(discriminant) == (41, 1) and alternatives['None']['tag'] == 2
            and some['tag'] is None and fields == FIELDS and tuple(borrow) == (0, 4),
            'actual compiled channel layout differs')
    return dict(elf_sha256=digest, owner_address=address, owner_bytes=size,
                slot_addresses={str(slot): address+offset+slot*stride for slot in (8, 9)},
                stride=stride, borrow_address=address)


def channel(raw):
    require(type(raw) is bytes and len(raw) == 44, 'exact native channel bytes required')
    values = {name: int.from_bytes(raw[at:at+width], 'little')
              for name, (at, width) in FIELDS.items()}
    return _checked_channel(values)


def _checked_channel(values):
    require(type(values) is dict and set(values) == set(FIELDS), 'complete channel fields required')
    for value in values.values():
        word(value)
    require(values['depth'] == 8 and values['max_payload'] == 512
            and values['head'] < 8 and 0 <= values['len'] <= values['high_water'] <= 8
            and values['mailbox'] == values['saturated'] == 0
            and values['received'] <= values['sent'] < 0xffffffff
            and values['sent']-values['received'] == values['len']
            and values['dropped'] < 0xffffffff, 'invalid/unconfigured/saturated channel')
    return values


def register_receipt(original, token, elf_sha256):
    require(elf_sha256 in ELF_HASHES and type(token) is str
            and re.fullmatch('[0-9a-f]{32}', token), 'fixed image/owner required')
    require(type(original) is dict and set(original) == REGISTER_KEYS, 'complete fixed register set required')
    for value in original.values():
        word(value)
    require(all(original[name] & mask == 0 for name, mask in MASKS.items()), 'owned field occupied')
    require(original['otyper'] & 1 == 0 and original['lckr'] == 0
            and all(original[n] & 1 == 0 for n in ('exti_imr', 'exti_emr', 'exti_rtsr', 'exti_ftsr')),
            'PA0 lock/type/EXTI conflict')
    # Exact ordinary asynchronous 8N1, no SBK (ES0287 2.10.4/2.10.7), no DMA,
    # RTS, CTS interrupt, smartcard, half-duplex or IrDA. Never write CR1/CR2.
    require(original['cr1'] & ~(1 << 7) == 0x202c and original['cr2'] == 0
            and original['cr3'] in (0, 1), 'unsupported USART mode/ownership')
    require(original['sr'] & (CTS_FLAG | 0xf) == 0, 'preexisting CTS/error flag')
    target = {name: (original[name] & ~MASKS[name]) | BITS[name] for name in MASKS}
    return dict(protocol=PROTOCOL, elf_sha256=elf_sha256, token=token,
                original=original.copy(), target=target)


def restore_steps(receipt, current, token):
    require(type(receipt) is dict and set(receipt) == {'protocol', 'elf_sha256', 'token', 'original', 'target'}
            and receipt['protocol'] == PROTOCOL and token == receipt['token'], 'owned receipt required')
    require(receipt == register_receipt(receipt['original'], token, receipt['elf_sha256']),
            'receipt changed')
    require(type(current) is dict and set(current) == set(MASKS), 'fixed current register set required')
    for name, value in current.items():
        word(value)
        require(value in (receipt['original'][name], receipt['target'][name]), 'foreign register change')
    # The caller must revalidate ownership before each write; this is not I/O.
    return [('cr3', receipt['original']['cr3']), ('sr', SR_CLEAR_CTS)] + [
        (name, receipt['original'][name]) for name in ('moder', 'pupdr', 'afrl')]


def halted_channels(first, second, core_before, core_after, borrow_before, borrow_after):
    require(type(first) is dict and type(second) is dict and set(first) == set(second) == {'8', '9'},
            'both fixed channels required')
    require(all(type(raw) is bytes for raw in (*first.values(), *second.values())), 'raw bytes required')
    require(first == second, 'torn channel observation')
    require(type(borrow_before) is bytes and type(borrow_after) is bytes
            and borrow_before == borrow_after == b'\0'*4,
            'channel owner borrowed/incomplete')
    for core in (core_before, core_after):
        require(type(core) is dict and set(core) == CORE_KEYS, 'complete core observation required')
        for value in core.values():
            word(value)
        require(core['dhcsr'] & (1 << 17) != 0 and core['dhcsr'] & ((1 << 19) | (1 << 25)) == 0
                and core['xpsr'] & 0x1ff == 0 and core['xpsr'] & (1 << 24) != 0
                and core['primask'] == core['basepri'] == core['faultmask'] == 0,
                'not a halted, noncritical Thread-mode observation')
    require(core_before['xpsr'] == core_after['xpsr'], 'core changed while observing')
    return {slot: channel(raw) for slot, raw in first.items()}


def saturation_delta(before, blocked):
    require(type(before) is dict and type(blocked) is dict and set(before) == set(blocked) == {'8', '9'},
            'fixed decoded channels required')
    for slot in ('8', '9'):
        _checked_channel(before[slot])
        _checked_channel(blocked[slot])
        for key in ('sent', 'received', 'dropped'):
            require(0 <= before[slot][key] <= blocked[slot][key] < 0xffffffff,
                    'reset/wrap/saturation or regressing counter')
    reliable, diagnostic = blocked['8'], blocked['9']
    require(reliable['dropped'] == before['8']['dropped'] == 0,
            'reliable channel lost a record')
    require(diagnostic['len'] == diagnostic['high_water'] == 8
            and diagnostic['dropped'] > before['9']['dropped'], 'diagnostic full/drop not observed')
    return dict(diagnostic_drop_delta=diagnostic['dropped']-before['9']['dropped'],
                reliable_drops=0, hardware_verified=False, performance_sample=False)


def snapshot_script(layout):
    """Fixed reads only. The formal caller must already own the halted CPU."""
    require(type(layout) is dict and layout.get('elf_sha256') in ELF_HASHES, 'bound compiled image required')
    expected = dict(elf_sha256=layout['elf_sha256'], owner_address=0x20000404, owner_bytes=13268,
        slot_addresses={'8': 0x20000614, '9': 0x20000640}, stride=44, borrow_address=0x20000404)
    require(type(layout) is dict and layout == expected, 'fixed compiled layout required')
    # No caller-controlled Tcl fragments, addresses, sizes, retries or writes.
    return r'''
proc cts_core {} {
    set status [read_memory 0xE000EDF0 32 1]
    if {[llength $status] != 1} {error {Incomplete halt status}}
    set dhcsr [lindex $status 0]
    set regs [get_reg -force {xPSR primask basepri faultmask}]
    if {[llength $regs] != 8 || [dict size $regs] != 4} {error {Incomplete core read}}
    set words [list $dhcsr]
    foreach key {xPSR primask basepri faultmask} {
        if {![dict exists $regs $key]} {error {Missing core register}}
        lappend words [dict get $regs $key]
    }
    foreach word $words {
        if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $word] || $word < 0 || $word > 0xFFFFFFFF} {
            error {Invalid core word}
        }
    }
    if {($dhcsr & 0x20000) == 0 || ($dhcsr & 0x2080000) != 0 ||
        ([lindex $words 1] & 0x10001FF) != 0x1000000 ||
        [lindex $words 2] != 0 || [lindex $words 3] != 0 || [lindex $words 4] != 0} {
        error {Not halted at a noncritical Thread-mode boundary}
    }
    return $words
}
proc cts_words {address count} {
    set words [read_memory $address 32 $count]
    if {[llength $words] != $count} {error {Incomplete fixed CTS read}}
    foreach word $words {
        if {![regexp {^(0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8})$} $word] || $word < 0 || $word > 0xFFFFFFFF} {
            error {Invalid memory word}
        }
    }
    return $words
}
set cts_payload "CTS_READ_BEGIN\nCTS_CORE_BEFORE=[cts_core]\n"
set cts_borrow [cts_words 0x20000404 1]
if {[lindex $cts_borrow 0] != 0} {error {Channel owner is borrowed}}
append cts_payload "CTS_BORROW_BEFORE=$cts_borrow\n"
append cts_payload "CTS_SLOT8_FIRST=[cts_words 0x20000614 11]\n"
append cts_payload "CTS_SLOT9_FIRST=[cts_words 0x20000640 11]\n"
append cts_payload "CTS_SLOT8_SECOND=[cts_words 0x20000614 11]\n"
append cts_payload "CTS_SLOT9_SECOND=[cts_words 0x20000640 11]\n"
set cts_borrow [cts_words 0x20000404 1]
if {[lindex $cts_borrow 0] != 0} {error {Channel owner changed}}
append cts_payload "CTS_BORROW_AFTER=$cts_borrow\nCTS_CORE_AFTER=[cts_core]\nCTS_READ_END\n"
set cts_payload
'''


def parse_snapshot(text):
    require(type(text) is str and len(text) < 4096, 'bounded snapshot transcript required')
    lines = text.splitlines()
    labels = ('CTS_CORE_BEFORE', 'CTS_BORROW_BEFORE', 'CTS_SLOT8_FIRST', 'CTS_SLOT9_FIRST',
              'CTS_SLOT8_SECOND', 'CTS_SLOT9_SECOND', 'CTS_BORROW_AFTER', 'CTS_CORE_AFTER')
    require(len(lines) == 10 and lines[0] == 'CTS_READ_BEGIN' and lines[-1] == 'CTS_READ_END',
            'complete single snapshot required')
    records = {}
    for label, line in zip(labels, lines[1:-1]):
        prefix = label+'='
        require(line.startswith(prefix), 'missing/duplicate/reordered snapshot receipt')
        tokens = line[len(prefix):].split(' ')
        count = 5 if 'CORE' in label else (1 if 'BORROW' in label else 11)
        require(len(tokens) == count and all(re.fullmatch(r'0|[1-9][0-9]*|0x[0-9a-fA-F]{1,8}', t)
                    for t in tokens), 'invalid snapshot words')
        records[label] = [word(int(t, 16 if t.startswith('0x') else 10)) for t in tokens]
    core = lambda label: dict(zip(('dhcsr', 'xpsr', 'primask', 'basepri', 'faultmask'), records[label]))
    blob = lambda label: struct.pack('<'+'I'*len(records[label]), *records[label])
    return halted_channels(
        {s: blob('CTS_SLOT'+s+'_FIRST') for s in ('8', '9')},
        {s: blob('CTS_SLOT'+s+'_SECOND') for s in ('8', '9')},
        core('CTS_CORE_BEFORE'), core('CTS_CORE_AFTER'),
        blob('CTS_BORROW_BEFORE'), blob('CTS_BORROW_AFTER'))
