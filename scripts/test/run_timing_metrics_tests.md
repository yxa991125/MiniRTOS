# Frozen Reference Metrics Readout

`run_timing_metrics_tests.py` is an offline test entry. It binds the actual
`protected-reference-timing` (role13) ELF/DWARF and matching supported static
budget evidence, then uses synthetic bank contents and fake stage actions.
It never opens a device, programs Flash, resets a board or executes ARM code.

```powershell
$py = 'runs/tooling/stack-audit-py312/Scripts/python.exe'
& $py scripts/test/run_timing_metrics_tests.py `
  --build-meta <release-build>/build_meta.json `
  --build-meta <debug-build>/build_meta.json `
  --budget-evidence runs/mpu-reference-counter-budget/20261029-v1/summary.json `
  --legacy-meta <legacy-role8-build>/build_meta.json `
  --openocd <openocd.exe> --openocd-scripts <openocd-scripts> `
  --probe-rs <probe-rs.exe> --powershell <powershell.exe>
```

Each run records source snapshots, hashes, actual read plans, test output and a
result under `runs/timing-metrics-tests/`. Explicit external tool paths allow
testing the formal backend's preflight without invoking its device stages.
PowerShell negative tests stop at option validation, before resolving tools.
The offline normal/errors/pressure CLI helper uses process-scoped
`RemoteSigned`, without changing machine policy. Its encoded test content,
serial/probe/process guards, assertions and timeouts remain unchanged.

## Formal Hardware Mode

Only the existing `scripts/test/run_mpu_hil.ps1` entry may access the board:

```powershell
powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass `
  -File scripts/test/run_mpu_hil.ps1 `
  -BuildMeta <role13-build>/build_meta.json -Port COM6 -Probe <explicit-probe> `
  -ConfirmF411 -MotionDisconnected -TimingMetrics `
  -TimingBudgetEvidence runs/mpu-reference-counter-budget/20261029-v1/summary.json `
  -OpenOcd <openocd.exe> -OpenOcdScripts <openocd-scripts> -Python <python.exe>
