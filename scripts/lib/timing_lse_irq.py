"""Typed frozen TIM5 IRQ records; no device I/O or frequency acceptance."""
import io
import struct

from elftools.elf.elffile import ELFFile
from elftools.common.exceptions import ELFError
import timing_calibration as c

SYMBOL = 'CORTEXOS_LSE_REFERENCE'
SIZE = 60
FIELDS = ('publication', 'captures', 'windows', 'first', 'last', 'in_window',
          'minimum_window_ticks', 'maximum_window_ticks', 'minimum_interval_ticks',
          'maximum_interval_ticks', 'minimum_first', 'minimum_last', 'error',
          'rejected_before', 'rejected_after')
FIELDS_V2 = FIELDS[:10] + ('total_ticks_lo', 'total_ticks_hi') + FIELDS[12:]
PROTOCOL_V2 = 'lse-irq-record-v2'
LIMIT = 8_400_000
PERIODS = 1024


def namespace(die):
    names, parent = [], die.get_parent()
    while parent:
        if parent.tag == 'DW_TAG_namespace' and 'DW_AT_name' in parent.attributes:
            names.append(parent.attributes['DW_AT_name'].value.decode())
        parent = parent.get_parent()
    return list(reversed(names))


def structure(die, name, ns, size, fields):
    c.require(die.tag == 'DW_TAG_structure_type' and die.attributes['DW_AT_name'].value.decode() == name
              and namespace(die) == ns and die.attributes['DW_AT_byte_size'].value == size,
              'LSE record type identity/size')
    members = [m for m in die.iter_children() if m.tag == 'DW_TAG_member']
    c.require(len(members) == len(fields) and {m.attributes['DW_AT_name'].value.decode() for m in members} == set(fields),
              'LSE record member set')
    result = {}
    for member in members:
        key = member.attributes['DW_AT_name'].value.decode()
        c.require(member.attributes['DW_AT_data_member_location'].value == fields[key]
                  and not any(k in member.attributes for k in ('DW_AT_bit_offset', 'DW_AT_data_bit_offset', 'DW_AT_bit_size')),
                  'LSE record field offset')
        result[key] = member.get_DIE_from_attribute('DW_AT_type')
    return result


def scalar(die):
    c.require(die.tag == 'DW_TAG_base_type' and die.attributes['DW_AT_name'].value == b'u32'
              and die.attributes['DW_AT_byte_size'].value == 4 and die.attributes['DW_AT_encoding'].value == 7,
              'LSE record scalar type')


def region(row):
    c.require(type(row) is dict and {'symbol', 'bytes', 'field_offsets', 'address'} <= set(row),
              'LSE record descriptor fields')
    c.require(row.get('protocol', 'lse-irq-record-v1') in ('lse-irq-record-v1', PROTOCOL_V2),
              'LSE record protocol')
    fields = FIELDS_V2 if row.get('protocol') == PROTOCOL_V2 else FIELDS
    c.require(row['symbol'] == SYMBOL and type(row['bytes']) is int and row['bytes'] == SIZE
              and type(row['field_offsets']) is dict and set(row['field_offsets']) == set(fields)
              and all(type(row['field_offsets'][name]) is int and row['field_offsets'][name] == 4 * index
                      for index, name in enumerate(fields)),
              'LSE record layout description')
    at = c.uint(row['address'])
    c.require(at % 4 == 0 and 0x20000000 <= at <= 0x20010000 - SIZE, 'LSE record outside kernel RAM')
    return at, at + SIZE


