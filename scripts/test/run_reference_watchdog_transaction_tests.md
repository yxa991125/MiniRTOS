# Reference Watchdog Transaction Tests

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_reference_watchdog_transaction_tests.py
```

The existing Python environment supplies pyelftools, Capstone and Tcl. The
native Jim controls use the pinned OpenOCD host executable with `noinit`, all
ports disabled, and no interface/target configuration. No board is accessed.

Each run records consumed source versions, generated Tcl, copied data, native
stdout/stderr and results under `runs/reference-watchdog-transaction-tests/`.
The suite covers native DWARF/MPU binding, matching double copies, all individual
write failures before/after their side effects, durable ownership and held-state
recovery, foreign-state refusals, and unknown outcome after resume.

These are synthetic API transactions, not Cortex-M or peripheral emulation.
`hardware_entry_ready` and `watchdog_reset_verified` stay false. Only the formal
HIL entry may later connect this transaction to a physical F411.
