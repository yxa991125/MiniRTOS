"""Typed read-only binding of the optional four-byte SVC envelope maximum."""
import io
import struct
from elftools.elf.elffile import ELFFile
from elftools.common.exceptions import ELFError
import timing_calibration as c
import timing_lse_irq as typed

SYMBOL='CORTEXOS_TIMING_SPAN'
PROTOCOL='svc-envelope-v1'
MAXIMUM=0x00ffffff
WITNESS_SYMBOL = 'CORTEXOS_TIMING_SPAN_WITNESS'
WITNESS_SIZE = 32
WITNESS_FIELDS = dict(cycles=16, ticks=20, slot=24, switches=28)
WITNESS_V2_SIZE = 32
WITNESS_V2_PROTOCOL = 'svc-envelope-witness-v2'
WITNESS_V2_FIELDS = dict(overall_cycles_slot=8, overall_ticks=12, overall_switches=16,
                         zero_switch_cycles_slot=20, zero_switch_ticks=24, zero_switch_samples=28)
DEFERRED_SYMBOL = 'CORTEXOS_TIMING_SVC_DEFERRED'
DEFERRED_SIZE = 36


def deferred_regions(plan):
    row = plan['svc_deferred']
    c.require('svc_envelope' in plan and row['protocol'] == 'svc-deferred-v1'
              and row['symbol'] == DEFERRED_SYMBOL and type(row['bytes']) is int
              and row['bytes'] == DEFERRED_SIZE and row['field_offsets'] == {'pending': 0, 'maximum': 32}
              and all(type(v) is int for v in row['field_offsets'].values()), 'deferred descriptor contract')
    at = c.uint(row['address'])
    c.require(at % 4 == 0 and 0x20000000 <= at <= 0x20010000 - DEFERRED_SIZE,
              'deferred record outside kernel RAM')
    occupied = list(plan['metrics'].values()) + list(plan['symbols'].values()) + [plan['svc_envelope']]
    for key in ('svc_envelope_witness', 'lse_irq_reference'):
        if key in plan:
            occupied.append(plan[key])
    c.require(all(at + DEFERRED_SIZE <= r['address'] or r['address'] + r['bytes'] <= at
                  for r in occupied), 'deferred record overlaps a metric or clock object')
    return at, at + DEFERRED_SIZE


def bind_deferred(data, plan):
    """Historical images without this symbol keep their original readout ABI."""
    try:
        elf = ELFFile(io.BytesIO(data))
        matches = elf.get_section_by_name('.symtab').get_symbol_by_name(DEFERRED_SYMBOL) or []
        if not matches:
            return None
        c.require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM'
                  and len(matches) == 1 and 'svc_envelope' in plan, 'deferred symbol/architecture contract')
        symbol = matches[0]
        at = symbol['st_value']
        c.require(symbol['st_info']['type'] == 'STT_OBJECT' and symbol['st_size'] == DEFERRED_SIZE
                  and isinstance(symbol['st_shndx'], int), 'deferred symbol type/size')
        section = elf.get_section(symbol['st_shndx'])
        c.require(section['sh_flags'] & 7 == 3 and section['sh_addr'] <= at
                  and at + DEFERRED_SIZE <= section['sh_addr'] + section['sh_size'], 'deferred section')
        variables = [d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
            if d.tag == 'DW_TAG_variable' and d.attributes.get('DW_AT_name')
            and d.attributes['DW_AT_name'].value == DEFERRED_SYMBOL.encode()
            and d.attributes.get('DW_AT_location')
            and bytes(d.attributes['DW_AT_location'].value) == b'\x03' + struct.pack('<I', at)
            and namespace(d) == ['cortexos_timing_runtime', 'engine']]
        c.require(len(variables) == 1, 'deferred DWARF variable/address ambiguity')
        bank = typed.structure(variables[0].get_DIE_from_attribute('DW_AT_type'),
            'Bank<cortexos_timing_runtime::envelope_state::Deferred>',
            ['cortexos_timing_runtime', 'engine'], DEFERRED_SIZE, {'__0': 0})
        cell = typed.structure(bank['__0'], 'UnsafeCell<cortexos_timing_runtime::envelope_state::Deferred>',
            ['core', 'cell'], DEFERRED_SIZE, {'value': 0})
        fields = typed.structure(cell['value'], 'Deferred', ['cortexos_timing_runtime', 'envelope_state'],
            DEFERRED_SIZE, {'pending': 0, 'maximum': 32})
        typed.scalar(fields['maximum'])
        array = fields['pending']
        c.require(array.tag == 'DW_TAG_array_type', 'deferred pending array')
        typed.scalar(array.get_DIE_from_attribute('DW_AT_type'))
        ranges = [d for d in array.iter_children() if d.tag == 'DW_TAG_subrange_type']
        c.require(len(ranges) == 1 and ranges[0].attributes['DW_AT_count'].value == 8,
                  'deferred pending capacity')
        row = dict(protocol='svc-deferred-v1', symbol=DEFERRED_SYMBOL, address=at,
            bytes=DEFERRED_SIZE, field_offsets={'pending': 0, 'maximum': 32}, variable_die=variables[0].offset)
        deferred_regions({**plan, 'svc_deferred': row})
        return row
    except c.Refusal:
        raise
    except (ELFError, KeyError, IndexError, StopIteration, TypeError, ValueError, AttributeError, struct.error) as error:
        raise c.Refusal('invalid deferred SVC ELF/DWARF layout') from error


