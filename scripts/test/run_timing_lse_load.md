# F411 Same Window LSE Reference

Use the formal `run_mpu_hil.ps1` entry with explicit `-TimingLseLoad`,
`-TimingMetrics`, `-TimingMetricsLoad normal`, current resource evidence and an
ordinary restore receipt. The mode accepts only the reviewed BE56 Release
measurement image and its 2D45 ordinary restore image on the known F411 endpoint.
The new mode cannot be combined with the other diagnostic modes.

The host owns otherwise unused TIM5 and LSE. It records state before writes,
preserves HSI/PLL/AHB/APB configuration, starts no new IRQ or DMA, and does not
change firmware RAM or MPU permissions. Each fixed capture observes 129 events,
with every event representing eight LSE cycles. It is scheduled during the
original normal load and native measurement window, at 20-second intervals.

Overcapture or any other capture failure stops the experiment without retry.
After the owned load and observer terminate, a separate guarded transaction
restores TIM5, LSE, backup write protection and the original power clock gate.
Unknown clock, epoch, process or ownership state prevents restoration writes.
The ordinary image is restored only after field cleanup succeeds, followed by
complete Flash comparison and a new-boot five-command smoke check.

Raw timing and reference records share a candidate and reset cycle. Frequency
ratios are not accepted SI frequency floors: total LSE error and transfer error
remain explicit, as do the SVC costs outside the software observation interval.
Original metric endpoints, deadlines and the 100 us threshold are unchanged.

Offline tests:

```powershell
runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_timing_lse_load_tests.py --output runs/mpu-lse-load/<new-run>/offline-tests --openocd D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe
```

These tests use mock register commands in OpenOCD without an adapter or target.

## Historical Polling Results

The first BE56 attempt stopped in the first polling round with the v1
`OVERCAPTURE` result and zero committed captures. Its failed SR value was not
published, so the precise rejected flag remains unknown. No frequency ratio or
new performance result was accepted, and the measurement was not retried.

The v2 collector recorded SR=0x1010 on the next independent run, confirming
CC4OF before the first accepted capture. Numeric restoration guards accept
hexadecimal and decimal encodings with the same value whitelist. Both failed
polling runs and their ordinary APP restoration records remain preserved.

The owned backup fields and ordinary APP were recovered separately, with full
Flash comparison, a new boot banner and all five commands passing. See
`docs/dev/LSE_LOAD_ATTEMPT_2026-11-17.md` for the failure and recovery evidence.

## Native IRQ Load Collector

`-TimingLseIrqLoad` selects the exact 89ED Release measurement receipt and 9F48
ordinary restore receipt, with the supported four-slot/60 B static budget.
It is exclusive with `-TimingLseLoad`, probes and other diagnostics. Add
`-TimingLseOfflinePlan` to check and snapshot the full formal plan without
enumerating endpoints, flashing, resetting or opening the serial port.

The existing formal entry performs endpoint checks, Flash comparison, one new
reset cycle and the unchanged normal serial load. It enables CC4 IRQ before
capture. The CPU alone acknowledges CCR4; the host reads the frozen 60 B record.
Unused channels 1..3 are disabled inputs, avoiding their reset-value comparison
flags at timer rollover. Unexpected status and overcapture remain failures.
Native DIER/CCER stop, IRQ quiet state, guarded field cleanup and ordinary APP
restoration are checked separately. Frozen-invalid diagnostics retain two raw
reference copies and the original failure without retrying measurement.

The first two IRQ runs stopped at rollover; the corrected configuration completed
the original 120-million-TIM2-tick window and normal load. See
`docs/dev/F411_LSE_IRQ_LOAD_2026-11-17.md` for counts and evidence. The record does
not establish a full-window SI frequency floor: cold-prefix coverage, frequency
transfer and total LSE error remain required. The full call envelope also
includes thread scheduling delay. Original statistics and endpoints remain.

Focused collector tests, without a device:

```powershell
runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_timing_lse_irq_hil_tests.py --output runs/mpu-lse-irq-hil/<new-run>/offline
```
