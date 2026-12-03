"""Finite serial window handoff around the unchanged formal load worker."""
import json
import time
from uuid import uuid4

import timing_calibration as c
import timing_window_witness as wire

FREEZE_QUERY_SECONDS = 125
TOTAL_SECONDS = 131


def reply(directory, action, nonce):
    result = json.loads((directory/'result.json').read_text('utf-8-sig'))
    c.require(result['status'] == 'received' and result['failure'] is None
              and result['port_closed'] is True and result['port'] == 'COM6'
              and result['action'] == action and result['nonce'] == nonce
              and result['baud'] == 115200 and result['dtr'] is False and result['rts'] is False
              and result['retries'] == 0 and result['reset'] is False,
              'serial witness worker result mismatch')
    c.require((directory/'request.bin').read_bytes() == wire.request(action, nonce),
              'serial witness request mismatch')
    data = (directory/'rx.bin').read_bytes()
    chunks = [json.loads(row) for row in (directory/'chunks.jsonl').read_text('utf-8').splitlines()]
    offset, last_ms = 0, 0
    for chunk in chunks:
        c.require(type(chunk['offset']) is int and type(chunk['count']) is int
                  and chunk['offset'] == offset and 0 < chunk['count'] <= 512
                  and type(chunk['elapsed_ms']) is int and last_ms <= chunk['elapsed_ms'],
                  'serial chunk coverage/order')
        offset += chunk['count']
        last_ms = chunk['elapsed_ms']
    c.require(offset == len(data) and 0 < offset <= 65536 and data.endswith(b'\r\n'),
              'serial reply incomplete or oversized')
    c.require(result['elapsed_ms'] >= last_ms and (directory/'pre.bin').stat().st_size <= 65536,
              'serial timing/pre-request metadata mismatch')
    lines = data.split(b'\r\n')[:-1]
    c.require(all(len(line) <= 2046 and all(32 <= v <= 126 for v in line) for line in lines),
              'serial reply contains control/non-ASCII bytes')
    c.require(not any(line.startswith((b'ERR ',b'FAULT',b'PANIC',b'boot ok')) for line in lines),
              'error or reboot during witness')
    found = [line+b'\r\n' for line in lines if line.startswith(b'TIMING ')]
    c.require(len(found) == 1, 'missing or duplicate serial window receipt')
    parsed = wire.parse(found[0])
    c.require(parsed['action'] == action and parsed['nonce'] == nonce,'wrong serial session reply')
    return found[0]


class Exchange:
    def __init__(self, backend, emit):
        self.backend, self.emit = backend, emit

    def __call__(self, action, nonce):
        b = self.backend
        destination = b.run/'serial-window'/action.lower()
        b.invoke('window-'+action.lower(), [b.args.powershell,'-NoProfile','-NonInteractive',
            '-ExecutionPolicy','Bypass','-File',b.root/'scripts/lib/timing_window_exchange.ps1',
            '-Port',b.args.port,'-Action',action,'-Nonce',nonce,'-Output',destination],10)
        raw = reply(destination,action,nonce)
        self.emit(dict(event='serial-window-receipt',action=action,raw_hex=raw.hex(),
                       port_closed=True))
        return raw


def collect(load, exchange, snapshot, emit, *, now=time.monotonic, sleep=time.sleep, nonce=None):
    """No SWD read/halt before the board's complete, successful serial session."""
    session = wire.Session(nonce or uuid4().hex)
    start = now()

    def budget():
        c.require(0 <= now()-start <= TOTAL_SECONDS,'serial metric freeze deadline')

    raw = exchange('START',session.nonce)
    session.accept(raw)
    budget()
    load.start_serial(raw)
    while load.completed is None:
        load.check()
        budget()
        if load.completed is None:
            sleep(0.1)
    # Process exit plus the original load's result validation precede END.
    raw = exchange('END',session.nonce)
    session.accept(raw,load_succeeded=True)
    budget()
    load.completed_in_capture = True
    load.finish()
    emit(dict(event='serial-load-completed-during-capture',host_elapsed_s=now()-start))
    left = FREEZE_QUERY_SECONDS-(now()-start)
    if left > 0:
        sleep(left)
    budget()
    raw = exchange('FROZEN',session.nonce)
    session.accept(raw,load_succeeded=True)
    budget()
    value = snapshot(session)
    budget()
    return value
