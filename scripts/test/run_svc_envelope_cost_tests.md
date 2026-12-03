# SVC Envelope Cost Checks

Run the current exact-image host checks without configuring an interface:

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_svc_envelope_cost_tests.py --openocd 'D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe' --openocd-scripts 'D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts' --probe-rs 'C:/Users/XueAng/.cargo/bin/probe-rs.exe' --powershell 'C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'
```

The 19 checks bind the exact 89ED timing / 9F48 ordinary pair, preserve the
existing four-stop ownership and cleanup driver, and exercise malformed
receipts, basic-frame padding, counter wrap, all four timeouts, 36 write-failure
branches, foreign debug state, unknown process ownership and exact restoration.
The OpenOCD model has no interface or target configuration. These checks do not
collect physical timing data.

The formal `scripts/test/run_mpu_hil.ps1` entry has explicit
`-SvcEnvelopeCostObservation -SvcEnvelopeCostRestoreBuildMeta <meta>` selectors.
Add `-SvcEnvelopeCostOfflinePlan` for preparation only. The mode is exclusive
with other HIL modes and requires explicit tools, board and endpoint selectors.
It accepts no arbitrary PCs, image hashes, retries or alternative time budgets.

The physical observation and recovery details are in
`docs/dev/F411_SVC_ENVELOPE_COST_2026-11-17.md`.
