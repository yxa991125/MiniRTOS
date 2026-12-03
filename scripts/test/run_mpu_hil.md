# F411 MPU Hardware Validation

## Queue-Cost Diagnostic

The exact clock-fixed B2 pair also supports `-TimingLseReadObservation` with
`-TimingMetrics -TimingLseIrqLoad -TimingMetricsLoad normal` and its existing
budget/restore arguments. This is a separate read diagnostic, not a load run:
one running clock snapshot is followed by one halt/read/resume transaction
with a 500 ms halt wait. It records DHCSR, DBGMCU_CR and RCC_CSR, does not write
clock/debug configuration, and produces zero performance samples. The ordinary
APP is restored through the retained verified recovery. CTS and other loads
are rejected. `-TimingLseOfflinePlan` checks it without accessing the board.

`-TimingLseTransferObservation` selects a separate non-halting diagnostic for
the same exact B2 pair and budget. It is mutually exclusive with the halt/read
diagnostic. Nine fixed reads compare word blocks, individual words and byte
blocks over the same vector, boot-record and counter-source ranges. DHCSR
brackets and raw clock snapshots are retained; vectors are compared with the
actual ELF. No halt or configuration writes occur during acquisition. This
does not establish continuous state, atomic snapshots, calibration or timing
acceptance. Zero performance samples, first-error stop, ordinary recovery and
the offline-plan option remain unchanged.

`-TimingLseDapObservation` runs that same nine-read diagnostic through the exact
reviewed `stlink-dap.cfg` and `dapdirect_swd` transport, with only a `mem_ap`
target on AP0. It cannot be combined with either preceding read diagnostic.
It configures the debug-port/access-port transport but creates no Cortex-M
target, sends no CPU halt/reset commands during observation, and does not
write target memory. CPU state comes from actual DHCSR reads, never the
memory target's synthetic running state. Download, full Flash comparison,
fresh reset, budget checks and ordinary recovery keep their original paths.
This diagnostic is not enabled for any performance load.

`-QueueCostProbe` selects exact role18 Release candidates. The clock-fixed
A1/A2/B1 set is bound separately by `queue_cost_clock_fixed_admission.py` to
newly computed resource proofs. Historical bindings in `queue_cost_admission.py`
remain unchanged and reject stale current sources. Supply `-QueueCostCases` (unique comma-separated
indices 0..31), `-QueueCostRestoreBuildMeta`, `-Python`, the fixed probe/COM6 and
board authorization flags. `-QueueCostOfflinePlan` checks inputs without opening
a device. Device execution instead requires `-QueueCostGdb` pointing to ARM GDB.
Other HIL modes cannot be combined with this mode.

`-QueueCostClockStartup` additionally selects the exact retained B1, case 0 only,
for a short startup diagnostic. It observes the capability load and next two
instructions at reviewed sites, records CPU/DEMCR/DWT state, and restores the
ordinary APP. It never writes DWT or DEMCR and reports zero performance calls.
After the clock-order source fix, this historical candidate no longer matches
current sources; it must not be admitted by changing its old manifest. New
candidates require separate resource admission.

`-QueueCostFirstStop` is a separate diagnostic for exact clock-fixed B1 condition
22. It checks the actual panic entry and wait-bank layout, selects the condition
at main, and waits at most five seconds for the first panic or Reset entry using
owned hardware breakpoints. It preserves registers, the fixture/wait banks and
bounded stack snapshots, then restores the ordinary APP. It does not alter the
watchdog, clocks, IRQ masks or MPU configuration. A timeout or changing readout
is retained as inconclusive, without retries. This mode has zero performance
samples and cannot be combined with the clock-startup diagnostic.

Each condition has one fresh reset, eight target calls, selection at main before
timing initialization, and 135 seconds of uninterrupted host observation to
cover the original 120-second firmware window. Raw banks are retained before
checking results. The first failure stops the batch. The runner closes only its
own transports, then uses the formal verified flash and fresh serial smoke
entries to restore the retained ordinary APP. A wrapper timeout with unknown
child termination prevents a competing restoration operation.

Outputs go to a new `runs/queue-cost-hil/` directory. This is the A1/A2/B1 fixture
transport, not B2 formal performance acceptance. An unconfigured LSE bank does
not supply a frequency reference. Startup failures, the successful clock-fixed
B1 condition, and remaining representative coverage are recorded in
`docs/dev/SVC_STAGE_ANALYSIS_2026-11-20.md`. Complete representative conditions
before expanding to the full matrix.

## Preconditions

`-ReferenceSerialByteDiagnostic` is an exclusive, default-off diagnostic for the
exact ordinary B8F Release candidate. Supply the existing resource budget and
same-image observation evidence plus explicit tools/endpoints. It checks current
sources, unique endpoints and full Flash, then runs one 60-second pressure load
using pre-decoding byte chunks instead of `ReadLine`. It does not flash, reset,
collect MSP or accept ordinary resource/timing results. The original failure is
retained; a clean diagnostic does not clear it. Do not combine with other modes.

