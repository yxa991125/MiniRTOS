# Captured LSE Span Checks

Run the pure arithmetic checks against the already-bound Debug and Release
record layouts. No endpoint enumeration, probe, serial port or network is used.

```powershell
runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_timing_lse_span_tests.py --output runs/mpu-lse-span/<new-run>/tests --plan runs/timing-lse-irq-tests/20261117-043757-2d57ed/debug-plan.json --plan runs/timing-lse-irq-tests/20261117-043757-2d57ed/release-plan.json --retained-source runs/mpu-lse-span/20261117-v1/before/scripts/lib/timing_lse_irq.py
```

The added `captured_span_bound` function requires authenticated endpoints
enclosing the accepted captures, with TIM5 PSC=0, ARR=0xffffffff, unchanged
internal clock configuration and no counter rewrites. It validates the original
TIM2 epoch and checks that an additional full TIM5 revolution cannot fit inside
the enclosing span. The arithmetic result does not authenticate its own inputs,
calibrate SI frequency, cover the cold prefix, or accept timing performance.

The fixed offline replay in `runs/mpu-lse-span/20261117-v1/replay.py` binds those
conditions to the sealed 89ED hardware transcript. It checks exact transaction
commands, record transfers and the frozen record against the original manifest.
The associated negative replay alters parsed test objects only; it does not
modify or regenerate historical experiment data. See
`docs/dev/F411_LSE_SPAN_2026-11-17.md` for the result and scope.
