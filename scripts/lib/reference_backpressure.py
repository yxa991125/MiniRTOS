"""Offline-only fixed-image trigger/layout prerequisite; no hardware operations."""
import io
import struct

from capstone import Cs, CS_ARCH_ARM, CS_MODE_THUMB, CS_MODE_MCLASS
from capstone import arm
from elftools.elf.elffile import ELFFile
from elftools.dwarf.dwarf_expr import DWARFExprParser

import app_isolation_image as typed
from app_isolation_observation import field_type, location_piece
import reference_resources as resources
from timing_calibration import require
from timing_calibration_image import sha

PROTOCOL = 'reference-backpressure-preflight-v1'
IMAGES = {
    '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92': dict(profile='release',call_pc=0x0800c3a0,guard_preserved=True),
    '569F04B67AEA644C69D243136AFD3BBD3F4CB1D55368B69D747BF1F978DB5D3C': dict(profile='debug',call_pc=0x08023052,guard_preserved=True),
    'F1AB9BACFC02716D7F25278DB64E5B4A1C49D91B5075DFA017F924898AB9CA83': dict(profile='release',call_pc=0x0800c100),
    'CBEACBC1E6C980FAF5F6D6A500CA3BB375B575C223E8F53F52CBFF09DEF58666': dict(profile='debug',call_pc=0x08022dac),
    '9214A18D20A5069E4D4A4BF1D5D8727FED56736F0692D580C7A581B6EB282D0C': dict(profile='release',call_pc=0x0800c118),
    '41B5901CAFD5737F60537A56B09491F10274E5478DBA034E71F692F9B17B59D2': dict(profile='debug',call_pc=0x08022db8),
    '8E78F24B6DD50A364EF85612B00BDCCB38CEA5D209FAFF3D2832BC958FDDA106': dict(profile='release',call_pc=0x0800c118),
    '3273134A6A8E839521DD8AE4449D94A9A0CBA4853F1822AB6800E0DBCCE0DD65': dict(profile='debug',call_pc=0x08022db8),
    'D9A7E8AF1ECE61F555891CB754C600B34269CC034A1D4AFD7A6D58B6311599C9': dict(profile='debug',call_pc=0x08022db8,guard_preserved=True),
    'CFFDF5D4F34302DEDF7373BED67253716CC53C1620BFFE857D023615B2B4B2B2': dict(profile='release',call_pc=0x0800c0f8,guard_preserved=True),
    'B50F1EC84D423393E7B044D9832380C8B8B16FB82F412CBDB35BDC7C7E088FD7': dict(profile='debug',call_pc=0x08022dec,guard_preserved=True),
    '86B32458DFAA5D0CB92004072D02A98FFA2A967C9B8419EA81506F3403F5FF4B': dict(profile='debug',call_pc=0x08022dec,guard_preserved=True),
    '43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159': dict(profile='release',call_pc=0x0800c0f8,guard_preserved=True),
    'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69': dict(profile='release',call_pc=0x0800c0f8,guard_preserved=True),
    'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303': dict(profile='release',call_pc=0x0800c0f8,guard_preserved=True),
    '033EAEDDF78CF0F3C78C6DF137E6C45EB022CC506D11FE338B8A02A3F46AF880': dict(profile='debug',call_pc=0x08023284,guard_preserved=True),
    '65E128416E2E74D0697BE29AE1B7B70B2E80F800780752A8F202A6A41C94DC15': dict(profile='debug',call_pc=0x08023290,guard_preserved=True),
    'DB745BF0D112CF386859E16C932BF43227C6C7AA7583916B72AB95ECD0FF9349': dict(profile='release',call_pc=0x0800c13a,guard_preserved=True),
    '43BA35DEE6C6FFFE0B84FE9F4CD1FB884373D89A6B37A2835BA0F80D0758B2E6': dict(profile='release',call_pc=0x0800c13a,guard_preserved=True),
    '886BE69858186D6D15AA348EF1134C1007B808591D04A7585B0FC200364A1906': dict(profile='debug',call_pc=0x080232c8,guard_preserved=True),
}
INNER = ('inner', 'value', 'value', 'value')