```

This mode is exclusive: it cannot be combined with calibration, boundary,
fixture, isolation, reference diagnostics or nondefault timing protocols.
Ordinary role11, legacy role8 and dedicated probe images are rejected.

The mode inherits current endpoint identification, guarded Flash programming,
complete Flash readback/debug restoration, independent reset, source/tool pins
and owned observer cleanup. It does not add an alternate programming path.

The observer polls the window for at most 131 seconds, then reads only four
ELF-bound kernel-RAM banks (4008 bytes total). A successful readout requires a
FROZEN window, no invalid flag, no active owners, drained publication state,
valid counters and accounting, stable frozen header and valid clock audits.
The audit bound is 100 ms; the snapshot bound is 15 seconds. These are host
observation limits, not target latency allowances. Partial/failed reads stop;
they are not retried. Raw replies and host time brackets are journaled before
semantic validation, including replies that lead to rejection.

`frozen-metrics.json` preserves the histograms, largest processing witnesses,
outcome counts, ready/response conservation, overdue counts and missing sample
classes. Percentiles are histogram-bin intervals, not exact percentile values.
Budget overruns (100 us SVC/mask, 20 ms ready/response) remain valid diagnostic
data: the file is retained and the run exits nonzero with
`nominal-budget-exceeded`. Integrity errors also exit nonzero, with raw evidence.

An exit-zero result means readout integrity and no observed nominal overrun in
this capture only. This first mode does not generate or attest a required
pressure workload, establish physical timer accuracy, prove absence of reset,
accept stack margin or sign off performance/the overall goal. Those flags stay
false. The timing image is not automatically restored to an ordinary image.

## Declared Normal Load

Add `-TimingMetricsLoad normal` to the same formal HIL invocation to run the
existing full-health soak concurrently with capture. The default remains
`none` (passive readout). A load without explicit metrics mode is rejected.

The normal class is fixed before execution: 115200 baud, 60 seconds of the
existing PING/ECHO/LED/PWM rotation, one complete STAT after each command,
100 ms pauses, 1800 ms reply deadline and zero replays. The existing startup
observation (2.5 seconds), fresh ECHO admission, 15-second health warmup and
tail drain are retained. All five roles/four application heartbeats, periodic
health, stack sample records, zero unexpected error/drop counters and watchdog
feed progress are checked by the existing health parser.

The HIL starts an owned `soak_default_app.ps1` child only after observing
CAPTURE and sufficient nominal window room. The child uses the distinct
`protected-reference-timing` identity but the existing reference wire protocol.
This child mode requires NoFlash/NoReset/FullHealth and the fixed parameters;
it cannot download, reset, change baud or replay failed commands. Ordinary
smoke/soak selections still reject timing images unless explicitly selected.

Completion must be noticed while the target still reports CAPTURE, not merely
after FROZEN. A failed, late, unverified or over-100-second child aborts the
batch; there is no automatic second child or reset. Parent cleanup owns the
process tree, preserves partial stdout/stderr and records an unknown tree as a
failure. The soak's original raw serial, full STAT and health evidence is kept
under `load/normal` inside the HIL run and bound to the same firmware hash.

This establishes only the normal-load class. Four-STAT/slow-output backpressure
and deliberate error/recovery classes remain separate required work, and
`workload_coverage_accepted`/`timing_performance_accepted` stay false even when
normal load and readout succeed. No CNC workload is reintroduced.

## Declared Error And Recovery Load

`-TimingMetricsLoad errors` selects a separate capture, not an exception list
for the normal health run. The HIL freezes a fresh six-hex nonce in its plan
before device access and launches the existing smoke/framing worker with that
nonce. The original eight cases, 3000 ms case deadline, 40 ms fragment quiet
and 80 ms final quiet remain unchanged: 192-byte legal echo, fragmented and
coalesced input, empty CR/LF, filtered noise, parser refusals, 193-byte overflow
and recovery. The unsupported CNC command is only a parser refusal case; no
Sender, job, Fake Bridge or motion workload is required.

The child uses explicit role13 identity and reference wire protocol. Its timing
mode rejects flash/reset/banner requirements, changed serial/deadline settings,
missing nonce/output and output outside a fresh `runs/` directory. The parent
reuses the same owned-process cleanup and CAPTURE completion proof as normal
load, with a declared 55-second child limit and 65-million nominal-us admission
room. These are capture orchestration bounds, not physical timing acceptance.

`load/errors` retains the smoke identity, raw serial log, exact framing plan and
per-case result. Parent validation checks all eight ordered cases, byte/base64
agreement, case deadlines, exact reply/drop counts and the complete ordered
attempt/written ledger without duplicate writes. Four parser refusals and two
line-drop reports are expected only in this class. Normal full-health checks
remain zero-error/zero-drop. The errors class does not attest full health or a
complete STAT frame; the existing smoke STAT header check is not renamed as
one. Backpressure/log saturation, hardware execution and full performance
acceptance remain separate work.

## Declared Four-STAT Pressure Load

`-TimingMetricsLoad pressure` reuses the same explicit role13 full-STAT soak
worker, with `-TimingPressure` fixed by the parent. Each response-paced burst
is one 20-byte write containing four `STAT\n` commands. All four complete
five-role frames must arrive under the same 3000 ms deadline; completing one
frame does not renew that deadline. The worker then performs a strict 100 ms
idle read before the next burst, rejecting duplicate/unsolicited replies while
retaining background records. The body runs for 60 seconds after the existing
startup/admission/health warmup. No flash, reset or command replay is allowed.

The existing health validator still checks every task/header and all UART,
input, command-drop and reliable-output error conditions. Only this separate
pressure parser may preserve a reported health diagnostic-drop counter. It
does not replace that counter with zero: raw sample values, first/last values,
delta, frame occupancy and burst/write ledgers are checked against one another.
The producer counter saturates, so a saturated or backwards value is refused,
not interpreted as a legitimate wrap. Normal FullHealth remains zero-drop and
cannot consume a pressure receipt as a normal receipt.

This mode uses the real existing health producer (250 ms cycles and 5-second
reports plus its normal brief/detailed records), not a privileged injected
logger or arbitrary application callback. It records the actual input and
output cadence; it does not guarantee the diagnostic queue will become full.

Readout also requires nonzero command/UART occupancy during the complete STAT
frames and captured UartWaitTx blocked samples, LogSubmit samples and LogDrain
samples before declaring the pressure path observed. A host read pause alone
is not target backpressure evidence. Missing target-side evidence returns
nonzero with `pressure-path-not-observed`, retaining the frozen measurements.
Aggregate capture counters are not proof that every individual burst caused a
block; that claim remains false.

If pressure is observed but the reported producer drop counter never advances,
the status is explicitly `pressure-observed-log-full-pending`. Exit zero in
that case is a diagnostic result, not log-saturation acceptance. Advancing
drops shows a reported queue-full event, but not a complete start-to-finish
loss census: `complete_log_saturation_accepted`, full coverage and performance
remain false. No hardware execution or long-soak acceptance follows from the
offline tests.
