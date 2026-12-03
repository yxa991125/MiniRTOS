# Release Resource Epoch Bootstrap Tests

`run_reference_resource_epoch_hil_tests.py` tests the exact ordinary B8F Release
preflight, existing full-hour qualification, existing v3 baseline admission,
unchanged budget/layout/read protocol, phase ordering and stop-on-failure.
It also checks diagnostic baseline rejection and exclusive formal CLI selection.
No probe enumeration, serial opening, target read, flash or reset occurs.

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_reference_resource_epoch_hil_tests.py `
  --openocd D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe `
  --openocd-scripts D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts `
  --probe-rs C:/Users/XueAng/.cargo/bin/probe-rs.exe `
  --powershell C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe
```

The positive host fixture copies retained short-load records and adjusts only
the host-model image identity. It is explicitly marked `OFFLINE_MODEL_ONLY`,
is never executed on a CPU and cannot be reported as a new B8F physical sample.
The unmocked positive test runs the existing v3 validator and full parent
qualification. Only isolated negative/orchestration cases cache that validated
parent. Actual device execution remains exclusive to `run_mpu_hil.ps1`.

Keep the existing resource decoder/cleanup suite and Release v3 suite as
regressions. The v3 suite accepts all four explicit selectors together:
`--build-meta`, `--budget`, `--evidence`, `--parent`. Legacy defaults remain
unchanged; stale historical production inputs are still rejected.
