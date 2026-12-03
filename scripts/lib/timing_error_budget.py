"""Conditional error arithmetic only. Inputs are assumptions, not calibration evidence."""
from fractions import Fraction


class Unbounded(ValueError):
    pass


def exact(value):
    if type(value) not in (int, Fraction):
        raise Unbounded("an exact integer or Fraction is required, never float/bool")
    return Fraction(value)


def uncertainty(ppm, name):
    if ppm is None:
        raise Unbounded(name + " error bound is unknown")
    value = exact(ppm) / 1_000_000
    if not 0 <= value < 1:
        raise Unbounded(name + " bound must be nonnegative and below one million ppm")
    return value


def si_band(relative_lower, relative_upper, *, pc_error_ppm=None, drift_ppm=None):
    lower, upper = exact(relative_lower), exact(relative_upper)
    if not 0 < lower <= upper:
        raise Unbounded("positive ordered frequency bounds required")
    pc = uncertainty(pc_error_ppm, "PC scale")
    drift = uncertainty(drift_ppm, "oscillator drift")
    return lower * (1 - pc) * (1 - drift), upper * (1 + pc) * (1 + drift)


def band(frequency):
    if type(frequency) not in (tuple, list) or len(frequency) != 2:
        raise Unbounded("two explicit frequency bounds required")
    lower, upper = map(exact, frequency)
    if not 0 < lower <= upper:
        raise Unbounded("positive ordered frequency bounds required")
    return lower, upper


def count_interval_us(count, frequency, *, unwrapped_cost_us=None):
    if type(count) is not int or count < 0:
        raise Unbounded("nonnegative unambiguous count required")
    if unwrapped_cost_us is None:
        raise Unbounded("unwrapped endpoint cost is unknown")
    extra = exact(unwrapped_cost_us)
    if extra < 0:
        raise Unbounded("endpoint cost cannot be negative")
    lower, upper = band(frequency)
    return (max(0, count - 1) * 1_000_000 / upper,
            (count + 1) * 1_000_000 / lower + extra)


def nominal_upper_us(nominal_us, frequency, *, unwrapped_cost_us=None):
    value = exact(nominal_us)
    if value < 0 or unwrapped_cost_us is None:
        raise Unbounded("nonnegative nominal value and known endpoint cost required")
    extra = exact(unwrapped_cost_us)
    if extra < 0:
        raise Unbounded("endpoint cost cannot be negative")
    lower, _ = band(frequency)
    return value * 1_000_000 / lower + extra


def compare_upper(upper_us, limit_us):
    value, limit = exact(upper_us), exact(limit_us)
    if value < 0 or limit <= 0:
        raise Unbounded("nonnegative upper bound and positive limit required")
    return {"conditional_upper_within_limit": value <= limit,
            "reference_assumptions_verified": False, "physical_calibration_verified": False,
            "timing_performance_accepted": False, "complete_goal": False}


def ceil_us(value):
    value = exact(value)
    if value < 0:
        raise Unbounded("negative duration")
    return -(-value.numerator // value.denominator)
