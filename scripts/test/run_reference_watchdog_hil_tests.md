# Reference Watchdog Offline Controls

Run with the repository's pinned Python environment:

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_reference_watchdog_observation_tests.py
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_reference_watchdog_hil_tests.py
```

These controls parse the ordinary Release ELF and source receipt, exercise
synthetic loss/reset observations and the formal HIL orchestration, and verify
explicit wrapper dispatch with a local argument-recording function. They never
invoke a hardware backend, enumerate devices, open serial or execute an ARM CPU.

Tests cover both loss cases, inclusive heartbeat expiry, progressing peers,
feed-stop evidence, reset boundaries, ordinary recovery, serial corruption,
one-shot transport framing, process liveness, no-flash ordering, first-error
stop, final source binding and conflicting formal-entry parameters. Raw test
logs, consumed sources and results go to separate timestamped `runs/` folders.

No offline pass proves real IWDG behavior or closes N13, physical timing or the
MPU goal. The only physical entry is the exclusive mode documented in
[run_mpu_hil.md](run_mpu_hil.md#ordinary-reference-watchdog-loss).
