# SVC Entry And Return Observation Tests

`run_svc_span_tests.py` checks the exact C28/6F8B/39FBFD instruction sequence, native frame
and register checks, preceding-bank preservation, all four halt timeouts,
before/after debug-write failures, receipt integrity and owned cleanup.
OpenOCD Jim controls use `noinit`, disabled ports and host command stubs without
an interface or target. `run_svc_span_hil_tests.py` checks real offline preflight,
formal mode isolation, process ownership and restoration admission with a shadow
transaction. Neither script provides CPU or physical timing evidence.

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_svc_span_tests.py `
  --build-meta runs/build/20261111_152316_b28d61_f411-nucleo_release_protected-reference-timing/build_meta.json `
  --openocd D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe

& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_svc_span_hil_tests.py `
  --openocd D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe `
  --openocd-scripts D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts `
  --probe-rs C:/Users/XueAng/.cargo/bin/probe-rs.exe `
  --powershell C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe
```

Each invocation creates a new result directory. A failed run and its consumed
source snapshots remain separate from subsequent corrected runs.

For current 6F8B/D459, pass the following selectors to both commands (the first
command takes only `--build-meta`). The original C28/B8F defaults remain:

```text
--build-meta runs/build/20261112_012436_b824e2_f411-nucleo_release_protected-reference-timing/build_meta.json
--restore-build-meta runs/build/20261112_164123_ae2219_f411-nucleo_release_protected-reference/build_meta.json
```

Unknown images, cross-paired restoration and mixed stop sites are refused.
The four waits, first-failure stop, owned cleanup and strict boot-banner
restoration are unchanged. A span is one path, not an all-SVC bound.

For the independent-observer 39FBFD/D459 pair, use:

```text
--build-meta runs/build/20261113_200910_710459_f411-nucleo_release_protected-reference-timing/build_meta.json
--restore-build-meta runs/build/20261113_201508_c99dcf_f411-nucleo_release_protected-reference/build_meta.json
```

The selected health-run SVC/continuation is `0x0800189E/0x080018A0`;
the End/BX stops are `0x08018C08/0x08000220`. The End frame is exactly 52 B.
The archived basic-frame validator is not edited: its identical code runs in
a private namespace with only this image's PC table rebound. The prior
independent maximum must persist to End and cannot decrease after publication;
a newly raised maximum cannot exceed the same-call complete observed span.

The explicit `-SvcSpanObserverCost` modifier (with `-SvcSpanObservation`) uses
the separate `health-heartbeat-same-call-observer-cost-v1` protocol, only for
39FBFD/D459. Its middle stop is `0x08000214`, immediately after the independent
End read. R4 and R1 contain that call's start/end cycles; MSP is top minus 8
and saved EXC_RETURN is at MSP+4. The original End's 52 B base contract remains
unchanged and is not reused as this stop's geometry.

`run_svc_observer_cost_tests.py` checks cold/warm maximum publication, native
counter rollover, both frame padding forms, R4 restoration, all four timeouts,
MMIO failures and an offline formal-argument forwarding fixture. It is a host
test, including `noinit` Jim controls without a target/interface. This mode
does not reconstruct an unrecorded exact original-End sample from a histogram.
