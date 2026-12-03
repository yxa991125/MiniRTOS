# Firmware Identity Tests

Role16 startup-probe has ten explicit cases and flags7, never an ordinary APP.
Reader tests reject zero/overflow selection and mismatched case/mode. All prior
role/variant encodings retain their meanings; partial runs still require
completed=true and exit0 before they can be accepted.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_firmware_identity_tests.ps1
```

This is an offline identity/ELF reader and flash-rejection suite, not an MPU,
board acceptance test. Role 10 (`app-isolation-probe`) uses flags 7 and variants
1-30; `app_actor` and `fault_case` identify its selection. The suite covers
all 30 combinations, invalid bounds/flags/boards and mode confusion. Normal
smoke, timing modes and default MPU HIL rejection are separately tested by
`run_app_isolation_tests.py`. A runnable identity does not authorize flashing.

This remains separate from any actual
board, UART or successful download test. It generates synthetic ELF32 files and
raw rejection logs under `runs/firmware-identity/`, with source hashes and named
checks in result.json. Failed runs are retained.

Role 11 (`protected-reference`) is the separate F411 four-task reference build:
variant 0, flags 3, not a dedicated probe or a renamed CNC APP. The suite rejects
wrong boards, flags, variants and mode confusion. Actual reference ELFs also
retain all four reference task entries and production boot/SVC symbols, without
legacy APP/Sender/probe entries; demangled symbol logs are archived. These static
checks do not prove the tasks ran or their MPU policy was installed.

`-Images` additionally checks actual newly built ELF files. For several paths,
invoke the script from PowerShell with `-Images @('first.elf','second.elf')`;
a comma-containing string through `powershell -File` is not an array.

For a recorded formal build matrix, use `-BuildMatrix path/to/build-matrix.json`
instead of constructing shell arrays. It requires passed entries with directory,
board/profile/mode/case and ELF hash, then verifies those exact images and their
expected identities. It is mutually exclusive with Images; result.json records
the selected paths, so an empty or partial selection cannot count as a full run.

`completed` is true only after every selected actual image finishes. A body
exception preserves the partial check list but sets both `completed` and
`passed` false; acceptance additionally requires process exit0. Role15 explicit
context variants1..10 retain flags7 and cannot impersonate an ordinary APP.

Role14 (`reference-fault-probe`) retains variants 1..24 (six fault cases across
four roles, disabled watchdog) and 25..48 (the same selections, enabled watchdog).
Variants 49..56 add stale-addresses/guard-stack across four roles with the
watchdog disabled; 57..64 are their enabled-watchdog counterparts. Variants
65..67 select command-only table-held/logger-held/uart-disabled diagnostics with
the watchdog disabled; 68..69 select enabled-watchdog table-held/logger-held.
Only role14 gains `watchdog_policy`; older identity object shapes remain
unchanged. A role14 image cannot match ordinary reference, timing or old role10.
See [reference fixture checks](run_reference_fault_tests.md) for actual-ELF and
guarded entry rejection coverage. No hardware result is implied.

The current positive schema matrix contains 161 valid board/mode/probe
combinations, including all 69 role14 selections, ten role15 context cases,
ten role16 startup cases and twelve role17 UART-deadline cases. The earlier
108-combination matrix is historical, not the current suite size. Negative
cases cover ELF ranges, duplicate descriptors, read-only load mapping, schema,
flags, supported configurations and mismatches. Six CLI cases call the actual
flash script for wrong board, audit/renamed audit, missing identity, malformed
identity with legacy permission and the original audit marker with legacy
permission. Their fresh child process has no probe executable on PATH and a
Start-Process tripwire; an unexpected process-launch attempt fails the test.
Each rejection also checks the source file can be opened exclusively afterward.
For actual UART-probe ELFs, Arm nm additionally checks RTOS bootstrap/SVC owner
symbols are absent; Arm tools are required for that optional real-ELF scope.
For timing-probe ELFs it checks the shared clock/result symbols, a 576-byte RAM
record, no fake-clock/RTOS service owner, and a WFI instruction in the two sleep
cases. These are static checks, not evidence of actual sleep or a passed probe.

The current suite reports 76 named schema/rejection checks plus one named check
per selected actual ELF. The 161 synthetic combinations are exercised within
one named check, not counted as 161 CPU executions. A 51-image selection thus
requires 127 successful named checks, all selected images, completion and exit0.

Role9 has flags5, not a hardware-isolation claim, and cannot match the normal
APP, role8 timing mode or MPU probe. Only this new role gains a timing_case
property; the older identity object shape remains unchanged for receipt
compatibility. Wrong cases, flags and unknown roles are rejected.

Synthetic descriptors check schema roles only. The experimental protected APP
and its separate clock-startup timing mode are built through the formal build
entry; this test does not execute them or certify their hardware protection.
Timing cannot match normal protected-app, and wrong timing flags, board or
probe variant are rejected.
Legacy opt-in is not authentication and cannot bypass an identified mismatch.
Generated synthetic ELF files are schema fixtures, not runnable board firmware;
they must not be selected for hardware flashing.
See [identity contract](../../docs/dev/FIRMWARE_IDENTITY_v1.md).
