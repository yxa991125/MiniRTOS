# Current Release CTS Regression

Run from the repository root:

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_reference_current_cts_tests.py
```

The runner consumes the exact ordinary B8F build, current ordinary resource
budget and independently validated same-image-hour/resource-epoch evidence.
It calls the unchanged resource validator and real ELF/DWARF/instruction
decoders. The old 43E policy and transaction tests run alongside current-image
controls for fixed layout, image-specific PC/comparator, raw receipt parsing,
timeout cleanup, formal capture, owned external cleanup and warm smoke identity.

Tcl execution uses synthetic registers only. No probe, serial port, QEMU,
flash, reset or physical calibration is performed. A passing result is an
offline prerequisite, not a physical log-full observation. Results and source
snapshots are written to `runs/reference-current-cts-tests/`.

Explicit current-source selection requires all three arguments together:

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_reference_current_cts_tests.py --build-meta <D459-build-meta.json> --resource-budget <normal-budget.json> --resource-evidence <matching-v3-evidence.json>
```

The exact D459 Release uses the actual Idle call at `08014308`, lower-halfword
FPB comparator `48014309`, shared WFI `08019024`, unchanged channel owner and
tick address. The suite also executes native OpenOCD `noinit` transactions for
this selected site and retains the old policy/transaction controls. A retained
historical epoch view may be labelled as an offline fixture; it is not a current
device epoch and must not authorize a later physical capture.

The actual PowerShell pre-port image guard covers 16 release/debug, allowed/
unknown image and CTS-on/off combinations, including the selected D459 hash.
Updating only the Python image set is not sufficient for formal admission.
