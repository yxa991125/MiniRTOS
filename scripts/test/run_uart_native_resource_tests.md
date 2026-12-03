# Native UART Resource Admission Tests

This offline test checks the exact post-save-gate UART Release resource registry.
It does not enumerate probes, open serial ports, flash firmware, or run QEMU.

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_uart_native_resource_tests.py `
  --matrix-evidence runs/mpu-uart-native-matrix/20261103-v1/resource-index.json `
  --legacy-gate-source runs/mpu-uart-native-matrix/20261103-v1/before/uart_deadline_probe_hil.py
```

The matrix must contain all twelve actual images and immutable resource receipts.
`uart_deadline_probe_hil.py` keeps legacy resource tuples unchanged and binds the
new images through a separate `NATIVE_RESOURCES` registry. Its six fields are the
receipt hash, MSP bound, case, actor PSP bound, Idle PSP bound, and blocker PSP
bound. The current 84-byte Idle bound does not replace the old 160-byte bound;
stack capacities and all hardware/performance thresholds remain unchanged.
Tests exercise the real file-only resource admission function, preserve the old
registry verbatim, and reject other cases, Debug profiles, changed receipts,
incorrect bounds, failed producers, stale source inputs, and paths outside the
project. Semantic refusals temporarily substitute a reviewed receipt hash in
memory so that hash rejection cannot conceal a missing field check.

Results and the unit-test log are stored in `runs/uart-native-resource-tests/`.
The existing `run_uart_deadline_hil_tests.py` remains the owned transport,
preflight, CLI-conflict, capture, and failure-stop regression suite. Passing
either offline suite is not physical UART, stack-margin, or timing acceptance.
Actual hardware execution remains exclusively through `run_mpu_hil.ps1`.
