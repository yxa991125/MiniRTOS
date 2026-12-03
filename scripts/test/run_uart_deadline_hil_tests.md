# Native UART HIL Boundary Tests

This is an offline test suite. It does not enumerate a probe, open a serial port,
flash, halt or reset a board. Use the pinned stack-audit Python environment.

The invocation below uses the repaired fixture and its matching reviewed
resource receipt. Old receipts must not be substituted for the new ELF.
The same ten groups bind all twelve native release variants to their individual
reviewed resource receipts. Read-at/after use
`runs/mpu-uart-deadline-matrix/20261101-v1/resource/`; write and RX/TX-ready
variants use `runs/mpu-uart-deadline-matrix/20261101-v2/`. Variant/operation and
collector assertions derive from the selected actual ELF, not variant1 defaults.
Debug, unreviewed ELF hashes and mismatched cases/receipts remain rejected.
A synthetic completion never counts as a physical result.

TX controls require zero host writes and no input intent/completion files. They
reject forged write records or claimed sends. Mock TX payload journals retain
the real 512-byte per-chunk bound; oversized chunks are rejected for RX and TX.

```powershell
.\runs\tooling\stack-audit-py312\Scripts\python.exe -B `
    scripts/test/run_uart_deadline_hil_tests.py `
    --build-meta runs/build/20261031_232745_9db1f6_f411-nucleo_release_uart-deadline-probe/build_meta.json `
    --uart-resource-evidence runs/mpu-uart-fixture-budget/20261031-v5/closeout.json `
    --openocd <reviewed-openocd.exe> --openocd-scripts <reviewed-scripts> `
    --probe-rs <probe-rs.exe> --powershell <powershell.exe>
```

Ten groups check current-source/ELF/resource preflight without devices, rejection
of unsupported cases/profiles or altered evidence, native-only collector options,
owned child completion and cleanup, mandatory single-write intent/completion and
journal ordering, RAM/serial cross-checks, fixed non-DR read restrictions, actual
PowerShell mode conflicts/default rejection and stop-without-retry stage ordering.
Historical resource artifacts must be pinned without recursively copying their
snapshots into the new run; the real offline preflight checks that boundary.
Serial, RAM and child processes are simulated. Passing these controls is not a
physical UART or deadline result.

The regression also consumes the first failed physical batch's real LF boot and
CRLF ARMED prefix verbatim. Its appended RESULT/RAM are explicitly synthetic;
the original failed result remains failed, with no input sent and no physical
deadline acceptance.

Each execution creates a new `runs/uart-deadline-hil-tests/` directory containing
raw test/CLI output, source snapshots and hashes. Failed runs remain unchanged.