def rx_capacity(data):
    """Bind the actual atomic RX array; total stream volume alone is not admission proof."""
    elf = ELFFile(io.BytesIO(data))
    rows = [s for s in elf.get_section_by_name('.symtab').iter_symbols()
            if '11APP_RX_RING' in s.name and s['st_info']['type'] == 'STT_OBJECT']
    require(len(rows) == 1, 'unique native APP RX ring required')
    symbol = rows[0]
    variables = [d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
        if d.tag == 'DW_TAG_variable' and d.attributes.get('DW_AT_linkage_name')
        and d.attributes['DW_AT_linkage_name'].value.decode() == symbol.name]
    require(len(variables) == 1, 'unique native APP RX type required')
    array = field_type(variables[0].get_DIE_from_attribute('DW_AT_type'), ('inner', 'bytes'))
    require(array.tag == 'DW_TAG_array_type', 'native RX atomic byte array required')
    dims = [d for d in array.iter_children() if d.tag == 'DW_TAG_subrange_type']
    require(len(dims) == 1 and dims[0].attributes['DW_AT_lower_bound'].value == 0, 'native RX array shape differs')
    count = dims[0].attributes['DW_AT_count'].value
    element = array.get_DIE_from_attribute('DW_AT_type')
    require(type(count) is int and count > 0 and count & (count-1) == 0
            and element.attributes['DW_AT_name'].value == b'AtomicU16'
            and typed.type_bytes(element) == 2 and typed.type_bytes(array) == count*2
            and symbol['st_size'] == count*2+12, 'native RX capacity/storage differs')
    section = elf.get_section(symbol['st_shndx'])
    require(section['sh_flags'] & 7 == 3 and 0x20000000 <= symbol['st_value']
            and symbol['st_value']+symbol['st_size'] <= 0x20010000, 'native RX owner outside kernel RAM')
    return dict(capacity_bytes=count, storage_bytes=symbol['st_size'], address=symbol['st_value'], symbol=symbol.name)


def trigger(elf, profile, expected_call):
    require(profile in ('debug','release'), 'unknown trigger profile')
    symbols = list(elf.get_section_by_name('.symtab').iter_symbols())
    def function(token, call_target=None):
        found = [s for s in symbols if token in s.name and s['st_info']['type'] == 'STT_FUNC']
        decoded = []
        for symbol in found:
            address = symbol['st_value'] & ~1
            decoder = Cs(CS_ARCH_ARM,CS_MODE_THUMB | CS_MODE_MCLASS);decoder.detail = True
            raw = typed.bytes_at(elf,address,symbol['st_size'],execute=True)
            code = list(decoder.disasm(raw,address))
            require(sum(i.size for i in code) == len(raw), 'incomplete trigger function decode')
            if call_target is None or any(i.mnemonic == 'bl' and len(i.operands) == 1
                and i.operands[0].type == arm.ARM_OP_IMM and i.operands[0].imm == call_target for i in code):
                decoded.append((symbol,code))
        require(len(decoded) == 1, 'unique trigger function/call target required: '+token)
        return decoded[0]
    current = expected_call in (0x0800c3a0, 0x08023052)
    block,_ = function('9scheduler16block_current_in17' if current else '9scheduler13block_current17')
    token = '5uarts5begin28_' if profile == 'debug' else '5uarts5begin17'
    owner,code = function(token,block['st_value'] & ~1)
    calls = [i for i in code if i.mnemonic == 'bl' and len(i.operands) == 1
        and i.operands[0].type == arm.ARM_OP_IMM and i.operands[0].imm == block['st_value'] & ~1]
    require(len(calls) == 1, 'one UART begin/block call required')
    call = calls[0];index = code.index(call)
    if current and profile == 'release':
        expected = [('add.w','sl, r8, r0, lsl #2'),('ldr','r0, [sp, #0x10]'),
            ('add.w','r1, sl, #4'),('ldm.w','r0, {r2, r3, r4, r5, r6}'),
            ('stm','r1!, {r2, r3, r4, r5, r6}'),('mov','r4, lr'),('strd','fp, ip, [sl, #0x18]')]
    elif current:
        expected = [('ldr','r0, [sp, #0x50]'),('ldr','r1, [sp, #0x18]'),('ldr','r2, [sp, #0x34]'),
            ('rsb','r2, r2, r2, lsl #3'),('add.w','r1, r1, r2, lsl #2'),('add','r2, sp, #0xf0'),
            ('ldm.w','r2!, {r3, ip, lr}'),('stm.w','r1!, {r3, ip, lr}'),
            ('ldm.w','r2, {r3, r4, ip, lr}'),('stm.w','r1, {r3, r4, ip, lr}'),
            ('ldr','r0, [r0]'),('movs','r1, #0'),('str','r1, [sp, #0x14]')]
    elif profile == 'release':
        expected = [('ldr','r1, [sp, #4]'),('add.w','ip, sb, r1, lsl #2'),
            ('ldm.w','r0, {r1, r3, r4, r5, r6}'),('add.w','r2, ip, #4'),
            ('stm','r2!, {r1, r3, r4, r5, r6}'),('strd','fp, lr, [ip, #0x18]')]
    else:
        expected = [('ldr','r0, [sp, #0x18]'),('ldr','r1, [sp, #0x30]'),
            ('rsb','r1, r1, r1, lsl #3'),('add.w','r0, r0, r1, lsl #2'),
            ('add','r1, sp, #0xec'),('ldm.w','r1!, {r2, r3, ip}'),
            ('stm.w','r0!, {r2, r3, ip}'),('ldm.w','r1, {r2, r3, ip, lr}'),
            ('stm.w','r0, {r2, r3, ip, lr}'),('movs','r0, #0'),('str','r0, [sp, #0x14]')]
    require(index >= len(expected), 'missing pending-copy prefix')
    prefix = code[index-len(expected):index]
    require([(i.mnemonic,i.op_str) for i in prefix] == expected, 'pending-copy prefix differs')
    require(index+1 < len(code) and code[index+1].address == call.address+4 and call.size == 4,
        'trigger is not the call return instruction')
    require(call.address == expected_call, 'candidate trigger address differs')
    return dict(owner=owner.name,call_pc=call.address,call_bytes=bytes(call.bytes).hex(),
        target=block['st_value'] & ~1,breakpoint_pc=code[index+1].address,
        return_instruction=dict(mnemonic=code[index+1].mnemonic,operands=code[index+1].op_str),
        prefix=[dict(pc=i.address,bytes=bytes(i.bytes).hex(),mnemonic=i.mnemonic,operands=i.op_str) for i in prefix],
        scope='Native pending copy before block call; runtime pid/action/ticket and halted consistency still required')


