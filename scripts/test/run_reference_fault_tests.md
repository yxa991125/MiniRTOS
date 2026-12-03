# Reference Fault Fixture Offline Tests

```powershell
runs/tooling/stack-audit-py312/Scripts/python.exe scripts/test/run_reference_fault_tests.py --build-matrix runs/mpu-reference-fault/<batch>/matrix.json --powershell C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe
```

The matrix must contain all 69 release role14 selections and debug command/kernel
with both watchdog policies. These are build-selection checks, not 69 new hardware
acceptance criteria. The script checks actual formal metadata, ELF hashes and
current source inventories, descriptor/private type DWARF layouts and exact fault
instructions. The old role10 audit remains independently exercised.

Pure descriptor tests corrupt every header/layout field, test all role/policy
combinations and reject confusion between the four- and five-role descriptors.
Guarded real PowerShell calls reject omitted/misapplied watchdog policy, Sender,
unsupported boards, ordinary smoke selection and the default MPU HIL path before
device construction, flash or cargo execution. The old role10 observer must also
reject role14.

Variants1-48 retain their original meanings. Variants49-56 append the four roles
times stale-addresses/guard-stack with watchdog disabled;57-64 repeat those with
watchdog enabled. The old role10 selection still rejects both new fault names.

Artifacts are in `runs/reference-fault-tests/`. No probe is enumerated or opened,
no serial port is opened, and no firmware executes in this suite. This does not
accept watchdog reset, ten-second stable stop, task isolation, fault recovery,
resource margin or N19/N24. The production timing contract is unchanged.
