# Conditional Timing Error Budget Tests

Run the reviewed Python interpreter with `scripts/test/run_timing_error_budget_tests.py`. This pure suite accesses no device, system clock or external reference. Source snapshots and results are written under `runs/timing-error-budget-tests/`.

The model keeps reference scale error, subsequent oscillator drift, count quantization and unwrapped endpoint costs separate. Unknown PC accuracy, drift or endpoint costs are refused rather than filled with zero. Exact fractions preserve limit decisions; only displayed upper durations are rounded upward.

An explicitly supplied zero error is still an assumption. `conditional_upper_within_limit` is mathematical only: every comparison leaves reference verification, physical calibration, performance and overall completion false. Tests cover scale direction, multiplicative drift, two-floor sampling quantization, slowest-frequency upper bounds, extra endpoint cost, unknown/invalid inputs, monotonic widening and fractional values just over the original limit. Neither these tests nor a datasheet nominal frequency certify the current hardware's accuracy.