def option_shape(die):
    """Describe the actual variant metadata; do not infer active runtime variants."""
    parts = [c for c in die.iter_children() if c.tag == 'DW_TAG_variant_part']
    require(len(parts) == 1, 'one native Option variant part required')
    part = parts[0]
    require('DW_AT_discr' in part.attributes, 'native Option discriminant missing')
    discr = part.get_DIE_from_attribute('DW_AT_discr')
    offset = discr.attributes['DW_AT_data_member_location'].value
    width = typed.type_bytes(discr.get_DIE_from_attribute('DW_AT_type'))
    require(type(offset) is int and width in (1,4) and 0 <= offset <= typed.type_bytes(die)-width,
        'Option discriminant range')
    variants = []
    for variant in part.iter_children():
        if variant.offset == discr.offset:
            require(variant.tag == 'DW_TAG_member', 'Option discriminant must be a member')
            continue
        require(variant.tag == 'DW_TAG_variant', 'unexpected native variant child')
        members = [c for c in variant.iter_children() if c.tag == 'DW_TAG_member']
        require(len(members) == 1, 'one native variant payload required')
        member = members[0];payload = member.get_DIE_from_attribute('DW_AT_type')
        variants.append(dict(name=member.attributes['DW_AT_name'].value.decode(),
            discriminant=(variant.attributes['DW_AT_discr_value'].value if 'DW_AT_discr_value' in variant.attributes else None),
            offset=member.attributes['DW_AT_data_member_location'].value,
            payload_bytes=typed.type_bytes(payload),payload_die=payload.offset))
    require({v['name'] for v in variants} == {'None','Some'}, 'expected Option None/Some variants')
    return dict(bytes=typed.type_bytes(die),die=die.offset,discriminant_offset=offset,discriminant_bytes=width,variants=variants)


def validate_spans(spans):
    require(type(spans) is list and bool(spans), 'nonempty fixed span list required')
    names = set()
    ordered = []
    for row in spans:
        require(set(row) == {'name','address','bytes'}, 'unknown span key')
        name,address,size = row['name'],row['address'],row['bytes']
        require(type(name) is str and name and name not in names, 'duplicate/invalid span name')
        require(type(address) is int and type(size) is int and address%4 == size%4 == 0 and size > 0
            and 0x20000000 <= address <= 0x20020000-size, 'invalid fixed SRAM span')
        names.add(name);ordered.append((address,address+size))
    ordered.sort()
    require(all(end <= start for (_,end),(start,_) in zip(ordered,ordered[1:])), 'overlapping capture spans')
    require(sum(row['bytes'] for row in spans) <= 16384, 'capture byte ceiling exceeded')


