# Running CTS Transaction Tests

Run from the repository root:

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_timing_cts_tests.py
```

The suite executes the generated query, arm and restore Tcl with synthetic
registers. It also runs the exact scripts in the pinned OpenOCD interpreter
using `noinit`, without an interface, target or endpoint. No board connection,
flash, reset, QEMU or physical timing measurement occurs.

The fixed transaction only admits measurement Release 39FBFD00. Tests cover
native read encodings, PA0/USART ownership, exact write order, CTS-only status
clear, every arm/restore write failure and lost acknowledgement, foreign
configuration, journal reuse, low CTS and missing/forged/duplicate receipts.
The suite checks the retained measurement ELF hash and both frozen Goal hashes.

Results, source snapshots and generated Tcl are retained in
`runs/timing-cts-tests/`. A pass establishes the offline transaction behavior,
not hardware entry readiness or performance acceptance. Integration with the
formal metrics collector and finite serial hold remains separate.
