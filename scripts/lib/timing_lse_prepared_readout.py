"""Bounded, post-FROZEN readout for the firmware-owned LSE candidate."""
import time

import timing_calibration as c
import timing_metrics as metrics
import timing_metrics_image as image
import timing_lse_prepared as prepared
import timing_lse_transaction as tx

HALT_NS = 750_000_000


def bind(plan, elf):
    image.regions(plan)
    layout = prepared.bind(elf)
    begin, end = prepared.region(layout)
    regions = list(plan['metrics'].values()) + list(plan['symbols'].values())
    regions += [plan[k] for k in ('svc_envelope','svc_envelope_witness','svc_deferred','lse_irq_reference')
                if k in plan]
    c.require(all(end <= r['address'] or begin >= r['address']+r['bytes'] for r in regions),
              'prepared record overlaps measurement bank')
    plan['lse_prepared'] = layout
    plan['sampling']['measurement_bytes'] += layout['bytes']
    plan['prepared_readout'] = dict(protocol='firmware-lse-frozen-readout-v1',
        halt_after_phase=4, max_halt_ns=HALT_NS, copies=2, live_lse_configuration=False,
        live_window_admission=True, automatic_retries=0, timing_performance_accepted=False)
    return plan


class Reader(metrics.MetricsReader):
    def __init__(self, connection, plan):
        super().__init__(connection, plan)
        begin, end = prepared.region(plan['lse_prepared'])
        self.regions['prepared'] = (begin,end-begin)


def released(query, bracket, clock):
    tx.words(query,irq_capture=True)
    tx.irq_policy(query)
    c.require(query['dhcsr'] & (1 << 17) and query['dhcsr'] & ((1 << 19)|(1 << 25)) == 0,
              'release readout requires halted, non-reset CPU')
    c.require(query['cfsr'] == query['hfsr'] == 0,'fault in prepared LSE readout')
    c.require(query['freeze'] & 0x1809 == 0,'prepared readout must not freeze timers/watchdog')
    c.require([query[k] for k in ('cfgr','dck','pll','cr')] == clock['boot'][3:7],
              'prepared source changed')
    c.require(query['enable'] & tx.TIMER == 0 and query['reset'] & tx.TIMER == 0
              and query['sleep'] & tx.TIMER and query['bdcr'] == bracket['raw'].get('backup',0),
              'firmware did not release TIM5/LSE')
    c.require((query['irq_pending1']|query['irq_active1']) & tx.IRQ_BIT == 0,
              'released TIM5 still pending/active')
    saved = bracket['raw']
    c.require(query['enable'] & tx.PWR == saved['power_gate'],'PWR gate not restored')
    if saved['power_gate']:
        c.require(query['pwr'] == saved['power_cr'],'PWR control not restored')


def associate(bracket, reference, window):
    """Compare native counter units; this does not supply an SI frequency floor."""
    c.require(reference.get('protocol') in ('lse-irq-record-v1', 'lse-irq-record-v2'),
              'unknown LSE reference protocol')
    c.require(bracket['end_tick'] - bracket['start_tick'] == bracket['elapsed_ticks'],
              'prepared elapsed ticks do not match endpoints')
    end = window['end_lo'] | window['end_hi'] << 32
    c.require(window['phase'] == 4 and bracket['start_tick'] < end <= bracket['end_tick'],
              'prepared interval does not bracket window end')
    raw = reference['raw']
    c.require(128*raw['maximum_interval_ticks'] < 1 << 32,'LSE interval sum can wrap')
    partial = (raw['last']-raw['first']) & c.MASK
    lower = raw['windows']*raw['minimum_window_ticks']+partial
    upper = 84*(bracket['elapsed_ticks']+1)
    if reference.get('protocol') == 'lse-irq-record-v2':
        total_ticks = reference['total_ticks']
        c.require(total_ticks <= upper < total_ticks + (1 << 32),
                  'LSE total permits missing timer revolution')
        slack = upper - total_ticks
        c.require(slack <= 2 * raw['maximum_interval_ticks'] + 84 * 20_000,
                  'LSE unlocated slack exceeds cold-prefix coverage bound')
        return dict(protocol='prepared-lse-counter-bracket-v2',
            first_tim2_tick=bracket['start_tick'], last_tim2_tick=bracket['end_tick'],
            window_end_tick=end, enclosing_cycle_upper=upper, captured_total_cycles=total_ticks,
            captured_modulo_cycle_lower=lower, unlocated_cycle_slack=slack, counter_alias_excluded=True,
            same_run_reference=True, full_metric_window_covered=True, cold_prefix_covered=True,
            frequency_floor_hz=None, timing_performance_accepted=False)
    c.require(lower <= upper < lower+(1 << 32),'LSE interval permits missing timer revolution')
    return dict(protocol='prepared-lse-counter-bracket-v1',
        first_tim2_tick=bracket['start_tick'],last_tim2_tick=bracket['end_tick'],
        window_end_tick=end,enclosing_cycle_upper=upper,captured_modulo_cycle_lower=lower,
        unlocated_cycle_slack=upper-lower,counter_alias_excluded=True,
        same_run_reference=True,full_metric_window_covered=False,cold_prefix_covered=False,
        frequency_floor_hz=None,timing_performance_accepted=False)


