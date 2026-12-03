"""Native layout and frozen firmware-owned LSE bracket; no device operations."""
import io
import struct

from elftools.elf.elffile import ELFFile
from elftools.common.exceptions import ELFError
import timing_calibration as c
import timing_lse_irq as reference
import timing_metrics_image as metrics

SYMBOL = 'CORTEXOS_LSE_PREPARED'
SIZE = 32
FIELDS = ('publication','stage','power_gate','power_cr','start_lo','start_hi','end_lo','end_hi')
BORROWED_SIZE = 36
BORROWED_FIELDS = FIELDS[:4]+('backup',)+FIELDS[4:]
NAMESPACE = ['CortexOS','bsp','f411_nucleo','lse','prepared']


def fields(size):
    c.require(type(size) is int and size in (SIZE,BORROWED_SIZE),'prepared LSE size/version')
    return FIELDS if size == SIZE else BORROWED_FIELDS


def region(layout):
    c.require(type(layout) is dict and {'symbol','address','bytes','field_offsets'} <= layout.keys(),
              'prepared LSE descriptor')
    names = fields(layout['bytes'])
    size = layout['bytes']
    c.require(layout['symbol'] == SYMBOL,
              'prepared LSE identity/size')
    c.require(type(layout['field_offsets']) is dict and set(layout['field_offsets']) == set(names)
              and all(type(layout['field_offsets'][name]) is int and layout['field_offsets'][name] == i*4
                      for i,name in enumerate(names)), 'prepared LSE field offsets')
    at = c.uint(layout['address'])
    c.require(at % 4 == 0 and 0x20000000 <= at <= 0x20010000-size, 'prepared LSE kernel region')
    return at,at+size


def bind(data):
    try:
        elf = ELFFile(io.BytesIO(data))
        c.require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM',
                  'prepared LSE architecture')
        found = elf.get_section_by_name('.symtab').get_symbol_by_name(SYMBOL)
        c.require(found is not None and len(found) == 1, 'unique prepared LSE symbol')
        symbol = found[0]
        size = symbol['st_size']
        names = fields(size)
        c.require(symbol['st_info']['type'] == 'STT_OBJECT'
                  and type(symbol['st_shndx']) is int, 'prepared LSE symbol type/size')
        section = elf.get_section(symbol['st_shndx'])
        at = symbol['st_value']
        c.require(section['sh_flags'] & 7 == 3 and section['sh_addr'] <= at
                  and at+size <= section['sh_addr']+section['sh_size'], 'prepared LSE section')
        variables = [d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
                     if d.tag == 'DW_TAG_variable' and d.attributes.get('DW_AT_name')
                     and d.attributes['DW_AT_name'].value == SYMBOL.encode()
                     and d.attributes.get('DW_AT_location')
                     and bytes(d.attributes['DW_AT_location'].value) == b'\x03'+struct.pack('<I',at)]
        c.require(len(variables) == 1, 'prepared LSE variable address')
        bank = reference.structure(variables[0].get_DIE_from_attribute('DW_AT_type'),
                                   'Prepared',NAMESPACE,size,dict(publication=0,payload=4))
        atomic = reference.structure(bank['publication'],'AtomicU32',['core','sync','atomic'],4,dict(v=0))
        cell = reference.structure(atomic['v'],'UnsafeCell<u32>',['core','cell'],4,dict(value=0))
        reference.scalar(cell['value'])
        cell = reference.structure(bank['payload'],'UnsafeCell<'+'::'.join(NAMESPACE)+'::Payload>',
                                   ['core','cell'],size-4,dict(value=0))
        owned_size = size-20
        payload = reference.structure(cell['value'],'Payload',NAMESPACE,size-4,
                                      dict(owned=0,start=owned_size,end=owned_size+8))
        owned_fields = dict(stage=0,power_gate=4,power_cr=8)
        if size == BORROWED_SIZE:owned_fields['backup'] = 12
        owned = reference.structure(payload['owned'],'Owned',NAMESPACE+['protocol'],owned_size,owned_fields)
        for field in owned.values():
            reference.scalar(field)
        for name in ('start','end'):
            metrics.type_layout(payload[name],('array',2,'u32'))
        layout = dict(symbol=SYMBOL,address=at,bytes=size,
                      field_offsets={name:4*i for i,name in enumerate(names)},
                      variable_die=variables[0].offset)
        region(layout)
        return layout
    except c.Refusal:
        raise
    except (ELFError,KeyError,IndexError,TypeError,ValueError,AttributeError,struct.error) as error:
        raise c.Refusal('invalid prepared LSE ELF/DWARF') from error


def evaluate(data,layout):
    region(layout)
    size = layout['bytes']
    c.require(type(data) is bytes and len(data) == size,'prepared LSE payload size/type')
    raw = dict(zip(fields(size),struct.unpack('<'+'I'*(size//4),data)))
    c.require(raw['publication'] == raw['stage'] == 4,'prepared LSE not stopped/released')
    c.require(raw['power_gate'] in (0,1 << 28),'prepared LSE saved power gate')
    c.require(raw.get('backup',0) in (0,3),'prepared LSE saved backup configuration')
    start = raw['start_lo'] | raw['start_hi'] << 32
    end = raw['end_lo'] | raw['end_hi'] << 32
    c.require(end > start,'prepared LSE non-increasing bracket')
    return dict(raw=raw,start_tick=start,end_tick=end,elapsed_ticks=end-start,
                record_integrity_verified=True,counter_alias_excluded=False,
                same_workload_window_verified=False,frequency_floor_hz=None,
                timing_performance_accepted=False)
