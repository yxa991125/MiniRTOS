"""Fixed native layout and copied-data checks for the N13 loss experiment."""
import io
import json

from elftools.elf.elffile import ELFFile

import app_isolation_image as typed
from app_isolation_observation import field_type
import reference_backpressure_event as event
import reference_watchdog as w
from timing_calibration import require, uint

PROTOCOL = 'reference-watchdog-capture-v1'
TASKS = 0x20003818
STRIDE = 132
FIELDS = dict(pid=(0, 4), sp=(4, 4), state=(42, 1), has_timeout=(52, 1),
    in_ready_queue=(72, 1), in_timeout_queue=(92, 1), stack_start=(100, 4), stack_end=(104, 4),
    runtime_ticks=(116, 4), heartbeat_registered=(120, 1),
    heartbeat_timeout_ticks=(124, 4), heartbeat_last_seen_tick=(128, 4))
DOMAINS = ((0x20018000, 8192, 0x20019000, 4096),
           (0x2001c000, 4096, 0x2001c800, 2048),
           (0x2001d000, 4096, 0x2001d800, 2048),
           (0x2001a000, 8192, 0x2001b000, 4096))
READS = {
    'tasks': (TASKS, 32, 265), 'current_pid': (0x20003d80, 32, 1),
    'ticks': (0x20006e64, 32, 1), 'feeds': (0x20006e68, 32, 1),
    'watchdog_enabled': (0x20006e31, 8, 1),
    'borrow_waits': (0x20000000, 32, 1), 'borrow_uart': (0x200000fc, 32, 1),
    'borrow_tx': (0x20003fb4, 32, 1), 'borrow_health': (0x20003d8c, 32, 1),
    'mpu_type': (0xe000ed90, 32, 1), 'mpu_ctrl': (0xe000ed94, 32, 1),
    'mpu_rnr': (0xe000ed98, 32, 1), 'cpacr': (0xe000ed88, 32, 1),
    'fpccr': (0xe000ef34, 32, 1), 'icsr': (0xe000ed04, 32, 1),
    'cfsr': (0xe000ed28, 32, 1), 'hfsr': (0xe000ed2c, 32, 1),
    'dhcsr': (0xe000edf0, 32, 1), 'dfsr': (0xe000ed30, 32, 1),
    'freeze': (0xe0042008, 32, 1),
}


CLOSEOUT_IMAGE = '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92'
CLOSEOUT_READS = dict(READS, tasks=(0x2000381c,32,265), current_pid=(0x20003d84,32,1),
    ticks=(0x20006e6c,32,1), feeds=(0x20006e70,32,1), watchdog_enabled=(0x20006e39,8,1),
    borrow_uart=(0x20000100,32,1), borrow_tx=(0x20003fbc,32,1), borrow_health=(0x20003d90,32,1))


def reads(elf_sha256=w.ELF_SHA256):
    require(elf_sha256 in w.IMAGE_SITES, 'exact bound ordinary Release required')
    return CLOSEOUT_READS if elf_sha256 == CLOSEOUT_IMAGE else READS


def plan(case, elf_sha256=w.ELF_SHA256):
    return dict(protocol=PROTOCOL, stimulus=w._plan(case, elf_sha256),
                reads={k:list(v) for k,v in reads(elf_sha256).items()}, hardware_entry_ready=False)


def checked_plan(value):
    require(type(value) is dict and type(value.get('stimulus')) is dict, 'fixed capture plan required')
    expected = plan(value['stimulus'].get('case'), value['stimulus'].get('elf_sha256'))
    try:
        same = json.dumps(value, sort_keys=True, allow_nan=False) == json.dumps(expected, sort_keys=True)
    except (TypeError, ValueError):
        same = False
    require(same, 'capture plan/layout/types differ')
    return expected


