"""Offline decoding of the fixed ordinary TX blocking point; no device access."""
import io
import struct

from capstone import Cs, CS_ARCH_ARM, CS_MODE_MCLASS, CS_MODE_THUMB
from elftools.elf.elffile import ELFFile
from elftools.dwarf.dwarf_expr import DWARFExprParser

import app_isolation_image as typed
from app_isolation_observation import field_type, location_piece
import reference_backpressure as prerequisite
from timing_calibration import require, uint

PROTOCOL = 'reference-backpressure-event-v1'
INNER = prerequisite.INNER
TX_STACK = (0x2001d800, 2048)


def preserves_guard(plan):
    return prerequisite.IMAGES.get(plan['elf_sha256'], {}).get('guard_preserved', False) is True


def variants(die):
    parts = [c for c in die.iter_children() if c.tag == 'DW_TAG_variant_part']
    require(len(parts) == 1, 'unique variant part required')
    part = parts[0]
    discr = part.get_DIE_from_attribute('DW_AT_discr')
    offset = discr.attributes['DW_AT_data_member_location'].value
    width = typed.type_bytes(discr.get_DIE_from_attribute('DW_AT_type'))
    require(type(offset) is int and width in (1, 4) and 0 <= offset <= typed.type_bytes(die)-width,
            'variant discriminant outside type')
    result = {}
    for child in part.iter_children():
        if child.offset == discr.offset:
            continue
        require(child.tag == 'DW_TAG_variant', 'unexpected variant member')
        members = [m for m in child.iter_children() if m.tag == 'DW_TAG_member']
        require(len(members) == 1, 'unique variant payload required')
        member = members[0]
        name = member.attributes['DW_AT_name'].value.decode()
        require(name not in result, 'duplicate variant name')
        result[name] = dict(tag=child.attributes['DW_AT_discr_value'].value
                           if 'DW_AT_discr_value' in child.attributes else None,
                           offset=member.attributes['DW_AT_data_member_location'].value,
                           die=member.get_DIE_from_attribute('DW_AT_type'))
    return (offset, width), result


def enum_values(die):
    require(die.tag == 'DW_TAG_enumeration_type', 'native enum required')
    result = {c.attributes['DW_AT_name'].value.decode(): c.attributes['DW_AT_const_value'].value
              for c in die.iter_children() if c.tag == 'DW_TAG_enumerator'}
    require(result and len(set(result.values())) == len(result), 'ambiguous enum values')
    return result


def fields(die, paths):
    result = {}
    for name, path in paths.items():
        dtype = field_type(die, path)
        if dtype.tag == 'DW_TAG_pointer_type':
            require(dtype.cu['address_size'] == 4, 'ARM pointer width differs')
            offset, parent = 0, die
            for component in path:
                matches = [c for c in parent.iter_children() if c.tag == 'DW_TAG_member'
                           and c.attributes.get('DW_AT_name')
                           and c.attributes['DW_AT_name'].value == component.encode()]
                require(len(matches) == 1, 'unique pointer field required')
                offset += matches[0].attributes['DW_AT_data_member_location'].value
                parent = matches[0].get_DIE_from_attribute('DW_AT_type')
            require(0 <= offset <= typed.type_bytes(die)-4, 'pointer field outside type')
            result[name] = (offset, 4)
        else:
            result[name] = typed.typed_field(die, path)
    return result


