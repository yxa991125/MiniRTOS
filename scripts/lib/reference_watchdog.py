"""Offline, exact-image sleep stimulus checks. No transport or device writes."""
import io
import struct

from capstone import Cs, CS_ARCH_ARM, CS_MODE_THUMB, CS_MODE_MCLASS
from elftools.elf.elffile import ELFFile

import app_isolation_image as typed
from reference_resources import geometry as resource_geometry
from timing_calibration import require, uint
from timing_calibration_image import sha

PROTOCOL = 'reference-watchdog-sleep-stimulus-v1'
ELF_SHA256 = '43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159'
CLOCK_SLEEP = 0x43580102
CLOCK_HANDLE = 0xC0010700
SLEEP_MS = 10_000
REGISTERS = ('pc', 'msp', 'psp', 'sp', 'control', 'xpsr', 'basepri', 'primask',
             'faultmask', 'r0', 'r1', 'r2', 'r3')
DEBUG = ('dhcsr', 'dfsr', 'freeze', 'cfsr', 'hfsr', 'current_pid', 'watchdog_enabled', 'feeds')
SITES = {
    'member-heartbeat-loss': dict(role='rx', pid=2, symbol='9rx_worker3run17h',
        owner=0x0801444c, owner_bytes=0x3ae, pc=0x08014680,
        stack_start=0x2001c820, stack_end=0x2001d000, request_offset=32,
        original_ms=20, prefix='40f202100199c4f2583008aa042301df'),
    'health-worker-stall': dict(role='health', pid=4, symbol='13health_worker3run17h',
        owner=0x08001ada, owner_bytes=0x32e, pc=0x08001b22,
        stack_start=0x2001b020, stack_end=0x2001c000, request_offset=84,
        original_ms=250, prefix='40f202102146c4f2583015aa042301df'),
}
IMAGE_SITES = {
    '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92': {
        'member-heartbeat-loss': dict(SITES['member-heartbeat-loss'],
            owner=0x08013f5e, owner_bytes=0x3ae, pc=0x08014192),
        'health-worker-stall': dict(SITES['health-worker-stall'],
            owner=0x08001b08, owner_bytes=0x32e, pc=0x08001b50),
    },
    ELF_SHA256: SITES,
    'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69': {
        **SITES,
        'member-heartbeat-loss': dict(SITES['member-heartbeat-loss'], owner=0x08014344, pc=0x08014578),
    },
    'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303': {
        **SITES,
        'member-heartbeat-loss': dict(SITES['member-heartbeat-loss'], owner=0x08014666, pc=0x0801489A),
    },
    'DB745BF0D112CF386859E16C932BF43227C6C7AA7583916B72AB95ECD0FF9349': {
        **SITES,
        'member-heartbeat-loss': dict(SITES['member-heartbeat-loss'], owner=0x080146AA, pc=0x080148DE),
    },
    '43BA35DEE6C6FFFE0B84FE9F4CD1FB884373D89A6B37A2835BA0F80D0758B2E6': {
        **SITES,
        'member-heartbeat-loss': dict(SITES['member-heartbeat-loss'], owner=0x0801472C, pc=0x08014960),
    },
}


def _plan(case, elf_sha256=ELF_SHA256):
    require(type(case) is str and case in SITES, 'only the two reviewed loss scenarios are supported')
    require(type(elf_sha256) is str and elf_sha256 in IMAGE_SITES, 'exact bound ordinary Release required')
    return dict(protocol=PROTOCOL, elf_sha256=elf_sha256, profile='release', case=case,
        site=dict(IMAGE_SITES[elf_sha256][case]), sleep_ms=SLEEP_MS, hardware_entry_ready=False,
        hardware_access=False, physical_timing_accepted=False, complete_goal=False)