This entry flashes and resets hardware. Positively identify the F411 board, selected ST-Link and serial port first. Obtain confirmation that all motion hardware is disconnected. These CPU-isolation fixtures require only the Nucleo USB connection, not a CNC bridge. Future CNC APP validation must use only a PC Fake Bridge.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode mpu-probe -MpuCase core
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_mpu_hil.ps1 -BuildMeta runs/build/<build-id>/build_meta.json -Port COM6 -Probe <vid:pid:serial> -ConfirmF411 -MotionDisconnected
```

Use the actual build receipt, port and probe ID, not the placeholders. Supported cases match the [QEMU suite](run_qemu_mpu.md). Build and execute each separately. Never substitute a different chip or request full-chip erase to get past an attachment failure.

## Behavior

### Counter And Network Reference

`-TimingMetrics -TimingNetworkReference` is an explicit reference-only mode for
measurement Release 39FBFD00. Supply the current resource evidence using
`-TimingBudgetEvidence`, the current ordinary D459 receipt using
`-TimingRestoreBuildMeta`, and the usual explicit tools and board endpoints.
It cannot be combined with a serial load, CTS, calibration, probe or diagnostic
mode. The existing independent-board authorization applies; the entry still
checks the current unique ST-Link/serial association before any flash operation.

The original firmware, resource budget and timing endpoints do not change.
After the usual full Flash comparison and fresh reset, four original 42-word
audits enclose two single-use NIST UDP exchanges, separated by at least 60 host
seconds. Four window reads must remain in the same active CAPTURE. Each audit
retains its original 100 ms limit; exchanges have a 3-second deadline and the
whole reference observation is bounded by 131 host seconds. No target register
or host clock is adjusted during sampling, and no failure is retried.

Raw requests, replies, target words and host brackets are journaled before
acceptance. `network-reference.json` reports a conditional mean-frequency band,
not a frozen performance readout or an instantaneous-frequency guarantee.
Server-reported uncertainty and within-window drift remain explicit; physical
calibration and performance acceptance stay false. Historical performance
samples are not recalibrated by this run.

Normal recovery uses the existing full readback and default five-command
protocol, with `RemoteSigned` for this mode. Failure recovery requires a known
owned reset and a terminal owned observer; unknown process/debug state is not
overwritten. Restoration failure returns nonzero, and no second restore is
attempted. The ordinary mode, CTS protocol and historical failed runs remain
unchanged.

### Running CTS Timing Load

`-TimingMetrics -TimingMetricsLoad pressure -TimingCtsLogSaturation` adds the
fixed running-CPU CTS hold to the existing pressure collector. It requires
`-TimingBudgetEvidence`, `-TimingCtsRestoreBuildMeta` and explicit tools/endpoints,
and is exclusive to this mode. Measurement Release 39FBFD00 and the reviewed
publication-observer Release 11B8353D are admitted, each with its matching
resource budget. The ordinary D459 restore receipt additionally admits the
exact November 14 rebuild. Full source and image checks remain required;
ownership journals and cleanup bind to the selected measurement image.

The original 120-second timing window, 60-second load, four-STAT bursts,
50/55-second hold/release gate, 3-second replies and zero retry remain. No new
request is submitted during the hold. Four clock/window guards surround the
arm and restore transactions. These transactions do not halt the CPU or write
FPB, freeze, clocks, core registers or measurement banks. Raw native responses,
the owned journal and all serial phase records are retained.

The original ordinary `-CtsLogSaturation` mode remains separate and is not a
timing sample. The new phase's `performance_sample=true` identifies inclusion
in the measurement window, not physical timing acceptance. Full frozen-bank
and counter-rate checks retain their original meaning and thresholds.

On failure, only token-owned fields are restored. A failed TCP stream is not
reused: external cleanup requires the owned observer and load to have stopped.
Ordinary recovery uses the existing flash path, full Flash comparison and
default five-command warm smoke without another reset. It is not the separate
strict boot-banner diagnostic and never clears its historical failures.

### First Health LogSubmit Cost Attribution

`-SvcChannelBodyObservation -SvcChannelRestoreBuildMeta <ordinary-release>/build_meta.json`
selects the fixed first-health LogSubmit diagnostic for the exact 6DA timing
Release image. It is exclusive to this mode and requires explicit OpenOCD,
OpenOCD scripts and Python paths. The scoped implementation is retained in
`runs/mpu-svc-channel-gated-transaction/20261111-v1/`; this is not an arbitrary-address
profiler. The current ordinary restore receipt is
`runs/build/20261111_010550_a5b5fd_f411-nucleo_release_protected-reference/build_meta.json`.

The owned transaction stops at the native LogSubmit call, its immediate return,
and the unchanged SVC End counter witness. Its first wait is bounded at 10000 ms
to admit the first periodic health report; later waits are 1000 ms each, with no
measurement retry. The first stop must be PID4, the exact LogSubmit handle and a
complete private `health:` record. All followed request, payload, result and
hardware-frame spans are checked before reading. The two FPB slots, watchdog
freeze and debug configuration are restored with token-owned journals. Normal
43E restoration requires the original observer's authoritative terminal receipt
and verified owned cleanup, and includes full Flash comparison and a new-epoch
five-command smoke.

The call and immediate return require BASEPRI `0x10` with the SVC mask owner
active; the End witness requires BASEPRI zero and that owner released. Raw
registers and window words remain unchanged in receipts. This phase-aware route
supersedes the retained first attempt's ungated observation model.

This divides active CPU cycles into prefix, call/body and suffix. Interior halt
time contaminates both SVC and outer-mask wall-clock samples, so neither the partition nor
its aggregate wall metrics enter normal/pressure/error performance acceptance.
No timer, IRQ, MPU, task RAM or CPU context is rewritten by the transaction.
The normal formal flash and restore stages remain unchanged.

### Ordinary Per-Task Sampling

`-ReferenceSamplingObservation` is exclusive to the exact ordinary 43E or B8F Release
receipt and requires explicit Python/OpenOCD paths. It never flashes or writes
task data. It checks current sources, unique probe/COM ownership, normal debug
state and all loaded Flash bytes, then performs one checked software reset.
The owned collector reads the fixed 196 B sample bank twice around the normal
nonhalting heartbeat/tick/status reads. Changing banks are retained but not used
as coherent records. After the existing 15000-tick warmup it observes 10000 ticks
and consecutive completion intervals for all five present tasks, within a
40-second host bound. Native LF boot and CRLF health records are independently
checked. Cleanup, full Flash and no-reset five-command smoke follow.

This records logical sampling rounds/cursors/ages, not physical microseconds,
SVC latency, watchdog reset behavior or overall N13 acceptance.

For B8F, the same admission chain independently decodes its actual 196 B bank,
five registered stack sizes and fixed read spans. It does not inherit old
runtime observations or accept an arbitrary ordinary Release. Offline checks
can select the current receipt with `run_reference_sampling_tests.py --build-meta`;
omitting that option preserves the original test fixture and freshness checks.

### Existing Core With Full Readback and Ordinary Restore

`-CoreRestoreBuildMeta <ordinary-Release-build>/build_meta.json` selects the owned
backend for the existing `mpu-probe/core` fixture. It requires explicit Python,
OpenOCD and OpenOCD scripts paths, and rejects every other mode/evidence switch.
The legacy default route is unchanged; this is not a new firmware mode.

The backend binds the exact reviewed Release core ELF, complete current source
inventory, vectors and RAM/stack layout. It reuses unique probe/COM-parent checks,
formal flashing, full loaded-Flash readback, token-owned raw serial collection,
checked reset and bounded process cleanup. After a verified experiment epoch and
terminated collector it restores ordinary 43E, compares all loaded Flash bytes,
and runs a fresh-epoch five-command smoke check. A failed experiment remains FAIL.

**Currently offline:** the dedicated core's full MSP resource review is not yet
complete. Preparation requires
`runs/mpu-n05-core-hil/20261110-v1/resource-review.json` with matching ELF/proof
hashes, complete call-chain review, no unresolved sites and fitting MSP/PSP
bounds. Until that reviewed evidence exists, the formal entry stops before
device discovery, flashing or serial access. A synthetic test packet is not
hardware admission. See `docs/dev/MPU_N05_CORE_PREPARATION_2026-11-10.md`.

### Explicit Ordinary CTS Saturation

`-ReferenceBackpressureObservation -CtsLogSaturation` selects the finite CTS
backend instead of the resource breakpoint collector. Supply the same explicit
ordinary Release build receipt, resource budget and same-image hour/independent
resource-epoch evidence. Only the exact 43E, B8F and D459 Releases are accepted; Debug, other
availability injections and special modes are rejected before device access.
Use `-ResourceBudgetEvidence`, `-ResourceEvidence`, `-OpenOcd`,
`-OpenOcdScripts`, `-Python`, and the existing explicit board/probe/port flags.

D459 binds its actual Idle call at `08014308` (lower halfword, comparator
`48014309`) and shared WFI at `08019024`. Its tick address `20006E64`, channel
owner `20000404` / 13268 bytes, and slots 8/9 remain ELF/DWARF checked. Old
upper-halfword sites retain their original comparator encoding. All load,
deadline, ownership, restore and acceptance checks below are unchanged.

No flash/reset occurs. The original 60-second four-STAT load pauses after its
first completed burst, with no request outstanding, during one owned 50-second
CTS-high interval. The serial worker keeps reading; its release gate is bounded
to 55 seconds. Actual queue counters must prove saturation: elapsed time alone
is insufficient. The original 30-second attempt did not fill the queue and
remains FAIL with its original source. After restoration the worker resumes
the unchanged 20-byte/four-command burst with its original 3-second deadline
and zero retries. The 60-second observation includes the injection; it is not
60 seconds of uninterrupted requests or continuous input throughout a blocked UART.

The original register/token receipt precedes writes. Unused PA0/AF7 and an
empty debug owner are required; no output pin, CR1, DR, clock, IRQ, grant or
firmware change is permitted. Fixed double reads require an owned halted,
noncritical Thread boundary. CTS is removed before restoring the pin; watchdog
freeze is removed before resume. Only a terminated owned observer and matching
receipt permit external cleanup. Failed observations remain FAIL after cleanup.

The explicit CTS collector uses `reference-cts-full-hil-v3` / phase-v2. The actual
ELF must prove its image-bound Idle-specific callsite before shared `__wfi`:
43E uses `0x080140EE`, B8F uses `0x08013FE6`. The channel owner, scalar layout,
fixed read spans, UART pending-copy prefix and current resource/epoch inputs
are revalidated for each image; old addresses or old evidence are not aliases.
One empty, owned FPB slot is installed directly with the verified v1 comparator
encoding, then waited once for at most 1000 ms. The exact PC is recorded and
checked; Thread/zero-mask/unborrowed/double-read guards are not relaxed. The
comparator and original FPB enable are restored before capture/resume. Direct
fixed-slot installation/removal avoids depending on an OpenOCD breakpoint
cache during external cleanup. Wrong PC, timeout, foreign slot/control or any
failed restoration is a failure, not an invitation to retry a random halt.
Debug-request halt is reserved for restoring owned state on failure, never for
accepting an observation. The v1 failed attempt and its sources remain intact.
Require actual depth8/drop increase, zero reliable loss, original-deadline serial
accounting and task/feed progress, then full Flash comparison and a warm
five-command smoke without reset. This does not accept physical performance,
resources, complete K11/N22 or the full Goal.

Without an explicit special-mode switch, only `f411-nucleo` / `mpu-probe` metadata is accepted. The runner verifies the immutable firmware SHA-256 before calling the existing `flash_board.ps1` with verification and reset enabled. It opens the serial port before reset, retains raw logs and observes the stopped firmware for ten seconds. `core`, `rpc` and `sender` require exactly one successful result and no fault; negative fixtures require the expected pid, MemManage exception, status and valid address (or IACCVIOL for execute). `rpc` is a transport fixture; `sender` uses the real shared business engine with test I/O. Neither accepts the normal five-task APP or UART/Fake Bridge. Support in this script is not evidence that a particular image has run on hardware.

The formal build receipt must be passed. Before constructing/opening a serial
port, the runner also reads the ELF's embedded identity and checks the actual
F411/mpu-probe/case/runnable fields, rather than trusting sidecar labels alone.
It verifies the copied run snapshot again before hardware access. Legacy images
without identity are not accepted by this acceptance runner; explicit legacy
flashing is a separate, unverified-identity compatibility path in flash_board.
No hardware result is implied by these host-side checks.

The flash entry uses `-Speed 0` (probe defaults) rather than sending an explicit frequency command before entering debug mode. This accommodates the observed ST-Link V2 J31 initial-mode behavior without a probe firmware update or any erase-protection override.

Artifacts are under `runs/mpu-hil/<timestamp-case-id>/`: ELF, firmware/build/source hashes, safety confirmations, flash command/output, serial log and result. Detailed probe output is also retained by `flash_board.ps1` under `runs/flash/`. A connection/flash failure is a failure, never an accepted isolation result.

These fixtures never enable the watchdog and do not run the normal APP. Successful CPU isolation tests do not accept the future five-task protected APP, production health/watchdog integration, physical LED/PWM output, CNC, DMA isolation, or fault recovery. See [status](../../docs/dev/MPU_NATIVE_ARCHITECTURE.md).

## Ordinary First Entries

`-ReferenceEntryObservation` is a separate, exclusive cold-start observation for
the two explicitly reviewed ordinary role11 Debug/Release candidates. It requires
the same explicit Python/OpenOCD paths, board confirmation and endpoint selectors
as the other special modes. It does not require endurance or resource-budget
evidence, and it does not accept resource margins or timing performance.

Before discovery it checks the complete current ordinary source inventory,
receipt ownership, embedded identity, audited ARM layout and actual entry symbols.
The existing formal flash and whole-Flash readback precede one owned reset-halt
transaction. Protocol v2 selects the guard-repair ordinary candidates. Only after
the actual reset PC/MSP and debug ownership are verified, fixed private-state
ranges are painted with `0xA5A5A5A5` and each 32-byte guard with `0x47554152`.
Each write is read back in chunks of at most 64 words before the first resume.
No kernel RAM, bootstrap header, usable stack or pointer-selected range is painted.
Four hardware breakpoints observe the four real task entries before
their prologues. Fixed-size reads verify cleared private state, preserved guards and valid bootstrap
headers, matching state arguments, unprivileged Thread/PSP execution and fault/MPU
status. No pointers are followed and no task code is replaced or patched.

Preexisting halt/freeze/comparators refuse ownership before writes. Each failed
entry stops the batch; each wait is bounded to ten seconds and is never replayed.
Owned breakpoints, FPB enable and debug configuration are restored and the CPU is
resumed even on a recoverable capture failure. Raw partial output and cleanup
receipts remain under `runs/mpu-reference-entry-hil/`. Debugger interference and
watchdog debug freeze are explicit: this is not a timing, long-stability, runtime
stack-margin or watchdog-behavior sample. Default HIL still rejects ordinary APPs.
Older v1 transcripts are historical evidence only and are not accepted as v2 seed
or guard preservation observations. Raw seed readbacks are required, not inferred
from a later zero-valued state.

## Normal Reference Resource Observation

`-ReferenceResourceObservation -ResourceBudgetEvidence <supported-budget.json>
-ResourceEvidence <sealed-endurance-closeout.json>` is an exclusive after-load
resource mode for a matching current normal F411 role11 release image. It also
requires the explicit Python/OpenOCD/tool paths used by other special modes.
The default fixture runner still rejects normal APP images; failed-debug
diagnostics and timing/fault modes are unchanged and cannot be combined with it.

Before enumeration, this mode checks the actual build owner, source inventory,
ELF identity, static budget, same-image one-hour evidence and all sealed inputs.
MSP cache scalar fields come from symbols and DWARF, not caller addresses or
runtime pointers. It performs no flash, reset, canary rewrite or option-byte
change. Existing whole-Flash halt/read/restore/resume proves the file-backed
load bytes at observation, not retrospective execution identity for the hour.

The debugger is closed for a formal 60-second no-flash/no-reset
ReferencePressure/FullHealth load. One subsequent halt reads two identical
copies of the fixed 64 B cache, cookie, tick and 8 KiB MSP. Prior debug-freeze
must be zero; it is restored and the CPU resumed on normal completion or read
failure. Busy cache, malformed data, stale sample, changed context or unsupported
stack usage stops without re-reading the observation. Cleanup is not a retry.
The existing 10000-tick age/association limit and 64-word warning reservation
are retained. Arbitrary addresses, task-private reads and user-memory services
are not exposed. Artifacts are under `runs/mpu-reference-resource-hil/`.

Observed fill-pattern usage includes startup and the retained running epoch;
it is not worst-case proof, accepted operating margin, physical microsecond
measurement, full watchdog acceptance or overall resource signoff. Normal
health/watchdog remain enabled. Use the existing standalone-board authorization
and recheck the unique current probe/COM parent for each batch.

Normal debug uses the same explicit resource switch but requires distinct
`normal-debug-resource-load-established-v2` evidence bound to its actual debug
receipt and a completed same-image60s FullHealth/ReferencePressure load. The
result is `reference-resources-debug-v2`, never one-hour endurance acceptance.
The following observer load remains60s with no flash/reset; epoch association,
fixed addresses, two-copy/cache/reserve checks and single-attempt cleanup remain
unchanged. Release still requires its original sealed one-hour evidence and
returns `reference-resources-v1`; cross-profile/short/wrong-image evidence fails
before device access. Flash/fresh-boot preparation and eventual normal-release
restoration are separate formal operations, not added powers of this observer.

For the exact ordinary Debug ELF `033EAEDDF78CF0F3C78C6DF137E6C45EB022CC506D11FE338B8A02A3F46AF880`,
the observer proves the native Idle/WFI call chain and uses the Idle-only call
at `0803B1B2` instead of an arbitrary halt. It arms one owned FPB v1 comparator
and executes one `wait_halt 1000`. The captured PC must match; Thread mode,
trusted PSP, registered Idle/MSP ranges and zero interrupt masks are required.
The original busy-cache refusal, two-copy reads, capacity and age checks remain.
No capture retry is performed. The ownership journal precedes hardware writes;
cleanup restores its comparator, original FPB enable and debug freeze before
resuming. External cleanup requires known observer termination and matching
ownership; foreign state or a new halt after recorded resume intent is refused.
Other images retain their existing capture path. Offline controls (no adapter):

```powershell
python scripts/test/run_reference_resource_idle_tests.py --build-meta <033E-build-meta.json> --openocd <openocd.exe> --output runs/<fresh-directory>
```

The explicit Release evidence status
`same-image-hour-with-independent-resource-epoch-v3` separates two obligations:
the original same-image one-hour qualification is still admitted through the
unchanged legacy path (at least 3600000 ms), while a separately bound, completed
60-second healthy pressure load establishes the resource experiment's epoch.
The view binds the parent evidence, current receipt/source inventory/ELF and
the short load's raw serial, decoded frames, pressure accounting and summaries.
Both collectors associate their subsequent no-reset load with this labelled
resource epoch; the original hour tick/reset remain recorded, without claiming
reset continuity between independent experiments. Unversioned evidence retains
its previous interpretation; Debug and paired timing budgets are unchanged.
This does not shorten endurance, relax load/capture deadlines or accept margins.
Historical offline fixture views are parser test data, not a current device
baseline or authorization to associate a later physical run with an old epoch.

For this resource mode only, the budget may also be the explicit
`ordinary-candidate-conditional-budgets-reviewed` artifact. Both ordinary
profiles, five basic PSP capacities, conditional MSP, exact receipt/image/source
inventory and sealed inputs are checked. Scope and acceptance flags cannot be
used to claim timing-instrumentation support or overall resource acceptance.
This branch requires the bound healthy load summary for both profiles, in
addition to the existing Release-hour / Debug-minute evidence. The legacy
paired timing-budget branch remains separate; the ordinary branch does not
satisfy its instrumentation-cost gate. Backpressure's native trigger admission
is not expanded by this resource-only adapter.

## Reference Failure Read Diagnostic

`-ReferenceReadDiagnostic -FailureEvidence <sealed-summary.json>` is a separate,
mutually exclusive diagnostic for the report166 role11 debug admission failure.
It does not enable normal APP acceptance in the default dedicated-fixture path.
The default variant deliberately accepts only that sealed failure and its
exact archived debug ELF, not arbitrary future images or caller-selected addresses.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_mpu_hil.ps1 -ReferenceReadDiagnostic -FailureEvidence runs/mpu-reference-f411-channel/20261029-v1/summary.json -BuildMeta runs/build/20261028_214516_9eee4d_f411-nucleo_debug_protected-reference/build_meta.json -Port COM6 -Probe <0483:374b:serial> -ConfirmF411 -MotionDisconnected -Python <reviewed-python.exe> -OpenOcd <reviewed-openocd.exe> -OpenOcdScripts <reviewed-scripts-directory>
```

