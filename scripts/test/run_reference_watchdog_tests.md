# Reference Watchdog Offline Tests

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_reference_watchdog_tests.py
```

Uses the existing Python environment with pyelftools and Capstone. Results,
logs, exact input hashes and the two native plans go into a new directory under
`runs/reference-watchdog-tests/`; prior runs are not overwritten.

The fixed ordinary Release 43E ELF is inspected, not executed. The tests verify
native RX/health ClockSleep boundaries and the one-word proposed stimulus,
with wrong-image, argument, identity, stack, mode, integer type and debug-state
refusals. Synthetic register dictionaries do not prove real CPU state.

This entry has no device transport and cannot flash, reset or modify the board.
`hardware_entry_ready` and `watchdog_reset_verified` remain false. Actual loss
and IWDG reset must later use an explicit mode of `run_mpu_hil.ps1`; direct use
of the pure helper does not authorize a hardware transaction.
