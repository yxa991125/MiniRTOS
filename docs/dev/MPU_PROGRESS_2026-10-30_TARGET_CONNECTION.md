# Target Connection Diagnostic

## Scope and Change

The prior normal-load attempt could identify ST-Link/VCP but could not open the F411 debug connection. Historical `runs/flash/20261029_174513_f411-nucleo` completed in 8.92 seconds with the same 1800 kHz SWD/chip/probe selectors. Therefore the recent errors do not establish unsupported speed or a firmware/MPU defect.

The existing formal `run_mpu_hil.ps1` now has an explicit `-TargetConnectDiagnostic` option, accepted only with role13 `-TimingMetrics`, current budget evidence and no serial load. `scripts/lib/timing_hil.py` reuses source/image/tool preflight and unique endpoint checks, then runs one fixed `probe-rs info --connect-under-reset --non-interactive` command. This requests reset-held attachment; it is not an observation of undisturbed task execution. No flash, erase, option-byte operation, runtime readout, workload or automatic retry is part of this sequence.

`scripts/test/run_timing_hil_tests.py` adds four tests for stage order/first-failure stop, exclusive options, exact command and result semantics. The formal-entry documentation was updated separately from frozen Goal documents.

## Verification

| Test | Result | Receipt |
| --- | --- | --- |
| Current role13 HIL orchestration | 42 passed | `runs/timing-hil-tests/20261029-235604-9ffcda` |
| Release/debug metrics and normal/errors/pressure integration | 168 passed | `runs/timing-metrics-tests/20261029-235648-c687a8` |
| Legacy role8 HIL regression | 42 passed | `runs/timing-hil-tests/20261030-000040-9df61f` |

These are offline tests. There were no firmware edits, new builds, ARM QEMU runs or repeated native static audits. The existing fixed role13 ELF and native resource evidence were reused after current-input verification.

## Single Hardware Diagnostic

Plan: `runs/mpu-target-connection/20261029-v1/plan.json`. Actual run: `runs/mpu-target-connection/20261030-000109-6e14a6`.

The current unique ST-Link/COM6 parent check succeeded. The requested reset-held SWD connection still emitted:

```text
Error while probing target: The protocol speed could not be set to '1800' kHz.
Command failed with status JtagNoDeviceConnected.
```

The tool exited zero despite the error. The formal result deliberately records diagnostic completion only, keeps `target_connection_verified=false` and all runtime/metrics/performance acceptance false, and requires review of raw output. This report records that review as **target unavailable**, not PASS. It is not established that reset assertion completed before the speed-setting error.

The stage process is terminal with no timeout, live parent or unknown process tree. There was no flash/reset-runtime/observer/serial-load stage and no following hardware attempt. Board runtime and firmware identity remain unverified. The raw command, stdout/stderr, endpoint inventory, input snapshots and process receipt are retained.

## Next Action and Limits

Target SWD access remains the hardware blocker. A targeted external check with the vendor connection tool was requested, without erase/programming/option-byte changes. That tool was not found on PATH or in its standard installation directory; this does not prove it is absent everywhere. Repeated CN2/safety confirmations were not requested.

Do not alter kernel behavior or loosen MPU/timing acceptance to work around an unresolved debug link. Normal/errors/pressure runtime evidence, permissions/FP, resource margins, watchdog and long-duration acceptance remain pending. No N item or overall Goal is newly closed. TODO, architecture and the four existing root documents remain hash-identical; this separate report is the checkpoint record.