def evaluate_deferred(data, maximum):
    c.require(type(data) is bytes and len(data) == DEFERRED_SIZE, 'deferred payload type/length')
    *pending, cycles = struct.unpack('<9I', data)
    c.require(not any(pending), 'frozen deferred records still pending')
    c.require(type(maximum) is int and 0 <= cycles <= maximum <= MAXIMUM
              and bool(cycles) == bool(maximum), 'deferred count outside enclosing envelope')
    return dict(protocol='svc-deferred-v1', observed=bool(cycles), maximum_cycles=cycles or None,
        scope='paired-nonblocking-handler-through-original-publication',
        paired_by_registered_task=True, original_handler_publisher_included=True,
        thread_resume_wait_included=False, exception_entry_and_return_included=False,
        own_record_store_and_postlude_included=False, overhead_subtracted=False,
        physical_calibration_verified=False, full_processing_cost_verified=False)


def witness_regions(plan):
    row = plan['svc_envelope_witness']
    c.require(type(row) is dict and {'protocol', 'symbol', 'bytes', 'field_offsets', 'address'} <= set(row),
              'witness descriptor contract')
    c.require('svc_envelope' in plan, 'witness requires original envelope')
    v2 = row['protocol'] == WITNESS_V2_PROTOCOL
    size, fields = (WITNESS_V2_SIZE, WITNESS_V2_FIELDS) if v2 else (WITNESS_SIZE, WITNESS_FIELDS)
    c.require(row['symbol'] == WITNESS_SYMBOL and type(row['bytes']) is int
              and row['bytes'] == size and row['protocol'] in ('svc-envelope-witness-v1', WITNESS_V2_PROTOCOL)
              and type(row['field_offsets']) is dict and row['field_offsets'] == fields
              and all(type(v) is int for v in row['field_offsets'].values()), 'witness descriptor contract')
    at = c.uint(row['address'])
    c.require(at % 4 == 0 and 0x20000000 <= at <= 0x20010000 - size,
              'witness outside kernel RAM')
    occupied = list(plan['metrics'].values()) + list(plan['symbols'].values()) + [plan['svc_envelope']]
    for key in ('lse_irq_reference', 'svc_deferred'):
        if key in plan:
            occupied.append(plan[key])
    c.require(all(at + size <= r['address'] or r['address'] + r['bytes'] <= at
                  for r in occupied), 'witness overlaps a metric or clock object')
    return at, at + size