def geometry(data):
    digest = sha(data)
    require(digest in IMAGES, 'unsupported ordinary backpressure image')
    candidate = IMAGES[digest]
    profile = candidate['profile']
    msp = resources.geometry(data)
    elf = ELFFile(io.BytesIO(data));symbols = list(elf.get_section_by_name('.symtab').iter_symbols())
    dwarf = elf.get_dwarf_info();parser = DWARFExprParser(dwarf.structs)
    variables = [d for cu in dwarf.iter_CUs() for d in cu.iter_DIEs() if d.tag == 'DW_TAG_variable'
        and 'DW_AT_location' in d.attributes and 'DW_AT_linkage_name' in d.attributes]
    types = {}
    def owner(token,size):
        found = [s for s in symbols if token in s.name and s['st_info']['type'] == 'STT_OBJECT']
        require(len(found) == 1, 'unique snapshot object: '+token)
        symbol = found[0]
        matches = [d for d in variables if symbol.name == d.attributes['DW_AT_linkage_name'].value.decode()
            or (token == '9scheduler11CURRENT_PID' and symbol.name == d.attributes['DW_AT_linkage_name'].value.decode()+'.0')]
        require(len(matches) == 1, 'unique typed snapshot object: '+token)
        variable = matches[0];die = variable.get_DIE_from_attribute('DW_AT_type')
        require(typed.type_bytes(die) == symbol['st_size'] == size, 'snapshot object size: '+token)
        at = location_piece(parser.parse_expr(variable.attributes['DW_AT_location'].value),size,0,size)
        require(at == symbol['st_value'] and at%4 == 0 and 0x20000000 <= at <= 0x20010000-size,
            'snapshot object address: '+token)
        section = elf.get_section(symbol['st_shndx'])
        require(section['sh_flags'] & 7 == 3 and section['sh_addr'] <= at <= section['sh_addr']+section['sh_size']-size,
            'snapshot object section: '+token)
        types[token] = die
        return dict(address=at,bytes=size,symbol=symbol.name,variable_die=variable.offset,type_die=die.offset)
    wait_bytes = 256 if candidate['call_pc'] in (0x0800c3a0, 0x08023052) else 252
    owners = dict(waits=owner('10protection5WAITS',wait_bytes),uart=owner('10protection5uarts5STATE',244),
        copies=owner('10protection6COPIES',4100),tx=owner('11APP_TX_RING',1040),
        current=owner('9scheduler11CURRENT_PID',4),ticks=owner('7systick5TICKS',4))
    wait_pending = field_type(types['10protection5WAITS'],(*INNER,'pending'))
    uart_pending = field_type(types['10protection5uarts5STATE'],(*INNER,'pending'))
    wait_element = wait_pending.get_DIE_from_attribute('DW_AT_type')
    uart_element = uart_pending.get_DIE_from_attribute('DW_AT_type')
    require(typed.type_bytes(wait_pending) == typed.type_bytes(uart_pending) == 8*28,
        'eight native pending records required')
    require(typed.type_bytes(wait_element) == typed.type_bytes(uart_element) == 28, 'native pending stride differs')
    layouts = dict(wait_option=option_shape(wait_element),uart_option=option_shape(uart_element))
    spans = [dict(name=name,address=row['address'],bytes=row['bytes']) for name,row in owners.items()]
    spans += [dict(name='msp_state',address=msp['state'],bytes=64),dict(name='paint_cookie',address=msp['cookie'],bytes=4),
        dict(name='msp',address=msp['msp'],bytes=msp['msp_bytes'])]
    validate_spans(spans)
    return dict(protocol=PROTOCOL,status='offline-trigger-layout-verified',profile=profile,elf_sha256=digest,
        trigger=trigger(elf,profile,candidate['call_pc']),owners=owners,option_layouts=layouts,spans=spans,msp=msp,
        hardware_access=False,hardware_entry_ready=False,live_wait_verified=False,coherent_snapshot_verified=False,
        full_resource_accepted=False,runtime_margin_accepted=False,timing_performance_accepted=False,complete_goal=False)
