# Running LSE Capture Core Tests

This entry tests the host-side TIM5 capture protocol. It does not connect to a
probe, configure a target interface, build firmware or run a board experiment.
OpenOCD executes the generated Tcl against mock register commands and shuts down
without initializing an adapter.

```powershell
runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_timing_lse_window_tests.py --output runs/mpu-lse-window/<new-run>/offline-tests --openocd D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe
```

`--output` must be a new directory under this project's `runs/`. `--openocd`
must match the existing reviewed OpenOCD binary hash. Results include the eight
test groups, ten interpreter scenarios, generated Tcl and raw process logs.

The current v2 packet preserves rejected SR values and distinguishes CC4
overcapture from other unexpected status bits. The decoder can still read v1
archives; a historical v1 failure without SR data does not identify the exact
rejected flag. New formal captures require the v2 packet.

The capture core requires a future formal caller to own TIM5/LSE and bind the
clock tree and workload epoch. CCR4 reads acknowledge CC4IF. The generated body
has two fixed CCER writes; it must not be sent through the passive counter-read
interface. Its 500 ms loop budget leaves room inside the existing 1 s transport
budget without changing original metric-read deadlines.

Successful mock captures establish the software protocol, not hardware capture
throughput, reference accuracy or the F411 100 us performance result.
