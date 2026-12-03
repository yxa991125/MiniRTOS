"""Fixed counter/NTP observation; callers own target access and explicit mode selection."""
from fractions import Fraction
import socket
import struct
import time

import timing_boundary as boundary
import timing_calibration as c
import timing_endpoints as endpoints
import timing_metrics as metrics

PROTOCOL = 'reference-network-bracket-v1'
IMAGE = '39FBFD003461936A15B123B401E0A8C7E120E5277E44C8B766A34A05D664491E'
SEPARATION_NS = 60_000_000_000
TOTAL_NS = 131_000_000_000
NETWORK_NS = 3_000_000_000
PEER = ['2610:20:6f97:97::4', 123, 0, 0]
SOURCES = ('scripts/lib/timing_network_reference.py', 'scripts/lib/timing_reference_capture.py',
           'scripts/test/run_app_smoke.ps1', 'scripts/lib/app_test_image.ps1',
           'scripts/lib/app_serial.ps1', 'scripts/lib/app_framing.ps1')


def rational(value):
    return dict(numerator=value.numerator, denominator=value.denominator)


def decode_packet(request, reply):
    c.require(type(request) is bytes and type(reply) is bytes
              and len(request) == len(reply) == 48, 'exact NTP request/reply bytes required')
    c.require(request[:40] == bytes([0x23]) + bytes(39), 'unexpected NTP client request')
    stamp = struct.unpack_from('!Q', request, 40)[0]
    c.require(stamp != 0 and reply[0] >> 6 == 0 and (reply[0] >> 3) & 7 in (3, 4)
              and reply[0] & 7 == 4 and reply[1] == 1, 'not a synchronized primary reply')
    ref, origin, receive, transmit = struct.unpack_from('!QQQQ', reply, 16)
    c.require(origin == stamp, 'NTP origin mismatch')
    c.require(0 < ref <= receive <= transmit and transmit-ref <= 3600 << 32,
              'invalid or stale NTP timestamps')
    delay = Fraction(struct.unpack_from('!i', reply, 4)[0], 65536)
    dispersion = Fraction(struct.unpack_from('!I', reply, 8)[0], 65536)
    precision = struct.unpack_from('!b', reply, 3)[0]
    c.require(0 <= delay <= 1 and dispersion <= 1 and -64 <= precision <= 0,
              'unsupported advertised reference uncertainty')
    return dict(stamp=stamp, transmit=Fraction(transmit, 1 << 32),
                distance=delay/2 + dispersion + Fraction(2)**precision)


def audit(value):
    # Reuse every existing group/configuration and the original 100 ms audit limit.
    required = {'before_ns', 'after_ns', 'raw_before_ns', 'raw_after_ns', 'host_resolution_ns', 'words'}
    c.require(type(value) is dict and required <= set(value), 'missing counter audit field')
    endpoints.validate_audit(value)
    return boundary.extended(value)


def exchange(value):
    c.require(type(value) is dict and set(value) == {'send_ns', 'receive_ns', 'request', 'reply', 'peer'},
              'unknown or missing reference exchange field')
    before, after = c.uint(value['send_ns'], 64), c.uint(value['receive_ns'], 64)
    c.require(0 < after-before <= NETWORK_NS, 'reference exchange timing budget')
    c.require(type(value['peer']) is list and len(value['peer']) == 4
              and all(type(v) is int for v in value['peer'][1:])
              and value['peer'] == PEER, 'unexpected reference endpoint')
    return decode_packet(value['request'], value['reply'])


def validate_plan(plan):
    c.require(type(plan) is dict and plan.get('firmware_sha256') == IMAGE and plan.get('profile') == 'release'
              and plan.get('metrics_protocol') == metrics.PROTOCOL, 'unreviewed reference candidate')
    metrics.image.regions(plan)


def evaluate(plan, events):
    validate_plan(plan)
    c.require(type(events) is list and len(events) == 6, 'exactly A1/N1/B1/A2/N2/B2 required')
    a1, n1, b1, a2, n2, b2 = events
    audits = [a1, b1, a2, b2]
    counts = [audit(value) for value in audits]
    packets = [exchange(n1), exchange(n2)]
    for before, network, after in ((a1, n1, b1), (a2, n2, b2)):
        c.require(before['after_ns'] <= network['send_ns'] < network['receive_ns'] <= after['before_ns'],
                  'counter reads do not enclose server exchange')
    c.require(b1['after_ns'] <= a2['before_ns'], 'reference marker order')
    c.require(n2['send_ns']-n1['send_ns'] >= SEPARATION_NS, 'reference markers too close')
    c.require(b2['after_ns']-a1['before_ns'] <= TOTAL_NS, 'reference observation total deadline')
    c.require(packets[0]['stamp'] != packets[1]['stamp'], 'duplicate reference request')
    c.require(all(metrics.clock_signature(row['words']) == metrics.clock_signature(a1['words'])
                  for row in audits), 'reference clock configuration or boot changed')
    c.require(all(new > old for old, new in zip(counts, counts[1:])),
              'extended counter stopped/reset/reversed')
    # No modulo subtraction: the production coarse anchor supplies wrap information.
    # One tick expands each difference for integer sampling phase.
    low_count, high_count = max(0, counts[2]-counts[1]-1), counts[3]-counts[0]+1
    delta = packets[1]['transmit']-packets[0]['transmit']
    epsilon = sum((packet['distance'] for packet in packets), Fraction(0))
    c.require(4 <= delta <= Fraction(TOTAL_NS, 1_000_000_000), 'reference timestamp separation outside window')
    c.require(delta > epsilon and low_count > 0, 'reference separation/uncertainty inconclusive')
    low, high = Fraction(low_count)/(delta+epsilon), Fraction(high_count)/(delta-epsilon)
    c.require(0 < low <= high, 'invalid counter/reference interval')
    # The inner count difference lies inside the two server instants. Even its
    # minimum rate cannot exceed the declared F411 100 MHz operating ceiling.
    c.require(low*84 <= 100_000_000, 'anchor jump inconsistent with F411 clock ceiling')
    return dict(protocol=PROTOCOL, status='conditional-current-counter-reference-mean-band',
        firmware_sha256=IMAGE, projected_counts=counts,
        timer_hz_lower=rational(low), timer_hz_upper=rational(high),
        core_hz_lower=rational(low*84), core_hz_upper=rational(high*84),
        server_separation_seconds=rational(delta), advertised_error_sum_seconds=rational(epsilon),
        full_network_and_register_brackets_included=True, symmetric_network_delay_assumed=False,
        host_scale_used_as_SI=False, average_frequency_only=True,
        within_window_drift_verified=False, reference_error_independently_verified=False,
        physical_calibration_verified=False, timing_performance_accepted=False, complete_goal=False)