Before enumeration, it binds the failed single nonce/reply, formal image owner,
all 149 current production inputs, actual ELF identity, UART symbols and DWARF
command-buffer/bootstrap-pointer layouts. The reviewed OpenOCD binary/configs,
owned-process handling and unique current probe/COM parent checks are reused.
The COM port is not opened. There is no flash, reset, halt, resume, watchdog freeze,
serial request or arbitrary pointer-following read. Two fixed bounded snapshots
contain three UART counters, the command header and buffers, DHCSR and freeze
status; a bad first sample stops before the second request. Raw replies, sources,
commands and owned-process cleanup are retained under `runs/mpu-reference-diagnostic/`.

Exit zero means only that these diagnostic bytes were captured. Live sequential
reads are non-atomic and do not prove the same reset epoch, wire bytes, runtime
image identity, root cause, timing, isolation or APP acceptance. The diagnostic
does not automatically recover or replace the failed firmware. A changed failure
or firmware requires an explicit new reviewed binding, never weaker matching.

Offline controls use the existing entry `scripts/test/run_timing_hil_tests.py`
with `--reference-meta <failed-build-meta> --failure-evidence <sealed-summary>` and
the four explicit tool arguments. Without `--build-meta`, only the reference
diagnostic cases run; this is not a pass of the original timing suite. Supplying
`--build-meta` retains that suite's original current-source/role8 checks.

### RX Counters After the Sealed Debug Burst

Explicit `-ReferenceReadDiagnostic -ReferenceRxErrors` also supports the exact
`runs/mpu-debug-gated-hil/20261101-v1/closeout.json` fingerprint with its
ordinary Debug `3273134A...` owner. This is not a wildcard for future failures.
The adapter checks the sealed single-write failure, all 156 current native
inputs, actual ELF symbols and the 32-byte error-counter DWARF layout before
enumeration. The original reader and other error bindings remain separate.

It reads exactly 13 words twice: received bytes, software overflow, hardware
error total/details, DHCSR and debug-freeze state. No UART data register, serial
port, halt, reset, flash, write or caller-supplied address is allowed. The first
invalid sample stops; transport failure cannot be retried. These cumulative
counters do not attest the running ELF, same reset epoch or attribution to the
failed burst. Do not reuse the archived Debug addresses as live evidence after
restoring Release. Offline controls use `run_reference_burst_rx_tests.py` with
the four explicit tool arguments; artifacts remain under the existing
`runs/mpu-reference-diagnostic/` entry.

## Four-Role Reference Fault Fixtures