def bind(data):
    try:
        elf = ELFFile(io.BytesIO(data))
        c.require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM', 'LSE record ELF architecture')
        found = elf.get_section_by_name('.symtab').get_symbol_by_name(SYMBOL)
        c.require(found is not None and len(found) == 1, 'unique LSE record symbol required')
        symbol = found[0]
        c.require(symbol['st_info']['type'] == 'STT_OBJECT' and symbol['st_size'] == SIZE
                  and isinstance(symbol['st_shndx'], int), 'LSE record symbol size/type')
        section = elf.get_section(symbol['st_shndx'])
        at = symbol['st_value']
        c.require(section['sh_flags'] & 7 == 3 and section['sh_addr'] <= at
                  and at + SIZE <= section['sh_addr'] + section['sh_size'], 'LSE record section')
        variables = [d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
            if d.tag == 'DW_TAG_variable' and d.attributes.get('DW_AT_name')
            and d.attributes['DW_AT_name'].value == SYMBOL.encode() and d.attributes.get('DW_AT_location')
            and bytes(d.attributes['DW_AT_location'].value) == b'\x03' + struct.pack('<I', at)]
        c.require(len(variables) == 1, 'LSE record variable/address ambiguity')
        reference = structure(variables[0].get_DIE_from_attribute('DW_AT_type'), 'Reference',
            ['cortexos_timing_runtime', 'lse'], SIZE, dict(publication=0, capture=4))
        atomic = structure(reference['publication'], 'AtomicU32', ['core', 'sync', 'atomic'], 4, dict(v=0))
        cell = structure(atomic['v'], 'UnsafeCell<u32>', ['core', 'cell'], 4, dict(value=0))
        scalar(cell['value'])
        cell = structure(reference['capture'], 'UnsafeCell<cortexos_timing_runtime::lse_state::Capture>',
            ['core', 'cell'], 56, dict(value=0))
        capture = structure(cell['value'], 'Capture', ['cortexos_timing_runtime', 'lse_state'], 56, dict(state=0))
        names = {m.attributes['DW_AT_name'].value.decode() for m in capture['state'].iter_children()
                 if m.tag == 'DW_TAG_member'}
        v2 = names == set(FIELDS_V2[1:])
        fields = FIELDS_V2 if v2 else FIELDS
        snapshot = structure(capture['state'], 'Snapshot', ['cortexos_timing_runtime', 'lse_state'],
            56, {name: 4 * index for index, name in enumerate(fields[1:])})
        for member in snapshot.values():
            scalar(member)
        result = dict(symbol=SYMBOL, address=at, bytes=SIZE, variable_die=variables[0].offset,
            reference_type_die=variables[0].get_DIE_from_attribute('DW_AT_type').offset,
            snapshot_type_die=capture['state'].offset,
            field_offsets={name: 4 * index for index, name in enumerate(fields)})
        if v2:
            result['protocol'] = PROTOCOL_V2
        region(result)
        return result
    except c.Refusal:
        raise
    except (ELFError, KeyError, IndexError, StopIteration, TypeError, ValueError, AttributeError, struct.error) as error:
        raise c.Refusal('invalid LSE record ELF/DWARF') from error


def publication(data, layout=None):
    c.require(type(data) is bytes and len(data) == SIZE, 'LSE record payload length/type')
    value = int.from_bytes(data[:4], 'little')
    states = (0, 1, 2, 3, 4) if layout is not None and layout.get('protocol') == PROTOCOL_V2 else (0, 1, 2)
    c.require(value in states, 'LSE reference failed or invalid publication')
    return value


def evaluate(data, layout):
    region(layout)
    c.require(publication(data, layout) == 2, 'LSE reference is not frozen')
    v2 = layout.get('protocol') == PROTOCOL_V2
    raw = dict(zip(FIELDS_V2 if v2 else FIELDS, struct.unpack('<15I', data)))
    c.require(raw['error'] == raw['rejected_before'] == raw['rejected_after'] == 0, 'LSE reference rejected a capture')
    c.require(raw['windows'] > 0 and raw['captures'] >= 129 and 1 <= raw['in_window'] <= 128,
              'LSE reference has no complete window or invalid progress')
    c.require(raw['captures'] - 1 == raw['windows'] * 128 + raw['in_window'] - 1, 'LSE capture/window conservation')
    low, high = raw['minimum_interval_ticks'], raw['maximum_interval_ticks']
    minimum, maximum = raw['minimum_window_ticks'], raw['maximum_window_ticks']
    c.require(0 < low <= high < LIMIT and 128 * low <= minimum <= maximum <= 128 * high
              and maximum < LIMIT, 'LSE reference interval/window bounds')
    if not v2:
        c.require((raw['minimum_last'] - raw['minimum_first']) & 0xffffffff == minimum,
                  'LSE minimum-window witness mismatch')
    partial = (raw['last'] - raw['first']) & 0xffffffff
    count = raw['in_window'] - 1
    c.require(count * low <= partial <= count * high and partial < LIMIT, 'LSE partial-window bounds')
    result = dict(protocol=PROTOCOL_V2 if v2 else 'lse-irq-record-v1', raw=raw, reference_periods=PERIODS,
        record_integrity_verified=True, partial_window_used=False,
        counter_alias_excluded=False, capture_freshness_verified=False,
        same_workload_window_verified=False, frequency_floor_hz=None,
        physical_calibration_verified=False, timing_performance_accepted=False)
    if v2:
        total = raw['total_ticks_lo'] | (raw['total_ticks_hi'] << 32)
        c.require(raw['windows'] * minimum + partial <= total <= raw['windows'] * maximum + partial,
                  'LSE total-ticks conservation')
        result['total_ticks'] = total
    return result