def geometry(data):
    base = prerequisite.geometry(data)
    elf = ELFFile(io.BytesIO(data))
    dwarf = elf.get_dwarf_info()
    symbols = list(elf.get_section_by_name('.symtab').iter_symbols())
    variables = [d for cu in dwarf.iter_CUs() for d in cu.iter_DIEs()
                 if d.tag == 'DW_TAG_variable' and 'DW_AT_linkage_name' in d.attributes
                 and 'DW_AT_location' in d.attributes]
    rows = [s for s in symbols if '9scheduler5TASKS17' in s.name
            and s['st_info']['type'] == 'STT_OBJECT']
    require(len(rows) == 1, 'unique task owner required')
    symbol = rows[0]
    matches = [d for d in variables if d.attributes['DW_AT_linkage_name'].value.decode() == symbol.name]
    require(len(matches) == 1, 'unique task owner DWARF required')
    variable = matches[0]
    task_type = variable.get_DIE_from_attribute('DW_AT_type')
    parser = DWARFExprParser(dwarf.structs)
    address = location_piece(parser.parse_expr(variable.attributes['DW_AT_location'].value), 1060, 0, 1060)
    section = elf.get_section(symbol['st_shndx'])
    require(typed.type_bytes(task_type) == symbol['st_size'] == 1060 and address == symbol['st_value']
            and address % 4 == 0 and 0x20000000 <= address <= 0x20010000-1060
            and section['sh_flags'] & 7 == 3
            and section['sh_addr'] <= address <= section['sh_addr']+section['sh_size']-1060,
            'task owner type/address/section differs')
    owners = {name: dict(row) for name, row in base['owners'].items()}
    owners['tasks'] = dict(address=address, bytes=1060, symbol=symbol.name,
                          variable_die=variable.offset, type_die=task_type.offset)
    types = {name: dwarf.get_DIE_from_refaddr(row['type_die']) for name, row in owners.items()}
    layout = {}
    pending_types = {}
    for name in ('waits', 'uart', 'tasks'):
        path = INNER if name == 'tasks' else (*INNER, 'pending')
        array = field_type(types[name], path)
        element = array.get_DIE_from_attribute('DW_AT_type')
        stride = typed.type_bytes(element)
        require(typed.type_bytes(array) == 8*stride, 'eight pending/task slots required')
        discr, option = variants(element)
        require(set(option) == {'None', 'Some'} and option['Some']['tag'] is None,
                'expected native niche Option')
        some = option['Some']
        offset, size = typed.typed_field(some['die'], ('__0',))
        inner = field_type(some['die'], ('__0',))
        require(size == stride and offset == some['offset'] == 0, 'native Some payload differs')
        pending_types[name] = inner
        layout[name] = dict(offset=typed.typed_field(types[name], path)[0], stride=stride,
                            discriminant=discr, none=option['None']['tag'], fields={})
    wait = pending_types['waits']
    layout['waits']['fields'] = fields(wait, dict(pid=('ticket', 'pid'), sequence=('ticket', 'sequence'),
        object=('key', 'object'), kind=('key', 'kind'), context=('context',)))
    deadline = field_type(wait, ('deadline',))
    discr, options = variants(deadline)
    require({k: v['tag'] for k, v in options.items()} == {'None': 0, 'Some': 1}, 'deadline Option encoding')
    layout['waits']['deadline'] = dict(offset=typed.typed_field(wait, ('deadline',))[0], discriminant=discr,
        value=typed.typed_field(options['Some']['die'], ('__0',)))
    layout['waits']['kinds'] = enum_values(field_type(wait, ('key', 'kind')))
    layout['waits']['global'] = fields(types['waits'], dict(sequence=(*INNER, 'sequence'),
        **{name: (*INNER, 'stats', name) for name in ('started', 'granted', 'timed_out', 'cancelled', 'failed')}))
    uart = pending_types['uart']
    layout['uart']['fields'] = fields(uart, dict(pid=('ticket', 'pid'), sequence=('ticket', 'sequence')))
    action = field_type(uart, ('action',))
    discr, actions = variants(action)
    require(set(actions) == {'Read', 'Write', 'RxReady', 'TxReady'}
            and all(a['tag'] is not None for a in actions.values()), 'UART action variants differ')
    layout['uart']['action'] = dict(offset=typed.typed_field(uart, ('action',))[0], discriminant=discr,
        tags={k: a['tag'] for k, a in actions.items()},
        space=typed.typed_field(actions['TxReady']['die'], ('space',)))
    task = pending_types['tasks']
    layout['tasks']['fields'] = fields(task, {name: (name,) for name in
        ('pid', 'sp', 'state', 'has_timeout', 'in_ready_queue', 'in_timeout_queue', 'stack_start', 'stack_end')})
    layout['tasks']['states'] = enum_values(field_type(task, ('state',)))
    privilege = field_type(task, ('privilege',))
    discr, privileges = variants(privilege)
    require(set(privileges) == {'Trusted', 'Protected'}, 'task privilege variants differ')
    protected = privileges['Protected']
    domain_offset, _ = typed.typed_field(protected['die'], ('__0',))
    domain = field_type(protected['die'], ('__0',))
    layout['tasks']['privilege'] = dict(offset=typed.typed_field(task, ('privilege',))[0],
        discriminant=discr, protected=protected['tag'], domain_offset=protected['offset']+domain_offset,
        fields=fields(domain, dict(arena_start=('arena', 'start'), arena_size=('arena', 'size'),
            stack_start=('stack', 'start'), stack_size=('stack', 'size'), permissions=('permissions',))))
    layout['tx'] = fields(types['tx'], {name: ('inner', *INNER, name) for name in ('head', 'tail', 'full')})
    layout['borrows'] = {name: typed.typed_field(types[name], ('inner', 'value', 'borrow', 'value', 'value'))
                         for name in ('waits', 'uart', 'tasks')}
    layout['borrows']['tx'] = typed.typed_field(types['tx'], ('inner', 'inner', 'value', 'borrow', 'value', 'value'))
    spans = [dict(row) for row in base['spans'] if row['name'] != 'copies']
    spans += [dict(name='tasks', address=address, bytes=1060),
              dict(name='tx_stack', address=TX_STACK[0], bytes=TX_STACK[1])]
    prerequisite.validate_spans(spans)
    # Only instruction-boundary SVC 1 sites in actual executable functions qualify.
    svc_returns = set()
    decoder = Cs(CS_ARCH_ARM, CS_MODE_THUMB | CS_MODE_MCLASS)
    for symbol in symbols:
        if symbol['st_info']['type'] != 'STT_FUNC' or not symbol['st_size']:
            continue
        start = symbol['st_value'] & ~1
        code = typed.bytes_at(elf, start, symbol['st_size'], execute=True)
        for instruction in decoder.disasm(code, start):
            if instruction.mnemonic == 'svc' and bytes(instruction.bytes) == b'\x01\xdf':
                svc_returns.add(instruction.address+2)
    require(svc_returns, 'native SVC 1 sites missing')
    return dict(protocol=PROTOCOL, status='offline-event-layout-verified', profile=base['profile'],
        elf_sha256=base['elf_sha256'], trigger=base['trigger'], owners=owners, layout=layout, spans=spans,
        msp=base['msp'], svc_returns=sorted(svc_returns), hardware_access=False, hardware_entry_ready=False,
        full_resource_accepted=False, runtime_margin_accepted=False, timing_performance_accepted=False,
        complete_goal=False)