`-ReferenceFaultProbe` is a separate, exclusive mode for current release role14
`reference-fault-probe` receipts. The ELF and receipt must agree on actor, fault
and watchdog policy. Legacy role10, normal role11 and timing role13 cannot enter
this path; old modes continue rejecting role14.

The appended `stale-addresses` and `guard-stack` selections use the same fixed
reader, stop/reset windows and serial protocol. Exact stimuli, appended variant
numbers and limits are documented in [reference fault boundaries](../../docs/dev/REFERENCE_FAULT_BOUNDARIES_v1.md).

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_mpu_hil.ps1 -ReferenceFaultProbe -BuildMeta <role14-build>/build_meta.json -Port COM6 -Probe <probe-id> -ConfirmF411 -MotionDisconnected -Python <reviewed-python> -OpenOcd <reviewed-openocd> -OpenOcdScripts <reviewed-scripts>
```

The existing unique endpoint checks, software-IWDG precondition, formal verified
flash/full readback, owned raw serial collector, independent vector-checked reset
and read-only observer are reused. No option bytes are modified. The collector
drains until 100 ms quiet after its stop request; its 90-second/64-KiB cap and
parent's bounded shutdown remain in effect. Pre-admission serial bytes are kept
but not accepted as the new software-reset boot.

- `disabled`: four APP creation events, exact selected fault and unchanged three
  snapshots spanning at least ten conservative PC seconds. Watchdog remains off
  and unfed; no output may continue after the fault.
- `enabled`: production 1500 ms IWDG setup, one admitted software-reset boot/fault,
  one IWDG-reset boot, then resumed production workers. The fixture chooses these
  entries only after the cached IWDG cause; this is not normal-APP fault recovery.
  Three post-reset RAM samples settle for 18 seconds, have a 34-second total cap
  and span at least ten seconds. Cleared fault state, IWDG cause, MPU/debug state,
  tick/feed progress and advancing healthy UART reports are all required. Stack
  sampling has the same explicit 15-second warmup as normal full-health checks.
  This does not measure watchdog frequency or absolute reset latency.

Raw evidence is under `runs/mpu-reference-fault-hil/`. Failure stops the batch;
normal APP restoration is a separate explicit action after successful cases.
Success applies only to the selected fixture/variant/window, not all permissions,
contexts, resources, timing or N19/N24. Offline controls:
`run_reference_fault_hil_tests.py --build-matrix <current-matrix>`, with the four
explicit tool paths used by the existing HIL tests. They execute no devices.

## Five-Role Isolation Fixtures

`-AppIsolationProbe` accepts only a formal F411 release `app-isolation-probe` role10 receipt. It is exclusive with all timing modes and nondefault timing protocols. Default MPU, normal smoke and timing modes continue to reject role10.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_mpu_hil.ps1 -AppIsolationProbe -BuildMeta <role10-build>/build_meta.json -Port <COM-port> -Probe <0483:374b:serial> -ConfirmF411 -MotionDisconnected -Python <reviewed-python.exe> -OpenOcd <reviewed-openocd.exe> -OpenOcdScripts <reviewed-scripts-directory>
```

The backend binds the actual ELF identity, descriptor, fault instructions, private types, full current build-source set and runtime DWARF locations. It reuses the reviewed source/tool/endpoint checks, formal verified flash and full Flash readback. Software IWDG option and known debug/freeze state are checked before flashing; option bytes are never changed. A separate vector-checked reset normalizes debug bits before observation. Unlike a clock stimulus, this fault experiment permits known initial debug bits 0..7 because they are cleared at that reset; it does not weaken the trusted-clock fixture's initial-zero rule.

An owned PowerShell child opens serial before the independent reset. It preserves pre-reset bytes separately, publishes readiness bound to PID/token/endpoint, and accepts atomic arm/stop files. It records raw byte chunks and has a 64 KiB / 90-second hard limit, no child-spawning commands and bounded termination. The OpenOCD observer is separately owned. Both must stop cleanly for success; failure prevents subsequent cases and does not automatically reflash another image.