def bind_witness(data, plan):
    """Optional exact typed record; absence preserves historical image bindings."""
    try:
        elf = ELFFile(io.BytesIO(data))
        c.require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM',
                  'witness ELF architecture')
        matches = elf.get_section_by_name('.symtab').get_symbol_by_name(WITNESS_SYMBOL) or []
        if not matches:
            return None
        c.require('svc_envelope' in plan and len(matches) == 1, 'witness without unique envelope binding')
        symbol = matches[0]
        at = symbol['st_value']
        size = symbol['st_size']
        c.require(symbol['st_info']['type'] == 'STT_OBJECT' and size == WITNESS_SIZE
                  and isinstance(symbol['st_shndx'], int), 'witness symbol type/size')
        section = elf.get_section(symbol['st_shndx'])
        c.require(section['sh_flags'] & 7 == 3 and section['sh_addr'] <= at
                  and at + size <= section['sh_addr'] + section['sh_size'], 'witness section')
        variables = [d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
            if d.tag == 'DW_TAG_variable' and d.attributes.get('DW_AT_name')
            and d.attributes['DW_AT_name'].value == WITNESS_SYMBOL.encode()
            and d.attributes.get('DW_AT_location')
            and bytes(d.attributes['DW_AT_location'].value) == b'\x03' + struct.pack('<I', at)
            and namespace(d) == ['cortexos_timing_runtime', 'engine']]
        c.require(len(variables) == 1, 'witness DWARF variable/address ambiguity')
        bank = typed.structure(variables[0].get_DIE_from_attribute('DW_AT_type'),
            'Bank<cortexos_timing_runtime::envelope_state::Witness>',
            ['cortexos_timing_runtime', 'engine'], size, {'__0': 0})
        cell = typed.structure(bank['__0'], 'UnsafeCell<cortexos_timing_runtime::envelope_state::Witness>',
            ['core', 'cell'], size, dict(value=0))
        members = {d.attributes['DW_AT_name'].value.decode() for d in cell['value'].iter_children()
                   if d.tag == 'DW_TAG_member'}
        c.require(members in ({'starts', 'maximum'}, {'starts', 'overall', 'zero_switch'}),
                  'witness member set')
        v2 = members == {'starts', 'overall', 'zero_switch'}
        witness = typed.structure(cell['value'], 'Witness', ['cortexos_timing_runtime', 'envelope_state'],
            size, dict(starts=0, overall=8, zero_switch=20) if v2 else dict(starts=0, maximum=16))
        array = witness['starts']
        c.require(array.tag == 'DW_TAG_array_type', 'witness starts must be an array')
        scalar = array.get_DIE_from_attribute('DW_AT_type')
        if v2:
            c.require(scalar.tag == 'DW_TAG_base_type' and scalar.attributes['DW_AT_name'].value == b'u16'
                      and scalar.attributes['DW_AT_byte_size'].value == 2
                      and scalar.attributes['DW_AT_encoding'].value == 7, 'witness starts must be u16')
        else:
            typed.scalar(scalar)
        ranges = [d for d in array.iter_children() if d.tag == 'DW_TAG_subrange_type']
        c.require(len(ranges) == 1 and ranges[0].attributes['DW_AT_count'].value == 4,
                  'witness requires four task counters')
        buckets = [('overall', 'PackedWitness', 12, dict(cycles_slot=0, ticks=4, switches=8)),
                   ('zero_switch', 'ZeroSwitchWitness', 12, dict(cycles_slot=0, ticks=4, samples=8))] if v2 else [
                   ('maximum', 'MaximumWitness', 16, {name: offset - 16 for name, offset in WITNESS_FIELDS.items()})]
        for member, name, byte_size, offsets in buckets:
            bucket = typed.structure(witness[member], name,
                ['cortexos_timing_runtime', 'envelope_state'], byte_size, offsets)
            for value in bucket.values():
                typed.scalar(value)
        result = dict(protocol=WITNESS_V2_PROTOCOL if v2 else 'svc-envelope-witness-v1', symbol=WITNESS_SYMBOL, address=at,
            bytes=size, field_offsets=dict(WITNESS_V2_FIELDS if v2 else WITNESS_FIELDS), variable_die=variables[0].offset,
            witness_type_die=cell['value'].offset)
        witness_regions({**plan, 'svc_envelope_witness': result})
        return result
    except c.Refusal:
        raise
    except (ELFError, KeyError, IndexError, StopIteration, TypeError, ValueError, AttributeError, struct.error) as error:
        raise c.Refusal('invalid SVC witness ELF/DWARF layout') from error


