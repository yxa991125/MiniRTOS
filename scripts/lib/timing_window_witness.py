"""Strict board serial window receipts; no device access or clock calibration."""
import re

SPAN = 120_000_000
ROOM = 90_000_000
MAX = (1 << 64) - 1
TOKEN = re.compile(r'[0-9a-f]{32}')
LINE = re.compile(
    rb'TIMING v=2 action=(START|END|FROZEN) nonce=([0-9a-f]{32}) '
    rb'stage=([123]) phase=([24]) invalid=0 clock=1 '
    rb'now_lo=(0|[1-9][0-9]{0,9}) now_hi=(0|[1-9][0-9]{0,9}) '
    rb'deadline_lo=(0|[1-9][0-9]{0,9}) deadline_hi=(0|[1-9][0-9]{0,9})\r\n')

class Refusal(ValueError):
    pass

def require(condition, message):
    if not condition:
        raise Refusal(message)

def token(value):
    require(type(value) is str and TOKEN.fullmatch(value) is not None
            and value != '0'*32, 'invalid session nonce')
    return value

def request(action, nonce):
    require(action in ('START','END','FROZEN'), 'unknown witness action')
    return f'TIMING {action} {token(nonce)}\r\n'.encode('ascii')

def parse(raw):
    require(type(raw) is bytes, 'raw serial bytes required')
    match = LINE.fullmatch(raw)
    require(match is not None, 'malformed or failed window witness')
    action, nonce, stage, phase, *words = match.groups()
    words = [int(value) for value in words]
    require(all(value <= 0xffffffff for value in words), 'counter word width')
    row = dict(action=action.decode('ascii'), nonce=nonce.decode('ascii'),
               stage=int(stage), phase=int(phase), now=words[0] | (words[1] << 32),
               deadline=words[2] | (words[3] << 32))
    token(row['nonce'])
    require(row['now'] <= MAX and SPAN <= row['deadline'] <= MAX, 'counter width/origin')
    expected = {'START':(1,2),'END':(2,2),'FROZEN':(3,4)}[row['action']]
    require((row['stage'], row['phase']) == expected, 'action/stage/phase mismatch')
    if row['phase'] == 2:
        require(row['deadline']-SPAN <= row['now'] < row['deadline'], 'outside capture')
    else:
        require(row['now'] >= row['deadline'], 'freeze before drain')
    if row['action'] == 'START':
        require(row['deadline']-row['now'] >= ROOM, 'insufficient original load room')
    return row

class Session:
    """One host transaction; callers retain the raw lines and load worker result."""
    def __init__(self, nonce):
        self.nonce = token(nonce)
        self.rows = []

    def accept(self, raw, *, load_succeeded=False):
        row = parse(raw)
        index = len(self.rows)
        require(index < 3, 'session already complete')
        require(row['action'] == ('START','END','FROZEN')[index], 'duplicate or out-of-order witness')
        require(row['nonce'] == self.nonce, 'different boot/session')
        if index:
            require(load_succeeded is True, 'successful original worker result required')
            start, previous = self.rows[0], self.rows[-1]
            require(row['now'] >= previous['now'], 'clock moved backwards')
            if index == 1:
                require(row['deadline'] == start['deadline'], 'capture deadline changed')
            else:
                require(row['deadline'] >= start['deadline'], 'drain before scheduled deadline')
        self.rows.append(row)
        return dict(row)

    def bracket(self):
        require(len(self.rows) == 3, 'missing start/end/frozen receipt')
        start, end, frozen = self.rows
        return dict(nonce=self.nonce, start_tick=start['now'], end_tick=end['now'],
                    deadline_tick=start['deadline'], frozen_tick=frozen['now'],
                    drain_tick=frozen['deadline'], same_capture_bracket=True,
                    physical_frequency_proven=False, timing_performance_accepted=False)
