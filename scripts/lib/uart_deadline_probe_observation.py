"""Fixed, ELF-bound UART deadline observations; no device access or software UART."""
import re
import time

import app_isolation_observation as base
from timing_calibration import parse_values, require, uint
from uart_deadline_probe_image import CASES

LIVE = (('systick', 0xE000E010, 2), ('nvic_enable', 0xE000E100, 3),
        ('nvic_active', 0xE000E300, 3), ('uart_sr', 0x40004400, 1),
        ('uart_cr1', 0x4000440C, 1))


def expected(plan):
    spec = plan['inspection']
    variant = spec['variant']
    require(type(variant) is int and 1 <= variant <= 12 and spec['case'] == CASES[variant - 1],
            'bound native UART case')
    kind, edge = divmod(variant - 1, 3)
    success, tx = edge == 0, kind in (1, 3)
    return dict(variant=variant, operation=13 + kind, edge=edge - 1, success=success, tx=tx,
                status=0 if success else 15 if kind == 1 else 8,
                value=(1, 4, 0, 0)[kind] if success else 0,
                recovered=int(not tx and not (kind == 0 and success)),
                tx_bytes=(1024 + 4 * int(kind == 1 and success)) if tx else 0,
                rx_bytes=int(not tx), delivery_ipsr=22 if edge < 2 else 15)