def evaluate_witness(data, maximum, protocol=None):
    c.require(type(data) is bytes and len(data) == WITNESS_SIZE, 'witness payload type/length')
    c.require(protocol in (None, 'svc-envelope-witness-v1', WITNESS_V2_PROTOCOL), 'unknown witness protocol')
    v2 = protocol == WITNESS_V2_PROTOCOL
    if v2:
        words = struct.unpack('<4H6I', data)
        packed, ticks, switches, zero_packed, zero_ticks, samples = words[4:]
        c.require(switches <= 0xffff, 'witness switch delta exceeds 16-bit bound')
        c.require((packed | zero_packed) & 0xfc000000 == 0, 'witness reserved bits')
        cycles, slot = packed & MAXIMUM, packed >> 24
        zero_cycles, zero_slot = zero_packed & MAXIMUM, zero_packed >> 24
    else:
        cycles, ticks, slot, switches = struct.unpack('<8I', data)[4:]
    c.require(type(maximum) is int and 0 <= maximum <= MAXIMUM and cycles == maximum,
              'witness does not match original envelope maximum')
    c.require(slot < 4 and ticks <= 1_000_000 and cycles <= 84 * (ticks + 1), 'witness sample bounds')
    c.require(cycles > 0 or (ticks, slot, switches) == (0, 0, 0), 'empty witness contains a sample')
    result = dict(protocol=WITNESS_V2_PROTOCOL if v2 else 'svc-envelope-witness-v1', observed=bool(cycles), maximum_cycles=cycles,
        tim2_ticks=ticks, arena_slot=slot, context_switch_delta=switches,
        context_switch_path_observed=bool(switches), different_task_execution_proven=False,
        same_maximum_verified=True,
        zero_switch_count_proves_irq_absence=False, scheduling_cost_subtracted=False,
        physical_calibration_verified=False, timing_performance_accepted=False)
    if v2:
        if samples == 0:
            c.require(zero_packed == zero_ticks == 0 and (cycles == 0 or switches > 0),
                      'empty zero-switch bucket inconsistent with overall witness')
        else:
            c.require(0 < zero_cycles <= cycles and zero_slot < 4 and zero_ticks <= 1_000_000
                      and zero_cycles <= 84 * (zero_ticks + 1), 'zero-switch sample bounds')
        c.require(not (cycles > 0 and switches == 0) or (samples >= 1 and zero_cycles == cycles),
                  'zero-switch maximum inconsistent with overall witness')
        result.update(switch_counter_width_bits=16,
            zero_switch_observed=bool(samples), zero_switch_maximum_cycles=zero_cycles if samples else None,
            zero_switch_nominal_counter_span_us=(zero_cycles + 83) // 84 if samples else None,
            zero_switch_tim2_ticks=zero_ticks if samples else None,
            zero_switch_arena_slot=zero_slot if samples else None, zero_switch_samples=samples,
            zero_switch_full_caller_envelope_included=True, zero_switch_preemption_may_include_irq=True)
    return result

def namespace(die):
    result=[];parent=die.get_parent()
    while parent:
        if parent.tag=='DW_TAG_namespace' and 'DW_AT_name' in parent.attributes:
            result.append(parent.attributes['DW_AT_name'].value.decode())
        parent=parent.get_parent()
    return list(reversed(result))

def field(die,name,ns,member):
    c.require(die.tag=='DW_TAG_structure_type' and die.attributes['DW_AT_name'].value.decode()==name
              and namespace(die)==ns and die.attributes['DW_AT_byte_size'].value==4,'envelope type identity/size')
    fields=[d for d in die.iter_children() if d.tag=='DW_TAG_member']
    c.require(len(fields)==1 and fields[0].attributes['DW_AT_name'].value.decode()==member
              and fields[0].attributes['DW_AT_data_member_location'].value==0
              and not any(k in fields[0].attributes for k in ('DW_AT_bit_offset','DW_AT_data_bit_offset','DW_AT_bit_size')),
              'envelope field identity/offset')
    return fields[0].get_DIE_from_attribute('DW_AT_type')

