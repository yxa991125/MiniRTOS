# MPU QEMU Clock Mode Checks

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_clock_tests.ps1
```

Pure PowerShell checks for `scripts/lib/qemu_clock.ps1` and the formal MPU runner's
parameter declaration. They cover the unchanged host default, exact fixed
instruction vector, no empty host argument, metadata scope/JSON round trip,
fresh instances, mode normalization, malformed values and unavailable shift tuning.
No QEMU, Cargo, probe, serial port or hardware is accessed.

Each invocation writes checks, exit code and the four input hashes to
`runs/qemu-clock-tests/<timestamp-id>/result.json`. These checks are counted
separately from Rust/Python tests and CPU MPU executions. Actual mode acceptance
requires the formal runner and its real MPU/guest assertions; see
[the clock contract](../../docs/dev/QEMU_CLOCK_CONTRACT_v1.md).
