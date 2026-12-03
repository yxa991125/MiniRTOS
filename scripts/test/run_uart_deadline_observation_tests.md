# Native UART Observation Tests

This offline suite prepares the existing F411 UART deadline fixture for hardware
observation. It does not open a serial port, discover a probe, flash or reset a
board. Use the Python environment from `scripts/lib/stack_audit_requirements.txt`.

```powershell
.\runs\tooling\stack-audit-py312\Scripts\python.exe `
    scripts/test/run_uart_deadline_observation_tests.py `
    --build-matrix runs/mpu-uart-fixture-budget/20261031-v1/identity-schema-correction/matrix.json
```

The matrix must contain the twelve `uart-deadline-probe` variants in both profiles.
Each receipt, current consumed source inventory and actual ELF is checked. Test
results, source snapshots, hashes and raw PowerShell output are written to a new
`runs/uart-deadline-observation-tests/` directory; failed runs are not overwritten.

After the fixture boot-cache correction, the archived matrix above is historical
and deliberately fails current-source binding. Only the repaired read-before
debug/release images have been rebuilt so far; do not relabel the remaining
twenty-two old images as current. The full matrix must be rebuilt before this
positive suite can be reported as current again.

## Scope

- Fixed reads bind the result, actor state and production fault/trace/watchdog
  objects to the actual ELF. The UART data register is never read by the observer.
- Synthetic observations cover before/at/after outcomes, a unique completion,
  delivery before rescheduling, recovery bytes, real interrupt source expectations,
  private stack ranges and live peripheral/fault/reset state.
- Three bounded snapshots must preserve terminal state over at least ten seconds.
  A bad or slow first sample stops immediately; no retry can erase that failure.
- Exact raw serial framing includes the actual vector values, the complete TX
  payload and a terminal result cross-checked against RAM. A bare `valid=true`
  marker is not sufficient.
- The pure PowerShell prefix decoder handles every split of the admission prefix.
  It requests a single `0xD3` only for RX cases after the complete matching armed
  line, and requests no input for TX cases.
- The owned serial collector remains read-only unless its explicit
  `-UartDeadlineVariant 1..12` option is supplied. In that mode it uses a 500 ms
  write timeout, publishes input intent before sending one fixed byte, records
  completion, and fails without retry on port or record errors. Offline tests use
  fake serial/publication objects; the suite never opens a port. The collector's
  capture gate, missing admission, split input, TX no-write and uncertain-write
  cases are checked separately from synthetic RAM observations.

The host wrap tests validate decoder arithmetic only, not physical tick wrap.
Synthetic observations and successful ELF binding are not UART HIL results,
resource-budget acceptance or closure of a frozen N/K item.

## Hardware Boundary

The explicit `run_mpu_hil.ps1 -UartDeadlineProbe -UartResourceEvidence` path now
connects these helpers to the shared owned transport. Default HIL still rejects
role17. The repaired release/read-before candidate now has its own v5 resource
receipt and one physical passing cell. Other cases/debug are not admitted by
that receipt. See the [formal entry](run_mpu_hil.md#native-uart-deadline-probe)
and [offline HIL tests](run_uart_deadline_hil_tests.md). Do not invoke a separate
device path or substitute the normal four-worker stack budget for this fixture.