def snapshot(reader, plan, emit, header, initial, control, *, now=time.perf_counter_ns,
             serial_session=None):
    """Only the caller's completed load and FROZEN header authorize one halt."""
    serial_bracket = None
    if serial_session is None:
        c.require(metrics.window(header,plan)['phase'] == 4,'refuse halt before FROZEN')
        c.validate_words(initial)
    else:
        from timing_window_witness import Session
        c.require(type(serial_session) is Session and header is None and initial is None,
                  'serial readout cannot substitute fabricated live data')
        serial_bracket = serial_session.bracket()
    start = now()
    owned = False
    try:
        emit(dict(event='prepared-halt-intent',host_ns=start))
        reply = control.call('prepared-halt',
            'set d [lindex [read_memory 0xe000edf0 32 1] 0]\n'
            'if {($d & 0x020A0000) != 0} {error PREPARED_FOREIGN_STATE}\n'
            'halt\nwait_halt 100\nset d [lindex [read_memory 0xe000edf0 32 1] 0]\n'
            'if {($d & 0x020A0000) != 0x00020000} {error PREPARED_HALT_FAILED}\n'
            'set receipt PREPARED_HALTED')
        c.require(reply == b'PREPARED_HALTED','missing owned halt receipt')
        owned = True

        def read(label, audit=False):
            before = now()
            c.require(before-start < HALT_NS,'prepared halt readout deadline')
            value = reader.read(plan['addresses']) if audit else reader.read_metric(label)
            after = now()
            emit(dict(event='prepared-clock' if audit else 'prepared-bank',label=label,
                before_ns=before,after_ns=after,words=value if audit else None,
                payload_hex=None if audit else value.hex(),raw_hex=getattr(reader,'last_raw',b'').hex(),
                chunks=[] if audit else getattr(reader,'last_chunks',[])))
            c.require(before <= after and after-start < HALT_NS,'prepared halt readout deadline')
            if audit:
                c.require(after-before <= 100_000_000,'prepared clock audit exceeds 100 ms')
                c.validate_words(value,halted=True)
            return value

        before = read('before',True)
        labels = ('window','prepared','lse','span','span_witness','svc_deferred','svc','mask','ready')
        copies = [{name:read(name) for name in labels} for _ in range(2)]
        after = read('after',True)
        c.require(copies[0] == copies[1],'halted metric banks changed')
        payloads = copies[0]
        if serial_bracket is None:
            c.require(payloads['window'] == header,'header changed before halted readout')
        else:
            header = payloads['window']
            observed = metrics.window(header,plan)
            end = observed['end_lo'] | observed['end_hi'] << 32
            c.require(observed['phase'] == 4 and end == serial_bracket['drain_tick'],
                      'frozen bank differs from serial window')
            for words in (before, after):
                anchor, raw = words['epoch'][1], words['timer'][0]
                delta = ((raw >> 20) - (anchor & 4095)) & 4095
                c.require(delta <= 1 and anchor+delta <= c.MASK,'serial clock anchor cannot be projected')
                tick = ((anchor+delta) << 20) | (raw & ((1 << 20)-1))
                c.require(tick >= serial_bracket['frozen_tick'],'clock predates serial FROZEN')
        # The firmware releases TIM5/PWR before freezing. Those gates, unlike
        # the CPU and TIM2 clock configuration, are expected to change.
        signatures = [metrics.clock_signature(w) for w in
                      ((initial,before,after) if serial_bracket is None else (before,after))]
        for sig in signatures:
            sig['enable'] = [sig['enable'][0] & ~(tx.TIMER|tx.PWR)]
        c.require(all(s == signatures[0] for s in signatures),'prepared clock configuration changed')
        c.require(before['dwt'] == after['dwt'],'halted DWT changed; reset or execution occurred')
        bracket = prepared.evaluate(payloads.pop('prepared'),plan['lse_prepared'])
        result = metrics.evaluate(plan,payloads)
        query = tx.parse_query(control.call('prepared-release-state',tx.query_script(irq_capture=True)),
                               irq_capture=True)
        emit(dict(event='prepared-release-state',query=query))
        released(query,bracket,after)
        result['lse_prepared'] = bracket
        result['lse_counter_bracket'] = associate(bracket,result['lse_irq_reference'],metrics.window(header,plan))
        if serial_bracket is not None:
            result['serial_window'] = serial_bracket
            result['serial_receipts'] = serial_session.rows
        result.update(firmware_sha256=plan['firmware_sha256'],profile=plan['profile'],
            snapshot_before_ns=start,snapshot_after_ns=now(),prepared_release_verified=True,
            halted_double_copy_verified=True)
        c.require(now()-start < HALT_NS,'prepared halt readout deadline')
        return result
    finally:
        if owned:
            if not reader.failed and not control.failed:
                emit(dict(event='prepared-resume-intent',host_ns=now()))
                reply = control.call('prepared-resume',
                    'set d [lindex [read_memory 0xe000edf0 32 1] 0]\n'
                    'if {($d & 0x020A0000) != 0x00020000} {error PREPARED_OWNER_CHANGED}\n'
                    'resume\nset d [lindex [read_memory 0xe000edf0 32 1] 0]\n'
                    'if {($d & 0x020A0000) != 0} {error PREPARED_RESUME_FAILED}\n'
                    'set receipt PREPARED_RESUMED')
                c.require(reply == b'PREPARED_RESUMED','missing owned resume receipt')
                emit(dict(event='prepared-resumed',host_ns=now(),halt_elapsed_ns=now()-start))
                c.require(now()-start < HALT_NS,'prepared halt including resume exceeded deadline')
            else:
                emit(dict(event='prepared-resume-not-attempted',reason='transport state unknown'))
                c.require(False,'cannot resume through failed readout transport')
