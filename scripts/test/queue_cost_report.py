"""Strict paired QueueSend fixture records. No synthetic timing acceptance."""
import argparse
import json
import re
import statistics
import struct
from pathlib import Path

FIELDS = ("sequence case pid slot tag payload wait_kind wait_ticks occupied receivers "
          "senders due expired pumps status outcome phase start_switches end_switches "
          "envelope_cycles envelope_ticks handler_cycles envelope_flags q_valid").split()


def condition(index):
    if type(index) is not int or not 0 <= index < 32:
        raise ValueError('unknown case')
    c = dict(case=index, payload=130, wait_kind=index % 2, occupied=0,
             receivers=0, senders=0, due=0)
    if index < 8:
        c['payload'] = [0, 3, 130, 512][index // 2]
    elif index < 12:
        c['occupied'] = 4 if index < 10 else 8
    elif index < 16:
        c['receivers'] = 1 if index < 14 else 3
    elif index < 20:
        c.update(occupied=8, senders=1 if index < 18 else 3)
    elif index < 24:
        c.update(occupied=4, due=1 if index < 22 else 3)
    elif index < 28:
        c.update(payload=512, receivers=1 if index < 26 else 3)
    elif index < 30:
        c.update(payload=512, occupied=4, wait_kind=1, due=1 if index == 28 else 3)
    else:
        c.update(payload=512, occupied=8)
    c['wait_ticks'] = 100 if c['wait_kind'] else 0
    c['outcome'] = (2 if c['wait_kind'] else 1) if c['occupied'] == 8 else 0
    c['returned'] = 15 if c['occupied'] == 8 else 0
    c['status'] = 15 if c['outcome'] == 1 else 0
    c['expired'] = c['due']
    c['phase'] = 2
    c['valid'] = 1
    return c


def check_call(r, c, sequence):
    if r['sequence'] != sequence or any(r.get(k) != v for k, v in c.items()):
        raise ValueError(f'call/state mismatch at {sequence}')
    if not 1 <= r['pumps'] <= 16:
        raise ValueError('pump count')


def qemu_report(text, index):
    c = condition(index)
    start = f'QUEUE_COST_START case={index} samples=8 mpu=true trace_hook=false target_timing=false'
    result = (f'QUEUE_COST_RESULT case={index} samples=8 roles=5 real_waits=true '
              f'deferred={8 if c["due"] else 0} source=test-io target_timing=false valid=true')
    for prefix, exact in [('QUEUE_COST_START', start), ('QUEUE_COST_RESULT', result),
                          ('PASS MPU', 'PASS MPU case=queue-cost functional=true')]:
        lines = [s.strip() for s in text.splitlines() if s.startswith(prefix)]
        if lines != [exact]:
            raise ValueError('missing/duplicate/invalid ' + prefix)
    if re.search(r'(?mi)^\s*FAIL\b|panic:', text):
        raise ValueError('CPU failure')
    rows = []
    names = ('case sequence payload wait_kind wait_ticks occupied receivers senders '
             'due expired pumps status outcome returned phase valid').split()
    pattern = ' '.join(f'{k}=(\\d+)' for k in names)
    for line in text.splitlines():
        if not line.startswith('QUEUE_COST_CALL'):
            continue
        m = re.fullmatch('QUEUE_COST_CALL ' + pattern, line.strip())
        if not m:
            raise ValueError('malformed call')
        r = dict(zip(names, map(int, m.groups())))
        check_call(r, c, len(rows) + 1)
        rows.append(r)
    if len(rows) != 8:
        raise ValueError('requires exactly eight CPU calls')
    return dict(case=index, records=rows, functional_passed=True,
                hardware_performance_accepted=False, source='real-MPU-QEMU-test-io')


def decode(data, variant):
    if variant not in ('coarse', 'fine', 'control') or len(data) != 1100:
        raise ValueError('fixture layout or variant')
    w = struct.unpack('<275I', data)
    index, status, completed, deferred, active = w[:5]
    c = condition(index)
    if (status, completed, active, deferred) != (3, 8, 0, 8 if c['due'] else 0):
        raise ValueError('incomplete fixture')
    pids = w[6:11]
    if len(set(pids)) != 5 or not all(1 <= p < 8 for p in pids):
        raise ValueError('invalid principals')
    rows = []
    for i in range(8):
        raw = w[11 + 32 * i:11 + 32 * (i + 1)]
        r = dict(zip(FIELDS, raw[:24]))
        r.update(q=list(raw[24:31]), valid=raw[31], returned=w[267 + i])
        check_call(r, c, i + 1)
        if r['pid'] != pids[0] or r['slot'] != 8 or r['tag'] != 0x51430000 | (i + 1):
            raise ValueError('unselected target call')
        if not 0 < r['handler_cycles'] < 2**31 or not 0 < r['envelope_cycles'] < 2**31:
            raise ValueError('invalid cycle count')
        if r['envelope_flags'] != 0x100 | r['outcome']:
            raise ValueError('unpaired START/END')
        switches = (r['end_switches'] - r['start_switches']) & 0xffffffff
        if switches >= 2**31:
            raise ValueError('switch counter ordering')
        r['switches'] = switches
        r['classification'] = ('blocked-and-resumed' if r['outcome'] == 2 else
                               'nonblocking-switched' if switches else
                               'immediate-error' if r['status'] else 'immediate-success')
        if variant == 'fine':
            if r['q_valid'] != 0x7f:
                raise ValueError('missing/duplicate Q point')
            d = [(b - a) & 0xffffffff for a, b in zip(r['q'], r['q'][1:])]
            if any(x >= 2**31 for x in d):
                raise ValueError('Q order')
            r['q_cycles'] = d
        elif r['q_valid'] or any(r['q']):
            raise ValueError('unexpected fine instrumentation')
        rows.append(r)
    cycles = [r['envelope_cycles'] for r in rows]
    return dict(case=index, variant=variant, records=rows,
                envelope=dict(minimum=min(cycles), median=statistics.median(cycles), maximum=max(cycles)),
                acceptance=False, fixed_probe_cost_subtracted=False)


def correlate_stages(report, stage_data):
    from svc_stage_report import decode as decode_stages
    stages = decode_stages(stage_data)
    if report['variant'] == 'control':
        raise ValueError('control must not have stages')
    if len(stages['records']) != 8:
        raise ValueError('requires eight stage records')
    for call, stage in zip(report['records'], stages['records']):
        if (stage['sequence'], stage['operation'], stage['arena'], stage['payload'],
            stage['wait_kind'], stage['wait_ticks'], stage['status'], stage['outcome'],
            stage['expired'], stage['queue_steps'], stage['timing_phase']) != (
                call['sequence'], 6, 0x20018000, call['payload'], call['wait_kind'] + 1,
                call['wait_ticks'], call['status'], call['outcome'], call['expired'], call['pumps'], 2):
            raise ValueError('stage/call correlation mismatch')
        call['stages'] = stage
        if report['variant'] == 'fine':
            p4, p5 = stage['stamps']['P4'], stage['stamps']['P5']
            service = (p5 - p4) & 0xffffffff
            positions = [(q-p4) & 0xffffffff for q in call['q']]
            if service >= 2**31 or any(q > service for q in positions):
                raise ValueError('Q points outside this call service interval')
            call['service_cycles'] = service
            call['q_sum_cycles'] = sum(call['q_cycles'])
            call['service_outside_q_cycles'] = service - call['q_sum_cycles']
    return report


if __name__ == '__main__':
    p = argparse.ArgumentParser()
    p.add_argument('input', type=Path)
    p.add_argument('output', type=Path)
    p.add_argument('--qemu', type=int)
    p.add_argument('--variant', choices=['coarse', 'fine', 'control'])
    p.add_argument('--stages', type=Path)
    a = p.parse_args()
    if (a.qemu is None) == (a.variant is None):
        p.error('choose exactly one of --qemu INDEX or --variant VARIANT')
    result = qemu_report(a.input.read_text(encoding='utf-8-sig'), a.qemu) if a.qemu is not None else decode(a.input.read_bytes(), a.variant)
    if a.stages:
        if a.qemu is not None: p.error('QEMU functional records have no hardware stage cycles')
        result = correlate_stages(result, a.stages.read_bytes())
    with a.output.open('x', encoding='utf-8') as f:
        json.dump(result, f, indent=2)
