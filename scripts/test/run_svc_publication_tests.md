# SVC Publication Readout Checks

Run with the existing stack-audit Python environment:

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_svc_publication_tests.py --elf <debug-CortexOS.elf> --elf <release-CortexOS.elf>
```

This offline entry inspects actual metric DWARF, generates synthetic frozen
payloads, and executes the formal QEMU runner's PowerShell receipt guard. It
does not connect a device, run QEMU, issue a resource budget, or accept timing.
Outputs and input snapshots are retained under `runs/svc-publication-tests/`.

The extra field at byte 29 is an upper-rounded cycle maximum in units of 64.
Zero, 255, missing samples, a shorter outer maximum, incomplete ownership,
and malformed or duplicate progress receipts are refused. The original precise
cycle field remains independent at byte 30. A valid readout is not complete SVC
latency: the new publisher and exception entry/return are separately accounted.