Three fixed non-halting snapshots span at least ten conservative PC seconds, and must match the expected MemManage task/domain/address/PC, unchanged first-fault/tick/scheduling state, disabled/unfed watchdog, software-reset reason, live MPU and non-halted state. CFSR/HFSR and MMFAR/BFAR are separate spans because DFSR lies between them. Serial must contain exactly one complete matching fault and no continued output. The read transport cannot issue reset, halt, memory writes or arbitrary reads. See the [frozen observation contract](../../docs/dev/MPU_APP_ISOLATION_PROBE_v1.md#4-正式-hil-的观察合同).

Artifacts are under `runs/mpu-app-isolation-hil/`. Success accepts only this dedicated five-role entry-instrumented fixture and finite stop window, not ordinary role7, all services, FP/context combinations, watchdog reset behavior, resource/performance or final delivery. The fixture remains flashed; normal APP restoration is an explicit separate batch step only after success. Missing serial, cleanup, reset or Flash evidence cannot be replaced with a RAM-only pass.

## Explicit Timing Observation

This separate mode accepts only the formal `protected-app-timing` role8 build and retains the production five tasks/health/watchdog. It does not change the default dedicated-fixture path above. The initial full-v1 failures are recorded in report 146; report 148 records an accepted explicit endpoint-v2 coarse rate, not full calibration or performance acceptance.

The trusted `timing-probe` role9 fixtures from report 149 require the separate explicit `-TimingProbe` mode below. Default MPU and TimingCalibration paths still reject them; do not rename an image, substitute a role8 receipt, or bypass this entry.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_mpu_hil.ps1 -TimingCalibration -BuildMeta <measurement-build>/build_meta.json -Port <COM-port> -Probe <0483:374b:serial> -ConfirmF411 -MotionDisconnected -Python <stack-audit-python.exe> -OpenOcd <reviewed-openocd.exe> -OpenOcdScripts <reviewed-openocd-scripts-directory>
```

Run only after current board/connection/safety confirmation. All tool paths are explicit; the backend currently pins the reviewed OpenOCD binary and four configuration files. Unsupported versions are rejected, not silently substituted. The selected probe must be the sole enumerated ST-Link V2-1 and the selected COM port must be its current PnP child. The COM port is checked but not opened or used as APP protocol evidence.

The Windows inventory subprocess now uses read-only registry candidates and cfgmgr32 NORMAL live devnodes, checks started/problem status and obtains the actual parent. Remembered COM registrations alone are insufficient. The previous PowerShell PnP provider timed out before flashing; that original failure remains archived. The inventory still has a 20-second deadline and does not bypass parent matching.

Before any device action, the host interval clock must be monotonic, nonadjustable and have reported resolution at most 1 us. Capture uses `perf_counter_ns` (QPC on the tested Python), records implementation/resolution, and expands both raw request endpoints outward by one resolution unit. Nanosecond return units are not nanosecond precision. The old GetTickCount64-based capture omitted its 15.625 ms resolution and its program-success result was withdrawn from acceptance without rewriting the original sample.

The sequence is: source/image/tool preflight, current endpoint matching, formal verified flash/reset, full file-backed ELF Flash comparison outside measurement, debug-freeze restoration/resume, separate new-epoch reset, then non-halting bounded counter observations. The full Flash read temporarily halts the CPU and freezes watchdogs; those operations are prohibited inside the accepted measurement interval. A failed stage stops without trying a different probe, clearing a measurement failure or retrying samples. If an interrupted read has recorded an original freeze value of zero, one bounded cleanup may restore zero/resume; this does not restart acceptance. Unknown original state is not overwritten and remains explicitly unverified.

The running observer disables the target configuration's examine/reset hooks, GDB/telnet, work area and non-loopback access. The sampled RPC commands are only the fixed `read_memory` spans. Child commands and the observer have bounded ownership/termination and retain raw logs, result codes and generated configurations. These observations do not prove attachment universally nonintrusive; a halt, freeze, inactive epoch or excessive read uncertainty rejects capture rather than repairing the target. The corrected hardware run stopped at index 14 with a 52.9187 ms request bracket, above the unchanged 50 ms limit; it was not retried or reduced to its valid prefix.

Subcommand output goes directly to per-stage files so a failed start or timeout cannot discard output already written. A failed/timed-out tree termination attempts a bounded stop through the owned parent handle and records PID, parent liveness and `process_tree_unknown`. Killing the parent alone does not certify that descendants exited. Unknown tree state blocks every subsequent device command, including readback cleanup; no automatic reattach/reset is allowed. If the OS refuses termination, the live/unknown state is retained for manual inspection rather than labeled stopped or accepted.

Artifacts are in `runs/mpu-timing-hil/`. Exit zero means only `counter-rate-observed-remaining-calibration-pending`, not full physical calibration or performance acceptance. WFI, hardware wrap/stop/configuration rejection, PC timebase accuracy, final runtime state and all original resource/performance/long-soak requirements remain separate. See [clock-read contract and offline tests](prepare_timing_calibration.md).

The current reader merges only immediately adjacent logical spans, preserving the ordered 42 target words and all checks. Actual F411 images use 16 low-level reads for 17 logical spans (CCER plus CNT/PSC/ARR), without reading gap registers or caching boot data. The complete RPC bracket, not only CNT, still has the 50 ms limit. The single post-change hardware run in report 147 stopped at index 0 with 53.8429 ms; fewer API calls are not proof of measured speedup, and no accepted rate has been obtained.

## Explicit Endpoint Protocol

`-TimingCalibration -TimingProtocol endpoint-v2` explicitly selects the protocol in [timing contract section 24](../../docs/dev/MPU_TARGET_TIMING_v1.md#24-显式endpoint-v2协议与区间推导). The default remains `full-v1`; its complete-request 50 ms limit and rejected samples are unchanged. A nondefault protocol without TimingCalibration, or endpoint-v2 together with TimingReadDiagnostic, is rejected before hardware access.

Each of 17 cycles performs the complete 42-word audit, a separate fixed TIM2 CNT read, and another complete 42-word audit. Every original configuration, source, MPU, halt/freeze and epoch-freshness check runs on both audits; no fields are cached or removed. CNT must lie between the two audit counter values within a bounded modular interval. The CNT request has a 10 ms outward QPC bracket; each audit has a separate 100 ms freshness budget and the complete cycle a 250 ms budget. Total duration, minimum endpoint span, exact rational rate bounds and 2% coarse tolerance remain 15 seconds, 7 seconds and 980000..1020000 Hz. Audit time is not substituted for, or subtracted from, the CNT endpoints.

This is a versioned measurement protocol, not a claim that the old complete-request bound was satisfied. Artifacts are under `runs/mpu-timing-endpoint-v2/`; plan, journal and result identify the protocol and keep `full_v1_accepted=false`. Source/endpoint checks, formal flash/readback, freeze restore, new-epoch reset, observer ownership and failure-without-retry remain unchanged. Even success is only a relative-PC coarse-rate result; physical calibration, PC accuracy, WFI/hardware rejection and all original performance/resource/full-delivery requirements remain pending.

The first explicit v2 hardware run, `20261028-154013-775ee5`, completed 17 endpoints and 34 audits; the largest endpoint bracket was 2.8895 ms. Its raw words and exact rate interval were replayed independently. This is coarse-rate evidence for v2 only; see [report 148](../../docs/dev/MPU_NATIVE_VALIDATION.md#148-显式endpoint-v2与有效粗频率实机观测-2026-10-28).

## Read Latency Diagnostic

Use the same command with both `-TimingCalibration -TimingReadDiagnostic` to diagnose the read path without reflashing or resetting. Supplying the diagnostic switch without the explicit timing mode is rejected. Current safety confirmation, source/image/tool preflight and current probe/COM parent matching still apply. This mode does not attest the running image or current configuration and cannot replace calibration.

It reuses the read-only observer and performs exactly three rounds of 21 RPCs: a target-free `expr 1` baseline, one TIM2 CNT word, the 16-word boot record, the original full 42-word observation, then each of its 17 spans separately. All target addresses are subsets of the original observation. Total target reads are 303 words; no active statistics, halt, reset, resume, register write or flash operation is permitted. The request budget is 10 seconds, with no new RPC started when fewer than one second remains. Transport/parsing/deadline failure stops without retry.

Artifacts are under `runs/mpu-timing-diagnostic/`, including per-request raw bytes, values and outward QPC brackets. `read-latency.json` reports all three durations per label; no `counter-rate.json` is produced. Exit zero means diagnostic collection only, never rate, physical calibration, configuration, runtime-image or performance acceptance. Separate RPC durations are not exact timings of the subreads inside a compound request. The frozen work card is [timing contract section 22](../../docs/dev/MPU_TARGET_TIMING_v1.md#22-读回延迟诊断工作卡).

## Trusted Clock Stimuli

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_mpu_hil.ps1 -TimingProbe -BuildMeta <timing-probe-build>/build_meta.json -Port <COM-port> -Probe <0483:374b:serial> -ConfirmF411 -MotionDisconnected -Python <reviewed-python.exe> -OpenOcd <reviewed-openocd.exe> -OpenOcdScripts <reviewed-scripts-directory>
```

This mode requires a current formal F411 release `timing-probe` role9/flags5 receipt. The embedded case, symbol and DWARF 576-byte result layout must agree with that receipt. It cannot be combined with calibration, latency diagnostics or endpoint-v2. No ordinary APP, trusted Bench or role8 image is accepted. These fixtures are trusted, not protected five-task applications, and do not enable a software watchdog or configure UART/GPIO/PWM/DMA.

After source/tool and current probe/COM-parent checks, a read-only OpenOCD attachment reads FLASH_OPTCR.WDG_SW and requires initial DBGMCU_CR=0. Hardware-watchdog selection or a nonzero initial debug configuration is rejected before flashing; option bytes are never changed. Formal verified flashing and full file-backed Flash comparison/debug-freeze restore precede a fixture-only controlled reset. OpenOCD holds at reset, verifies PC/SP against the actual image's initial vectors, restores known-zero DBGMCU_CR while halted (only low-three-bit 0/7 states are accepted), requires zero freeze and verifies the restore before resume. A fixed 100 ms wait precedes observer attachment. This avoids probe-rs reset changing the debug sleep flags during short fixtures; role8 reset and normal health/watchdog policy are unchanged.

The nonhalting observer waits 200 ms, reads the complete 144-word result plus 12 live clock/debug/option/fault words twice with a 100 ms gap, then stops its owned process. Reads must finish within three seconds, each request within one second. There is no success polling or retry. Both published records must match; the host independently checks every sample, live configuration, capture outcome, actual sleep evidence, unused slots, faults and halt state. All raw replies are journaled before judgment.

Artifacts are saved in `runs/mpu-timing-fixtures/`. `clock-fixture.json` and a successful result mean only that specific stimulus passed. They do not accept coarse frequency, SI calibration, performance, full resources, five-task isolation or the overall plan. Execute cases in the fixed order from timing contract section 26 and stop at the first failure; do not loop-flash to select a passing sample. A finished fixture remains on the board unless a separately recorded restoration is performed.

Report 150 records four accepted hardware cases after the controlled-reset fix, then formal restoration of the five-task measurement image and an accepted endpoint-v2 coarse-rate capture. The initial wrong-register observation and debug-reset interference remain failed or withdrawn-scope samples. No acceptance is claimed for normal APP sleep observation, hardware wrap/reset rejection, SI calibration or performance.

## Internal Reference Capture

The explicit `-TimingProbe -TimingReferenceCapture -TimingRestoreBuildMeta <ordinary-release-build>/build_meta.json`
modifier selects only the reviewed role9/variant5 `clock-reference-v1` image. It
requires the ordinary 43E Release restore receipt and is exclusive with every
other mode/evidence/protocol option. Legacy TimingProbe still rejects variant5.
Use the same explicit Python/OpenOCD/probe/port and standing isolated-F411 safety
flags as above; the runner rechecks the unique probe/VCP relationship.

Admission pins the exact reference ELF, resource extraction and normal restore
sources. The diagnostic's Reset/main chain is2432 B; reserving two extended,
padded fatal frames and handler residency gives2664 B within the free top8 KiB.
This is not normal-RTOS full-resource acceptance. Before flashing and before
resuming the new reset epoch, require no foreign FPB/DWT comparator, debug
freeze or unexpected halt state. No breakpoint or watchpoint is installed.

After formal flash/full readback/reset, only fixed read-only ranges are used:
192 record words plus30 live RCC/TIM2/debug/IRQ/option/fault words, twice, with
the existing200/100 ms settling and3 s/1 s read bounds. No halt, register read,
counter write or success polling occurs inside this capture. Packet success,
stable publication, restored clocks and live state are independently checked.

Success restores ordinary43E through formal flash, full Flash comparison and a
fresh-epoch five-command smoke including its boot banner. Capture failure may
perform the same restoration only after a verified reference reset and confirmed
owned observer termination, with no unknown process tree and no prior restore
attempt. It remains FAIL; restoration is cleanup, not a capture retry. Earlier
or ownership-unknown failures stop without taking over hardware. A restore-stage
failure is never retried automatically. Raw logs and all failures are retained.

Artifacts remain under `runs/mpu-timing-fixtures/`, with `clock-reference.json`
and separately named normal-restore outputs. A successful ratio observation is
not complete physical calibration, SI accuracy, performance or Goal acceptance.

## Natural Rollover and Reset Boundary

Add `-TimingBoundary reset` or `-TimingBoundary natural-wrap` to the explicit `-TimingCalibration -TimingProtocol endpoint-v2` invocation. Neither boundary mode can be combined with TimingProbe or TimingReadDiagnostic. Both require a current formal role8 image, current probe/COM-parent checks, formal verified flashing, complete Flash readback/restore and a fresh reset before observation.

Boundary results are saved under `runs/mpu-timing-boundaries/` with a separate `controlled-reset-v1` or `natural-wrap-v1` protocol. They do not accept the ordinary 17-point coarse-rate protocol, SI calibration, performance or the overall MPU goal.

The natural-rollover observer reads all original 42 hardware words, with a 100 ms complete-request limit and outward QPC brackets. It waits ten seconds between ordinary reads and 500 ms near rollover, requires one real high-to-low TIM2 transition, the production coarse anchor crossing 4095 to at least 4096, compatible extended/host elapsed time and four post-rollover observations. It never writes TIM2, pauses, resets or freezes the target inside the observation window. Maximum runtime is 4500 seconds with 512 samples; errors stop without retries. Do not reset, unplug, reflash or independently attach to the board during the experiment. This checks the production checkpoint extension, not every capture interleaving or the business soak requirements.

The reset challenge waits two seconds, reads a valid old epoch, performs one fixed `reset run` through its explicitly separate Tcl transport, waits 100 ms and reads a valid new boot. A real backward counter away from natural rollover must be rejected by ordinary continuity validation. Failed reset commands, invalid readbacks or unhealthy startup are experiment failures, not successful rejections. This proves one controlled cross-reset case, never universal reset absence. The normal read-only transport still has no reset operation.

## F411 FP Context

Use `-ContextProbe -BuildMeta <passed-context-probe-release-receipt>` with the
existing explicit Python/OpenOCD/scripts/probe/port and confirmation parameters.
It is mutually exclusive with every other HIL mode or timing option. Default
HIL still rejects role15; this selection rejects ordinary/reference/old probes.

Three variants separately check full initial/retained S0-S31/FPSCR with >=64
blocking resumptions per actor, unauthorized first FP use, and revocation after
an FP-capable task. Positive execution includes basic-task/Idle alternation and
deliberate privileged FP noise in production SysTick's fixed wrapper. These
three protected actors are not a replacement for actual application-role isolation.

The positive `fp-context` now additionally runs one explicit Trusted thread.
Its independent full GPR/FP banks must survive64 raw PendSV saves/restores, not
just an ABI call; initial trusted CONTROL2/basic frame transitions to CONTROL6/
extended frame. A212-byte kernel evidence object and2048-byte private test stack
are bound by ELF/DWARF. This case uses `f411-fp-context-mixed-v2` and an explicit
`trusted=1` admission; all original protected/Idle assertions remain mandatory.
Other seven variants keep their protocols. See [mixed-context checks](run_context_mixed_tests.md).

The actual descriptor, State/Store DWARF, entry instructions, register banks and
vector/wrapper targets must agree. No arbitrary addresses or runtime pointers
are accepted. Fixed RAM reads check the complete published proof against actual
private banks/counters, live CPU/MPU/FP registers and the real fault record.
Negative cases require NOCP with the denied task/domain and exact faulting FP
instruction, not a success string. Positive cases require zero faults and all
register values, not the fixture's mismatch counter alone.

The reviewed shared backend owns endpoint checks, software-IWDG preconditions,
verified Flash/full readback, independent reset, raw serial capture and process
cleanup. The fixed read-only observer takes three nonhalting snapshots, with a
one-second initial wait, 5.5-second periods, one-second read limits, 16-second
total bound and >=10-second conservative stable span. No automatic retry,
Option Bytes changes or normal-image restoration follows a failure. Successful
batch restoration is recorded separately. Artifacts: `runs/mpu-context-hil/`.

Variants1..3 do not accept explicit NVIC nesting/alignment, all trusted-task mixtures,
DebugMonitor, lazy FP, complete stack budgets or target microsecond performance.

The appended `context-probe -ContextCase irq-policy` variant4 uses the same HIL
selection and stable-stop limits. Its descriptor additionally binds a516-byte
kernel policy transcript:18 preflight refusals, two prepared-token read-only
refusals, actual DebugMonitor enable readback and exact restore/pending/mask
checks. The host independently validates all20 records and still requires the
complete positive FP control. A missing/unsupported DebugMonitor stimulus is
not PASS. This only fills the named hardware policy prerequisite; explicit NVIC
nesting/alignment and late-arm fail-stop remain independent requirements.

## Target Connection Diagnostic

`-TimingMetrics -TimingBudgetEvidence <current-budget> -TargetConnectDiagnostic`
is an explicit connection diagnostic for the current role13 candidate, without
`-TimingMetricsLoad`. It retains current source/ELF/tool and unique probe/VCP-parent
checks, then executes exactly one `probe-rs info` at 1800 kHz SWD with
`--connect-under-reset --non-interactive`. The reset line is asserted during
attachment, so this is not a nonintrusive runtime observation. It does not flash,
erase, change option bytes, start a serial workload or read metrics. No fallback
or automatic retry follows failure. Raw output must be reviewed even if the
command exits zero; diagnostic completion is not target/runtime/MPU/performance
acceptance. Runtime identity remains unverified after this diagnostic.

# Native IRQ Context Variants

The existing explicit `-ContextProbe` entry accepts role15 variants5..8 only
after current-source/actual-ELF binding. The four frame/padding cases use the
formal build `-ContextCase irq-basic-aligned|irq-basic-padded|irq-fp-aligned|irq-fp-padded`.
HIL checks fixed typed objects, actual vectors and native reference priorities,
raw private state, real IRQ frames and three nonhalting stable observations over
at least10seconds. Unsupported stimulation or any mismatch fails without retry.
The dedicated fixture starts without watchdog; all successful cells require
separately recorded normal reference restoration. It does not claim normal UART,
complete stack bounds, timing performance or overall MPU acceptance.

## Ordinary Reference Backpressure Resource Observation

Explicit `-ReferenceBackpressureObservation -ResourceBudgetEvidence <budget.json>
-ResourceEvidence <same-image-load-evidence.json>` samples the existing ordinary
role11 image, not a new fixture. It is exclusive with all other modes and requires
the same explicit OpenOCD/Python paths, source-bound receipt, historical resource
budget, unique probe/serial association and whole-Flash comparison.

The backend owns the original 60-second `ReferencePressure` workload without a
flash, reset or stack repaint. After its first completed four-STAT burst and the
second raw write record, observation settles for 10 ms without delaying the
workload. This reduces in-flight RX interference but does not prove a drained
wire; final unchanged health/protocol checks still apply. One hardware FPB
breakpoint then targets the verified UART block-return instruction.
Only an initially running CPU with no existing debug freeze or FPB comparators
can be sampled. Two identical fixed-range halted reads must match native wait,
UART, TCB, saved SVC/request and TX-ring state. The breakpoint, FPB enable and
watchdog debug-freeze state are restored and the CPU resumed before evaluating
the sample. Partial capture failures still clean up; cleanup never retries the
measurement. Existing/unowned debug state is refused without modification.

The original 3000 ms shared burst deadline, health checks and zero retries remain
mandatory. A halt-induced protocol failure is a failure, not permission to extend
the deadline. Completion must occur in the owned load/reset interval and observed
stack use must fit the already bound static budget. This is an explicitly
debugger-intrusive resource observation, never a microsecond performance or
noninterference sample. It does not accept overall resource margins or close the
MPU goal. Artifacts are under `runs/mpu-reference-backpressure-hil/`.

Offline tests execute the actual Tcl transaction against host-only command
implementations, including partial-write/breakpoint/wait/read failures and
preexisting debug-state refusal. They do not emulate hardware MPU acceptance.
The entry is tested by `scripts/test/run_reference_backpressure_hil_tests.py`.

### Explicit Debug TX Availability Injection

`-ReferenceBackpressureObservation -DebugTxPause` is a separate, opt-in
resource-only injection for exactly bound ordinary Debug D9A7E8AF, B50F1EC8 or
86B32458. Each image is independently checked against its native pending-copy
prefix and call-return site; the two latter images both return at 08022DF0.
It cannot be combined with
the suspended DebugBackpressureStimulus. It preserves the original four-STAT
20-byte bursts, 3000 ms reply deadline, 10000 ms breakpoint wait, health checks,
capacities and zero retries. No extra serial command or queue prefill is added.

After the first completed burst, soak waits at most five seconds for its fresh
run-local token. The observer verifies its unique FPB comparator, reads both NVIC
enable banks, and requires EXTI0 IRQ6 and USART2 IRQ38 enabled. It exclusively
persists `debug-tx-pause.owned` with the token, original enables and FPB state
before any IRQ write. Only ICER0 bit6 is cleared; the original second burst is
released by `debug-tx-pause.armed`. RX capture and SysTick remain enabled;
priorities and pending bits are not modified. Actual TxReady/wait/frame and
two-copy SRAM checks remain mandatory; disabling an IRQ alone is not a pass.

Cleanup restores only ISER0 bit6 and verifies both original enable banks before
resuming the CPU. External cleanup can use the exclusive ownership receipt if
the Tcl transport/log tail is lost, but refuses unknown process trees, wrong
tokens, foreign enable changes, freeze or comparators. Restore failure cannot
authorize resume. A failed load/capture remains failed even when cleanup works.
The normal image must have fresh same-epoch Debug load evidence after a flash;
an earlier pre-Release-flash Debug record cannot establish the new epoch.

The observer builds its fixed capture command and verifies the complete input
inventory before starting the owned load. Inside the five-second arm window it
rechecks all live inputs (including inputs shared with the historical inventory),
tools, ELF, generated command and the unchanged plan/inventory/gate. Archived-only
inputs are fully rechecked after the load and before acceptance. They must not
consume the arm window: a late gate leaves the second burst unsent and does not
test the intended CPU block-return site. No arm, reply or breakpoint deadline is
extended; any post-check failure preserves the raw sample without acceptance.

This is explicitly service-unavailability/debugger interference, not an
ordinary microsecond performance sample. Offline wiring and recovery are tested
by `run_reference_tx_pause_tests.py`; the Tcl transaction and host gate are also
covered by the existing backpressure and app-pressure suites.

Current D9/CFF initialization preserves guard bytes rather than assigning zero.
For these exact candidates, capture reads the fixed TX guard twice before any
stimulus gate or breakpoint wait, requires an identical complete 32-byte baseline,
and compares both halted snapshots against it. Missing, reordered or inconsistent
baseline records fail; nonzero guard contents are not unconditionally accepted.
This checks preservation over the observation interval, not initialization or
hardware isolation. Historical zero-initializing candidates retain their zero
check. Older D9/CFF transcripts without a pre-capture baseline remain incomplete
and cannot be retrospectively promoted to accepted hardware samples.

### Explicit Debug Stimulus

**Suspended on F411.** The 2026-11-01 physical batch received `ERR line_drop`
and never captured the requested TxReady event. The actual RX ring holds 256
bytes, not 1024; the 512-byte burst had no concurrent-drain admission proof.
The formal preflight now refuses that stimulus before endpoint access, and
soak refuses its explicit switch before serial access. The protocol below is
retained for interpreting historical artifacts and offline tests, not as a
currently runnable acceptance procedure. The default four-STAT path is unchanged.
See the [failure and recovery regression](../../docs/dev/MPU_PROGRESS_2026-11-01_DEBUG_GATED_STOP.md).

`-ReferenceBackpressureObservation -DebugBackpressureStimulus` selects an
additional resource-only subphase on an ordinary Debug image. The default
four-STAT workload and legacy capture path are unchanged. All existing current
source, same-image healthy load, endpoint and whole-Flash checks still apply.

After the first complete four-STAT burst, the load waits at most 5 seconds for
an owned run-local gate. The capture transaction verifies the actual armed FPB
comparator before exclusively creating that gate with a fresh token. Only then
does the load write 256 `?\n` commands in one 512-byte write. It must receive
exactly 256 `ERR unknown` replies within one 3000 ms deadline, without replay.
This explicit expected-error phase retains every raw reply and counts its 256
commands/errors separately; the ordinary command ledger is not silently
increased or filtered. Four-STAT pressure then continues through the original
60-second body with unchanged health/drop accounting. The breakpoint wait stays
10000 ms, and cleanup/decoder requirements remain unchanged.

This is a coordinated, debugger-intrusive resource stimulus, not the legacy
non-delayed workload or a performance sample. Its 3328 reply bytes are not proof
of instantaneous ring saturation: an accepted native TxReady snapshot is still
required. A missing/foreign gate, short or extra reply stream, late reply,
no-hit, unhealthy load or incomplete cleanup fails the batch. The historical
Debug no-hit sample remains failed. Native gate/Tcl tests are also exercised by
`run_reference_backpressure_tests.py`; offline checks do not authorize a probe
or establish F411 backpressure acceptance.

Cleanup checks DHCSR before resuming: after a no-hit timeout the CPU may already
be running, and OpenOCD rejects redundant `resume`. Both normal and emergency
cleanup verify the final running state. Emergency cleanup additionally refuses
freeze values outside the owned zero/0x1800 states. This is cleanup only:
a no-hit/failed capture remains failed even if cleanup succeeds; no sample is
retried or accepted on the strength of a cleanup marker.

The Idle-repair candidates are admitted only by their exact ELF hashes:
Release `9214A18D...` binds block-call/return `0x0800C118/0x0800C11C`,
Debug `41B5901C...` binds `0x08022DB8/0x08022DBC`. The decoder independently
checks the actual pending-copy instructions, block call and typed layout;
the Tcl transaction requires the image/profile/return-site tuple, not merely
membership in an address list. Historical F1/CBE tuples remain readable but
do not bypass current-source or running-epoch checks.

This mode can consume the reviewed ordinary basic-context budget as well as
the legacy paired timing prerequisite, without accepting instrumentation cost
or performance. The ordinary branch still uses the original TX PSP and MSP
bounds and same-image Release-hour / Debug-minute prerequisites. Offline
admission of Debug does not authorize use of a pre-Release-flash Debug epoch.

That offline suite additionally accepts the paired explicit
`--debug-build-meta` / `--debug-resource-evidence` inputs to check the existing
Debug counterpart, native trigger and original bounds; supplying only one fails.
This does not authorize a flash or make retained pre-reset load evidence valid
after a new Debug boot. A new failed FullHealth baseline must remain failed;
basic serial diagnosis without reset does not replace its acceptance criteria.

# Native Startup Commit Probe

Explicit `-StartupProbe` consumes only startup-probe/role16 release receipts
bound to current source, ELF/DWARF and the ten fixed cases. It is exclusive with
all other modes/protocols. Uses the reviewed endpoint/Flash/reset/serial owner;
three nonhalting snapshots must prove >=10s stable stop with software watchdog
option and no debug freeze. Negative cases require the real arm panic after
four-image publication; the normal control must complete bootstrap and64 ticks.
The fixture disables watchdog before registration, never through a task service.
Refusal stops without retry, and normal APP restoration is separate. This is not
normal watchdog, complete resource/performance or overall MPU acceptance.

## Native UART Deadline Probe

Explicit `-UartDeadlineProbe -UartResourceEvidence <closeout.json>` uses the same
formal flash, whole-Flash readback, endpoint matching, fresh-reset and owned
serial path. It is exclusive with every other mode and requires explicit Python,
OpenOCD and configuration paths. Default HIL continues to reject role17.

Current admission supports the repaired release/read-before ELF `895B7B01...`
with the exact `runs/mpu-uart-fixture-budget/20261031-v5/closeout.json` receipt
and its 4820-byte conditional MSP bound. The old `78F0D075...`/v4 pair remains
historical and fails current-source binding; receipts are not interchangeable.
Release `read-at` (`13274D9C...`) and `read-after` (`61077457...`) additionally
require their exact `read-at-receipt.json` / `read-after-receipt.json` under
`runs/mpu-uart-deadline-matrix/20261101-v1/resource/`. Each has a separately
reexecuted 4820-byte conditional lifecycle MSP bound and refusal controls;
the common numeric bound does not make their receipts interchangeable.
The nine write/RX-ready/TX-ready release variants use their individual
`<case>-receipt.json` under `runs/mpu-uart-deadline-matrix/20261101-v2/`.
The allowlist binds ELF, receipt hash, case, MSP and actor PSP: write uses240 B,
RX-ready216 B, TX-ready248 B. Each is freshly derived from its current CFG;
the former read-only actor equality is not reused. Debug still requires review.
See the
[current prerequisite](../../runs/mpu-uart-fixture-budget/20261031-v5/REPORT.md).
Sealed historical artifacts remain pinned at every stage and are indexed in
`historical-inputs.json`, without recursively copying their source snapshots.

The native collector sends exactly one `0xD3` after the complete matching
post-reset boot/ARMED prefix. The raw BSP banner uses LF and the fixture's
ARMED/RESULT records use CRLF; neither is normalized. It records intent before the write and completion
afterward; uncertainty fails without retry. Owned PID/token, chunk journal,
monotonic ordering and raw byte counts are checked. Normal collectors remain
read-only. Three fixed nonhalting RAM snapshots over at least ten seconds must
match the exact serial transfer/result and production state. The observer never
reads the destructive UART data register or synthesizes peripheral completion.

Results are stored under `runs/mpu-uart-deadline-hil/`. A failure stops the batch;
normal APP restoration is separate and must not be inferred from fixture success.
The fixture starts with watchdog disabled. Passing it does not accept normal APP,
absolute microsecond accuracy, frozen timing thresholds or the complete MPU goal.
Offline admission/ownership controls use
[run_uart_deadline_hil_tests.py](run_uart_deadline_hil_tests.md).

The repaired read-before cell passed on F411 on 2026-11-01, followed by separate
normal APP restoration and full Flash comparison. This is one of twelve physical
deadline cases, not complete UART/performance/MPU acceptance; see the
[finite result](../../runs/mpu-uart-deadline-acceptance/20261101-v1/REPORT.md).

Release read-at/read-after also passed on F411 on 2026-11-01, followed by separate
normal APP restoration, full Flash comparison and a no-reset warm smoke. RX read
therefore has recorded before/at/after samples. See the
[read-edge result](../../runs/mpu-uart-deadline-matrix/20261101-v1/REPORT.md).

The subsequent nine release write/RX-ready/TX-ready cells also passed on F411,
completing the finite twelve-cell physical matrix. Normal APP restoration,
full Flash comparison and a no-reset warm smoke were recorded separately.
Debug fixtures are not claimed as physically accepted, and these finite results
do not accept normal resource margins, frozen timing or the overall MPU goal.
See the [twelve-cell result](../../runs/mpu-uart-deadline-matrix/20261101-v2/REPORT.md).

## Native PendSV Boundary Pair

The existing `-ContextProbe` entry also accepts explicit role15 variants9/10,
built with `-ContextCase pendsv-legal|pendsv-outside-stack`. They use the distinct
`f411-pendsv-boundary-v2` protocol, not FP/IRQ or normal APP interpretation.
Debug images are restricted to offline auditing; physical admission is Release.

Before any device operation, actual ELF identity, descriptor/DWARF, test-island
ownership, naked actor instructions, vectors and the production MPU PendSV
pre-save gate must agree. The negative requires the authentic PSP, unchanged
ten-word save prefix, zero switch-wrapper entries, no task resumption and the
real first-fault record (exception14, CFSR0, unknown diagnostic PC). The positive
requires complete R4-R11/CONTROL/EXC_RETURN saves, actual resumed registers/SP
and another PendSV observation. Missing arrival is not success.

The reviewed Flash/readback/reset/serial ownership and fixed three RAM snapshots
over at least10 nonhalting PC seconds are unchanged. Synthetic observer tests
are not CPU evidence. Dedicated fixtures disable the software watchdog; normal
APP health/watchdog policy is not changed. Normal APP restoration is a separate
formal operation and must have its own fresh smoke/readback evidence.

Version2 reads the legal naked actor's fixed72-byte saved frame, not its entire
arena stack. Its expected PSP is bound to the descriptor's registered stack top
and independently checked in the snapshot. The original16384-byte transport
limit, read deadline, sample count/period and minimum stop span are unchanged.
The version1 transport failure remains a failed sample, not CPU acceptance.

## Ordinary Reference Watchdog Loss

Explicit `-ReferenceWatchdogObservation -WatchdogLoss member-heartbeat-loss|health-worker-stall`
is an exclusive, no-flash mode for the exact ordinary Release `43E00BF4...`
or `B8F1AF58...` candidate. It requires the matching BuildMeta, explicit Python/OpenOCD paths
and the existing F411 endpoint authorization. It does not accept diagnostic
firmware, a different profile, timing/evidence options or an implicit loss case.

Before stimulus it checks all156 compiled inputs, ELF/map, actual DWARF and
instruction sites, unique probe/VCP parentage, full Flash and normal health.
One initial software reset establishes a fresh serial epoch. At the task's real
pre-SVC ClockSleep site, one owned transaction double-checks registers, TCB,
all MPU banks and the private request. Only that four-byte sleep duration changes
from20/250 to10000 ms; code, TCB, heartbeat/feed state, IRQs, permissions,
watchdog configuration and Option Bytes are not changed.

Each image retains its own instruction and journal identity. B8F's RX site is
`0x08014578` in the worker at `0x08014344`; 43E retains `0x08014680` /
`0x0801444C`. Both currently use the actual health site `0x08001B22`.
The owner bounds, full instruction prefix, registered PSP, fixed TCB/MPU/read
layout and full compiled inventory are still decoded and checked, not inferred
from these addresses. An old-image owner journal cannot authorize B8F cleanup.

At that verified reset-vector halt, the backend checks and clears only sticky
DFSR HALTED/BKPT/VCATCH debug reasons (write-one-to-clear), then reads zero before
resume. DWT/EXTERNAL or unknown causes refuse admission. CFSR/HFSR are untouched;
the subsequent owned breakpoint still requires exact DFSR2. Native boot records
require LF and business logs require CRLF; neither is rewritten in raw evidence.

Ownership is journaled before writes; foreign state refuses takeover. The
transaction restores its RNR/FPB/freeze state and resumes. External cleanup
requires the actual original observer process to be terminal, not merely a
journal file. Once resumed, old task RAM is never rolled back. A failed or
ambiguous transaction is not replayed and cannot count as a watchdog result.

Fixed, nonhalting reads and raw serial must independently show the selected
heartbeat stopping, other roles progressing, feed stopping, IWDG reset and
healthy ordinary recovery. Reset during a read is not a valid sample. Host
observation bounds are5 s baseline,8 s loss/reset,20 s recovery warmup and two
5.5 s post-warmup intervals, within the existing90 s serial hard limit. These
host limits and nominal task ticks do not calibrate physical microseconds.
Post-observation full Flash and a no-reset five-command warm smoke are required.

Artifacts belong to `runs/mpu-reference-watchdog-hil/`; a failed case stops
without automatic retry. Offline controls are
`run_reference_watchdog_observation_tests.py` and
`run_reference_watchdog_hil_tests.py`. Their synthetic transport/state results
are not hardware watchdog evidence or overall N13 acceptance.

# SVC 返回尾段诊断

显式 `-SvcTailObservation` 使用精确6DA计时Release，必须同时给出 `-SvcTailRestoreBuildMeta` 指向当前普通43E Release回执，不能与其他模式或证据参数组合。默认入口不因此接纳普通/计时APP。

```powershell
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/test/run_mpu_hil.ps1 `
  -SvcTailObservation `
  -BuildMeta runs/build/20261110_161501_1e8ac0_f411-nucleo_release_protected-reference-timing/build_meta.json `
  -SvcTailRestoreBuildMeta runs/build/20261110_161138_4f845f_f411-nucleo_release_protected-reference/build_meta.json `
  -Probe 0483:374b:02290191523200213638414B -Port COM6 -ConfirmF411 -MotionDisconnected `
  -Python runs/tooling/stack-audit-py312/Scripts/python.exe `
  -OpenOcd D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe `
  -OpenOcdScripts D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts
```

先核对来源/工具/唯一端点、软件狗选项和全部Flash。一次独占事务完成复位、两断点及清理；实际ELF的_stack_end/_stack_start必须给出MSP2001E000..20020000，复位向量栈顶同为20020000，不根据内存总量猜测地址顺序。只允许调试MMIO及已知DFSR位清理，不写任务/内核RAM、计数器、IRQ或MPU。首次冷SVC的原时间戳、窗口、记录及返回现场必须配对，各等待1000 ms且不重采样。异常外部清理须先证明原进程终止并核对journal；未知所有权不接管。恢复使用正式普通43E烧录、全Flash及新epoch五命令，不将恢复成功改判为测量成功。

此诊断记录最后End墙钟读之后至BX执行之前的实际DWT周期差，保留可能IRQ和调试恢复开销；不包含BX/硬件退栈或入口前缀。停核期间TIM2继续运行，该轮聚合墙钟统计受污染，不用于性能签收，也不外推全路径WCET。原始命令、日志、计划、源码、ELF及恢复结果保存在新 `runs/mpu-svc-tail-hil/` 批次。

两个站点都处于Handler模式，实时CONTROL要求1；不把保存的Thread CONTROL=3当成此处读值。SPSEL在Handler模式读0，Thread/PSP返回另外核对EXC_RETURN。该差异的原始F411回执、官方PM0214和实际PendSV指令见 `docs/dev/MPU_SVC_TAIL_OBSERVATION_2026-11-10.md`。

# SVC 入口与硬件返回诊断

显式 `-SvcSpanObservation` 按精确镜像配对接纳 C28/B8F、6F8B/D459 和独立观察器
39FBFD/D459；普通镜像通过 `-SvcSpanRestoreBuildMeta` 指定。该模式独占，要求显式工具、
探针、串口及现有板卡授权参数。正式前置检查和全 Flash 核对保持原流程。

对39FBFD可显式附加 `-SvcSpanObserverCost`，读取同一次调用的独立观察器R4/R1起止周期；
该协议中间站点为0x08000214、MSP驻留8 B，输出与默认原End/52 B协议分开。
该开关不可单独使用，不改变默认站点、四次等待、零重试或严格恢复流程。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_mpu_hil.ps1 `
  -SvcSpanObservation `
  -BuildMeta runs/build/20261111_152316_b28d61_f411-nucleo_release_protected-reference-timing/build_meta.json `
  -SvcSpanRestoreBuildMeta runs/build/20261111_152459_4edfb5_f411-nucleo_release_protected-reference/build_meta.json `
  -Probe 0483:374b:02290191523200213638414B -Port COM6 -ConfirmF411 -MotionDisconnected `
  -Python runs/tooling/stack-audit-py312/Scripts/python.exe `
  -OpenOcd D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe `
  -OpenOcdScripts D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts
```

一次事务依次停在所选 HeartbeatOwn 的 Thread SVC 指令、原 End 后站点、BX 前和
同次 Thread 续点。第二 FPB 槽在首次 Thread 停核前关闭，避免其他 SVC 提前触发；
保留此前统计，以同次单条增量配对，不要求冷统计。每站等待 1000 ms，无测量重试。

Handler 只在登记健康栈内读取完整基本帧，先核对固定读取范围、CCR.STKALIGN 和
EXC_RETURN，再检查 xPSR 填充、续点和结果；Thread 恢复必须保持原 PSP/MSP、权限及
非结果寄存器。仅使用两个有限地址集合的 FPB 槽和原独占 journal，清理复用既有
调试状态恢复；外部清理必须证明原进程已终止。结束后单独恢复 B8F、全 Flash 核对
并执行新启动 epoch 五命令检查。

输出为包含可能 IRQ、尾链及调试恢复开销的活动周期分段，TIM2 端点不变。
停核批次的聚合墙钟记录不作性能签收，单次周期观察不作为所有路径 WCET。
原始证据进入 `runs/mpu-svc-span-hil/`。离线测试见 `run_svc_span_tests.md`。

# Release 资源 epoch 接续

`-ReferenceResourceEpochObservation` 是原 v3 基线与资源采集的顺序入口，只接纳普通
B8F Release。先完整核验原同镜像小时资格、预算、当前端点和全部 Flash，再执行一次
60 秒普通健康压力基线；该基线通过原 `same-image-hour-with-independent-resource-epoch-v3`
检查器后，才执行原 60 秒资源负载及 MSP 双读。两个短阶段不替代一小时资格。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_mpu_hil.ps1 `
  -ReferenceResourceEpochObservation `
  -BuildMeta runs/build/20261111_152459_4edfb5_f411-nucleo_release_protected-reference/build_meta.json `
  -ResourceBudgetEvidence runs/mpu-coalesced-resource-pressure/20261111-v1/normal-budget.json `
  -ResourceEvidence runs/mpu-current-release-endurance/20261111-v1/release-evidence.json `
  -Probe 0483:374b:02290191523200213638414B -Port COM6 -ConfirmF411 -MotionDisconnected `
  -Python runs/tooling/stack-audit-py312/Scripts/python.exe `
  -OpenOcd D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe `
  -OpenOcdScripts D:/Code/microOS/zephyr-sdk/hosttools/openocd/share/openocd/scripts
```

此模式独占，不烧录、复位或重新涂色。原 3 秒突发回复截止、两个 60 秒阶段、
115200 baud、零重试、固定栈范围与保留量不变。每次阶段失败立即停止；诊断字节采集
不能作为普通基线。旧小时 tick/reset 原样保留，当前资源 epoch 取自新基线，不通过
等待 uptime 超过旧值来冒充同一次启动。

前置计划保存在 `plan.json`；原 v3 消费者生成的独立 epoch 计划和清单另存于
`resource-epoch-plan.json` 与 `resource-epoch-inputs.json`。接续前逐字段确认资源边界、
镜像、布局和读取合同未变，重新固定新增输入后才启动资源负载。原资源入口和
`reference_resources.py` 保持不变。证据进入 `runs/mpu-release-resource-epoch-hil/`；
离线测试见 `run_reference_resource_epoch_hil_tests.md`。

