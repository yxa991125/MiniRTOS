"""Fixed-buffer FP evidence validation and three-snapshot stop observation."""
import re
import time

import app_isolation_observation as base
import context_policy
from context_probe_image import DOMAINS
from timing_calibration import parse_values, require


def spans(plan):
    if plan['inspection']['variant']>=9:
        import context_boundary
        return context_boundary.spans(plan)
    if plan['inspection']['variant']>=5:
        import context_irq
        return context_irq.spans(plan)
    result = []
    for name, value in plan['inspection']['runtime'].items():
        at, size = value['address'], value['bytes']
        require(type(at) is int and type(size) is int and at % 4 == 0 and size % 4 == 0
                and 0x20000000 <= at <= 0x20010000-size, 'bound kernel read span required')
        result.append((name, at, size//4))
    for i in range(plan['inspection']['count']):
        result.append(('state'+str(i), DOMAINS[i][0], 75))
    result += [(n, at, count) for n, at, count in base.LIVE]
    if plan['inspection']['variant'] == 4:
        result += [('nvic_enable',0xE000E100,3),('nvic_active',0xE000E300,3),
                   ('core_priorities',0xE000ED18,3),('demcr',0xE000EDFC,1),('ccr',0xE000ED14,1),
                   ('irq6_priority',0xE000E404,1),('irq38_priority',0xE000E424,1)]
    return result + [('cpacr',0xE000ED88,1), ('fpccr',0xE000EF34,1), ('fpdscr',0xE000EF3C,1)]


def command(plan):
    return 'list '+' '.join(f'{{*}}[read_memory 0x{at:08x} 32 {count}]' for _,at,count in spans(plan))


def decode(raw, plan):
    values, result, cursor = parse_values(raw), {}, 0
    require(len(values) == sum(count for _,_,count in spans(plan)), 'incomplete/extra context snapshot')
    for name,_,count in spans(plan):
        result[name] = values[cursor:cursor+count]
        cursor += count
    return result


def pattern(role):
    return [(0x11000000 if role == 1 else 0x55000000)+j*0x10101 for j in range(32)]+[
        0x00400001 if role == 1 else 0x00800010]


def validate_mixed(value, plan):
    require(plan['fixture_protocol'] == 'f411-fp-context-mixed-v2', 'distinct mixed observation protocol required')
    require(plan['inspection']['variant'] == 1 and plan['inspection']['trusted_mixed'] == dict(
        pid=4, rounds=64, state_bytes=212, stack_bytes=2048,
        raw_spin_begin=plan['inspection']['trusted_mixed']['raw_spin_begin'],
        raw_spin_end=plan['inspection']['trusted_mixed']['raw_spin_end'],
        switch_wrapper=plan['inspection']['trusted_mixed']['switch_wrapper']), 'mixed fixture selection changed')
    state = value['mixed']
    require(len(state) == 53 and len(value['mixed_stack']) == 512, 'mixed state/stack snapshot shape')
    require(state[:3] == [2,6,64] and state[3] >= 64 and state[4] == state[3]
            and state[5:7] == [0xFFFFFFFD,0xFFFFFFED] and 64 <= state[7] <= state[3]
            and state[8] == 1 and state[9] >= 63 and state[10] >= 63 and state[11] == 1,
            'missing trusted raw preemption, basic-to-extended return or blocking progress')
    require(state[12:20] == [0x77000000+i*0x10101 for i in range(8)]
            and state[20:] == [0x66000000+i*0x10101 for i in range(32)]+[0x00C00002],
            'trusted complete GPR/FP bank mismatch')
    return dict(trusted_pid=4, rounds=64, raw_saves=state[3], raw_restores=state[4],
                initial_control=2, restored_control=6, initial_return=0xFFFFFFFD, restored_return=0xFFFFFFED,
                ordinary_saves=state[9], ordinary_restores=state[10], complete_banks=True)


def validate(value, plan):
    if plan['inspection']['variant']>=9:
        import context_boundary
        return context_boundary.validate(value,plan)
    if plan['inspection']['variant']>=5:
        import context_irq
        return context_irq.validate(value,plan)
    require(set(value) == {n for n,_,_ in spans(plan)}, 'context snapshot fields')
    for name,_,count in spans(plan):
        require(type(value[name]) is list and len(value[name]) == count and
                all(type(v) is int and 0 <= v < 2**32 for v in value[name]), 'bad context field: '+name)
    spec = plan['inspection']
    variant, count = spec['variant'], spec['count']
    mixed = bool(spec.get('trusted_mixed'))
    proof = value['proof']
    require(len(proof) == 257 and proof[0] == 2, 'FP evidence is not completely published')
    w = proof[1:]
    positive = variant in (1,4)
    exception = 15 if positive else 6
    cfsr = 0 if positive else 1<<19
    require(w[:4] == [0x43584650,1,variant,0] and 0 <= w[4] <= 1001 and w[5] == exception
            and w[12:16] == [count+1+int(mixed),1,0,count] and w[45:48] == [cfsr,0,0]
            and w[246:] == [0]*10, 'FP result/context/disabled-watchdog header mismatch')
    require(value['tick'] == [w[4]] and value['trace'][0] == count+int(mixed) and value['trace'][5] == 0,
            'task/tick source does not match the stopped proof')
    require(value['mpu_type'] == [8<<8,5] and value['cfsr'] == [cfsr,0]
            and value['fpdscr'] == [0] and value['fpccr'][0] & 0xC0000001 == 0x80000000
            and w[8] & 0xC0000001 == 0x80000000, 'actual MPU/eager FP/fault register policy mismatch')
    require(value['debug_cr'] == [0,0] and value['optcr'][0] & (1<<5)
            and value['dhcsr'][0] & ((1<<19)|(1<<17)|2) == 0
            and value['icsr'][0] & 0x1ff == exception, 'halted/locked/debug-frozen or wrong active exception')
    require(value['rcc_csr'][0] & ((1<<29)|(1<<30)) == 0, 'watchdog reset flags after admitted software reset')
    for i in range(count):
        state = value['state'+str(i)]
        require(w[16+9*i:25+9*i] == state[66:75]
                and w[48+66*i:114+66*i] == state[:66], 'trusted proof differs from actual private registers/counters')
        require(state[67] == 0 and state[70] == 0 and state[72] == i+1, 'actor register mismatch/status/identity')
    for i in range(count,3):
        require(w[16+9*i:25+9*i] == [0]*9 and w[48+66*i:114+66*i] == [0]*66,
                'uncreated actor must not contribute fabricated evidence')
    if positive:
        require(w[4] >= 64 and w[9:11] == [1,2] and w[11] > 0 and w[43] == 15
                and w[44] & 0xF00000 == 0xF00000 and value['record'] == [0]*19,
                'missing trusted IRQ FP noise/Idle progress or unexpected fault')
        require(value['cpacr'][0] & 0xF00000 in (0x500000,0xF00000)
                and w[7] & 0xF00000 in (0x500000,0xF00000), 'FP access state invalid')
        for i in range(3):
            state = value['state'+str(i)]
            require(state[66] >= 64 and state[68:70] == ([7,7] if i < 2 else [3,3])
                    and state[71] == 1, 'actor did not repeatedly resume with the expected CONTROL')
            require(state[:33] == [0]*33 and state[33:66] == (pattern(i+1) if i < 2 else [0]*33),
                    'initial or retained full S0-S31/FPSCR bank differs')
    else:
        pid = 1 if variant == 2 else 2
        record = value['record']
        arena,size,stack,stack_size = DOMAINS[pid-1]
        require(record[:8] == [2,0x4358464C,1,19,6,1<<19,0,0xFFFFFFFD]
                and record[10:17] == [pid,arena,size,0,0,0,spec['fault_pc']]
                and record[9] & 1 == 1 and record[9] & 4 == 0
                and stack+32 <= record[8] <= stack+stack_size-32 and record[8] % 4 == 0
                and record[18] == record[8] and 0x2001E000 < record[17] <= 0x20020000,
                'real basic-frame NOCP/task/domain/PC publication required')
        require(value['cpacr'][0] & 0xF00000 == 0x500000 and w[7] & 0xF00000 == 0x500000,
                'unprivileged CP10/11 authority was not removed')
        denied = value['state'+str(pid-1)]
        require(denied[:68] == [0]*68 and denied[68:72] == [3,0,0,0], 'denied actor executed FP capture or initialized state')
        if variant == 2:
            require(w[9:11] == [0,0] and w[43:45] == [0,0], 'unauthorized first use was not the first actor')
        else:
            first = value['state0']
            require(first[:33] == [0]*33 and first[68:72] == [7,7,0,1]
                    and (first[33:66] == pattern(1) if first[66] else first[33:66] == [0]*33),
                    'revocation did not follow a clean initialized FP-capable task')
            require(w[9:11] == [1,2] and w[43] == 15 and w[44] & 0xF00000 == 0x500000
                    and denied[73:75] == [1,1], 'revocation/privileged IRQ return stimulus missing')
    result = dict(variant=variant, actual_roles=count, tick=w[4], expected_exception=exception,
                  minimum_rounds=min(value['state'+str(i)][66] for i in range(count)) if positive else 0,
                  real_nocp=not positive, full_register_banks=positive)
    if mixed:
        result['trusted_mixed'] = validate_mixed(value, plan)
    if variant == 4:
        result['interrupt_policy'] = context_policy.validate(value['policy'])
        require(value['nvic_enable'] == [64,64,0] and value['nvic_active'] == [0,0,0]
                and value['core_priorities'] == [0,0x10000000,0xF0F00000]
                and value['demcr'][0] & (15<<16) == 0 and value['ccr'][0] & 0x203 == 0x200
                and (value['irq6_priority'][0]>>16) & 255 == 0x20
                and (value['irq38_priority'][0]>>16) & 255 == 0,
                'live native interrupt configuration differs after restore/start')
    return result


def collect(reader, plan, emit, clock_ns=time.perf_counter_ns, sleep=time.sleep, resolution_ns=1):
    require(type(resolution_ns) is int and 0 < resolution_ns <= 1_000_000, 'coarse monotonic clock')
    request, start, records, previous = command(plan), clock_ns(), [], None
    first_after = None
    stable = ['proof','record','tick','trace']+['state'+str(i) for i in range(plan['inspection']['count'])]
    if plan['inspection'].get('trusted_mixed'): stable += ['mixed','mixed_stack']
    if plan['inspection']['variant']>=9:
        stable += ['marker','hardware_frame']
        if plan['inspection']['variant']==9: stable.append('stack')
    elif plan['inspection']['variant']>=5: stable += ['packet','guard']
    if plan['inspection']['variant'] == 4: stable.append('policy')
    for index in range(3):
        try:
            due = start+1_000_000_000+index*base.PERIOD_NS
            now = clock_ns()
            require(now >= (records[-1]['after_ns'] if records else start), 'host clock moved backwards')
            if now < due: sleep((due-now)/1_000_000_000)
            before = clock_ns()
            require(due <= before and before-start <= base.TOTAL_NS, 'sample start deadline')
            raw = reader._exchange(request)
            after = clock_ns()
            emit(dict(index=index,before_ns=before,after_ns=after,request=request,raw_hex=raw.hex()))
            require(0 <= after-before and after-before+2*resolution_ns <= base.READ_NS
                    and after-start+2*resolution_ns <= base.TOTAL_NS, 'read/total observation deadline')
            value = decode(raw, plan)
            result = validate(value, plan)
            if previous is not None:
                require(all(value[k] == previous[k] for k in stable), 'actor/kernel state progressed after terminal result')
                require(value['dhcsr'][0] & (1<<25) == 0, 'additional hardware reset during stop observation')
            else: first_after = after
            previous = value
            records.append(dict(before_ns=before,after_ns=after,observation=result))
        except Exception as error:
            reader.failed = True
            emit(dict(index=index,error=str(error),partial_raw_hex=getattr(reader,'last_raw',b'').hex()))
            raise
    span = records[-1]['before_ns']-first_after-2*resolution_ns
    require(span >= base.MIN_SPAN_NS, 'insufficient nonhalting stable span')
    return dict(status='context-ram-observation-only',samples=records,conservative_pc_span_ns=span,
                serial_verified=False,context_verified=False,complete_goal=False)


def validate_serial(raw, plan):
    if plan['inspection']['variant']>=9:
        import context_boundary
        return context_boundary.validate_serial(raw,plan)
    require(type(raw) is bytes and 0 < len(raw) <= 65536 and all(b in (10,13) or 32 <= b < 127 for b in raw),
            'corrupt/empty context serial capture')
    data = raw.replace(b'\r\n',b'\n')
    marker = b'boot ok (F411)\nreset=software\n'
    require(b'\r' not in data and data.count(marker) == 1, 'software-reset admission required')
    at = data.index(marker)
    lines = data[at:].decode('ascii').split('\n')
    require(len(lines) == 8 and lines[-1] == '' and lines[:2] == ['boot ok (F411)','reset=software'], 'exact complete terminal serial records required')
    match = re.fullmatch(r'MSP=0x([0-9a-f]{8}) PSP=0x00000000 VTOR=0x00000000',lines[2])
    require(match is not None and 0x2001E000 < int(match[1],16) <= 0x20020000 and int(match[1],16) % 8 == 0,
            'boot stack/vector context')
    spec = plan['inspection']
    vectors = spec['vectors']
    require(lines[3] == f"VEC PendSV=0x{vectors['pendsv']:08x} SysTick=0x{vectors['systick']:08x}"
            and lines[4] == 'cpu=84000000Hz', 'actual native vectors/nominal clock mismatch')
    prefix='IRQ_NATIVE' if spec['variant']>=5 else 'FP_NATIVE'
    trusted = ' trusted=1' if spec.get('trusted_mixed') else ''
    require(lines[5] == f"{prefix}_ARMED variant={spec['variant']} actors={spec['count']}{trusted} watchdog=false", 'fixture admission mismatch')
    if spec['variant']>=5: expected = 'IRQ_NATIVE_RESULT 0'
    elif spec['variant'] in (1,4): expected = 'FP_NATIVE_RESULT 0'
    else:
        pid = 1 if spec['variant'] == 2 else 2
        a,n,s,z = DOMAINS[pid-1]
        expected = (f'MPU_FAULT pid=Some({pid}) domain=Some(Protected(Domain {{ arena: Region {{ start: {a}, size: {n} }}, '
                    f'stack: Region {{ start: {s}, size: {z} }}, permissions: 0 }})) exception=6 cfsr=0x80000 hfsr=0x0 '
                    f"exc_return=0xfffffffd address=None bus_address=None pc=Some({spec['fault_pc']})")
    require(lines[6] == expected, 'missing/wrong FP result or actual fault diagnostic')
    return dict(serial_verified=True,pre_admission_bytes=at,watchdog_disabled=True,context_case=spec['case'])
