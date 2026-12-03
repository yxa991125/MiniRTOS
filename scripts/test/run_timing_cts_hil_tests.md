# Running CTS Collector Integration Tests

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_timing_cts_hil_tests.py
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_timing_cts_hil_tests.py --publication
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File scripts/test/run_reference_cts_gate_tests.ps1 -RunningTiming
```

The Python suite uses actual measurement/ordinary receipts, current resource
evidence and full formal preflight. All target registers, TCP responses and
child processes are synthetic. The complete soak script is executed with a
guard that refuses the serial constructor. No target endpoint is opened.

`--publication` selects only the reviewed 11B8353D measurement Release,
E583F7BA Debug rejection control, November 14 D459 restore receipt and
publication-observer resource budget. The default retains the historical
39FBFD receipt selection; both paths require their original source preflight.
Journals and transaction receipts retain the selected full image hash.

Checks include CAPTURE guards around both transactions, the 50-second hold,
wrong tokens, stopped workers, lost responses, owned external cleanup, ordinary
restoration and first-failure preservation. The gate byte regression writes a
real file with the production publisher and reads it through .NET, rejecting
CRLF instead of normalizing it. Raw test artifacts enter `runs/timing-cts-hil-tests/`.

The real-record regression consumes the retained completed serial load in
`runs/mpu-timing-metrics-hil/20261114-013430-1a8b66/`. It checks the existing
textual reset-reason contract against actual STAT frames and preserves that
run's failed parent capture; replay is not a frozen metric measurement.

The original gate suite also accepts `-RunningTiming` to check the new phase
receipt with the same synthetic serial/clock cases. Its default continues to
test the original ordinary CTS protocol. Neither suite proves physical log
saturation or microsecond timing acceptance.