def geometry(data, case):
    """Prove actual instruction boundaries, identity and registered stack layout."""
    require(type(data) is bytes, 'exact ordinary Release ELF bytes required')
    plan = _plan(case, sha(data))
    resources = resource_geometry(data)
    site = plan['site']
    require([site['stack_start'], site['stack_end']-site['stack_start']]
            == resources['psp_ranges'][site['pid']], 'registered PSP geometry differs')
    elf = ELFFile(io.BytesIO(data))
    symbols = list(elf.get_section_by_name('.symtab').iter_symbols())
    matches = [s for s in symbols if site['symbol'] in s.name and s['st_info']['type'] == 'STT_FUNC']
    require(len(matches) == 1, 'unique production worker function required')
    owner = matches[0]
    require(owner['st_value'] == site['owner'] | 1 and owner['st_size'] == site['owner_bytes'],
            'native worker boundary differs')
    code = typed.bytes_at(elf, site['owner'], site['owner_bytes'], execute=True)
    decoder = Cs(CS_ARCH_ARM, CS_MODE_THUMB | CS_MODE_MCLASS)
    instructions = list(decoder.disasm(code, site['owner']))
    require(sum(i.size for i in instructions) == site['owner_bytes'], 'worker disassembly incomplete')
    matches = [i for i, instruction in enumerate(instructions) if instruction.address == site['pc']]
    require(len(matches) == 1 and matches[0] >= 5, 'SVC must be an actual instruction boundary')
    prefix = instructions[matches[0]-5:matches[0]+1]
    require([i.mnemonic for i in prefix] == ['movw', 'ldr' if site['pid'] == 2 else 'mov',
                                          'movt', 'add', 'movs', 'svc']
            and b''.join(bytes(i.bytes) for i in prefix).hex() == site['prefix']
            and bytes(prefix[-1].bytes) == b'\x01\xdf', 'native ClockSleep argument prefix differs')
    return plan


def validate_hit(plan, registers, debug, request):
    """Derive one four-byte edit from copied data; this does not acquire ownership.

    A future formal HIL transaction must prove live halt/FPB/freeze ownership,
    exact image and trusted current PID, capture twice, then revalidate before
    any write. This function alone does not authorize or perform a transaction.
    """
    require(type(plan) is dict, 'fixed validated plan required')
    expected = _plan(plan.get('case'), plan.get('elf_sha256'))
    require(plan == expected and all(type(plan[k]) is type(v) for k, v in expected.items())
            and all(type(plan['site'][k]) is type(v) for k, v in expected['site'].items()),
            'fixed typed plan required')
    require(type(registers) is dict and set(registers) == set(REGISTERS), 'complete exact register set required')
    require(type(debug) is dict and set(debug) == set(DEBUG), 'complete exact debug snapshot required')
    for value in (*registers.values(), *debug.values()): uint(value)
    r, d, s = registers, debug, plan['site']
    require(r['pc'] == s['pc'] and r['control'] == 3
            and r['xpsr'] & 0x0700ffff == 0x01000000
            and r['basepri'] == r['primask'] == r['faultmask'] == 0,
            'unprivileged basic Thread at exact SVC with zero masks required')
    require(r['sp'] == r['psp'] and r['psp'] % 8 == 0
            and s['stack_start']+72 <= r['psp'] <= s['stack_end']-s['request_offset']-4,
            'live registered PSP and room for the basic save prefix required')
    require(0x2001e000 < r['msp'] <= 0x20020000 and r['msp'] % 8 == 0, 'kernel exception stack required')
    require(r['r0'] == CLOCK_SLEEP and r['r1'] == CLOCK_HANDLE and r['r3'] == 4
            and r['r2'] == r['psp']+s['request_offset'], 'exact existing ClockSleep request required')
    require(d['dhcsr'] & ((1 << 19) | (1 << 17) | (1 << 25) | 1) == (1 << 17) | 1
            and d['dfsr'] == 2 and d['freeze'] == 0x1800
            and d['cfsr'] == d['hfsr'] == 0,
            'owned breakpoint halt, temporary watchdog freeze and no reset/lock/fault required')
    require(d['current_pid'] == s['pid'] and d['watchdog_enabled'] == 1 and d['feeds'] > 0,
            'actual selected member and already-feeding normal watchdog required')
    require(type(request) is bytes and request == struct.pack('<I', s['original_ms']),
            'unchanged original sleep argument required')
    return dict(protocol=PROTOCOL, case=plan['case'], pid=s['pid'],
        address=r['r2'], bytes=4, original_hex=request.hex(),
        replacement_hex=struct.pack('<I', SLEEP_MS).hex(), sleep_ms=SLEEP_MS,
        hardware_entry_ready=False, hardware_access=False, complete_goal=False)
