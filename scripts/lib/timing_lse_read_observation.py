"""Exact B2 running/halting read comparison, outside every performance window."""
from pathlib import Path

from timing_lse_clock_fixed import ClockFixedIrqBackend
import timing_lse_metrics_hil as retained

clock = retained.h.clock


def packet_command(addresses):
    return ('concat [read_memory 0xe000edf0 32 1] [read_memory 0xe0042004 32 1] '
            '[read_memory 0x40023874 32 1] [' + clock.read_command(addresses) + ']')


def halted_command(addresses):
    return ('set obs_code [catch {halt; wait_halt 500; set obs_data [' + packet_command(addresses)
        + ']} obs_error]; set obs_resume [catch {resume} obs_resume_error]; '
        'if {$obs_code} {error $obs_error}; if {$obs_resume} {error $obs_resume_error}; set obs_data')


def decode(raw, addresses):
    values = clock.parse_values(raw)
    count = sum(n for _, _, n in clock.spans(addresses))
    clock.require(len(values) == count+3, 'read observation packet length')
    words = clock.parse_words(' '.join(map(str, values[3:])).encode('ascii'), addresses)
    try:
        clock.validate_words(words)
        valid, error = True, None
    except ValueError as failure:
        valid, error = False, str(failure)
    return dict(dhcsr=values[0], dbgmcu_cr=values[1], rcc_csr=values[2],
        words=words, clock_record_valid=valid, validation_error=error)


class ReadObservationBackend(ClockFixedIrqBackend):
    def prepare_plan(self):
        clock.require(getattr(self.args,'read_observation',False)
            and self.args.irq_capture and self.args.metrics_load == 'normal'
            and not self.args.metrics_cts, 'exclusive B2 read observation required')
        plan = super().prepare_plan()
        path = Path(__file__).resolve()
        plan['inputs'][path.relative_to(retained.ROOT).as_posix()] = retained.h.image.sha(path.read_bytes())
        plan['read_observation'] = dict(performance_samples=0, load_executed=False,
            writes='one halt and resume; no DBGMCU, clock, IRQ or memory writes',
            halt_wait_ms=500, automatic_retries=0)
        return plan

    def capture(self, reader, emit, diagnostic):
        control = retained.Control(reader.connection, emit)
        addresses = self.plan['addresses']
        before = decode(control.call('running-read',packet_command(addresses)),addresses)
        retained.h.write_json(self.run/'running-read.json',before)
        clock.require(before['dhcsr'] & (1 << 17) == 0, 'unexpected pre-existing halt')
        retained.h.write_json(self.run/'read-observation-intent.json',dict(
            action='one bounded halt/read/resume', performance_samples=0,
            dbgmcu_cr_before=before['dbgmcu_cr'], reset_confirmed=self.reset_confirmed))
        stopped = decode(control.call('halted-read',halted_command(addresses)),addresses)
        retained.h.write_json(self.run/'halted-read.json',stopped)
        clock.require(stopped['dhcsr'] & (1 << 17) != 0, 'halted read did not halt')
        clock.require(stopped['dbgmcu_cr'] == before['dbgmcu_cr'], 'debug configuration changed')
        return 'read-observation.json',dict(diagnostic_only=True,performance_samples=0,
            running=before,halted=stopped,clock_read_valid_after_halt=stopped['clock_record_valid'],
            physical_calibration_verified=False,timing_performance_accepted=False,
            no_clock_or_debug_configuration_writes=True)