def epoch_tick(words):
    """Project one validated TIM2 read using the original native coarse epoch."""
    c.validate_words(words)
    coarse, raw = words['epoch'][1], words['timer'][0]
    delta = ((raw >> 20) - (coarse & 4095)) & 4095
    c.require(delta <= 1 and coarse + delta <= c.MASK, 'LSE bracket epoch cannot be projected')
    return ((coarse + delta) << 20) | (raw & ((1 << 20) - 1))


def captured_span_bound(data, layout, before, after):
    """Exclude hidden TIM5 revolutions inside an authenticated capture bracket.

    The caller must establish that before precedes arming and after follows
    native freeze, in one unchanged clock configuration. This function checks
    the clock words and arithmetic, not the provenance of those endpoints.
    """
    record = evaluate(data, layout)
    first_tick, last_tick = epoch_tick(before), epoch_tick(after)
    c.require(before['boot'][2] == 84_000_000 and before['timer'][1] == 83,
              'LSE captured span requires the reference timer ratio')
    c.require(first_tick < last_tick, 'LSE captured-span bracket reversed or empty')
    for key in ('boot', 'source', 'rcc', 'dckcfgr', 'reset', 'sleep_enable',
                'timer_control', 'ccer', 'demcr', 'freeze', 'mpu_type'):
        c.require(before[key] == after[key], 'LSE bracket source changed: ' + key)
    c.require(before['timer'][1:] == after['timer'][1:] and before['dwt'][0] == after['dwt'][0],
              'LSE bracket timer/DWT configuration changed')
    # PWR and TIM5 gates are the only expected changes from before acquisition.
    c.require(before['enable'][0] & 8 == 0
              and after['enable'][0] == before['enable'][0] | (1 << 28) | 8,
              'LSE bracket peripheral ownership changed')
    raw = record['raw']
    c.require(128 * raw['maximum_interval_ticks'] < 1 << 32,
              'LSE modulo interval sum can itself wrap')
    partial = (raw['last'] - raw['first']) & c.MASK
    lower = raw['windows'] * raw['minimum_window_ticks'] + partial
    # TIM2 has PSC=83; TIM5 has PSC=0 and the same timer source. One extra
    # TIM2 tick encloses the endpoint phase uncertainty without an SI clock.
    upper = 84 * (last_tick - first_tick + 1)
    c.require(lower <= upper, 'LSE captures exceed enclosing timer span')
    c.require(upper < lower + (1 << 32), 'LSE enclosing span permits a hidden TIM5 revolution')
    return dict(protocol='lse-captured-span-bound-v1', scope='first-through-last-accepted-capture',
        first_tim2_tick=first_tick, last_tim2_tick=last_tick,
        enclosing_cycle_upper=upper, captured_modulo_cycle_lower=lower,
        unlocated_cycle_slack=upper-lower, counter_alias_excluded=True,
        endpoint_provenance_verified=False, capture_freshness_verified=False,
        full_metric_window_covered=False, frequency_floor_hz=None,
        physical_calibration_verified=False, timing_performance_accepted=False)