def geometry(data, case):
    stimulus = w.geometry(data, case)
    selected = reads(stimulus['elf_sha256'])
    base = event.geometry(data)
    task = base['layout']['tasks']
    require(base['owners']['tasks']['address'] == selected['tasks'][0] and base['owners']['tasks']['bytes'] == 1060
            and task['offset'] == 4 and task['stride'] == STRIDE
            and task['discriminant'] == (8, 4) and task['none'] == 2,
            'native task table/niche differs')
    elf = ELFFile(io.BytesIO(data))
    dwarf = elf.get_dwarf_info()
    outer = dwarf.get_DIE_from_refaddr(base['owners']['tasks']['type_die'])
    array = field_type(outer, event.INNER)
    option = array.get_DIE_from_attribute('DW_AT_type')
    _, variants = event.variants(option)
    tcb = field_type(variants['Some']['die'], ('__0',))
    actual = event.fields(tcb, {k:(k,) for k in FIELDS})
    require(actual == FIELDS and typed.type_bytes(tcb) == STRIDE, 'actual TCB field geometry differs')
    require(task['privilege'] == dict(offset=8, discriminant=(0, 4), protected=1, domain_offset=4,
        fields=dict(arena_start=(0, 4), arena_size=(4, 4), stack_start=(8, 4),
                    stack_size=(12, 4), permissions=(16, 4))), 'actual protected domain layout differs')
    for name, native in (('waits', 'borrow_waits'), ('uart', 'borrow_uart'), ('tx', 'borrow_tx')):
        offset, width = base['layout']['borrows'][name]
        require((base['owners'][name]['address']+offset, width*8, 1) == selected[native], 'borrow address differs')
    symbols = list(elf.get_section_by_name('.symtab').iter_symbols())
    for name, fragment in (('current_pid', '9scheduler11CURRENT_PID'), ('ticks', '7systick5TICKS'),
                           ('feeds', '7monitor14WATCHDOG_FEEDS'), ('watchdog_enabled', '7monitor16WATCHDOG_ENABLED'),
                           ('borrow_health', '6health4SPEC')):
        found = [s for s in symbols if fragment in s.name and s['st_info']['type'] == 'STT_OBJECT']
        require(len(found) == 1 and found[0]['st_value'] == selected[name][0]
                and found[0]['st_size'] == (28 if name == 'borrow_health' else selected[name][1]//8),
                'native monitor/health owner differs: '+name)
        if name == 'borrow_health':
            variables = [d for cu in dwarf.iter_CUs() for d in cu.iter_DIEs()
                         if d.tag == 'DW_TAG_variable' and d.attributes.get('DW_AT_linkage_name')
                         and d.attributes['DW_AT_linkage_name'].value.decode() == found[0].name]
            require(len(variables) == 1 and typed.typed_field(variables[0].get_DIE_from_attribute('DW_AT_type'),
                    ('inner','value','borrow','value','value')) == (0,4), 'native health borrow field differs')
    return plan(case, stimulus['elf_sha256'])


def _words(snapshot, name, count=1):
    values = snapshot[name]
    require(type(values) is list and len(values) == count, 'fixed snapshot width: '+name)
    for value in values: uint(value, READS[name][1] if name in READS else 32)
    return values


def validate(value, first, second):
    """Accept two identical halted copies; does not prove transport ownership."""
    fixed = checked_plan(value)
    require(type(first) is dict and type(second) is dict and first == second,
            'two identical complete halted snapshots required')
    for snapshot in (first,second):
        require(set(snapshot) == {*READS, 'registers', 'request', 'mpu'}, 'fixed snapshot fields required')
        for name, (_, _, count) in READS.items(): _words(snapshot, name, count)
        registers = snapshot['registers']
        require(type(registers) is list and len(registers) == len(w.REGISTERS), 'complete native register list required')
        for value in registers: uint(value)
        _words(snapshot,'request')
        _words(snapshot,'mpu',16)
    registers = first['registers']
    regs = dict(zip(w.REGISTERS, registers))
    debug = {name:first[name][0] for name in w.DEBUG}
    request = _words(first, 'request')[0]
    edit = w.validate_hit(fixed['stimulus'], regs, debug, request.to_bytes(4, 'little'))
    require(all(first[name] == [0] for name in ('borrow_waits', 'borrow_uart', 'borrow_tx', 'borrow_health'))
            and first['tasks'][0] == 0, 'kernel metadata borrowed at selected Thread boundary')
    require(first['mpu_type'] == [8 << 8] and first['mpu_ctrl'] == [5] and first['mpu_rnr'] == [2]
            and first['cpacr'][0] & (15 << 20) == 5 << 20
            and first['fpccr'][0] & 0xc0000001 == 0x80000000
            and first['icsr'][0] & 0x1ff == 0, 'actual MPU/FP/Thread mode differs')
    raw = b''.join(n.to_bytes(4, 'little') for n in first['tasks'])
    tick = first['ticks'][0]
    members = []
    for pid in range(8):
        row = raw[4+pid*STRIDE:4+(pid+1)*STRIDE]
        privilege = int.from_bytes(row[8:12], 'little')
        if pid >= 5:
            require(privilege == 2, 'unexpected extra task')
            continue
        require(privilege == (0 if pid == 0 else 1), 'required trusted/protected task differs')
        fields = {name:int.from_bytes(row[at:at+size], 'little') for name,(at,size) in FIELDS.items()}
        require(fields['pid'] == pid and fields['state'] <= 3, 'TCB identity/state differs')
        if pid == 0: continue
        arena, arena_bytes, stack, stack_bytes = DOMAINS[pid-1]
        domain = tuple(int.from_bytes(row[at:at+4], 'little') for at in range(12, 32, 4))
        require(domain == (arena, arena_bytes, stack, stack_bytes, 0)
                and (fields['stack_start'], fields['stack_end']) == (stack+32, stack+stack_bytes),
                'required domain/registered stack differs')
        require(fields['heartbeat_registered'] == 1 and fields['heartbeat_timeout_ticks'] == 1000
                and (tick-fields['heartbeat_last_seen_tick']) & 0xffffffff <= 1000,
                'all actual members must be fresh before stimulus')
        members.append(fields)
        if pid == edit['pid']:
            require(fields['state'] == 1 and fields['has_timeout'] == fields['in_ready_queue']
                    == fields['in_timeout_queue'] == 0, 'selected task is not solely Running')
            require(fields['sp'] % 4 == 0 and stack+32 <= fields['sp'] <= stack+stack_bytes-72,
                    'previous-switch SP outside registered stack')
    arena, size, stack, _ = DOMAINS[edit['pid']-1]
    banks = _words(first, 'mpu', 16)
    expected = ((0x08000000, 0x06080025), (arena, 0x13080000 | ((size.bit_length()-2) << 1) | 1),
                (stack, 0x10000009))
    for index in range(8):
        rbar, rasr = banks[2*index:2*index+2]
        require(rbar & 31 == index, 'actual selected MPU bank differs')
        if index < 3:
            require((rbar & ~31, rasr) == expected[index], 'active MPU region differs')
        else: require(rasr == 0, 'old MPU region remains enabled')
    return dict(edit=edit, tick=tick, feeds=first['feeds'][0], members=members,
                hardware_verified=False, hardware_entry_ready=False)
