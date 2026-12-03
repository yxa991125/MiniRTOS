# F411 reference UART capture repair (2026-10-29)

## Scope

This is an execution record, not a change to the goal or its acceptance criteria.
`MPU_IMPLEMENTATION_TODO.md` and `MPU_NATIVE_ARCHITECTURE.md` remain frozen.
The existing README, TESTING, DEV_LOG and TEST_LOG are also unchanged.
The previous ORE and SVC-duration evidence remains in the separate RX records.

## Repair

- Only `mpu-reference` uses BASEPRI 0x10 for kernel critical sections and SVC priority 0x10.
- USART2 priority zero captures bytes/errors into an atomic SPSC ring. It never borrows kernel RefCells, operates waits, drains TX or calls the scheduler.
- The fast handler disables TXEIE and pends EXTI0, a software-only completion IRQ at priority 0x20. That handler performs the existing TX/wait completion work under kernel exclusion. No unconditional PendSV request was added.
- Ring loss boundaries and damaged samples remain ordered. The host comparison checks 150,000 finite operations against the original tracked stream, plus a concurrent 100,000-byte order test and focused gap/wrap tests.
- MPU installation can be interrupted only by the trusted capture handler, which neither inspects protection policy nor runs task code. Kernel-aware handlers and unprivileged execution cannot observe its intermediate mapping.
- Non-reference configurations retain PRIMASK exclusion and their original IRQ/SVC policy. The optional CNC configuration is not claimed to have this UART repair.
- The optional latency observer now invalidates a record if capture freezes an in-flight publication. No new role12 measurement or performance acceptance is claimed.

## Verification

| Entry | Result | Evidence |
| --- | --- | --- |
| Full host | 574 executions, 556 unique test names; passed | `runs/host-tests/20261029-153431-504011` |
| Reference startup host doubles | 10 tests passed | `runs/host-tests/20261029-153453-27d933` |
| MPU QEMU debug/release | 23 cases each passed | `runs/qemu-mpu/20261029-152748-7a4a54`, `20261029-153015-97cce7` |
| Scheduler contract debug/release | Existing 13+1 checks passed in each profile | `runs/qemu-scheduler/20261029-153504-contract-f8f44d`, `20261029-153530-contract-00e110` |
| Native builds | F411 reference debug/release, optional protected APP release, F103 trusted APP release passed | `runs/mpu-fast-uart/20261029-v1/*.command.json` |
| F411 normal reference debug | Fresh ECHO admission, 5 commands, 8 framing cases passed | `runs/smoke/20261029_153927_4b4bf8_f411-nucleo` |
| F411 30-second full-health run | 141 commands passed, zero command replays; 70 STAT frames, 6 periodic health/sample records | `runs/soak/20261029_154028_6070f7` |

The QEMU reference fixture pends a real priority-zero NVIC IRQ from inside an SVC kernel critical section. It verifies immediate capture into the production SPSC implementation, nested mask restoration, deferred kernel completion and an unchanged PendSV bit. Both existing normal/pending reference scenarios remain enabled. Other cases cover UART/wrap/multi-wait, normal ABI, bootstrap pending, FP context and nested IRQ context. QEMU instruction time is not hardware WCET evidence.

The physical health run reported zero RX/TX errors, overflows, unexpected line drops, command drops, stale heartbeats or fault lines. Watchdog feeding remained enabled and increased; the last STAT reported 168 feeds. Framing deliberately exercises invalid/oversized input and correctly reports its expected line drops. Neither run is a watchdog-failure or long-soak acceptance.

## Preserved Failures

The first host run failed an old single-IRQ policy assertion. The first QEMU batch passed its two reference scenarios, then failed to compile an older fixture missing the new critical module. Both failures are retained; their adapters were corrected before the final runs.

The first physical attempt (`20261029-v1`, smoke `20261029_153632_b923bf_f411-nucleo`) flashed and verified the image, but reset was rejected because the caller supplied literal `--speed 0`. No serial test input was sent. This was my batch-configuration error, not a firmware protocol failure. A separate `20261029-v2` attempt used explicit 1800 kHz; no firmware change, UART-rate change, deadline relaxation or command replay was used. The failed attempt was not overwritten.

## Current State

The board now contains ordinary `protected-reference` debug firmware, SHA256 `7347501D74EE7EC925AEAC7D051D69207E768027ED08CB023DF89F5A104B12CB`, with normal health/watchdog operation. The native manifest has 155 inputs, all rechecked against the workspace. Endpoint checks matched the authorized ST-Link serial and COM6 parent before each physical stage; no probe/test processes were left running.

This closes the bounded normal-debug receive-failure reproduction for the tested traffic, not the entire MPU goal. Complete current-candidate permission/resource/exception-stack/performance/pressure/watchdog/long-stability acceptance remains governed by the frozen manual. Existing stack-budget proofs are not silently transferred to the new interrupt nesting. No N item is newly signed off here.

Batch index and integrity receipts: `runs/mpu-fast-uart/20261029-v2/summary.json`.
