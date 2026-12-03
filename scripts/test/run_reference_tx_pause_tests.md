# Debug TX-Pause Offline Checks

`run_reference_tx_pause_tests.py` checks the existing formal Debug TX-pause
wiring, fixed limits, Tcl ownership/recovery, input selection and load ledger.
It does not connect to a board. The historical default inputs remain unchanged.

For the current ordinary 86B Debug, select all three inputs together:

```powershell
runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_reference_tx_pause_tests.py `
  --build-meta runs/build/20261111_152438_304246_f411-nucleo_debug_protected-reference/build_meta.json `
  --resource-budget runs/mpu-coalesced-resource-pressure/20261111-v1/normal-budget.json `
  --resource-evidence runs/mpu-coalesced-f411-admission/20261111-v1/fresh-debug-evidence.json
```

Partial selection is rejected before preparation. The example uses an archived
ordinary load for offline tests, not authorization to collect a new physical
sample after a board reset. Actual HIL still requires the current boot epoch.

The retained wire-ledger case continues to use its original D9 plan; a current
86B identity is explicitly rejected for that old ledger. Other transaction tests
use the selected actual native image and its existing resource budget.

Results and source copies are saved under `runs/reference-tx-pause-tests/`.
Physical collection remains `run_mpu_hil.ps1 -ReferenceBackpressureObservation
-DebugTxPause` with the original 60-second, 5-second arm, 3-second reply and
10-second breakpoint limits and no measurement retry.