class Client:
    """Exactly two UDP exchanges. No synchronization, fallback server or retry."""
    def __init__(self):
        self.used, self.failed, self.last_send = 0, False, None

    def exchange(self, index, emit, now):
        c.require(not self.failed and index == self.used < 2, 'single-use reference exchange')
        self.used += 1
        try:
            seconds, nanos = divmod(time.time_ns(), 1_000_000_000)
            stamp = ((seconds+2_208_988_800) << 32) | ((nanos << 32)//1_000_000_000)
            c.uint(stamp, 64)
            request = bytes([0x23])+bytes(39)+struct.pack('!Q', stamp)
            emit(dict(event='network-reference-request', index=index, request_hex=request.hex()))
            with socket.socket(socket.AF_INET6, socket.SOCK_DGRAM) as connection:
                connection.settimeout(3)
                connection.connect(tuple(PEER))
                before = now()
                c.require(self.last_send is None or before-self.last_send >= SEPARATION_NS,
                          'reference query period violated')
                self.last_send = before
                c.require(connection.send(request) == 48, 'short reference request')
                reply = connection.recv(4096)
                after = now()
                result = dict(send_ns=before, receive_ns=after, request=request, reply=reply,
                              peer=list(connection.getpeername()))
                emit(dict(event='network-reference-reply', index=index, **serial_exchange(result)))
                exchange(result)
                return result
        except (OSError, ValueError) as error:
            self.failed = True
            emit(dict(event='network-reference-error', index=index, host_ns=now(), error=str(error)))
            raise


def serial_exchange(value):
    return {key+'_hex' if type(item) is bytes else key: item.hex() if type(item) is bytes else item
            for key, item in value.items()}


def collect(reader, plan, emit, client, check_inputs, *, now=time.perf_counter_ns, sleep=time.sleep):
    """Four original full audits enclose two exchanges during the existing CAPTURE."""
    validate_plan(plan)
    quantum = c.host_clock()['resolution_ns']
    start, events, windows = now(), [], []
    previous = None

    def budget():
        c.require(0 <= now()-start <= TOTAL_NS, 'network reference total deadline')

    def read(label, is_window):
        nonlocal previous
        budget()
        before = now()
        try:
            value = reader.read_metric('window') if is_window else reader.read(plan['addresses'])
        except (OSError, ValueError) as error:
            emit(dict(event='network-reference-read-error', label=label, raw_hex=getattr(reader,'last_raw',b'').hex(),
                      before_ns=before, after_ns=now(), error=str(error)))
            raise
        after = now()
        record = dict(raw_before_ns=before, raw_after_ns=after, before_ns=max(0,before-quantum),
                      after_ns=after+quantum, host_resolution_ns=quantum)
        emit(dict(event='network-reference-window' if is_window else 'network-reference-clock-audit',
                  label=label, raw_hex=getattr(reader,'last_raw',b'').hex(),
                  **record, words=None if is_window else value, payload_hex=value.hex() if is_window else None))
        c.require(after >= before, 'reference read clock reversed')
        budget()
        if is_window:
            c.require(after-before <= 1_000_000_000, 'reference window read deadline')
            header = metrics.window(value, plan)
            c.require(header['phase'] == 2, 'reference requires active CAPTURE')
            c.require(not windows or (header['end_lo'],header['end_hi']) ==
                      (windows[0]['end_lo'],windows[0]['end_hi']), 'reference capture identity changed')
            windows.append(header)
            return header
        record['words'] = value
        count = audit(record)
        if previous is not None:
            c.require(count > audit(previous) and metrics.clock_signature(value) ==
                      metrics.clock_signature(previous['words']), 'counter stopped/reset/configuration changed')
        previous = record
        return record

    for index in range(2):
        if index:
            remaining = events[1]['send_ns']+SEPARATION_NS-now()
            if remaining > 0:
                sleep(remaining/1_000_000_000)
        budget()
        check_inputs()
        read(f'{index}-window-before', True)
        events.append(read(f'{index}-counter-before', False))
        check_inputs()
        value = client.exchange(index, emit, now)
        exchange(value)
        events.append(value)
        events.append(read(f'{index}-counter-after', False))
        read(f'{index}-window-after', True)
        check_inputs()
    budget()
    result = evaluate(plan, events)
    result.update(events=[serial_exchange(row) if 'request' in row else row for row in events],
                  capture_headers=windows, hardware_entry_protocol=PROTOCOL)
    return result