def scalar(raw, descriptor, offset=0):
    at, size = descriptor
    require(type(raw) is bytes and size in (1, 4) and 0 <= at+offset <= len(raw)-size,
            'scalar outside fixed snapshot')
    return int.from_bytes(raw[at+offset:at+offset+size], 'little')


def decode(plan, first, second, registers, *, guard_reference=None):
    """Check copied memory only. The formal collector must separately prove halt/ownership."""
    require(plan['protocol'] == PROTOCOL and type(first) is dict and type(second) is dict,
            'event protocol and two fixed snapshots required')
    prerequisite.validate_spans(plan['spans'])
    wanted = {row['name']: row['bytes'] for row in plan['spans']}
    require(set(first) == set(second) == set(wanted), 'missing/extra fixed snapshot objects')
    for name, size in wanted.items():
        require(type(first[name]) is bytes and type(second[name]) is bytes
                and len(first[name]) == len(second[name]) == size and first[name] == second[name],
                'incomplete/differing halted snapshot: '+name)
    require(type(registers) is dict and set(registers) ==
            {'pc', 'msp', 'psp', 'control', 'xpsr', 'basepri', 'primask', 'faultmask', 'icsr', 'cfsr', 'hfsr'},
            'fixed register set required')
    for value in registers.values():
        require(type(value) is int, 'integer register required')
        uint(value)
    require(registers['pc'] == plan['trigger']['breakpoint_pc']
            and registers['xpsr'] & 0x10001ff == 0x100000b
            and registers['control'] in (0, 1) and registers['basepri'] == 0x10
            and registers['primask'] == registers['faultmask'] == registers['cfsr'] == registers['hfsr'] == 0
            and registers['icsr'] & (1 << 28), 'not the basic masked SVC block return with pending PendSV')
    require(0x2001e000 <= registers['msp'] <= 0x20020000 and registers['msp'] % 8 == 0,
            'MSP outside fixed exception stack')
    require(scalar(first['current'], (0, 4)) == 3, 'ordinary TX pid required')
    layout = plan['layout']
    borrows = {name: scalar(first[name], descriptor) for name, descriptor in layout['borrows'].items()}
    require(borrows == dict(waits=0xffffffff, uart=0xffffffff, tasks=0, tx=0),
            'native critical/borrow phase differs')
    records = {}
    for name in ('waits', 'uart', 'tasks'):
        row = layout[name]
        offset = row['offset']+3*row['stride']
        raw = first[name][offset:offset+row['stride']]
        require(scalar(raw, row['discriminant']) != row['none'], 'missing TX '+name+' record')
        records[name] = (raw, {key: scalar(raw, field) for key, field in row['fields'].items()})
    wait_raw, wait = records['waits']
    uart_raw, uart = records['uart']
    _, task = records['tasks']
    require(wait['pid'] == uart['pid'] == task['pid'] == 3 and wait['sequence'] == uart['sequence'] > 0,
            'wait/UART/task ticket identity differs')
    require(wait['object'] == 1 and wait['kind'] == layout['waits']['kinds']['UartTx'], 'wrong UART wait key')
    action = layout['uart']['action']
    require(scalar(uart_raw, action['discriminant'], action['offset']) == action['tags']['TxReady'],
            'ordinary TX-ready action required')
    space = scalar(uart_raw, action['space'], action['offset'])
    require(1 <= space <= 512, 'TX-ready requested space outside record capacity')
    deadline_layout = layout['waits']['deadline']
    require(scalar(wait_raw, deadline_layout['discriminant'], deadline_layout['offset']) == 1,
            'finite ordinary TX deadline required')
    deadline = scalar(wait_raw, deadline_layout['value'], deadline_layout['offset'])
    tick = scalar(first['ticks'], (0, 4))
    remaining = (deadline-tick) & 0xffffffff
    require(1 <= remaining <= 20, 'ordinary TX deadline reached/invalid')
    globals_ = {key: scalar(first['waits'], field) for key, field in layout['waits']['global'].items()}
    require(globals_['sequence'] >= wait['sequence'], 'future ticket sequence')
    pending = 0
    for pid in range(8):
        row = layout['waits']
        tag = scalar(first['waits'], row['discriminant'], row['offset']+pid*row['stride'])
        require(tag in (0, 1, row['none']), 'invalid wait niche')
        pending += tag != row['none']
        row = layout['uart']
        tag = scalar(first['uart'], row['discriminant'], row['offset']+pid*row['stride'])
        require(tag in (*row['action']['tags'].values(), row['none']), 'invalid UART niche')
        require((tag != row['none']) == (pid == 3), 'unexpected ordinary UART waiter')
    require(globals_['started'] == pending+sum(globals_[key] for key in ('granted', 'timed_out', 'cancelled', 'failed')),
            'wait completion conservation differs')
    require(task['state'] == layout['tasks']['states']['Blocked']
            and task['has_timeout'] == task['in_ready_queue'] == task['in_timeout_queue'] == 0,
            'task not solely blocked on native service')
    privilege = layout['tasks']['privilege']
    task_raw = records['tasks'][0]
    require(scalar(task_raw, privilege['discriminant'], privilege['offset']) == privilege['protected'],
            'TX task not protected')
    domain = {key: scalar(task_raw, field, privilege['offset']+privilege['domain_offset'])
              for key, field in privilege['fields'].items()}
    require(domain == dict(arena_start=0x2001d000, arena_size=4096,
                           stack_start=TX_STACK[0], stack_size=TX_STACK[1], permissions=0)
            and (task['stack_start'], task['stack_end']) == (TX_STACK[0]+32, TX_STACK[0]+TX_STACK[1]),
            'TX domain/stack differs')
    require(TX_STACK[0]+32 <= task['sp'] <= TX_STACK[0]+TX_STACK[1]-32 and task['sp'] % 4 == 0,
            'previous switch SP outside TX stack')
    context = wait['context']
    frame = context & ~1
    low, high = TX_STACK[0]+32, TX_STACK[0]+TX_STACK[1]
    require(context & 1 and frame == registers['psp'] and frame % 8 == 0 and low <= frame <= high-32,
            'delivery context outside validated TX stack/PSP')
    stack = first['tx_stack']
    saved = struct.unpack_from('<8I', stack, frame-TX_STACK[0])
    r0, handle, request, request_bytes, _, _, pc, xpsr = saved
    require(xpsr & 0x10001ff == 0x1000000 and pc in plan['svc_returns']
            and frame+32+(4 if xpsr & 512 else 0) <= high,
            'basic Thread SVC frame or alignment differs')
    require(r0 == 0x43580110 and handle == 0xc0010301 and request_bytes == 12,
            'saved SVC operation/handle/length differs')
    require(request % 4 == 0 and low <= request <= high-12, 'request outside fixed TX stack; no pointer following')
    request_space, wait_mode, wait_ticks = struct.unpack_from('<3I', stack, request-TX_STACK[0])
    require((request_space, wait_mode, wait_ticks) == (space, 1, 20), 'request/action/finite-wait mismatch')
    ring = {key: scalar(first['tx'], field) for key, field in layout['tx'].items()}
    require(ring['head'] < 1024 and ring['tail'] < 1024 and ring['full'] in (0, 1)
            and (not ring['full'] or ring['head'] == ring['tail']), 'invalid TX ring state')
    occupied = 1024 if ring['full'] else (ring['head']-ring['tail']) % 1024
    require(occupied > 1024-space, 'TX ring has room; no backpressure at trigger')
    words = struct.unpack('<512I', stack)
    if guard_reference is None:
        require(all(word == 0 for word in words[:8]), 'TX initialized guard bytes changed')
    else:
        require(preserves_guard(plan) and type(guard_reference) is bytes and len(guard_reference) == 32,
                'current preserved-guard baseline required')
        require(stack[:32] == guard_reference, 'TX guard differs from pre-capture baseline')
    free = next((index for index, word in enumerate(words[8:]) if word != 0xa5a5f00d), 504)
    require(0 < free < 504, 'TX stack watermark exhausted/empty')
    require(scalar(first['paint_cookie'], (0, 4)) == 0x4d535031, 'MSP paint cookie invalid')
    msp_words = struct.unpack('<2048I', first['msp'])
    msp_free = next((index for index, word in enumerate(msp_words) if word != 0xa55ab007), 2048)
    require(0 < msp_free < 2048, 'MSP watermark exhausted/empty')
    return dict(protocol=PROTOCOL, status='consistent-tx-block-snapshot', elf_sha256=plan['elf_sha256'],
        profile=plan['profile'], ticket=wait['sequence'], pid=3, action='TxReady', requested_space=space,
        tick=tick, deadline=deadline, remaining_ticks=remaining, tx_occupied_bytes=occupied,
        context_frame=frame, saved_pc=pc, wait_pending=pending, wait_stats=globals_,
        tx_psp_watermark_bytes=2016-4*free, msp_watermark_bytes=8192-4*msp_free,
        msp_instant_bytes=0x20020000-registers['msp'],
        tcb_sp_is_previous_switch=True, snapshot_fields_consistent=True, read_copies=2,
        hardware_verified=False, halt_ownership_verified=False, full_resource_accepted=False,
        runtime_margin_accepted=False, timing_performance_accepted=False, complete_goal=False)