def regions(plan):
    row=plan['svc_envelope']
    c.require(row['protocol']==PROTOCOL and row['symbol']==SYMBOL and row['bytes']==4
              and row['layout']=={'kind':'u32','bytes':4},'envelope descriptor contract')
    address=c.uint(row['address'])
    c.require(address%4==0 and 0x20000000<=address<=0x20010000-4,'envelope address outside kernel RAM')
    occupied=list(plan['metrics'].values())+list(plan['symbols'].values())
    c.require(all(address+4<=r['address'] or r['address']+r['bytes']<=address for r in occupied),
              'envelope overlaps a metric or clock object')

def bind(data,plan,enabled):
    c.require(type(enabled) is bool,'envelope build flag must be boolean')
    try:
        elf=ELFFile(io.BytesIO(data))
        matches=elf.get_section_by_name('.symtab').get_symbol_by_name(SYMBOL) or []
        c.require(bool(matches)==enabled,'envelope flag/symbol mismatch')
        if not enabled:return None
        c.require(len(matches)==1,'unique envelope symbol required')
        symbol=matches[0];address=symbol['st_value']
        c.require(symbol['st_info']['type']=='STT_OBJECT' and symbol['st_size']==4
                  and isinstance(symbol['st_shndx'],int),'envelope symbol type/size')
        section=elf.get_section(symbol['st_shndx'])
        c.require(section['sh_flags']&7==3 and section['sh_addr']<=address
                  and address+4<=section['sh_addr']+section['sh_size'],'envelope section is not writable non-executable RAM')
        variables=[d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
            if d.tag=='DW_TAG_variable' and d.attributes.get('DW_AT_name')
            and d.attributes['DW_AT_name'].value.decode()==SYMBOL
            and 'DW_AT_location' in d.attributes
            and bytes(d.attributes['DW_AT_location'].value)==b'\x03'+struct.pack('<I',address)
            and namespace(d)==['cortexos_timing_runtime','engine']]
        c.require(len(variables)==1,'envelope DWARF variable/address ambiguity')
        value=variables[0].get_DIE_from_attribute('DW_AT_type');types=[value.offset]
        value=field(value,'Bank<cortexos_timing_runtime::envelope_state::Envelope>',
                    ['cortexos_timing_runtime','engine'],'__0');types.append(value.offset)
        value=field(value,'UnsafeCell<cortexos_timing_runtime::envelope_state::Envelope>',
                    ['core','cell'],'value');types.append(value.offset)
        value=field(value,'Envelope',['cortexos_timing_runtime','envelope_state'],'word');types.append(value.offset)
        c.require(value.tag=='DW_TAG_base_type' and value.attributes['DW_AT_name'].value==b'u32'
                  and value.attributes['DW_AT_byte_size'].value==4 and value.attributes['DW_AT_encoding'].value==7,
                  'envelope word is not u32')
        row=dict(protocol=PROTOCOL,symbol=SYMBOL,address=address,bytes=4,layout={'kind':'u32','bytes':4},
                 variable_die=variables[0].offset,type_dies=types)
        regions({**plan,'svc_envelope':row})
        return row
    except c.Refusal:raise
    except (ELFError,KeyError,IndexError,StopIteration,TypeError,ValueError,struct.error) as error:
        raise c.Refusal('invalid SVC envelope ELF/DWARF layout') from error

def evaluate(data,nonblocking_samples):
    c.require(type(data) is bytes and len(data)==4,'envelope payload/type length')
    word=int.from_bytes(data,'little')
    c.require(word&~MAXIMUM==0,'frozen envelope is invalid, pending or has reserved bits')
    c.require(not nonblocking_samples or word>0,'nonblocking SVC samples without an envelope maximum')
    return dict(observed=bool(word),maximum_upper_cycles=word if word else None,
        nominal_counter_span_us=(word+83)//84 if word else None,
        nominal_envelope_within_100_us=(word+83)//84<=100 if word else None,
        original_nonblocking_samples=nonblocking_samples,
        target_exception_enter_handler_return_included=True,marker_boundary_and_thread_cost_included=True,
        preemption_may_be_included=True,overhead_subtracted=False,
        physical_calibration_verified=False,full_processing_cost_verified=False)
