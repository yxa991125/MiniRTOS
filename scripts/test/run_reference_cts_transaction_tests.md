# CTS Offline Integration Tests

Use the existing stack-audit Python for `run_reference_cts_transaction_tests.py`
and `run_reference_cts_hil_tests.py`, PowerShell for
`run_reference_cts_gate_tests.ps1`. Each creates a timestamped result under
`runs/`. These tests never enumerate a device.

The transaction suite executes generated query/arm/finish/recovery against
synthetic registers in Tcl, including write/cleanup failures, foreign state and
owner refusal. It also runs the reviewed OpenOCD with `noinit`, listeners
disabled, no interface, and synthetic target commands. This tests actual Jim
compatibility, not an MPU/USART. Jim-incompatible `entier` must not return.

The v2 transaction additionally verifies the exact ELF Idle callsite, direct
fixed-slot FPB installation, all ten arm/thirteen finish write-failure positions,
single-wait timeout/wrong-PC rejection, duplicate/foreign slots, and both original
FPB-enable/EIE states. It records the actual capture PC and restores the original
enable before resume. Native Jim covers both ordinary EIE/FPB configurations.

The gate suite uses fake .NET serial/clock objects to check atomic metadata,
no outstanding requests/writes, fixed interval, wrong tokens, early/late release
and unsolicited/control data. It verifies the intended rejection reason.

The HIL suite checks the real provenance plan, derived raw serial ledger,
count/deadline mutations, formal guards, framed transport, capture method,
cleanup ownership, and post-Flash/warm-smoke delegation. Derived fixtures remain
synthetic, not new physical results. The original pressure suite is an
independent compatibility check.

Hardware is only available through the explicit mode documented in
[run_mpu_hil](run_mpu_hil.md#explicit-ordinary-cts-saturation). Offline passes are
prerequisites, never physical CTS/drop/watchdog/timing results.
