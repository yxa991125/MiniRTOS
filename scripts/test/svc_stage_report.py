"""Decode a stopped, bounded CORTEXOS_SVC_STAGES bank; no target access."""
import argparse
import json
from pathlib import Path
import struct

POINTS = ('P1', 'begin_before', 'begin_after', 'P2', 'P3', 'P4', 'P5',
          'P6a', 'P6b', 'end_before', 'end_after', 'publish_after',
          'handler_published', 'P7')
FIELDS = ('sequence', 'operation', 'arena', 'payload', 'wait_kind', 'wait_ticks',
          'status', 'outcome', 'valid', 'basepri_in', 'primask_in', 'basepri_out',
          'primask_out', 'expired', 'queue_steps', 'uart_steps')
SEGMENTS = {'entry_gate': ('P1', 'P2'), 'frame_and_authority': ('P2', 'P3'),
            'request_decode': ('P3', 'P4'), 'service': ('P4', 'P5'),
            'reply_and_inner_report': ('P5', 'P6a'), 'mask_release': ('P6a', 'P6b'),
            'legacy_begin': ('begin_before', 'begin_after'),
            'legacy_end': ('end_before', 'end_after'),
            'legacy_publication': ('end_after', 'publish_after'),
            'handler_observed': ('P1', 'P7')}


def decode(data):
    if len(data) != 992:
        raise ValueError('expected exact 992-byte capture, including calibration')
    words = struct.unpack('<248I', data)
    armed, filter_op, count, active = words[:4]
    if armed != 0 or active != 0 or not 1 <= count <= 8:
        raise ValueError('bank is empty, active, or not disarmed')
    rows = []
    for i in range(count):
        row = dict(zip(FIELDS, words[4 + 30*i:20 + 30*i]))
        row['timing_phase'], row['outcome'] = row['outcome'] >> 8, row['outcome'] & 255
        if row['timing_phase'] > 4:
            raise ValueError('unknown original statistics window phase')
        valid = row['valid']
        if row['sequence'] != i + 1 or not 1 <= row['operation'] <= 29:
            raise ValueError('sequence or operation is invalid')
        if filter_op and filter_op != row['operation']:
            raise ValueError('operation filter mismatch')
        if valid & ~((1 << len(POINTS)) - 1):
            raise ValueError('duplicate or unknown checkpoint')
        required = ((1 << len(POINTS)) - 1) & ~(1 << 4 | 1 << 5)
        if valid & required != required or row['outcome'] > 2:
            raise ValueError('missing handler receipt or invalid outcome')
        if bool(row['status']) != (row['outcome'] == 1):
            raise ValueError('return status and completion state disagree')
        if valid & (1 << 5) and not valid & (1 << 4):
            raise ValueError('request checkpoint precedes authority validation')
        if row['outcome'] != 1 and valid != (1 << len(POINTS)) - 1:
            raise ValueError('successful/blocked service lacks request checkpoints')
        if valid & (1 << 5):
            if row['wait_kind'] > 3 or row['wait_kind'] != 2 and row['wait_ticks'] != 0:
                raise ValueError('invalid wait metadata')
        stamps = words[20 + 30*i:34 + 30*i]
        ordered = [stamps[j] for j in range(len(POINTS)) if valid & (1 << j)]
        total = (ordered[-1] - ordered[0]) & 0xffffffff
        if total >= 0x80000000 or any(((v - ordered[0]) & 0xffffffff) > total for v in ordered):
            raise ValueError('reversed or ambiguous counter order')
        elapsed = [((b-a) & 0xffffffff) for a,b in zip(ordered, ordered[1:])]
        if sum(elapsed) != total:
            raise ValueError('checkpoints do not form one ordered call')
        row['stamps'] = {p: stamps[j] if valid & (1 << j) else None for j,p in enumerate(POINTS)}
        row['cycles'] = {}
        for name, (a,b) in SEGMENTS.items():
            x,y = row['stamps'][a], row['stamps'][b]
            row['cycles'][name] = None if x is None or y is None else (y-x) & 0xffffffff
        rows.append(row)
    calibration = dict(zip(('dwt_pair_min', 'dwt_pair_max', 'inline_hook_min', 'inline_hook_max'), words[-4:]))
    if not (0 < words[-4] <= words[-3] and 0 < words[-2] <= words[-1]):
        raise ValueError('missing or invalid hardware calibration')
    return dict(protocol='svc-stages-diagnostic-v1', acceptance=False,
                P0=None, P8=None, off_cpu_subtracted=False,
                calibration=calibration, records=rows,
                largest_observed_call=max(rows, key=lambda r:r['cycles']['handler_observed']))


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('capture', type=Path)
    p.add_argument('output', type=Path)
    args = p.parse_args()
    result = decode(args.capture.read_bytes())
    with args.output.open('x', encoding='utf-8') as f:
        json.dump(result, f, indent=2)