def spans(plan):
    spec = plan['inspection']
    expected(plan)
    require(spec['proof_bytes'] == 260 and spec['state_address'] == 0x20018008
            and spec['state_bytes'] == 540, 'fixed result/private State layout')
    proof = uint(spec['proof_address'])
    require(proof % 4 == 0 and 0x20000000 <= proof <= 0x20010000 - 260, 'kernel proof range')
    result = [('proof', proof, 65), ('state', spec['state_address'], 135)]
    sizes = dict(record=76, trace=36, tick=4, feeds=4, enabled=1, reset_reason=1)
    require(set(spec['runtime']) == set(sizes), 'exact production runtime fields')
    for name, size in sizes.items():
        obj = spec['runtime'][name]
        at = uint(obj['address'])
        require(obj['bytes'] == size and 0x20000000 <= at <= 0x20010000 - size
                and (size == 1 or at % 4 == 0), 'typed runtime range: ' + name)
        require(at + size <= proof or proof + 260 <= at, 'runtime overlaps proof')
        result.append((name, at & ~3, 1 if size == 1 else size // 4))
    intervals = sorted((v['address'], v['address'] + v['bytes']) for v in spec['runtime'].values())
    require(all(end <= start for (_, end), (start, _) in zip(intervals, intervals[1:])),
            'production runtime objects overlap')
    return result + list(base.LIVE) + list(LIVE)


def command(plan):
    return 'list ' + ' '.join(f'{{*}}[read_memory 0x{at:08x} 32 {n}]' for _, at, n in spans(plan))


def decode(raw, plan):
    words, result, cursor = parse_values(raw), {}, 0
    layout = spans(plan)
    require(len(words) == sum(n for _, _, n in layout), 'complete UART snapshot')
    for name, _, n in layout:
        result[name] = words[cursor:cursor + n]
        cursor += n
    return result


def scalar(value, plan, name):
    obj = plan['inspection']['runtime'][name]
    return ((value[name][0] >> (8 * (obj['address'] & 3))) & 255
            if obj['bytes'] == 1 else value[name][0])


def validate(value, plan):
    layout, want = spans(plan), expected(plan)
    require(set(value) == {n for n, _, _ in layout}, 'UART observation field set')
    aliases = {}
    for name, at, n in layout:
        require(type(value[name]) is list and len(value[name]) == n, 'UART field extent: ' + name)
        for i, word in enumerate(value[name]):
            uint(word)
            address = at + 4 * i
            require(address not in aliases or aliases[address] == word, 'contradictory aliased reads')
            aliases[address] = word
    require(value['proof'][0] == 2, 'UART terminal publication incomplete/failed')
    w = value['proof'][1:]
    require(w[:6] == [0x43585552, 1, want['variant'], want['operation'], want['edge'] & 0xFFFFFFFF, 20]
            and w[11:14] == [1, want['status'], want['value']]
            and w[15] == 3 and w[17] == want['delivery_ipsr']
            and w[18:28] == [1, int(want['success']), int(not want['success']), 0, 0, 0,
                             want['rx_bytes'], want['tx_bytes'], 0, 0]
            and w[30:34] == [0, 0, 0, 0] and w[34] == want['recovered']
            and w[35:] == [0] * 29, 'UART completion/result/unique winner proof')
    delta = lambda a, b: (a - b) & 0xFFFFFFFF
    require(delta(w[7], w[6]) == 20 and delta(w[8], w[7]) == (want['edge'] & 0xFFFFFFFF)
            and delta(w[9], w[6]) == (19 if want['success'] else 20)
            and 25 <= delta(w[10], w[6]) <= 2120
            and delta(scalar(value, plan, 'tick'), w[6]) >= delta(w[10], w[6])
            and delta(scalar(value, plan, 'tick'), w[6]) <= 2120, 'deadline/event/delivery/resume chronology')
    require(w[14] % 8 == w[16] % 8 == 0 and 0x20019020 <= w[14] <= 0x2001A000 - 32
            and 0x20019020 <= w[16] <= 0x2001A000, 'saved frame/entry PSP outside actor stack')
    state = value['state']
    require(state[:7] == [2, 1, want['status'], want['value'], want['recovered'], 3, w[16]]
            and state[7:] == ([0x5A5A5A5A] * 128 if want['tx'] else [0xD3] + [0] * 127),
            'actual private state/transfer bytes disagree with terminal proof')
    require(value['record'] == [0] * 19 and value['cfsr'] == [0, 0] and value['mpu_type'] == [0x800, 5]
            and value['debug_cr'] == [0, 0] and value['optcr'][0] & 32
            and value['rcc_csr'][0] & ((1 << 29) | (1 << 30)) == 0
            and value['dhcsr'][0] & ((1 << 19) | (1 << 18) | (1 << 17) | 2) == 0,
            'live MPU/fault/debug/watchdog state')
    require(scalar(value, plan, 'enabled') == scalar(value, plan, 'feeds') == 0
            and scalar(value, plan, 'reset_reason') == plan['inspection']['runtime']['reset_reason']['software_value'],
            'watchdog disabled/unfed/software reset epoch')
    require(value['icsr'][0] & 0x1FF == 11 and value['systick'][0] & 7 == 0
            and value['systick'][1] == 83999 and value['nvic_enable'] == [0, 0, 0]
            and value['nvic_active'] == [0, 0, 0], 'terminal SVC/clock/IRQ stop state')
    # TC may change while the last diagnostic character leaves the UART. Never
    # equate the pre-print SR copy with a later live SR or read the destructive DR.
    require(w[28] & 0x2F == value['uart_sr'][0] & 0x2F == 0
            and w[29] == value['uart_cr1'][0]
            and w[29] & ((1 << 13) | (1 << 5) | 12 | (1 << 7)) == ((1 << 13) | (1 << 5) | 12),
            'UART errors/pending RX/disabled peripheral or undrained TX interrupt')
    indices = plan['inspection']['runtime']['trace']['indices']
    require(set(indices) == set(base.TRACE_FIELDS) and set(indices.values()) == set(range(9)), 'trace layout')
    require(value['trace'][indices['task_creates']] == 2 and value['trace'][indices['task_deletes']] == 0
            and value['trace'][indices['priority_updates']] == 0
            and value['trace'][indices['task_unblocks']] >= 2, 'actor/blocker lifecycle trace')
    return {**want, 'registered': w[6], 'deadline': w[7], 'event': w[8], 'delivered': w[9],
            'selected': w[10], 'tick': scalar(value, plan, 'tick'), 'watchdog_disabled': True,
            'ram_verified': True, 'serial_verified': False, 'physical_verified': False, 'complete_goal': False}


def collect(reader, plan, emit, clock_ns=time.perf_counter_ns, sleep=time.sleep, resolution_ns=1):
    require(type(resolution_ns) is int and 0 < resolution_ns <= 1_000_000, 'host clock resolution')
    request, start, records, previous, first_after = command(plan), clock_ns(), [], None, None
    for index in range(3):
        try:
            due = start + 1_000_000_000 + index * base.PERIOD_NS
            now = clock_ns()
            require(now >= (records[-1]['after_ns'] if records else start), 'backward observation clock')
            if now < due:
                sleep((due - now) / 1e9)
            before = clock_ns()
            raw = reader._exchange(request)
            after = clock_ns()
            emit(dict(index=index, before_ns=before, after_ns=after, request=request, raw_hex=raw.hex()))
            require(due <= before <= after and after - before + 2 * resolution_ns <= base.READ_NS
                    and after - start + 2 * resolution_ns <= base.TOTAL_NS, 'UART observation read/window budget')
            value = decode(raw, plan)
            result = validate(value, plan)
            if previous is not None:
                stable = ['proof', 'state'] + list(plan['inspection']['runtime'])
                require(all(value[n] == previous[n] for n in stable) and value['dhcsr'][0] & (1 << 25) == 0,
                        'UART terminal state changed or core reset')
            else:
                first_after = after
            previous = value
            records.append(dict(before_ns=before, after_ns=after, observation=result))
        except Exception as error:
            reader.failed = True
            emit(dict(index=index, error=str(error), partial_raw_hex=getattr(reader, 'last_raw', b'').hex()))
            raise
    span = records[-1]['before_ns'] - first_after - 2 * resolution_ns
    require(span >= base.MIN_SPAN_NS, 'UART stop observation span too short')
    return dict(status='uart-deadline-ram-observation-only', samples=records,
                conservative_pc_span_ns=span, physical_verified=False, complete_goal=False)


def validate_serial(raw, plan, ram=None):
    want = expected(plan)
    require(type(raw) is bytes and 0 < len(raw) <= 65536
            and all(b in (10, 13) or 32 <= b < 127 for b in raw), 'strict native UART serial bytes')
    vectors = plan['inspection']['vectors']
    # The shared BSP banner is raw LF; the fixture encoder uses CRLF below.
    prefix = (rb'boot ok \(F411\)\nreset=software\n'
              rb'MSP=0x([0-9a-f]{8}) PSP=0x00000000 VTOR=0x00000000\n')
    match = re.match(prefix, raw)
    require(match is not None and 0x2001E000 < int(match[1], 16) <= 0x20020000
            and int(match[1], 16) % 8 == 0, 'complete fresh native boot/MSP')
    middle = (f"VEC PendSV=0x{vectors['pendsv']:08x} SysTick=0x{vectors['systick']:08x}\ncpu=84000000Hz\n"
              f"UART_DEADLINE_ARMED variant={want['variant']} operation={want['operation']} "
              f"rx_input={0 if want['tx'] else 211} watchdog=false\r\n").encode('ascii')
    payload = b'Z' * 1024 + (b'EDGE' if want['tx_bytes'] == 1028 else b'') if want['tx'] else b''
    require(raw[match.end():].startswith(middle + payload), 'exact armed record/physical payload')
    tail = raw[match.end() + len(middle) + len(payload):]
    result = re.fullmatch(rb'UART_DEADLINE_RESULT variant=([0-9]+) status=([0-9]+) value=([0-9]+) '
                          rb'registered=([0-9]+) deadline=([0-9]+) event=([0-9]+) delivered=([0-9]+) '
                          rb'selected=([0-9]+) tx_bytes=([0-9]+) rx_bytes=([0-9]+) valid=true\r\n', tail)
    require(result is not None, 'single complete UART terminal record')
    fields = ('variant', 'status', 'value', 'registered', 'deadline', 'event', 'delivered', 'selected', 'tx_bytes', 'rx_bytes')
    numbers = dict(zip(fields, (uint(int(v)) for v in result.groups())))
    require(all(v == b'0' or not v.startswith(b'0') for v in result.groups()), 'noncanonical terminal number')
    require(all(numbers[n] == want[n] for n in ('variant', 'status', 'value', 'tx_bytes', 'rx_bytes')), 'wire result case')
    delta = lambda a, b: (numbers[a] - numbers[b]) & 0xFFFFFFFF
    require(delta('deadline', 'registered') == 20 and delta('event', 'deadline') == want['edge'] & 0xFFFFFFFF
            and delta('delivered', 'registered') == (19 if want['success'] else 20)
            and 25 <= delta('selected', 'registered') <= 2120, 'wire result chronology')
    if ram is not None:
        require(ram['ram_verified'] is True and all(numbers[n] == ram[n] for n in fields), 'serial/RAM result disagreement')
    return dict(serial_verified=True, ram_cross_checked=ram is not None, result=numbers,
                payload_bytes=len(payload), physical_verified=False, complete_goal=False)
