"""Exact precision requirements for an enclosing, complete SVC observation."""
from fractions import Fraction
from timing_error_budget import exact, uncertainty, Unbounded


def maximum_reference_error_ppm(cycles, nominal_hz, *, endpoint_cycles,
                                capture_ticks, periods, capture_error_ticks,
                                drift_ppm):
    """Largest remaining LSE tolerance compatible with the fixed 100 us gate.

    The capture ratio and drift terms must describe the SAME workload window.
    A negative result means even an exact LSE cannot establish this bound.
    """
    if type(cycles) is not int or cycles <= 0 or type(endpoint_cycles) is not int or endpoint_cycles < 0:
        raise Unbounded('positive full-call count and explicit endpoint margin required')
    if type(capture_ticks) is not int or type(capture_error_ticks) is not int or not 0 <= capture_error_ticks < capture_ticks:
        raise Unbounded('explicit capture endpoint bound required')
    if type(periods) is not int or periods <= 0:
        raise Unbounded('positive reference period count required')
    nominal_hz = exact(nominal_hz)
    if nominal_hz != Fraction(capture_ticks * 32768, periods):
        raise Unbounded('nominal frequency does not match raw capture')
    before_reference = Fraction((capture_ticks-capture_error_ticks)*32768, periods)
    before_reference *= 1-uncertainty(drift_ppm, 'within-window frequency transfer')
    needed_hz = (cycles+endpoint_cycles)*10_000
    return (1-Fraction(needed_hz, before_reference))*1_000_000


def upper_us(cycles, frequency_lower_hz, *, endpoint_cycles):
    if type(cycles) is not int or cycles <= 0 or type(endpoint_cycles) is not int or endpoint_cycles < 0:
        raise Unbounded('positive full-call count and explicit endpoint margin required')
    lower = exact(frequency_lower_hz)
    if lower <= 0:
        raise Unbounded('positive frequency lower bound required')
    return Fraction((cycles+endpoint_cycles)*1_000_000, lower)
