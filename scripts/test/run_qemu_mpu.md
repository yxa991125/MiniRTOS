# Native MPU QEMU Validation

## Entry

`-Case reference-app -ReferencePreflight -ClockMode instruction` runs the real
four-image boot transaction against eight fixed invalid configurations, checks
all 14336 arena words plus task/ready/policy/wait/copy/driver state, then commits
the corrected configuration and runs the unchanged 17-step production-worker
protocol. Normal/pending selectors remain 0/1. It is exclusive with timing,
pressure, isolation and other fixture options; repeat with `-Release` for the
other profile. Output requires eight ordered unique refusal receipts followed
by one commit receipt and the ordinary reference result. This is a real MPU CPU
test with trusted test I/O, not F411, watchdog hardware, timing or stack-margin
acceptance. The legacy five-task rollback suite remains unchanged.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Release
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -ClockMode instruction
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -ClockMode instruction -Release
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case core
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case rpc
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case rpc-deadline
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case rpc-wrap
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case rpc-accept
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case rpc-submit
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case sender
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case uart
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case uart-wrap
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case queue-wrap
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case wait-wrap
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case uart-multi
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case normal-abi
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case snapshot-context
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case data-context
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case data-errors
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case rx-stats
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case health-worker
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case tx-worker
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case sender-worker
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case rx-worker
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case command-worker
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case reference-app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case reference-app -Release
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case reference-app -ClockMode instruction -ReferenceIsolation
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case reference-app -ClockMode instruction -ReferenceIsolation -Release
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case boot-pending
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case boot-rollback
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case protected-startup
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case protected-startup -StartupIndex 18
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case protected-startup -StartupIndex 19
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case protected-startup -StartupIndex 20
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case protected-startup -StartupIndex 21
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case protected-startup -StartupIndex 22
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case protected-startup -StartupIndex 23
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case protected-startup -StartupIndex 24 -Release
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case fp-context
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case fp-denied
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case fp-revoked
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case domain-matrix
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case msp-watermark
```

Requires Windows Rust/Arm GCC and a WSL distribution with `qemu-system-arm` and `timeout`. The default distribution is `Ubuntu-24.04`; override `-WslDistribution` and `-Qemu` as needed. This runner does not flash hardware.

`-TimeoutSeconds` is the host execution limit for each QEMU process: 5-300
seconds, default 60. Long pressure runs may explicitly select 300; this does
not change their required repetitions, instruction-clock model, simulated
deadlines or F411 performance thresholds. A killed or incomplete run remains
failed. The Windows parent timeout flag does not identify an inner WSL timeout.

## Fault Address Boundaries

The independent `fault-matrix` family runs nineteen selectors (0-18). Selectors
0-9 retain their assertions, including `8 bus-precise` and `9 stale-addresses`.
The first performs an actual trusted CPU load from unmapped 0x60000000 and
requires BusFault/PRECISERR/BFARVALID, the exact load PC and BFAR. The second
preseeds both hardware address registers with distinct nonzero values before
a real protected UsageFault, then requires both stale raw values to remain
while the production record clears invalid address payloads/flags. Diagnostic
text is compared byte for byte with the same record.

These cases use the existing production exception/record/formatter path and
the existing explicit test transport. They do not synthesize fault bits,
change grants or validate physical F411 UART/watchdog failure behavior.
Run with `-Case fault-matrix -ClockMode instruction`, with and without `-Release`.
Offline receipt rejection tests use `run_fault_matrix_output_tests.ps1`.

Selectors 10-15 cover overflowing SP, unaligned SP, basic-frame tail overflow,
extended-frame tail overflow and two invalid EXC_RETURN encodings. Each begins
with an actual protected UDF/UsageFault and the production assembly entry. Only
this fixture family links a trusted wrapper that changes collector arguments,
then calls the unchanged production collector. Original CPU SP/EXC_RETURN/PC
remain separately checked and reported as `FAULT_CONTEXT_RESULT`; no injected
SP is dereferenced by the observer. The published PC must be unknown even where
the PC word alone would fit but the full frame would not. The extended-tail case
supplies ED but does not claim that the CPU generated a floating-point frame.
These trusted injections are not F411 malformed-context, FP recovery or complete
K06/N19 acceptance. The normal APP and all other fixture families do not link
this wrapper. Counts in older sections below describe their historical scope;
the current fault-matrix family has 19 fresh processes per selected profile.

Selectors 16 (`pendsv-legal`) and 17 (`pendsv-outside-stack`) execute real protected
threads and real SysTick/PendSV. A test-only switch wrapper observes the completed
production save without altering its registers or destination. The legal control
requires a complete save/restore round trip, full R4-R11 and CONTROL preservation,
and an unchanged out-of-stack marker. The negative case places a hardware frame
in exclusively test-owned arena data outside the registered stack. Success requires
production prewrite rejection, an unchanged marker and no resumed illegal thread;
an observed out-of-stack write is a kernel FAIL, not an expected-fault PASS.
These are not collector argument injections or hardware F411 acceptance.

Selector 18 (`nmi-published`) starts with a real protected UDF/UsageFault and the
production collector/formatter. After the first record is published and before
the first diagnostic byte, the fixture requests a real NMI with PRIMASK set.
Its dedicated trusted NMI observer checks the actual hardware frame, parent
UsageFault, Handler/MSP EXC_RETURN, exact first-record fields, denied re-claim,
MSP bottom sentinel and unchanged tick/feed counters. It exits QEMU from NMI,
not by resuming the faulted task; `diagnostic_returned=false` is intentional.
This observer is not the production default NMI handler, an interrupted-claim
CPU test, physical UART/watchdog/stable-stop evidence or a microsecond result.
The original selectors and six explicit argument injections retain their roles.

For just these two cases, invoke from a PowerShell session:

```powershell
& ./scripts/test/run_qemu_mpu.ps1 -Case fault-matrix -FaultIndex @(16,17) -ClockMode instruction
& ./scripts/test/run_qemu_mpu.ps1 -Case fault-matrix -FaultIndex @(16,17) -ClockMode instruction -Release
```

`FaultIndex` accepts unique selectors only with the exclusive `fault-matrix` case.
Omitting it runs all eighteen. The runner retains a SHA-256 checked input snapshot
and per-build linker maps in each new result directory; old runs are not rewritten.

## Four-Task Reference

`reference-app` is included in the default case list. Its dedicated binary enables
only `mpu-reference`, not prototype dispatch, and directly compiles the production
kernel, task/timer modules, shared startup, reference boot and four real workers.
It runs two independent processes: normal startup and preexisting SysTick/PendSV.
Board peripherals are trusted test I/O; the actual QEMU MPU/SVC/PendSV are used.
The guest checks private initialization, current hardware mappings, four task
identities/heartbeats/sleeps, both RX RPC clients, 17 protocol steps with 23 exact
reliable records, 192/193-byte framing/recovery, health and wait conservation.
The runner requires four unique task rows, both RPC rows and exact target/result/
pending receipts; missing, duplicate or inconsistent receipts fail.

The trusted SVC observation wrapper adds execution/MSP cost and does not modify
requests, return frames or MPU mappings. QEMU has eight implemented priority bits;
the F411 product has four. These are functional CPU tests, not target stack,
microsecond timing, physical UART/IRQ/watchdog or complete fault-matrix acceptance.
No role11 hardware image is flashed. See validation report159 for the preserved
fixture failures, exact runs and remaining acceptance boundaries.

## Clock Modes

`-ClockMode host` remains the default and preserves the original invocation without
icount. `-ClockMode instruction` explicitly adds the fixed pair
`-icount shift=0,align=off,sleep=off`. It is a one-instruction/one-virtual-nanosecond
functional model, not a Cortex-M cycle model, F411 performance estimate or repair
of previous host-mode failures. There is no adjustable shift or automatic fallback.
The guest ELF, MPU, stimulus, priorities, deadlines, window/drain thresholds and
all assertions are unchanged. Unsupported modes/engines and the existing 60-second
host execution timeout still fail.

Each result has a versioned `clock` object at top level and per execution, alongside
the actual argument vector. Do not combine different modes into one all-pass result
or use instruction-mode success to close host-mode failures or hardware acceptance.
The complete contract and remaining publication boundary are in
[QEMU Clock Contract v1](../../docs/dev/QEMU_CLOCK_CONTRACT_v1.md).

Offline parameter/metadata checks, without QEMU or hardware:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_clock_tests.ps1
```

## Contract

The separate `tests/qemu_mpu` firmware directly uses the production protection model, MPU backend, scheduler, timers, SVC, PendSV and fault trampolines. The machine is `netduinoplus2` with its hardware MPU model. No software permission emulation or protected-APP substitution is used.

CPU startup configuration is shared with production main: a checked cycle count, stopped SysTick, fixed exception priorities and MemManage/BusFault/UsageFault enables. MPU initialization is explicit in trusted boot, not hidden in individual fixture registration. Base cases run the production prepared-clock handoff; other fixtures retain their documented clock policy. Uninitialized-MPU creation rejection still runs before initialization. `boot-pending` additionally checks six rejected configurations leave CTRL/LOAD/priorities/fault enables unchanged, then reconfigures while stopped; the original ten prepare rejections and pending handoff remain independent. `BOOT_CONFIG_RESULT` records these six checks. With UsageFault enabled, the two negative FP cases now report exception 6 and HFSR=0, with the same NOCP and CPACR assertions, rather than the old forced HardFault sample.

The configured default matrix has 40 case groups and 160 independent QEMU executions: 27 single-run groups, 40 `domain-matrix` rows, 26 `protected-startup` rows, eight `fault-matrix` rows, four `irq-context` rows, four `snapshot-context` rows, four `data-context` rows, four `data-errors` rows, three `rpc-wrap` rows, six `rpc-accept` rows, six `rpc-submit` rows, twelve `uart-wrap` rows, twelve `queue-wrap` rows and four `wait-wrap` rows. It builds 41 ELFs because startup selectors24/25 use their own joint-load compilation family; a single-family subset builds only that family. Parameterized ELFs are reused with a fresh process per selector. These are configured counts, NOT a current all-pass claim; executed scopes are recorded in the validation report. UART/output/health/worker fixtures use test device I/O and real SysTick/MPU with production SVC/wait/monitor logic. These and the other QEMU-only groups are not supported build_board/run_mpu_hil MpuCase values or F411 USART/GPIO/PWM/watchdog acceptance. None replaces the normal protected-APP build/hardware acceptance. The host execution timeout defaults to 60 seconds per execution; guest deadlines are unchanged.

### Non-Probe ABI Boundary

`normal-abi` selects the separate `cortexos-qemu-normal-abi` binary with
`--no-default-features --features normal-abi`. Both build.rs and this binary
reject an inherited `mpu-probe` feature; the ordinary default binary keeps its
existing probe features. The runner records the actual arguments and copies
the selected binary, not a renamed probe ELF. This QEMU-only name describes
the normal authorization boundary, NOT a normal protected-APP firmware mode.

Five adversarial, basic-frame actors use the original F411 domains, priorities
1/2/3/4/5, dynamic TaskIds, twelve-object Manifest, seven channels, two UARTs/
RPCs and original HealthSpec. No Signal object, extra grant or PROBE permission
is added. They do not replace or constitute acceptance of the real workers.
The production SVC/MPU/scheduler/monitor and shared test device adapters run
unchanged. A fixed trusted wrapper observes before/after actual dispatch;
it cannot supply or rewrite a reply. Completion is observed by SysTick, not
reported through PROBE_RESULT. An actor assertion traps and fails the process.

Each role checks six normal-denial-only operations (3/4/5/15/18/21), versioned
240, and legacy NOW: 40 refusals. Nonempty refused requests use invalid address
1 and require the authorization/unsupported error rather than BadAddress;
the actual dispatcher source separately establishes the check-before-copy order.
Signal operations return WrongType for the existing CLOCK handle, not Denied;
240 returns UnsupportedOperation=2, not the probe feature's permission failure.
TX additionally cannot use operation22 on LOG or the Sender reply mailbox,
bringing the total to 42. Canonical rows require exact role/index/status and
zero detail; six refusals are not six extra grants for positive testing.

At each refusal the observer checks wait counters/pending, seven queue counts,
trace counters, PendSV pending, UART occupancy/byte counters, device calls,
empty shared copies and false signal tokens. A test-only drain-call counter
also stays zero. Each actor checks its untouched private buffer and subsequently
performs legal clock/heartbeat calls. These are specific invariants, not an
arbitrary-kernel-memory equality proof or a full bad-buffer parameter matrix.

Positive alias checks cover command/health StackSample29 and command/TX raw
receive22. The command actually blocks for an RX message, receives its saved
reply before selection, resumes and verifies exact payload/untouched tail; TX
consumes the separate OUT message. The alias_mask=15 summary denotes FOUR
checks, not fifteen executions. In the original alias phase one shared wait is started/granted,
with no pending/timeout/cancellation/failure; all seven queues empty, CFSR=0,
watchdog start/feed counts 1/1. The fake watchdog is not hardware reset proof.

The original wait remains a successful 20-tick message wait. The later inner
queue phase adds a separate Forever receive with capacity199: its eventual
192-byte message requires200 with the packet header, so delivery must first
write BufferTooSmall/200 to the saved frame. After resumption, a Poll failure
must still preserve the head, and a full200 receive recovers the original
tag/payload. Thus the queue-only subset has TWO started, ONE granted, ONE
failed and ZERO pending; the original one-grant assertion is not two grants.
The RPC phase below adds four failed waits and the later raw log phase adds
five grants. Whole-process totals are ELEVEN started, SIX granted, FIVE failed
and ZERO pending/timeout/cancellation; queue/RPC sub-summaries remain scoped.

The same actors now test two outer-request failures for each of the 23 normally
authorized operations: expected length plus one with pointer1, then exact
length with pointer1. The first must return InvalidArgument and expected-size
detail. The second returns BadAddress/detail0 for 19 nonempty operations;
the four empty-request operations return InvalidArgument/detail0 for their
noncanonical nonzero pointer. Totals are 27 InvalidArgument and 19 BadAddress.
Host definitions independently check actual selectors/sizes/normal grants.
The observer checks the same specific invariants, then actors continue legal
clock/heartbeat/sleep and original alias calls, not 23 new legal service paths.
RX does its added checks after delivering the original message, preserving
the command's original 20-tick wait. No grant, arena, stack or deadline changes.

The inner phase adds 62 exact NORMAL_QUEUE_ERROR rows on five normally granted
send/packet/raw paths, including arena crossing, 32-bit overflow, Flash output,
actual basic frames and the 104-byte software-save prefix, maximum+1 and short
head/capacity errors. Seven positive checks cover two distinct Flash512 sends,
one 192-byte send, packet192 receive, raw512/packet520 receives and deferred short
recovery. Only TX gains a 524-byte private test record buffer; production arenas,
stacks, guards, grants, channel capacities and deadlines remain unchanged.

Eight NORMAL_QUEUE_TARGET rows bind five addresses to actual frame+24 and three
to frame-104. The actor uses R13 at SVC, NOT unprivileged MRS PSP, and the runner
checks frame alignment, owning stack and exact address delta. The first MRS
stimulus really supplied 0xFFFFFFF8 and was rejected by this observer. The two
similar historical probe.rs sites were subsequently corrected in report89;
their old BadAddress replies still do not retrospectively certify frame overlap.

The fixed-snapshot phase uses command/health with unchanged normal grants and
six forms per role: UART40, health52, trace36, task64, task-list32 and stack-sample32.
It adds144 refusals (132 BadAddress/12 InvalidArgument),24 actual basic-frame
targets (frame+24/frame-104),24 aligned/unaligned legal decoded outputs and one
NORMAL_SNAPSHOT_SUMMARY. Null/one/kernel/peer/guard/MMIO/cross-end/overflow/Flash
destinations and invalid size/kind/pid must not write the actor buffer or alter
the existing observed kernel state. A separate Q-only observer captures actual
sampling metadata: rejection preserves every row; only successful StackSample
may update its own pid0 row. Cache warmup uses bounded actual user SVCs, not
direct kernel priming. Existing200-byte actor buffers and the original200-tick
guard/20-tick alias wait remain; command's new work precedes its alias wait.
The formal runner checks exact counts, identities/status/detail, real owning
stack/frame deltas, legal output addresses/offsets/lengths and recovery values.
These new actors use basic frames; other callers and extended/padded contexts
are not covered by these144 checks.

The RPC inner phase covers all ten normally authorized9/10/11/12 paths across
command/health/RX/Sender:141 precise refusals (100 BadAddress/31 InvalidArgument/
10 BufferTooSmall) and15 real basic-frame targets. Input checks allow Flash and
do not falsely reject a nonlive future software-save prefix; outputs reject
both the live frame and that prefix. Output maxima are204/200 including headers,
from RPC's192-byte payload bound, NOT generic message512. Three copied recovery
transactions use the unchanged service maxima192/192 and16/32, consecutive
IDs1/2/3, exact opcode/content/untouched tails and short Accept/Wait retry.
Two RX accepts and two command waits actually block; four saved-frame14/detail
receipts precede selection. Duplicate reply/repeated wait reject, only the three
intentional duplicate replies advance stale_replies. No normal grant is added.

A transparent, unsafe-free Q-only RpcTable facade explicitly forwards every
mutator to the unchanged production table and copies its public Call records
after each mutation. It has no DerefMut: an unwrapped new mutator cannot silently
escape observation. The trusted before/after observer compares these recorded
IDs/services/opcodes/phases; it neither rewrites replies nor services requests,
and does not retain a raw address across Runtime borrows.
Private sequence/channel-statistics equality is NOT claimed: consecutive IDs,
existing queue counts, content recovery and final empty call table are separate
assertions. Actor records remain unchanged; Sender's208-byte local PSP packet
holds the204-byte maximum request without enlarging any stack or arena.

The UART/log phase adds123 refusals across nine normally granted13/14/19/20
paths:94 BadAddress/21 InvalidArgument/six Denied/two BufferTooSmall, with twelve
actual basic-frame/prefix targets. Non-Poll reads and Sender writes lack the
extra wait grant and deny even with pointer1; malformed wait encodings reject
as InvalidArgument. A zero read capacity rejects64; canonical empty writes/logs
are legal but empty-one is not. Raw LogDrain0/511 against a512-byte head reports
short512 and preserves the head, not InvalidArgument.

Trusted test I/O injects64 bytes per UART before clock start. Actual Poll reads
copy all64 to unaligned own output, then empty Poll times out. Max Flash writes
512/192 and canonical empty writes succeed; trusted final TX pops check every
byte, exact counters and no remaining bytes. Two reads/two writes per port are
counted so malformed calls cannot silently touch the driver. No physical I/O
or performance acceptance is inferred from this model.

LOG fills eight records, drops two valid full-queue submissions, and ultimately
transports14 records/2066 bytes, including four empty records. Five later raw
drains really block; production completion writes exact bytes/status/value
before selection, then actors check payloads/untouched tails. The safe Q-only
MessageBank facade delegates operations to production and copies its stats
return when queue_counts inspects LOG. Rejections compare full ChannelStats,
including dropped/sent/received/high-water, without granting LogInspect21.
Final sent/received14, dropped2, high-water8 and empty queues/waits/copies are
asserted. This is not the real TX worker's full fairness/stress acceptance.

The initial debug fixture overflowed TX's original2 KiB stack. The corrected
entry returns from the original TX phase before new IO work, and case names
borrow static slices rather than allocating debug string arrays. No stack,
arena, guard, capacity or scene is removed/enlarged; keep the original200-tick
guard and20-tick alias wait. Short test prologues do not sign native margins.

The runner requires one NORMAL_ABI_CONFIG, 42 distinct NORMAL_ABI_DENIAL rows,
46 distinct NORMAL_ABI_REQUEST_ERROR rows, 62 distinct NORMAL_QUEUE_ERROR rows,
eight valid queue targets, one NORMAL_QUEUE_SUMMARY, the fixed-snapshot rows
above,141 NORMAL_RPC_ERROR/15 NORMAL_RPC_TARGET/four NORMAL_RPC_BLOCK/three
NORMAL_RPC_RECOVERY/one NORMAL_RPC_SUMMARY and one NORMAL_ABI_SUMMARY.
It also requires123 NORMAL_IO_ERROR/twelve NORMAL_IO_TARGET/five
NORMAL_IO_BLOCK/one NORMAL_IO_SUMMARY with exact identities, fields and bounds.
Rows require exact index/role/operation/kind/bytes/status/detail. These are
checks within one process, not additional independent QEMU executions. This does not close the full operation1-29 matrix,
extended/padded frames, sustained business, native stack/latency or physical
F411 acceptance. No build_board/run_mpu_hil `MpuCase normal-abi` is provided.

### Original Probe Frame Targets

The two queue_address_tests SVC sites now form their target from R13, not
unprivileged MRS PSP. For core/kernel/cross-domain/peripheral/guard/execute,
a fixed QEMU-only before/after wrapper checks the real request and reply,
wait/trace/PendSV invariants, and saves two target receipts until result/fault
reporting. It cannot rewrite replies. The existing owner has an FPU grant:
EXC_RETURN is ED, hardware bytes 104, with xPSR alignment padding recorded.
Each target must equal frame+hardware+padding-8, and the entire 4/200-byte
buffer must still fit its owning arena. This distinguishes actual live-frame
overlap from an unrelated out-of-range failure. Current runs exercise padding 0;
accepting a padding-4 receipt is not proof that padding 4 ran at these sites.

The runner requires exactly two PROBE_FRAME_TARGET rows in each of those six
groups and none elsewhere. This is 12 receipts per complete profile, not 12 new
QEMU executions. Shared Flash, normal authorizations and all service policies
are unchanged. The ordinary non-probe fixture retains its own basic-frame and
104-byte software-prefix checks. Neither certificate is the complete frame,
source, resource or F411 matrix.

The normal-abi parser's address-name prefix must not overwrite the global WSL
argument prefix. Report89 preserves two partial failed suites caused by this
collision, fixes the variable name, and adds four actual parser-scope controls
that reproduce the old failure and require the original WSL prefix afterward.

### RPC CPU Tick Wrap

`rpc-wrap` uses the existing RPC deadline actors and production services, with
three fresh processes selected by canonical `rpc-wrap 0/1/2` arguments. Each
process runs one D-1/D/D+1 main call and one recovery call. Before scheduler
initialization and while SysTick counter/interrupt are stopped, trusted QEMU
startup seeds TICKS once to 4294967285. This helper exists only in the explicit
rpc-wrap/rpc-accept/rpc-submit/uart-wrap/queue-wrap/wait-wrap QEMU cases; no production clock implementation or running
tick is rewritten.

The actual SysTick hook checks IPSR=15 and observes every wrapping increment,
one transition from u32::MAX to zero, and the final tick/count relation. The
main wait must register before wrap and have its deadline after wrap. The
selector is copied into each private arena before startup; protected actors
never read the trusted observer's kernel-RAM state.

The normal D-1/D/D+1 rules, D scanner deferral, late client selection, old-ID
reply during the new wait, duplicate rejection and exact output/tail checks
remain. Each wait must emit exactly one TaskUnblock. The runner requires the
start/clock/completion receipts, exactly two deadline rows with fresh IDs1/2,
and 4 starts, 4/3 grants, 0/1 timeouts, pending0 and 3/4 stale replies. New
calls use the original 20-tick fixture wait, not altered APP deadlines.

This is real CPU reply/wait wrap evidence, not all wait operations, extended
frames, physical devices or F411 acceptance. These diagnostic actors/grants
are not normal APP permissions. The original six-phase rpc-deadline process
remains a separate default regression; no build_board/run_mpu_hil case is added.

### RPC Accept Wait Modes

`rpc-accept` runs six fresh processes: finite D-1/D/D+1, Forever, Poll and zero.
Two protected actors use the original arenas with explicit diagnostic grants;
the producer has priority0, a trusted Thread blocker priority1, and the server
priority2. These are fixture roles, not changed production APP priorities.
The stopped-clock seed and actual SysTick observer are shared with rpc-wrap.

Each blocked accept crosses the clock wrap in its first phase. Finite waits
use 20 ticks; the Forever request arrives after 35 ticks, beyond that finite
interval, with no deadline. The blocker delays selection until D+5 (Forever:
event+5). D-1 still succeeds; D/D+1 return TimedOut while the late request stays
queued. D defers one background expiry pass so production RpcSubmit performs
the actual arbitration. A later immediate accept consumes the retained request
once without writing the expired output. Each process finishes with a new,
actual finite accept wait and an independently checked payload/reply.

The normal For(0) encoder intentionally emits Poll. Selector5 checks that
wrapper, then an explicit existing SVC with raw mode1/ticks0 on an empty queue.
Selector2 uses raw zero to consume the late queued request; selector1 uses
Poll. The observer validates the complete basic frame/request before reading
wire fields and distinguishes raw encodings, not the normalized Wait enum.
Immediate operations must not change wait statistics; empty outputs stay CC.
The raw call does not add an operation, permission or privileged callback.

Every blocked accept emits exactly one TaskUnblock. A new client's reply wait
rejects a longer old-ID reply without frame/output changes, and duplicate
replies are stale. Final request/mailbox/pending counts are zero. Four groups
have two blocked accept phases (4 started including client reply waits), and
Poll/zero groups one (2 started). Exactly two main timeouts occur per profile;
six processes contain ten blocked accept phases, not ten extra CPU runs.
This does not cover queue-full RpcSubmit, all frame/parameter combinations,
other wait kinds, normal APP or physical F411 acceptance.

### RPC Full-Queue Submit

`rpc-submit` has six fresh processes: finite D-1/D/D+1, Forever, Poll and zero.
Two protected filler clients build a real depth2/payload16 request queue; a
third protected client exercises backpressure. Reply depth3 is the required
diagnostic mailbox count for three clients. Request geometry matches normal
RREQ, but normal RREQ has only two clients, and SREQ depth8 has one. The normal
one-active-call-per-client configuration does not reach this full-queue path;
this is general service validation, not a normal APP load claim or reduced
production capacity. Explicit priorities are server0, fillers1/2, blocker3,
measured client4, in the original four arenas and unchanged stacks.

The original stopped-clock seed and actual SysTick observer remain. Main
finite submits span the wrap; the server frees space at D-1/D/D+1. D-1 grants
before late selection. D/D+1 return TimeoutNotSubmitted15, clear the reservation
and copy, never appear at the server, and remain stale after a new submission.
D defers one periodic scan so actual RpcAccept must arbitrate in production.
Forever frees space after35 ticks. Poll/API zero/raw zero fail without a wait;
fillers independently verify ready Poll/zero paths. Every process ends with
a new full-queue finite submit, exact request/reply, and zero pending queues,
mailboxes and kernel copies. Six processes contain ten measured submit phases;
their two filler reply waits per phase are accounted separately in statistics.

### Trusted Fixture Stack Storage

Four512-word blocker allocations in RPC deadline/wrap, RPC accept, RPC submit
and UART deadline now use initialized static OnceStack storage with an atomic
one-time claim. A debug singleton closure in the old ELFs alone reserved8264 B,
exceeding MSP8192 before its caller. Static storage avoids array value copies
without expanding the512-word task stacks or MSP. The new submit fixture also
separates policy construction temporaries from image installation.

The eight affected case groups (including uart-wrap, queue-wrap and wait-wrap) require one QEMU_BOOT_STACK and one
QEMU_RUNTIME_STACK receipt: valid MSP range/cookie and untouched painted bottom
word, with exact case identity. Submit additionally checks four startup stages
and all four protected initial contexts. These are boundary witnesses, not
complete peak/margin proofs. Old PASS receipts did not enforce these checks;
report104 supplies the current affected regressions, not a rewritten history.

### UART Timeout Re-Enrollment

The existing `uart` process retains all twelve deadline/late-selection phases.
Their original `UART_DEADLINE_SUMMARY` is now recorded before four additional
Read/Write/WaitRx/WaitTx re-enrollment phases. A finite 20-tick wait expires, then the
same protected task immediately starts a Forever wait without another sleep.
At registration+1 an empty-condition notification must leave its saved frame,
wait counters and ring contents unchanged. At +3 a real test-device byte or
TX space completes only the new wait; a repeated notification has no second
effect. These are level-condition checks, NOT replay of an identity-bearing IRQ.

Old RX buffers remain untouched; late bytes are recovered by the new read or
by a Poll after readiness. Exact transmitted bytes contain filler and NEW!,
never the expired OLD! copy. Extra TX is 2052 bytes/checksum 184587; final UART
totals are 9744/checksum 856734 and 24 waits/10 grants/14 timeouts/pending0.
Four `UART_REWAIT_RESULT` rows and one summary are validated in the same UART
execution, not four additional processes. Original phase totals16/6/10 are
still independently required; the UART bullet below describes that subphase.

The production MPU/SVC/wait/driver logic, actors, grants and capacities are unchanged.
This does not verify physical USART, arbitrary Ticket replay, mixed wait-kind
head selection, CPU tick wrap, extended frames or normal protected APP release.
The older UART522 and ProbeScalar240 stimuli now have the independent checks
below. Earlier reports called the latter ECHO; raw ECHO4 is a different call.

### Remaining Frame Stimuli

The six existing frame-observer cases and `uart` include fixed read-only
observation around actual dispatch, without rewriting requests or replies.
ProbeScalar240's complete four-byte outer request uses R13-8 and is checked
against the actual extended-frame tail (frame+hardware+padding-8). UART522
keeps its original one-byte output but uses R13-40, wholly inside the actual
40-byte basic software-save prefix, below and disjoint from the 32-byte hardware
frame. Merely retaining the old 112 offset would test only the conservative
104-byte reserved prefix, not the actual basic save range.

The observer checks own-arena full spans, EXC_RETURN/hardware/padding, BadAddress7
with detail0, target bytes and wait/trace/PendSV/UART state. A unique
LEGACY_FRAME_TARGET is required per related execution and forbidden elsewhere;
the previous two PROBE_FRAME_TARGET records per six cases remain unchanged.
Seven additional records per profile are not seven additional processes.
Current new targets have padding0; host padding geometry is not CPU coverage.
Old MRS stimuli and the initial observer's mistaken 64-byte UART filter have
retained failed samples. Production range checks, rights and limits are intact.

### UART Multiple Waiters

The coordinator first uses the existing diagnostic pending-count SVC and
bounded1-tick sleeps to wait for all four start-signal waits to register.
Before the first round, the trusted observer requires four actual matching
SignalWait TaskBlock events and emits exactly one UART_MULTI_STARTUP receipt
with started4/granted0/pending4/actor-mask15. A token given before enrollment
would be valid production behavior but would not satisfy this fixture's
32-start contract. The original2000-tick guard,100-tick UART waits, role
priorities, subsequent stimuli and32/48 summary expectations are unchanged.
The runner rejects a missing, duplicate or incorrect startup receipt.

The same process appends eight mixed rounds after the original eight-round
summary. The first six mixed-kind/length cases enroll equal-priority actors
5 then 4: Read1/WaitRx,
WaitRx/Read1, Write512/Write1, Write512/WaitTx1, WaitTx512/Write1 and
WaitTx512/WaitTx1. All waits retain 100 ticks. TX starts full; freeing only one
byte must not bypass the existing 512-byte head. Subsequent 511-byte and, where
needed, one-byte releases distinguish consuming from observing. Thirteen exact
event receipts check blocked frames, ring occupancy and duplicate notifications.
The original summary remains independently 32 started/granted. The final mixed
summary requires 48 started/46 granted/2 timed_out, no pending/cancelled/failed,
RX9/TX11272/checksum1025702.
The extra write buffer is private test data, not a normal APP capacity change.
These are rounds within one process, not extra QEMU processes or case groups.

This proves queued selection, not global FIFO: production `begin` pumps old
waiters then independently tries the new caller. The two additional cases keep
Write512 head and Write1/WaitTx1 tail at their original 100-tick deadlines.
With one free byte but an unsatisfied head, no new IRQ occurs after D-5 or D-3.
Production expiration must retire the head then complete the eligible tail at D;
the fixture only observes at D+1, before the next production expiry scan.
For the readiness-tail case, a new coordinator Poll-write of 0xA5 between D-8 and
D-3 succeeds while both old frames/waits remain unchanged, proving the separate
immediate path. The expired 512-byte payload must never appear on the wire.
`completed_order` labels mixed completions, including timeouts, not all grants.
The runner requires eight unique mixed results, sixteen resource events, two
progress results, one arrival result and both summaries. Original assertions
remain. Real tick wrap, physical USART, full sources/frames and resource margins
are still separate; ordinary APP is not enabled by these tests.

`uart-multi` is an independent process with one protected coordinator and four
protected basic-frame actors. Its dedicated grants do not change the normal
five-worker policy. Real signal SVCs enroll the actors; the production UART
service, shared wait table, MPU, SVC and PendSV decide all completions. A fixed
SysTick controller changes test-device conditions and issues the trusted UART
notification; it does not write TICKS, force task state or select a winner.

Eight rounds cover Read/Write/RxReady/TxReady under two selection policies:
an older low-priority waiter loses to a newer high-priority waiter; equal
priorities use registration order 5,4, deliberately opposite PID order.
Read/Write consume one resource per event, with two events five ticks apart.
RxReady/TxReady are level observations, not reservations: one remaining byte
or free slot legitimately completes both waits without consuming that resource.
All eight rounds use a fixed `Wait::For(100)`; this is not another deadline-edge
test and does not extend the separate `uart` case's 20-tick edge waits.

Each round requires an empty-condition notification after registration to leave
frames/resources/grants unchanged. Each event is immediately duplicated before
threads resume, with the same invariants. Actual TaskBlock/TaskUnblock events
identify registration and completion; a provisional zero SVC reply alone is not
completion. Saved frames are read only after own-stack/basic-frame validation.
Wire bytes, unchanged tails and private write-source reuse are checked exactly.
The runner requires eight canonical UART_MULTI_RESULT rows and one summary:
8 empty notifications, 12 duplicates, RX6/TX4100/checksum368838, and 32 started/
granted waits with no pending, timeout, cancellation or failure. These 32 waits
include 16 start-signal handshakes and are not 32 UART races.

This verifies neither ticket-bearing old completions nor wraparound, mixed-kind
head-of-line behavior, extended frames, cancellation or physical F411 USART
IRQs. An old IRQ notification carries no request identity; the service must
reevaluate the current condition, and may legitimately complete a new wait when
that condition is ready. Empty/duplicate notifications are not proof that an
old ticket cannot match a new request. The original `uart` deadline and legacy
checks remain separate and unchanged.

`msp-watermark` uses the production strong pre_init painter, fixed 8 KiB bounds and bounded SysTick sampler. A dedicated unprivileged actor verifies query/sample rejection, repaint-entry return without privilege change, and subsequent blocking/resumption. Trusted boot checks unknown/missing-cookie handling; a Handler temporarily invalidates only the cookie to detect a forbidden repaint. No stack canary is injected or restored. Successful protected-startup selectors independently require a cached MSP_WATERMARK_RESULT from the real five-worker workload, without adding this actor or prototype grants. Counts, monotonic history and the 32-position budget are checked; these observations include instrumentation overhead and are not native F411 peaks, instantaneous free space or a complete static stack proof. See [MSP observation contract](../../docs/dev/MSP_WATERMARK_v1.md). With multiple selectors, invoke the script in PowerShell using `-StartupIndex @(0,6)`; a comma-containing string passed through `powershell -File` is not an equivalent array.

The dedicated case also seeds PendSV and checks successful steps with raw PRIMASK=0 and PRIMASK=1, then NotPainted rejection while masked. Incoming masks and already pending bits must survive, with exactly one MSP_WATERMARK_MASK receipt. The cortex-m Primask::Active predicate means configurable exceptions enabled (raw bit 0); it is not a predicate that the mask bit is set. These checks do not measure critical-section microseconds or permit clearing pending work.

`boot-pending` also runs production configure_irqs against real NVIC registers: nine rejected plans preserve priorities, enables/pending, core configuration and masks; a valid two-IRQ plan writes priority zero without clearing pending. The runner requires exactly one canonical BOOT_IRQ_CONFIG_RESULT receipt. Existing six core-configuration checks, ten prepare rejections and the pending first-task handoff remain separately required. This does not execute F411 BoardContext/physical UART, independently stimulate an active IABR path, or prove the complete interrupt/MSP budget.

It then uses the same immutable F411 InterruptPolicy as the BSP. The full prepare checks fault/core priorities and enables, CCR alignment/thread rules, DebugMonitor controls, the exact enabled IRQ bitmap, empty active banks and listed IPRs; Prepared checks the policy again before arm. The fixture exercises 17 supported invalid states and two post-prepare changes, preserving real pending requests and configuration on rejection. These are checks within one boot-pending execution, not 19 new CPU processes. All earlier receipts remain mandatory. The source manifest includes production protected_startup, its QEMU fixture/selector and the capacity stimuli/observer.

The current QEMU binary retains raw SysTick=0xFE/PendSV=0xFF, so this fixture explicitly configures/readbacks F411's effective 0xF0/0xF0 before full-policy checks. It cannot set DEMCR.MON_EN: the unsupported stimulus is printed as UNSUPPORTED_INTERRUPT_POLICY and execution metadata is `interrupt_policy_debug_monitor=unsupported-required-F411`. The runner requires exactly 17 rejections plus that marker when unsupported, or 18 with no unsupported marker on a capable model; it never counts the missing stimulus as passed. Host predicate coverage is separate; F411 remains required. This is an interrupt-model limitation, not a software fallback for MPU. Fatal late-arm behavior and actual active/nested IRQs still need their own CPU/hardware cases.

- `core`: configuration rejection, nonprivileged execution, bounded copy, invalid address/operation/permission, forged startup SVC, blocking timeout/grants, S0/S16/FPSCR context preservation.
- The current `core` also checks boot-only immutable policy installation, forged typed handles, per-task wait/give rights, distinct signal objects and rejection without consuming an existing token. Other declared policy object kinds are not implemented device services.
- The fixture now creates five typed boot images using the real Sender/command/health/RX/TX state layouts. All five run unprivileged, check independent zero initialization, perform private writes and retain state across switches. `MPU_IMAGE` lines record ARM state sizes and stack budgets. These are acceptance entries, not the production APP loops or its final priorities.
- Boot image tests reject a bad last priority, overlapping/out-of-USER arenas, insufficient slots and repeat initialization. The fixture uses the production combined boot transaction for images, grants and channel bindings. Ten rejection cases include trusted/missing principals, bad/duplicate/missing channel bindings, byte/slot budgets, identity mismatch and a bad last image. Each leaves arena sentinels, task counts and Idle state unchanged; a subsequent valid transaction succeeds. Five TaskCreate callbacks verify all tasks and the installed policy are already visible. Standalone compatibility image/service APIs remain separate transactions.
- `core` runs 10,000 signal handshakes through typed Poll/finite/Forever wrappers, including at least 10,000 real blocking completions and 20,000 context switches in the stress interval. It verifies no pending records remain. `MPU_WAIT_STATS` records completion counts, table bytes and switches; the counts are not a microsecond performance result or a full IRQ-deadline-race test. SysTick checks that the raw task gate rejects Handler callers without issuing nested SVC.
- The typed clock/signal wrappers now use ABI v1 (R0 status, R1 value). Core checks independent clock grants, full-width scalar returns including former error sentinels, copied Flash/arena requests, bad versions/types/handles/lengths/addresses, live-frame overlap, malformed wait modes and token preservation. A reserved ProbeScalar operation is test-only, not an APP service. Trusted boot and SysTick callers are rejected by the v1 wrapper before SVC; original raw operations remain probe-only adapters.
- Core also exercises the production copied-queue SVCs: 192-byte payloads, eight-entry FIFO/full rejection, source overwrite, separate channels, receive direction denial, oversized payload rejection, Flash output rejection, immediate and blocked short-buffer preservation, a timed-out send that must never arrive, and a blocked send that resumes after one dequeue. Real LineAssembler and parse_command code run in separate RX/command domains.
- Queue payload/output spans reject null, kernel, peer, MMIO, guard, arena-end crossings and integer wrap. Inline SVC fixtures form PSP-8 at the instruction and verify both send and receive reject the live exception frame without consuming the queued message. Flash input, untouched output tails and zero-payload messages also run on the real MPU path. This is representative production span coverage, not the complete malicious-frame/ABI matrix or hardware deadline-race acceptance.
- RX assembly temporaries use short-lived helper frames so debug mode fits the unchanged 2016-byte usable RX stack. Message fixtures finish before the 10,000 signal handshakes; the original pending=0 stress assertion remains. Final wait statistics include Failed for a blocked short receive, with started=granted+timed_out+cancelled+failed+pending. The runner rejects line-level FAIL markers, not the benign counter name `failed`.
- Six deadline cases run fixed queue I/O in the real SysTick, not a software clock: receive/send at D-1, D, D+1. At D the record must still be present before ordinary expiry scanning, but must not consume a message or commit a send. The IRQ paths reuse the SVC publish/consume helpers. No TICKS injection or user callback is used.
- A higher-priority unprivileged fixture thread runs until D+5. A fixed trusted ContextSwitch observer records the first actual PendSV selection of the caller after blocking and rejects premature selection; the row's `resumed` field is not a timestamp collected only after cleanup. Fixture priorities and trace registration are restored afterward; no Handler busy wait or production scheduling-policy change is introduced.
- `MPU_IRQ_DEADLINE` rows 0-2 are receives, 3-5 sends; each group uses offsets -1/0/+1. `observed` is the later final assertion time. `MPU_IRQ_SUMMARY` requires completed=6, duplicate_rejected=6, old_during_new_rejected=5; the latter five attempts occur in SysTick while the new wait is active. These are six deterministic IRQ cases, not 10,000 IRQ races, real UART interrupts, hardware tick wrap or F411 acceptance.
- `kernel`: access to kernel RAM faults.
- `cross-domain`: access to another task arena faults.
- `peripheral`: direct MMIO access faults.
- `guard`: stack guard access faults.
- `execute`: executing arena data faults.
- `stale-region`: the source remains blocked on a signal while the next task attempts the old arena access. This avoids assuming a one-tick sleep guarantees another task ran; the MMFAR/DACCVIOL assertion is unchanged.
- `rpc`: typed unprivileged server and two clients use production RpcSubmit/Accept/Reply/Wait and the shared wait table. Checks include 192-byte copies, Busy on a second outstanding call, Poll NotReady preserving the call, denied generic mailbox receive/forged reply, independent per-client replies, short-buffer preservation/retry, post-submit OutcomeUnknown, stale/duplicate replies, full eight-entry request queue, pre-submit timeout without late enqueue and blocking submission recovery.
- The RPC fixture also rejects five invalid boot bindings before publishing tasks, verifies arena sentinels/task counts and then installs a valid binding. A server-side count query must equal 17 accepted requests, including committed requests whose clients stopped waiting, excluding Busy/full/expired submissions. This is transport accounting, not exactly-once application effects. `MPU_RPC_STATS` records saturating stale-reply rejections; wait statistics must conserve terminal/pending counts. Core prints zero RPC rejections because its policy does not install RPC.
- `sender`: the unprivileged Sender domain executes `cnc_rpc::dispatch` and the same `cnc_engine` used by the trusted legacy sender_task. Production RPC SVCs carry LOAD, START/reset/banner, ACK, PAUSE/RESUME, error, ABORT/hold/reset/banner, CLEAR and coherent snapshot operations. The command client cannot directly touch Sender state.
- The Sender fixture delays SetTransport before dispatch and BeginLoad after dispatch. Each client's finite reply wait times out; subsequent snapshots confirm the committed effect without retrying the operation. Two stale replies must be rejected. ABORT followed by a banner remains Idle with an intact job and no inflight lines. The fixture's bounded test I/O validates emitted line bytes and bridge sequence, not UART registers or the PC Fake Bridge serial workflow.
- `uart`: four invalid device bindings are rejected before arena/task publication. The original unprivileged 64-byte read, full 1024-byte TX, no-progress drain, expired write, copied 512-byte write, late RX, permissions/spans and four-wait checks remain. Twelve further phases cover UartRead/UartWrite/UartWaitRx/UartWaitTx at D-1/D/D+1 through production SVC/wait/driver-completion paths. A trusted priority-zero test task delays the client until D+5, so a pre-deadline success must remain successful despite late dispatch. A read-only trace checks a complete aligned basic frame and actual registration/delivery/selection ticks; real SysTick injects bytes or frees 64 TX bytes before ordinary expiry scanning. D must still have one pending record before the completion path rejects it; D+1 has already timed out. RX timeouts leave output unchanged and data for a subsequent Poll; readiness does not consume RX data. Expired writes never submit and a distinct new Poll write succeeds. Twelve duplicate IRQ calls consume nothing twice. Final totals are started=16/granted=6/timed_out=10/pending=0, 7692 transmitted bytes and exact checksum (original data, six new TX fills, one EDGE, two NEXT; no expired EDGE). The twelve UART_DEADLINE_RESULT rows and one summary occur within one execution/ELF, not twelve additional processes. The trusted 2 KiB stack/blocker and fixed CNC control bytes exist only in this diagnostic fixture, not the normal five-worker authorization. No TICKS writes, user callbacks or hardware-UART emulation claims are involved; extended frames, CPU tick wrap, multiwaiter ordering and F411 are separate requirements.
- `rpc-deadline`: two protected transport actors plus a fixed trusted blocker use the actual production request/reply path, with their own diagnostic-only grants and original arenas. Six sequential calls pair D-1/D/D+1 reply boundaries with three fresh recovery calls. Real SysTick wakes the server Thread at the reply tick; the blocker delays the client until D+5. At the sole D boundary, the QEMU-only forwarding wrapper deliberately defers one periodic expiry pass, so the real RpcReply SVC sees a still-pending expired wait and must perform its own arbitration. The exact defer tick is mandatory in the log and metadata. No TICKS write or Handler-issued RPC reply substitutes for the Thread SVC. Aligned complete basic frames and own-arena request bytes are checked, then parsed with production Request::decode. D-1 returns its original payload despite late selection; D and D+1 deliver OutcomeUnknown with the original ID and reject the server as StaleRequest. Every recovery first sends a longer old-ID reply while the new wait is pending: it must leave that wait and all 200 output bytes unchanged, then deliver the shorter correct new reply. Duplicate replies and subsequent old-ID polls also fail without tail writes. Six accepts advance the server's private counter once each; no old business request is replayed. The runner requires six canonical RPC_REPLY_DEADLINE_RESULT rows and exactly one summary/defer marker, 12 started/10 granted/2 timed_out/0 pending and 11 actual stale replies. These are six phases in one process, not six additional executions. The test neither alters normal APP grants/100-ms deadlines nor establishes complete RPC parameter/frame/multi-client/wrap or F411 coverage; it is QEMU-only, not a build_board/run_mpu_hil MpuCase.
- UART direction/wait rights, lengths, zero space, kernel output and the future PendSV software prefix are rejected; zero writes and readiness polls remain defined. The I/O adapter uses production RingBuf exact-write/drain-to-sink logic, but is not the F411 register adapter. Its fixed observer/stimulus is absent from native firmware, and CPU permissions are not emulated in software.
- `output`: real Command/TX domains use production task-side formatting/ServiceTx and SVCs. Three invalid Log bindings fail before publication. Independent 512 B x 8 channels verify counted diagnostic drop versus reliable backpressure, rejected calls with unchanged counters, short-buffer preservation, blocked raw receives and no 520 B task-stack packet. Twenty retries on a full UART retain the same private record; SysTick transmission starts only after a real TX-ready wait exists. The bulk sequence has 9 reliable and 8 diagnostic records, with a diagnostic after the first 8 reliable commits; the final UART checksum excludes no accepted bulk record. Two later formatted records verify blocked raw delivery, not physical transmission.
- The output fixture keeps the frozen 2016-byte usable TX stack. Debug assertions use short-lived helper frames rather than enlarging the stack or disabling its guard. It does not migrate the normal APP, CNC STAT formatting, watchdog or F411 driver. Wait/queue counters and independent original cases must still pass.
- `health`: real Command/Health domains use production HealthSpec, monitor, diagnostics and fixed SVCs. Five bad boot configurations fail before arena/task/heartbeat/watchdog publication. Backend checks require exactly three valid LED calls, two PWM calls, one watchdog start and two feeds; malformed/unauthorized controls cannot reach it. A stale command heartbeat blocks an authorized manager feed, a forged foreign heartbeat does not repair it, and the command task's own later heartbeat permits the second feed. Task/list/trace/health snapshots contain copied values, not kernel pointers; Idle is listed but is not an APP creation trace.
- Health uses a 16,000-cycle SysTick reload instead of the other fixtures' 1,600,000, so the real 1001-tick freshness test remains practical. It never sets TICKS, and the backend does not emulate watchdog countdown/reset; this is not a physical timing result. A Thread-mode panic reports only its source line through fixed PROBE_RESULT, avoiding direct unprivileged semihosting access to kernel data; Handler panics retain the trusted diagnostic path. Normal firmware has neither fixture nor this test panic handler.
- The health fixture now creates/deletes two trusted diagnostic tasks in the same slot and stack before APP boot. Each record is unknown after creation, matches a real legacy scan after sampling, and disappears on deletion; the two later APP creates make four creation traces, still excluding Idle. Health boot primes the actual sampler before heartbeat/watchdog startup. Protected snapshots are cache-only; independent instrumentation requires the legacy full-scan count to remain exactly two across all service queries.
- StackSample calls each report at most 32 actual volatile loads. A controlled marker in the command task's own usable stack lowers its observed free prefix to 16 words; restoring the sentinel must not increase the cached minimum. This tests sampling and ownership, not real stack peak consumption. Progress/timestamps describe a multi-call observation, not an instantaneous full-stack measurement. No software permission model replaces MPU.
- `rx-stats`: real RX/Command/Health domains use production task-side RX-statistics protocol/adapter and RPC SVCs. One post-submit reply timeout is followed by an abandoned server reply, then a valid request. While Command retains a cached reply, Health consumes its own newer snapshot first. Short output preserves the mailbox, Poll NotReady retains the ID, malformed requests return explicit business rejection, and a copied bad request stays bad after the source buffer is actually rewritten and observed through SVC. Controlled private counters, not real UART input, produce the samples. The server completes nine requests, then parks with no pending wait; exactly one stale reply and one timeout are required. It uses the usual 1,600,000-cycle reload, not the health fixture's faster tick, and is not the normal health/RX service loop or a performance result.
- `health-worker`: the production run loop/ServiceIo execute in the Health domain with Command/RX/TX fixture peers. The real log channel is initially full and later drained; observed reports drive one RX-service pause/timeout/resume. Original health fields, queue briefs, staged health/trace/task diagnostics and known/fresh sampling must be observed. A later stale command heartbeat stops driver feed while the health loop continues. Every service uses the real SVC/MPU path; final backend checks require one watchdog start, more than ten feeds and zero legacy full-stack scans. The 80,000-cycle real SysTick reload and call-count-only watchdog are not F411 timing/reset emulation. Controlled canary mutation and RX counts are not actual stack peaks or physical UART input; the other three peers are not normal APP loops.
- `tx-worker`: production TX run/ServiceIo and CNC STAT formatter, actual Sender business RPC and controlled sink. Exact 1780-byte output validates retained 512 B record after a readiness timeout, 8:1 order, unchanged copied snapshot after CLEAR and no interleaved diagnostic within the three CNC lines. A second phase only acknowledges after the actual diagnostic-channel wait, then sends late diagnostic/reliable data. Quiet operation beyond 1000 ticks must retain a fresh TX heartbeat. Final pending=1 is specifically the finite reliable receive for pid 4, not a leaked completion; global counters still conserve. A QEMU-only 4096 B capture does not add a production pool. Real 80,000-cycle SysTick/MPU, explicit disabled watchdog and test UART are not physical timing or normal five-task APP acceptance.

- `sender-worker`: actual production Sender/TX run/ServiceIo and fixed CNC UART peer. A gated startup proves post-submit reply timeout does not cancel BeginLoad or repeat business after StaleRequest. Real reset/banner, two raw lines and ACKs complete; then a full reliable queue prevents Bridge accounting until TX is released. Exact 144 B output covers initial filler, numbered lines, Pause/Resume and Abort/reset; the final banner leaves Idle, not automatic retransmission. Real IRQ observes the diagnostic-channel idle wait after the reliable burst. Final bounded sampling may outlast that finite wait, so pending can be zero or one; if one, a trusted observer requires the actual eligible pid3/slot1 wait, not arbitrary residue. The fixture is not normal RX/command or a PC serial bridge; watchdog is disabled and 80,000-cycle SysTick is not a product timing measurement.

- `rx-worker`: production RX run/ServiceIo, complete 192 B command copies, 193 B drop/recovery, full eight-slot queue, damaged partial line, and two actual line-drop logs. Statistics are derived by RX, not set by the fixture. During continuous input two unprivileged clients each read eight snapshots (2/2), with independent reply slots; an initially abandoned request produces exactly one stale reply and does not block subsequent work. UART bytes/errors/control are fixed test I/O. The ordinary 1,600,000-cycle SysTick, disabled watchdog and bounded input do not validate physical UART timing, normal command/health loops or full APP progress.

- `command-worker`: five production run/ServiceIo loops using the shared production register/config/entry modules, original arenas/priorities, 12 objects and both RPC services. A separate trusted task occupies slot 1 first; APP identities must become 2/3/4/5/6, health members=124 and TASK mask=127. It calls production register and all five entries directly, with zero prototype permissions and no command wrapper. A trusted prepared-start token validates the stopped clock before publishing resources; only the first bootstrap SVC enables it. A fixed 128-byte MSP-floor canary is checked after assembly and at final verification; this is not a hardware guard or complete stack bound. A fixed serial peer exercises PING/ECHO, LED/PWM and invalid commands, LOAD/Bridge two-line streaming and automatic raw replies, coherent CNC STAT, full STAT/TASK and real health reports. Control/watchdog backends only count calls. Final observation requires fresh heartbeats, positive stack margin above the warning threshold, no legacy full-stack scan and exactly two eligible idle queue waits (command receive and TX receive); normal active waits are not leaks. It uses 160,000-cycle SysTick and a watchdog backend without a hardware countdown/reset, not physical timing or PC serial Fake Bridge. APP raw lines and receipts are preserved in stdout.

- `boot-pending`: the same five production tasks plus actual startup rejection checks (PRIGROUP/priority, masks, running clock, zero reload, duplicate prepare, ISR and running PSP sources). The fixture sets real SysTick and PendSV pending bits while prepared; tick and switch counts must stay zero. After the bootstrap, the first PendSV must retain the original initial PSP and trampoline PC and no new scheduler PendSV request may have occurred; this is not a late task-block or slice-expiry substitute. The first SysTick, first switch and runtime rejection are all required (seen=7, rejections=10). Initial switch tick is observed, not forced to 0/1. Drop/cancel is tested without pending PendSV; abort with pending PendSV is fail-stop, not an unmask/recovery promise. No test writes TICKS or simulates CPU protection.

The build selects observers by the validated `cortexos_case` value, including the individual service and worker fixtures; mutually exclusive observers are not linked into the same debug ELF. This avoids combined-fixture Flash overflow without increasing the original 512 KiB Flash/RAM mapping, optimizing away debug, removing service checks or skipping cases. Group/row counts are defined above; an unsupported case is a build error.

`protected-startup` directly includes and calls the production protected_startup::run/initialize, not a second register/start implementation. The QEMU facade forwards initialization to the real scheduler/timer/monitor and MPU/SVC/start paths; fixed observers inspect stages without supplying fake kernel results. Only BoardContext/device I/O and the diagnostic exit sink are adapters. The board proves an eight-bit IPR readback, declares that actual QEMU policy with the same two IRQ numbers, and leaves the production FE/FF core configuration untouched. This differs deliberately from F411's four-bit policy; metadata says `QEMU-priority8-test-io-not-F411`. The reported 160 MHz clock value supplies a 160,000-cycle logical tick, not a measured board frequency or performance result.

The original seven canonical trusted-boot selectors cover normal and pending handoff successes plus core already taken, invalid clock, mismatched interrupt policy, missing App UART and missing LED failures. Both successes have only Idle plus APP pids 1-5, members=62 and TASK mask=63, no reserved actor or prototype/FPU grant. They retain the original 16-step protocol, two-line bridge/replies, full STAT/TASK, software reset reason, health/heartbeat/stack checks and two eligible idle waits. The pending row observes the first real PendSV's initial PSP/PC/R0 with no new scheduler request. Both rows use the existing five-image/basic-frame observer outside the active register frame.

Negative rows must enter a panic originating in the actual production startup file at the expected stage; mismatched errors or observer panics fail. Before the observer exits QEMU, it checks all 14,336 arena words unchanged, no APP TCB/ready publication or service policy, claims/waits/control/watchdog effects, traces or ticks. Prepared-stage failures retain BASEPRI=0xFE rather than pretending an ARM panic unwinds. This tests these startup stop boundaries, not rollback of already configured hardware, a ten-second halt, physical watchdog reset, damaged fault stacks or all failure modes. The runner distinguishes success/rejection receipts, model and identities, including duplicate/conflicting receipts; parameter rows are distinct processes, not new APP modes. The native APP guard and F411 acceptance remain required.

`boot-pending` additionally observes the five actual production images after register returns. Test-only code checks typed entry/trampoline/initializer, initialized header/state, TCB and all 18 basic-frame words; the first pending handoff retains PC and R0, and all five header byte snapshots must remain unchanged. The runner validates five unique BOOT_IMAGE_BINDING rows against the fixed role/pid/arena/priority/header/state/SP layout and the BOOT_BINDING_RESULT marker. Forty negative controls change expectations or metadata/frame copies, never the live tasks, and are not kernel rejection tests. These checks do not grant callback registration, make own-arena headers read-only, or prove normal BSP/complete stack budgets. The observer remains outside register's active frame after a preserved debug canary failure; no MSP enlargement or assertion removal is used. Raw ELF/DWARF identity receipts and scope are in [report 41](../../docs/dev/MPU_NATIVE_VALIDATION.md#41-五镜像初始化绑定与首交接观察-2026-10-24).

- `fp-context`: naked task entries capture S0-S31/FPSCR before a Rust prologue. One sees a nonzero trusted boot bank, another waits through a real trusted SysTick FP clobber before its first capture. Both statically authorized tasks must see a zero initial bank, CONTROL=7 and retain distinct complete patterns across at least 64 blocking SVC/PendSV rounds. A third unprivileged basic-frame task remains CONTROL=3 and also progresses. This tests initialized eager FP contexts, not every alignment, nested IRQ, integer pattern or F411 case.
- `fp-denied`: an unauthorized first task executes an actual FP register-store instruction; CFSR must be exactly NOCP (0x80000), CP10/CP11 privileged-only (0x500000), with the correct protected task and no completed initial capture.
- `fp-revoked`: an authorized task first completes a clean legal capture, then the next, unauthorized task faults on FP access. The same NOCP/CPACR checks and predecessor receipt prove the user grant did not survive the switch. UsageFault currently escalates to HardFault in this fixture; this is not a MemManage address fault.

Protected FPU access is an explicit Domain::FPU capability, not a PROBE or service grant. The legacy high/low acceptance actors contain FP inline assembly and unconditional compiler-generated VPUSH prologues, so their memory-fault cases also receive this capability to reach the intended stimulus. The five production APP domains still have zero prototype/FPU permissions. See [FP context v1](../../docs/dev/FPU_CONTEXT_v1.md).

Each case must exit successfully with its own `PASS MPU` marker and no panic/failure marker. Missing MPU capability is an error, not a skip. Data access fixtures require valid MMFAR plus DACCVIOL; execution requires IACCVIOL. The fixtures replace only the final diagnostic sink with semihosting and terminate QEMU after checking the recorded hardware fault. Product fault handlers instead halt.

`boot-rollback` uses production five-task registration and the original Manifest,
with APP identities2-6 after a trusted reserved task. Original cases0-6 retain
unready UARTs, incomplete health membership, missing/repeated watchdog and
missing LED/PWM bindings. Cases7-13 add invalid Log geometry, absent last channel,
wrong channel type, invalid last RPC server, duplicate last UART port, the exact
normal byte pool plus8 bytes, and missing HealthSpec. Only12 returns
ResourceCapacity; the other new cases return InvalidResource. All fourteen
unique BOOT_ROLLBACK rows must leave14336 arena words, unpublished TCB/ready/
timeout state, policy/claims/waits/cache, controls/watchdog and stopped clock
unchanged. Restoring inputs must allow one full commit and the original real
worker protocol/health. BOOT_PREFLIGHT_RESOURCE independently binds each new
case/error, not just the aggregate commit count.

BOOT_PREFLIGHT_NO_MPU checks a five-image preview before MPU initialization;
BOOT_PREFLIGHT_RUNNING checks AlreadyStarted from the real trusted task1 with
no trace/wait/resource change. It uses a zero-image preview so no large policy
is constructed on its fixed256-word stack. The final coordinator receipt must
show more than64 free words under the unchanged warning threshold. The first
formally passing sample with a stack warning is retained, not accepted as the
final baseline. These tests do not prove physical UART/GPIO/PWM/IWDG or rollback
of physical initialization/fatal commit failures. APP budgets are unchanged;
the original LED counterexample remains in report42.

`domain-matrix` runs all five F411 domain indices (Sender/Command/Health/RX/TX) against each other domain, with a read and a write per directed pair. The runner supplies a canonical selector through trusted boot semihosting and starts a separate QEMU process for each of forty rows. All five tasks/arenas are present, with zero PROBE/FPU permissions; the selected source has fixture priority 0 and the other four priority 6. These are CPU access actors, not the five normal business workers or their production priorities.

The naked source entry first writes/reads its own arena marker and records CONTROL/current SP, then performs one direct LDR or STR at target arena + 0x100. Unexpected success or bad own readback reaches UDF, not a success marker. The trusted fault sink requires the actual source pid/domain, all five configured identities, CONTROL=3, legal stack, own marker, untouched other markers, MemManage/CFSR=0x82, exact MMFAR and the precise LDR/STR PC label. It validates the fault stack before reading PC. The old mapping-revocation, guard/XN/kernel/peripheral and all other cases remain separate; this matrix does not prove normal APP ownership, full offset coverage or hardware acceptance.

Result rows retain `case`, add unique `id` and nullable `parameters`; matrix parameters contain index/source/target/access. Raw logs use `domain-matrix-<index>-qemu.*.log`; each row records its command and the shared immutable ELF hash. Count case groups, executions and distinct ELFs separately. Missing semihosting selector support or MPU is a failure, with no software permission fallback. The bounded command-line contract follows [Arm SYS_GET_CMDLINE](https://github.com/ARM-software/abi-aa/blob/main/semihosting/semihosting.rst); selectors are read in trusted boot only. Arguments and the default privileged-only semihosting policy are described in [QEMU invocation](https://www.qemu.org/docs/master/system/invocation.html).

`runs/qemu-mpu/<timestamp-id>/` contains raw logs, command/configuration metadata, source SHA-256 values and a separate ELF/SHA-256 per case. Changed sources during the suite invalidate the result. Intermediate Cargo output is under `runs/qemu-mpu-build/` and is not the immutable acceptance artifact.

The logical SysTick interval in this firmware is not a product millisecond performance measurement. Passing this suite does not validate full APP migration, every timeout race, all FP register patterns, DMA isolation, or F411 hardware behavior. See [architecture/status](../../docs/dev/MPU_NATIVE_ARCHITECTURE.md).

Wire details and current supported operations: [SVC ABI v1](../../docs/dev/MPU_SYSCALL_ABI_v1.md). The fixed request is at most 20 bytes; payloads are independently checked and copied. RPC request/reply output headers are 12/8 bytes and payloads at most 192 bytes. Passing the fixture does not complete Sender business RPC, normal APP, UART/log services or F411 acceptance; the exact reply-deadline IRQ matrix remains separate work.

The original `protected-startup` family retains selectors0-23: two successes/five early stops (0-6), nine late commit failures (7-15), capacity (16-18/22), bridge control (19), slow TX (20) and fairness (21/23). Selector24 is the separate joint-load family described below. Late cases change PRIMASK, FAULTMASK, BASEPRI, SVC priority, SysTick counter/interrupt/reload/source or an extra enabled IRQ after actual registration. They first check the read-only final-start error without repair, then invoke the real scheduler/arm and require a production architecture panic before scheduler-start publication. All five tasks/services and one watchdog start already exist: late stops are not rollback. Their receipt requires pending preservation, unchanged configuration/headers, zero ticks/switches/feeds and no protocol output. Early rejection still requires untouched arenas/no publication. Original selectors share one ELF. The QEMU eight-bit/test-I/O model and F411 gaps remain explicit. See [final commit contract](../../docs/dev/FIRST_TASK_BOOT_v1.md#11-最终提交的来源掩码与时钟快照).

Selectors 16/17 first run a serial-only capacity prelude through the unchanged production five workers and grants. The line case stores 128 distinct eight-byte lines (1024 bytes); the byte case stores 68 distinct 120-byte lines plus one 32-byte line (8192 bytes, 69 lines). A one-byte extra line must return ERR job_full, and a copied snapshot must retain all original lines with zero sent/acked. Each accepted line is then checked byte-for-byte and in sequence on CNCOUT, ACKed through the command/RPC path, and a final snapshot must report all sent/acked with no inflight/error state. The original 16-step protocol, two-line bridge, STAT/TASK, health and quiet-wait checks run afterward. The bridge sequence is retained across jobs, not reset to fit the observer. The canonical CAPACITY_RESULT contract is extended to selector 18 below. This is test-I/O integration, not a physical PC Fake Bridge, sustained-load or stack-peak certificate.

Capacity LOAD LINE replies may legally be OutcomeUnknown. The serial peer then sends a read-only CNC STAT query, requires the expected increment by exactly one line with no streaming/inflight effects, and continues without resubmitting that LOAD LINE. A read-only snapshot may itself return OutcomeUnknown before any snapshot output; at most eight such retries are allowed across the prelude. Unexpected errors, partial snapshots and inconclusive effects still fail. CAPACITY_RESULT reports equal unknown/confirmed LOAD counts and exactly N+1 observed LOAD LINE submissions (including the rejected extra line), guarding against blind replay; only selectors 16/17/18/22 may emit this marker.

Raw Bridge ACKs first execute a Snapshot (business opcode 12), then InjectResponse (11). An unknown result does not identify which step failed. A later successful CNC STAT from the same client crosses the same FIFO and single Sender worker after the earlier operation: the peer permits either exactly one committed ACK, with no replay, or no increment, followed by an explicit CNC RX ok only after that confirmation. Skipped/duplicate counts fail. CAPACITY_ACK_RESULT requires every unknown ACK to be resolved, no outstanding confirmation, and exactly N+1 accepted InjectResponse submissions (N ACKs and the final Idle response). This is a scoped peer protocol, not automatic production retry or a general multi-client deduplication service.

Selector 22 deterministically delays the first eligible accepted Snapshot and then InjectResponse by 110 ticks before unchanged business execution. Both real 100-tick waits must deliver OutcomeUnknown at their original deadlines and reject the later replies as StaleRequest. The first branch must confirm no ACK effect and replay only afterward; the second must confirm the existing effect without replay. Two unique RPC_ACK_DEADLINE receipts require distinct IDs, complete timelines, opcodes 12/11, actual wait registration, acceptance before the deadline, exact timeout delivery and later resumption. Snapshot's accepted payload length is zero; its nonzero ID and validated request header, not a positive payload length, establish acceptance. Neither case changes production SVC code, priorities, capacities or deadlines.

Selector 18 uses a fixed trusted test stimulus after the first real RpcAccept/copy: the current Sender sleeps 110 ticks before its unchanged worker executes the request. Priorities, grants, payloads and the real 100-tick reply deadline are unchanged. The trace must show acceptance before the deadline, OutcomeUnknown delivery exactly at it, a later StaleRequest reply, one query recovering the committed line and no replay. It must still complete the full 128-line job and original regression. RPC_DEADLINE_RESULT is mandatory only for 18; it is a deterministic contract/capture check, not attribution of the earlier uninstrumented failure.

The startup-only SVC wrapper always calls the unchanged production dispatcher. Its observer range-checks basic frames and copied request spans before reading, keeps a bounded RAM timeline for LOAD LINE, and uses existing TaskBlock/TaskUnblock/ContextSwitch hooks. No task writes privileged trace RAM, no service accepts user callbacks, and no UART timing line is printed inside these observation points. RPC_TIMING is emitted on completion or panic, freezes the first unknown-result request, and records submit/wait/registration/accept/reply/delivery/selection/continuation with UINT32_MAX for unknown fields. Accept-return and reply-entry bound business execution; they are not exact timestamps inside Engine. Instrumentation changes QEMU timing/stack costs and is not part of native firmware or a native resource/performance certificate.

Selector 19 loads 32 distinct 64-byte lines through the same production startup/workers/grants. The GRBL window fits one line but not two. The peer pauses after line 1, ACKs it while held, then checks two unchanged Hold snapshots at least 500 logical ticks apart with a now-free window; all five heartbeat timestamps must advance and health feeds must increase. Resume must emit the next line in order; after ACK 2 and line 3, ABORT emits hold/reset control records in the expected sequence. Two injected Hold statuses precede the reset observation, which must occur before the 1000-tick fallback measured from command submission. The aborting snapshot retains the third inflight line; a banner clears runtime to Idle while retaining the job. Two Idle snapshots and a further 500-tick no-stream interval reject automatic continuation. All emitted G-code is checked byte-for-byte, and the original protocol/health regression follows. LOAD LINE unknown results use read-only confirmation without replay. BRIDGE_CONTROL_RESULT is required exactly once only for 19. No private JOB access, priority changes, extra grants, controller motion, physical reset or physical stop verification is involved.

Selector 20 sends sixteen unique ECHO commands, paced by empty test RX rings, while leaving UART output undrained. Each reply is 176 payload bytes plus CRLF: five fit the 1024-byte UART, one can be staged by TX, and eight can occupy the reliable queue, so the input exceeds output capacity without needing to overflow the command queue. A trusted read-only TaskBlock observer validates the non-FP task's complete integer frame on its own stack during SVC and identifies Command QueueSend/OUT and TX UartWaitTx/APP. No task receives extra grants or a callback. With both blocking paths observed and a real TX-ready wait present, a further 500 logical ticks must leave UART occupancy unchanged while all five heartbeat timestamps and health feed counts advance; both finite wait paths must block again. Resuming the usual 64-byte-per-tick test sink requires all sixteen payloads, order and CRLF exactly once (2816 payload / 2848 wire bytes), then quiet waits and the original protocol/health regression. Late numbered duplicates fail even after the prelude. SLOW_TX_RESULT is required exactly once only for 20. This does not exhaust the diagnostic pool or establish sustained Sender business progress, physical throughput, worst-case stacks or hardware watchdog behavior.

Selectors 21/23 first load eight distinct 64-byte lines for the CNC UART transport, wait for a normal health report to leave a fresh bounded window, and start without reset. They fill APP output through sixteen real ECHO commands, then send twelve 193-byte invalid lines plus LF. Real RX LogSubmit SVC results must accept eight diagnostics and reject four; only the checked basic return frame is observed, not private RX state. The APP sink remains stopped for 500 logical ticks while a fixed CNC peer validates complete raw lines and ACKs them: pre-start status queries are drained before START, and the pre-window CNC TX count must be 65-127 bytes with no prior ACK, so it cannot already contain two complete 65-byte job lines. At least four job lines, all five heartbeat timestamps and health feeds must advance during the window. On resuming APP transmission, a fixed test-backend observer counts only successful whole-record UART commits. Its independent oracle rejects a ninth consecutive reliable commit while accepted diagnostics remain uncommitted; at least one full eight-record burst must occur. All sixteen ECHOs and eight diagnostic records must appear with exact CRLF. A copied CNC snapshot must show all eight job lines sent/ACKed/completed, followed by the original Bridge/protocol/health regression with exact line_drop=12 and cmd_drop=0. CNC polling is drained after the prelude too; the final CNC rings must be empty. OUTPUT_FAIRNESS_RESULT is required once for either selector. The observer and peer add no user grants or production callbacks. Submit acceptance/rejection is observed, not a separate read of the global diagnostic-drop counter. This bounded UART job is not physical serial, PC Fake Bridge, a throughput or worst-case-stack proof, or sustained-load acceptance.

For selectors 21/23, Logs completion need not imply that Sender has already queued its first line. The fixture retains APP output pressure and waits for that first full 65-byte CNC line before starting the unchanged 500-tick Hold window; it still rejects occupancy above 127 and requires at least four actual job lines during Hold. Selector 23 holds Sender immediately after its actual successful StartNoReset reply, releases it after Logs readiness, and requires FAIR_SENDER_GATE with initial_pending=0 and released=true. OUTPUT_FAIRNESS_RESULT is required once for either selector. This fixed trusted QEMU stimulus proves the asynchronous setup interleaving without adding task grants or weakening progress/fairness checks.

Optional StartupIndex selects unique indices 0-25 only when protected-startup is present; omission keeps the full 26-row group. The filter is recorded in result.json. A selected subset must not be reported as a full group or suite pass.

Selector24 runs the original sixteen-command/Fake Bridge/STAT/health baseline,
then10000 logical ticks of combined serial input, unique128-byte ECHO replies,
Sender snapshot RPCs,193-character invalid lines and periodic TX backpressure.
Each1000-tick window stops APP output for its first400 ticks; input has40-tick
slots and at most8 outstanding commands, without changing queues, grants,
priorities or deadlines. Each window must advance replies, actual Sender
RpcReply attempts, RX/TX bytes, heartbeats and successful watchdog feeds. Client
OutcomeUnknown and server StaleRequest are counted separately from successful
snapshots and reconciled without replay. Actual TX blocking, once-only ordered
replies, accepted/dropped diagnostics, exact injected RX bytes and final empty
queues/zero deferred copies/two eligible receive waits are required. Drain is
bounded to2000 additional ticks. This is not10000 completion races, physical
baud-rate/F411 timing, hardware watchdog or one-hour acceptance.

The runner automatically selects the QEMU-only joint-load feature for24/25 and
the original family for0-23, including mixed/out-of-order subsets. Each result
records the actual build arguments, ELF/hash and family. Both families keep the
same512KiB/64+8+56KiB map; the joint family omits unrelated capacity, Bridge,
slow-TX/fairness actors, not production workers, services or the original cases.
An incorrect runtime selector/family is rejected.
The aggregation initially overflowed debug Flash; that failure is retained, not
worked around by expanding memory. Report99 retains earlier window failures and
the subsequent debug stop on an unknown baseline ACK. Report100 adds bounded
read-only confirmation of committed baseline effects and successful ten-window
debug/release runs. Do not combine historical models into a current starvation
proof, extend deadlines, or infer physical performance from logical ticks.

Selector25 exercises the original baseline with nine actual side-effect requests
and the first read-only confirmation query. A fixed trusted handshake holds the
client after successful submit, then holds Sender after actual accept while
releasing the client to register its real wait. Sender is released at exactly
registration+110 ticks, not before. This removes the old implicit assumption
that an asynchronous accept always precedes the original deadline. The old
29-PASS/1-FAIL regression is retained. No Handler busy-waits, TICKS writes,
fabricated frame return, priority change or deadline extension is involved.
All ten distinct IDs must deliver OutcomeUnknown exactly at the unchanged100-tick
deadline and reject late replies as StaleRequest. Complete later same-client
snapshots must prove nine effects with exactly nine submissions and no replay;
one confirmation-query timeout is recovered by a bounded read-only retry.
BASELINE_ACK_DEADLINE is mandatory ten times only for25; submit<=accept<=register,
delivery=register+100 and reply>=register+110 are checked. BASELINE_ACK_SCHEDULE
requires ten client holds, ten server holds and ten actual releases only for25.
BASELINE_ACK_RPC is
mandatory only for24/25; their detailed observer is not linked into0-23.
BASELINE_ACK_RESULT is mandatory once for every successful startup selector,
and absent on rejected startup. Queries are bounded to eight retries; no-effect,
duplicate-effect, malformed or partial snapshots fail rather than count as
success. This fixed-job oracle is not a general deduplication/recovery service.
ACKs are serialized, with final Idle separate; the original two G-code lines,
STAT/TASK/health, quiet waits and capacities remain required. Other baseline
fixtures share this confirmation path without acquiring the startup observer.

`-Case fault-matrix` adds six fresh processes for a protected UsageFault, a guard-induced stacking error, trusted TASKS/production LOG_LOCK held faults, a clock-disabled USART2 and permanently busy test transport. It uses the real exception/MPU/minimal-record path and the actual production log.rs/IrqMutex/F411 bounded-poll implementation. Only transport readiness is replaced; the disabled-clock case additionally checks actual QEMU RCC and calls the raw production UART function. The RAM record must already be committed before the output attempt; invalid PC/address flags, held borrows, exact poll totals and no tick/feed progress are checked. Trusted actors are not called isolated APP tasks. The observer exits after diagnostics return, not after a ten-second product halt or physical watchdog reset. See [fault contract](../../docs/dev/FAULT_DIAGNOSTICS_v1.md); physical UART, full stack/WCET and F411 acceptance remain separate.

`-Case irq-context` adds four fresh processes with a real software-pended NVIC IRQ37 preempting production SysTick: basic/extended MSP frames with 0/4-byte alignment padding. Two explicit protected test actors verify all R4-R11, the authorized actor's S0-S31/FPSCR, CONTROL and denied PSP SVC0 across at least 64 IRQ/blocking SVC/PendSV rounds each. Active IRQ task calls and repeated startup preparation must fail without changing masks or pending bits. A forced pending SysTick exercises the initial frame before the first instruction; this frame is distinguished from runtime stack padding. The runner checks exact hardware-frame deltas, IPSR/IABR receipts, identities and progress. This is QEMU's checked eight-bit priority model, not physical USART or F411's four-bit policy. Hardware frames and the fixture's eight-byte manual handler prefix are not total MSP usage. See [IRQ contract](../../docs/dev/IRQ_CONTEXT_VALIDATION_v1.md).

The fixed fault encoder is included in the source manifest. The fault-matrix fixture compares every emitted byte against the original trusted format for its four successful transports and checks exact TXE/TC poll accounting. The reference formatter and capture storage belong only to the test observer, not to the native production fault root. Disabled and permanently busy transports still fail on the first fragment under the original shared budget.

`fault-matrix` now has eight selectors: the original six retain their indices, followed by trusted startup Thread/MSP and real IRQ37 Handler/MSP deep-stack faults. The original frame is `0x2001E0E0`, EXC_RETURN is F9/F1, and the diagnostic MSP must be above `0x2001F000` after the production fatal rebase. The original frame address/return and sentinel are checked, MSP PC stays unknown, and the Handler case retains the active IRQ. This is fatal discard, not exception recovery, destructors or guaranteed retention of old MSP frame contents. The production sink's byte-equivalence and shared-budget checks remain in all successful transports.

The configured complete default matrix is **37 groups, 148 executions and 38 ELFs**. Consult each result.json for the exact input manifest and subset actually executed. Report101 validates core, startup26 and three shared groups (30 executions) in both profiles, not the entire default suite. Ordinary protected APP, full exception/service matrices, stack peaks and F411 acceptance remain incomplete. Earlier31/103 full suites retain their original inputs and do not cover selectors24/25 or the later dedicated wrap/mode groups.

### UART CPU Tick Wrap

`uart-wrap` reuses the UART deadline actors and original 20-tick waits, with
twelve fresh processes: read/write/RX-ready/TX-ready, each at D-1/D/D+1. Every
process then performs a new same-kind finite D-1 wait. A one-time stopped-clock
seed of 4294967280 leaves setup allowance for TX fills; the first registration
must still precede wrap and its deadline must follow wrap. Real SysTick/IPSR,
contiguous increments, one Max-to-zero transition and final tick/count are
checked. The fixture bypasses the unrelated legacy prelude, not MPU or SVC.

Each wait must unblock exactly once and resume after D+5. A duplicate IRQ must
not complete it twice. Expired reads preserve their old output and leave the
late byte for a new Poll; readiness does not consume it. Expired writes never
put EDGE on the wire: a subsequent Poll writes NEXT. TX is checked byte for
byte across both phases, as well as by length/checksum (write2056 bytes,
TX-ready2048 bytes). Final rings, waits and kernel copies must be empty. Exact
START/two RESULT/CLOCK/SUMMARY rows and boot/runtime MSP boundary receipts are
required. This is four finite wait kinds, not all modes, address/frame cases,
physical UART timing or native stack-margin acceptance. No new production
service, grant, clock API or normal APP mode is introduced.

### Queue CPU Tick Wrap

`queue-wrap` has twelve fresh processes: QueueSend6, QueueReceive7,
QueueReceiveBytes22 and LogDrain20, each at D-1/D/D+1 followed by a new same-kind
finite D-1 wait. A stopped-clock seed4294967280 and actual SysTick audit are
used with the unchanged20-tick wait. Registration may equal the seed before
the first tick, but must precede wrap; the deadline must follow wrap. One D
background expiry scan is deferred, so a real peer SVC arbitrates expiry.

Two protected actors in original arenas use explicit diagnostic grants; the
peer is priority0, a static512-word trusted blocker priority1, measured task2.
These are not changes to normal APP priorities. The queue and log both retain
depth8/payload512; eight actual Poll sends with distinct3-byte payloads fill
the send queue. No message-bank insertion or reduced normal capacity is used.
The peer consumes exactly one filler or actually sends a new message through
QueueSend/LogSubmit, then blocks again. The measured task resumes no earlier
than D+5. Pending sends are copied and cleared at unique delivery. D/D+1 sends
never enter the queue; late received messages remain for a new Poll. Packet
headers/tags and raw/log payloads are checked separately, with untouched tails.

Each process checks two stale-ticket completions after delivery and the old
ticket against a new active wait, using the actual WaitTable rejection path
without synthesizing a completion or exposing a task cancellation API. Frames,
counts and storage remain unchanged. The actors drain and check every filler/
primary message in order; final queues, waits and copies are zero, and log
sent/received/drop counters are2/2/0. These are bounded payload wrap cases,
not full512-byte/mode/parameter/frame coverage. START/two RESULT/CLOCK/SUMMARY,
an exact D-only DEFER receipt and BOOT/RUNTIME MSP boundaries are mandatory.

### Signal and Scheduler Sleep Wrap

`wait-wrap` runs four fresh processes: SignalWait/Give at D-1/D/D+1, and a
separate ClockSleep20 path. Each performs a second same-kind20-tick operation.
The stopped-clock seed4294967280, actual SysTick audit, original arenas and
explicit peer0/blocker1/client2 roles are retained. A Signal object exists only
in the diagnostic signal configuration, never in the normal Manifest or the
sleep configuration. Both actors verify unprivileged CONTROL.

Signal D-1 grants once; D/D+1 deliver TimedOut at D and leave a late binary
token. The peer gives three times: later gives legitimately create/coalesce
one token, not another old completion and not an error. A single Poll consumes
it, the next Poll is empty, and no immediate call adds a wait record. Old-ticket
completion attempts after delivery and while the new wait is active must be
stale with unchanged frame/statistics/token/copies. D alone defers one periodic
expiry pass so actual peer SignalGive SVC must arbitrate the deadline.

Sleep uses production ClockSleep/SVC and the real scheduler timeout wheel,
not WAITS. TaskSleep registers a deadline; the observer checks Sleeping with
exactly one timeout membership at D-1, one TimeoutExpire exactly at D, then
Ready with one ready-list membership/no timeout at D+1. The blocker delays CPU
selection to D+5 or later. The saved successful return and second sleep must
remain correct; final measured-task timeout/ready-list memberships are zero.
The sleeping measured task is never manually unblocked and tick_at is never
called with synthetic time. Sleep must have zero WAITS starts/timeouts, not
two synthetic completions. Token/copies and all actual waits finish empty.

START/CLOCK/two operation-specific RESULT/SUMMARY rows, D-only DEFER and both
MSP boundaries are required. This closes these finite-wrap scenarios, not
all wait modes, parameters, padded/FP contexts, native margins or F411 timing.

### Normal Scalar Increment

The normal-abi process also checks eight operations1/2/8/16/23/24/27/28:
48 exact refusals (16 InvalidHandle,16 WrongType,10 InvalidArgument,6 Denied)
and14 legal recoveries. Handle/type and direction errors use request pointer1
to prove authorization before access. Rejection snapshots include all actual
heartbeat registrations/thresholds/timestamps. Positives inspect actual tick,
current-only heartbeat advancement and test LED/PWM state/call counts; final
controls are off/0 with3/3 calls, not physical output verification.

ClockSleep0 runs after the original queue/RPC/IO program. It must register
at least one tick, expire through the real timeout wheel and resume before
the final advancing heartbeat. The i32MAX-ms park is accepted and registered
at TICK_HZ1000; it is not waited to completion. Sleeping has_timeout remains
false while in_timeout_queue is true, as in the existing lifecycle contract.
Sleep does not add WAITS records: the process still finishes services at
11 started/6 granted/5 failed and zero pending/timeout/cancel.

Test-NormalScalarOutput requires exactly48 error rows,14 positive rows and
one sleep/heartbeat/summary row, with exact IDs/handles/status/detail and
deadline/selection/return relationships. Formal source inputs total152;
default groups/executions/ELFs remain37/148/38. The affected health and
health-worker groups must retain actual stale-feed suppression/revalidation.
The original200-tick guard and20-tick alias wait are unchanged. No claim of
latency improvement follows from changing observer lookup to a per-role cursor.

This increment does not discharge K04.3 legal adjacent output addresses or
supported extended/padded output frames. Normal FPU=false is not evidence
for those generic kernel obligations. Native resource acceptance, the normal
firmware mode and all required F411 measurements remain separate gates.

### Snapshot Context Edges

`snapshot-context` selects its own non-probe binary/feature. Four fresh CPU
processes cover basic/extended hardware frames with0/4 alignment padding.
Six immediate outputs (UART40,health52,trace36,task64,list32,StackSample32)
each use four actual R13-derived targets: two legal addresses exactly outside
the protected interval and two one-byte overlaps. The protected interval is
`[frame-104,frame+hardware+padding)`. Each profile executes96 actual SVCs.

The leaf assembly reserves96 bytes within the unchanged command-domain stack,
forms/fills targets without an intervening Rust call, and records restored
R4-R11/CONTROL plus all FP registers/FPSCR in floating contexts. Trusted checks
validate real frame/PC/EXC_RETURN/xPSR, output range/content/canaries and
non-result hardware words. Refusal bytes are compared after hardware stacking,
not incorrectly against the pre-exception initialization of overlapped bytes.
Only valid StackSample may change the target Idle cache; refusals preserve it.
Both boot/runtime8KiB MSP boundaries are required.

There are24 exact result rows per selector and one start/summary. The formal
parser independently checks selector/form/op/length, address equations,
hardware/padding/EXC_RETURN and status/value. Source inputs now total156.
This is a diagnostic task configuration, not normal APP authorization or an
FPU grant to the five normal workers. No build_board/run_mpu_hil value is added.
Only immediate fixed snapshots are covered; queue/RPC/UART-read/log output and
deferred saved-frame delivery remain explicit K04.3 obligations.

### Data Output Contexts

`data-context` selects its dedicated non-probe binary/feature and four fresh
CPU processes: basic/extended with0/4 actual padding. Two diagnostic actors
use original command/health arenas/stacks and priorities1/2. Normal grants and
five-task FPU permissions are unchanged. Main and peer exchange actual queue,
log and RPC data using Thread SVC; UART input is a trusted SysTick test-device
event followed by production uart_irq, not physical USART IRQ evidence.

Forms are packet receive11,raw queue3,raw log3,UART read3,RPC accept15,RPC reply
receive11 and LogInspect24. The first six each use four R13-relative targets
in both ready Poll and empty/deferred phases. LogInspect is immediate-only.
Thus52 calls/context and208/profile include104 legal/104 overlaps and48 actual
deferred grants. Lower blocked edges use For100, upper blocked edges Forever.
The legal protected interval and one-byte overlaps match snapshot-context.

TaskBlock records the actual PSP; TaskUnblock requires delivered bytes/result;
ContextSwitch checks the saved software frame at hardware-40/104 before return.
R4-R11,CONTROL,EXC_RETURN and upper FP words must match, and each caller records
its restored GPR/CONTROL/all FP registers/FPSCR. Full headers/IDs/opcodes/payloads
and unwritten Packet tails are checked in the actual user task as well.
Only legitimate PendSV prefix bytes may change an adjacent canary; those bytes
are checked as saved registers rather than incorrectly expected to remain0xCC.

Refusals preserve real queue statistics, waits/trace, signals/PendSV/copies,
UART counters and public RPC Call records. Test facades only forward production
methods and copy statistics/records, without cached kernel pointers. All queues,
RPC calls/mailboxes, signals/copies and waits finish empty. Current scenes have
24 actual service waits/grants per context, including preparation handshakes;
the12 specifically measured data blocks/deliveries/selections are separate.

The parser requires52 exact rows and one start/summary per context, independent
address/status/value formulas and completion-before-selection relationships.
BOOT/RUNTIME8KiB MSP boundaries are mandatory. The corrected fixture constructs
policy in a separate non-inlined function which returns before deep commit;
no MSP/arena/stack/guard budget is enlarged. The current formal input manifest
totals162, including the shared error-family definition below.

This family proves finite Granted output contexts. Report113 records its
original executed scope; report114 adds the separate failed-completion family
and reruns the shared Granted fixture. Neither family signs native resources,
the normal APP or F411 acceptance.

### Failed Data Output Contexts

`data-errors` uses the same dedicated binary, with `--no-default-features
--features data-errors`, and four canonical selectors. It shares the original
assembly, actors and fixed budgets; Packet appends a recovery counter at272,
total276 bytes, without moving any assembly field. Normal grants are unchanged.

Each context measures56 calls:24 BadAddress7,24 BufferTooSmall14,4 TimedOut8
and4 InvalidArgument6. Five forms7/22/20/10/12 offer capacities10/2/2/14/10
for3-byte payloads requiring11/3/3/15/11. Ready Poll and real deferred Failed
both preserve the output and queued data; full recovery then consumes once.
UART13 covers empty Poll and an actual For2 timeout. The peer sleeps4 ticks
before requesting trusted test-I/O injection; only a new receive takes the
late data. Empty Poll returns8 but does not increment the waiting-timeout count.
These WaitTable completions are not scheduler sleep-wheel TimeoutExpire events.
LogInspect21 capacities23/25 return14/24 and6/24 before address validation;
there is no invented blocking LogInspect path.

Per context,12 measured data waits comprise10 Failed and2 actual timeouts,
with24 full recoveries. Total service waits including handshake/recovery are
26 started,14 granted,10 failed,2 timed_out,0 cancelled/pending. Production
delivery precedes selection; saved frames and actual caller GPR/CONTROL/FP,
original output/tails and empty final resources are checked as in Granted.
One profile's four processes therefore measure224 calls,40 Failed completions,
8 waiting timeouts and96 recoveries, not224 independent QEMU executions.

The shared parser selects exact52/56-row contracts and distinct summary labels;
it rejects wrong families, missing/duplicate rows and deadline inconsistencies.
BOOT/RUNTIME MSP boundaries remain mandatory. Report114/coverage.json marks
finite H/Q output-context supplementation ready, not full K04.3/gate6 accepted.
Other copy-before-return error paths are explicit source composition, not fresh
CPU execution of every status. Per-operation disposition and F411 remain separate.
## Timing Epoch Component

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case timing-epoch -ClockMode instruction
```

This dedicated binary runs the production atomic Clock with explicit trusted
test I/O, not MPU, DWT or TIM2 hardware. It verifies real Thread/SysTick/SVC
preemption, raw rollover and sticky rejection. The exact result identifies the
source and says `target_timing=false`. It is not a protected-APP or timing
acceptance firmware. Existing MPU cases still require their real MPU behaviour.
Adding this case makes the full default 41 groups / 161 executions; a selected
subset must not be reported as the complete matrix. Report135 records the
current five-group/six-execution per-profile increment.

## Experimental Timing Hooks

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case protected-startup -StartupIndex 0 -ClockMode instruction -TimingHooks -Release
```

`-TimingHooks` requires explicit unique startup indices from 0 and 6. It compiles the real MPU and
five production workers without prototype dispatch. Only this fixture uses a
synthetic counter and a 10000-sequence-unit window; product firmware rejects its
test cfg. The result must explicitly say `target_timing=false`, include all five
roles and conserve published/selected and started/completed epochs after drain.
This selected test does not join the default 41-group matrix or prove physical
DWT/TIM2 timing. Report137 has functional passes for both profiles and both
indices, including a cache-only stack-warning gate and zero full scans.
The native mask subchains fit 64 bytes, but three debug observer chains still
exceed it; whole augmented-stack and physical timing acceptance remain open.

## UART Completion Pressure

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case uart-wrap -ClockMode instruction -UartPressure -TimeoutSeconds 300
```

Repeat with `-Release` for the other profile. The exclusive `-UartPressure`
builds the existing real SVC/SysTick/PendSV UART deadline fixture with a separate
test-only feature, 160000 cycles/tick and 2000 complete boundary/recovery pairs
per selector. The 12 processes produce 48000 actual blocked completions per
profile: 32000 grants, 16000 timeouts and 48000 duplicate IRQ checks. Each
operation class has 12000 records; profiles and classes are not pooled to meet
the 10000 minimum. Historical 1000-pair results retain their original scope. A single
pre-start seed crosses wrap in each process; no running clock writes occur.
Distinct UART_PRESSURE records prevent short ordinary passes being substituted.
The parser checks every phase, exact wire totals, late RX retention and no expired
write submission. This is functional CPU pressure with test-device I/O, not F411
UART, target timing, other queue/RPC pressure or full N22 acceptance. The ordinary
UART/wrap family retains its existing two-phase contract without the switch.
Only the pressure feature's trusted priority-zero blocker waits for SysTick with
WFI while remaining current/Running, instead of consuming virtual instructions
in a busy loop. All 4000 phase checks still require selection at or after D+5.
This avoids a host-time cost without reducing completions, shortening logical
deadlines, changing ordinary UART behaviour or claiming CPU-busy performance.

## Queue And Log Completion Pressure

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case queue-wrap -ClockMode instruction -QueuePressure -TimeoutSeconds 300
```

Repeat with `-Release`. This exclusive feature retains the production queue-send,
packet/raw receive and log-drain fixture, twelve selectors, depth8/payload limit512,
20-tick deadlines and D+5 delayed selection. Each selector executes2000 drained
two-phase pairs, with two observation Plans reused only after an authorized
ClockNow checkpoint checks the actual outcomes and cumulative kernel counters.
Kernel waits, identities, statistics and clock are never reset. Old tickets from
the preceding pair are injected into the next live wait without changing its
frame, copies or queues. D-scan deferral is repeated in every applicable pair.
The test-only higher-priority blocker uses WFI and160000 cycles/tick, not target
timing. Payloads are3 B; this is not512 B saturation/fairness or physical pressure.
Distinct QUEUE_PRESSURE records include every phase/pair and final conservation.
Each operation class has12000 completion records per profile; old6000-record
class results are preserved, not reinterpreted as meeting that volume.
The ordinary queue-wrap contract remains unchanged without the switch; the UART
and queue pressure switches cannot be combined. Neither closes full N22.

## RPC Reply Completion Pressure

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case rpc-wrap -ClockMode instruction -RpcReplyPressure -TimeoutSeconds 120
```

Repeat with `-Release`. This exclusive test-only feature repeats2000 boundary/
recovery pairs for each D-1/D/D+1 selector using actual protected RpcSubmit,
RpcAccept, RpcWait and RpcReply SVCs. Per profile it produces12000 reply waits
(8000 grants/4000 OutcomeUnknown) plus12000 separate server accept grants.
The request depth8, reply depth1, payload limit192,20-tick deadlines and D+5
delayed selection remain fixed. A WFI blocker and160000 cycles/tick avoid busy
virtual CPU time; this is not physical timing or full-queue submission pressure.

Global request IDs, wait statistics and the once-seeded clock are never reset.
Every pair's authorized ClockNow checkpoint checks empty request/mailbox queues,
cleared copies and client wait removal. Until the last pair the server already
has one legitimate Forever accept pending, included explicitly in conservation.
The previous pair's consumed reply ID is rejected during the next live wait at
D-2 without changing its output or completion. Normal duplicate and recovery-old
replies, actual OutcomeUnknown IDs, preserved tails and every D scan deferral
remain checked. Only validated bounded observer records are reused. Distinct
RPC_REPLY_PRESSURE records cannot substitute for ordinary rpc-wrap or vice versa.
No pressure switches can be combined; default RPC tests retain their contract.
This batch does not close submission/accept saturation, fairness or full N22.

## Full-Queue RPC Submission Pressure

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case rpc-submit -ClockMode instruction -RpcSubmitPressure -TimeoutSeconds 120
```

Repeat with `-Release`. The exclusive feature repeats1000 complete programs per
six selectors: D-1/D/D+1,Forever,Poll and explicitZero. Four protected actors use
production RPC SVCs and actual SysTick, retaining depth2/payload16,20-tick finite
waits,35-tick Forever stimulus and D+5 selection. Per profile it exercises10000
blocked primary submits (8000 grants/2000 TimeoutNotSubmitted), separately from
20000 filler reply grants. WFI/160000cycles per tick are not physical timing.

The server and two fillers park via real ClockSleep after each drained program.
An authorized client ClockNow checkpoint checks their distinct barrier trace,
empty request/mailbox queues, cleared copies, no RPC tickets, actual stale-reply
count and cumulative kernel statistics before waking peers and reusing observer
records. Kernel routes/IDs/tables/counters and clock never reset. Failed reserved
IDs remain in the global stream; full Poll/Zero rejects cannot become messages.
During the next full-queue live submit, the preceding consumed primary ID must
be rejected without changing its eight frame words, three tickets or source copy.
D-scan deferral repeats for every applicable program. Distinct pressure records
prevent ordinary short samples being substituted. No pressure switches combine;
ordinary rpc-submit retains its contract. Not maximum-payload saturation, target
timing, log fairness or full N22 acceptance.

## Signal And Sleep Completion Pressure

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case wait-wrap -ClockMode instruction -WaitPressure -TimeoutSeconds 120
```

Repeat with `-Release`. The exclusive test-only feature repeats5000 complete
two-phase pairs per D-1/D/D+1 signal selector and per sleep selector. Per profile,
30000 actual signal waits (20000 grants/10000 timeouts) are separate from10000
scheduler sleep wakes, which never enter WaitTable. Keep20-tick deadlines,
D+5 selection, the one pre-start wrap seed and all ordinary boundary checks.
WFI/160000cycles per tick are functional acceleration, not physical timing.

Every authorized ClockNow checkpoint checks both outcomes, cumulative counters,
zero token/copies/pending, and the running client's absence from timeout and
ready lists before reusing observer Plans. Kernel state/identities never reset.
The preceding pair's old ticket is injected through the trusted production
completion helper during the next live wait; full frame, ticket, scheduler
lists, statistics and storage must remain unchanged. Within-pair old/duplicate
checks and every D deferral remain enabled. Actual gives and existing-token
coalescing conserve main grants plus successful polls, without manufacturing
extra tokens. Sleep checks raw list membership before/after expiry and at every
drained checkpoint. Distinct WAIT_PRESSURE rows cannot substitute ordinary
short logs. No pressure switches combine; not log fairness or full N22.

## Maximum-Record Output Pressure

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case tx-worker -ClockMode instruction -OutputPressure -TimeoutSeconds 120
```

Repeat with `-Release`. The exclusive feature keeps the actual production
tx_worker::run/ServiceIo/ServiceTx,2KiB TX stack,512-byte/depth8 channels and
1024-byte UART with64-byte IRQ drain budget. Controlled protected producers and
a lower-priority health observer are dedicated test actors, not a substitute
normal command/RX/health configuration. No CNC business is required here.

Each of512 epochs formats16 reliable and12 diagnostic full512-byte records in
private task buffers, accepting8 diagnostics and counting4 drops. Exact commit
and wire order must be8R,1D,8R,7D; every byte, global ID and CRLF is checked,
including source overwrite and repeated failures while a record remains staged.
TXE is held low until25 ticks after an actual TX-space wait, then advances in
bounded IRQ steps. Producers park through real ClockSleep; an authorized observer
ClockNow checkpoint checks drained queues/UART, cleared copies, cumulative waits,
both barriers and one legitimate TX finite idle wait before waking producers.
The dedicated low-priority observer samples every8ms (one full record's minimum
drain granularity), not every UART tick; production TX's1ms batch sleep is unchanged.
TX local state and kernel identities/statistics never reset.12288 records and
6291456 wire bytes/profile are required, not partial counts. Health snapshots
and monitor progress are checked; this diagnostic's watchdog is explicitly off.
The test is functional CPU pressure, not physical UART/time, normal-reference
progress, resource-margin acceptance or full N22. No pressure options combine.

## Normal Reference Pressure

`-Case reference-app -ClockMode instruction -ReferencePressure -TimeoutSeconds 120`
and the same command with `-Release` run the unchanged production command/RX/TX/
health workers, original four domains/priorities and normal watchdog after the
existing reference startup/protocol checks. Ten independent1000-tick windows
hold TX for400ticks, admit bounded unique128-byte ECHO/STAT requests every40ticks
and overlength input on alternating slots. At most eight requests are outstanding.
The2000-tick drain and120s process bound are fixed. Actual SVC completion frames,
both RX-statistics RPC clients, queue/log acceptance, staged output and each wire
byte are checked. Existing idle receives are observed across the baseline/load
boundary, never cancelled or recreated. Per-window arrays require progress from
all four workers; `progress=30` is their logical role-bit mask, not an event count.
Final queues/copies must drain with only the two legitimate command/TX idle waits.
The explicit `stimulus=v2` recipe adds exactly12 extra194-byte bad lines only in
the first existing400-tick hold, between original slots, with an empty RX FIFO
and an eligible actual TX-space wait. No queue/state is written by the observer.
This forces extra log attempts while a blocked staged record prevents diagnostic
drain; at least four full-queue refusals during that hold must be observed through
actual LogSubmit returns. A separate BURST receipt binds input count/time and
full-before/refused-after accounting. Original input slots and acceptance checks
remain; stimulus-v1 failures are not reclassified as passes.
This exclusive feature has no prototype dispatch or timing hooks. It is logical
CPU integration pressure, not physical performance, F411 pressure or full N22.

## Production Startup Feature Boundary

The `protected-startup` family, including its joint-load variants, builds without
default features and without `mpu-probe`. It uses the production versioned SVC
dispatcher; the trusted test observer still inspects service installation and
all existing startup/rollback/wait/health/output assertions remain enabled.
`STARTUP_AUTH probe_compiled=false` is required exactly once for every variant.
The build script rejects prototype dispatch in this family. This also avoids
retaining unrelated prototype handlers in the debug fixture; FLASH, RAM, debug
optimization and timeout limits are unchanged. Other dedicated probe cases
retain their explicit prototype test paths.

## Four-Role Reference Isolation Matrix

`-Case reference-app -ClockMode instruction -ReferenceIsolation` is an explicit,
exclusive fixture mode. It runs 24 fresh CPU processes in source/target/access
order: command/RX/TX/health, every other role, read then write. Debug and release
are separate runs. Default reference selectors and the historical five-domain
40-row actor matrix are unchanged; neither is substituted for these 24 cells.

Each process first completes the existing 17-input/23-reply production-worker
baseline with all four original roles, static entries, private images, priorities,
grants, watchdog and real MPU/SVC/PendSV paths. Only then does a dedicated trusted
test wrapper redirect the selected worker's successful immediate HeartbeatOwn
exception return to a naked access stimulus. No task entry, production source,
arena capacity, MPU mapping or authorization is replaced. The injected block
occupies verified unused private arena padding, not a worker's live state/stack.
This is test fault injection, not an ordinary APP entry or permission grant.

The stimulus itself executes in unprivileged Thread mode, proves own read/write,
then issues an actual peer LDR or STR. Acceptance requires the production first
fault record, exact MemManage PC, CFSR/MMFAR, current role/domain/PSP/CONTROL and
unchanged peer marker words. A missing MPU, successful peer access, wrong fault,
missing injection or incomplete baseline fails; there is no software denial
fallback. Each fatal access ends that process. The guest post-baseline injection
deadline is 2000 logical ticks; the runner's existing process timeout is unchanged.

This mode proves the current four-role CPU matrix, not F411 timing, physical
fault-stop/watchdog duration, arbitrary instruction coverage or final Goal
acceptance. Normal reference and pressure modes reject isolation output.

## Four-Role Authorization Check

`-Case reference-app -ReferenceAuthorization -ClockMode instruction` runs the
unchanged four-worker baseline, then injects five denied request-register sets
at each real role's valid HeartbeatOwn SVC frame. The actual caller/MPU/stack
identity remains unchanged. Denied direction, forged/undefined handles, wrong
type and normal-image PROBE calls must return the exact status before parsing
the deliberately invalid payload pointer. Observed queue/wait/UART/control/
health/trace state and non-result frame words must be unchanged; the original
request is restored and must succeed, followed by at least 500 logical ticks and
two new heartbeats plus a sleep/block event per worker, within the fixed 2000
tick deadline. TX may use its existing finite receive wait rather than sleep
when no four-record batch is committed. The checker requires all 20 unique ordered cases and
four original returns/recoveries. This explicit fixture cannot mix timing,
preflight, pressure or isolation. It is trusted parameter injection into real
CPU SVC processing, not literal extra user instructions, physical authorization
acceptance or a microsecond measurement. Default runs reject its receipts.

# Four-Worker RPC Late Reply

`-Case reference-app -ReferenceRpcLate -ClockMode instruction -TimeoutSeconds 300`
selects an exclusive, bounded integration fixture (also available with `-Release`).
The original normal/pending selectors and 17-step protocol baseline run first.
Four unchanged production worker loops use production MPU/SVC/RPC services and
test UART/health devices. After one real RX accept per command/health client, a
trusted post-SVC hook sleeps RX for 130 logical ms without rewriting user frames
or results. The fixture requires the real 100 ms client timeout, rejected late
reply, a fresh successful request, wire-format recovery and progress by all roles.
`REFERENCE_LATE_*` receipts are checked separately from the baseline. This mode
does not measure physical latency or operate F411. Other fixture flags are refused.
The default executes both selectors. Explicit `-ReferenceRpcLateIndex 0` or `1`
can run only an unexecuted selector after a preserved runner/checker failure;
it requires this mode and does not reinterpret the existing selector numbers.

## SVC Envelope Protocol

`-Case reference-app -TimingHooks -SvcEnvelope -ClockMode instruction`
runs the existing normal/pending reference selectors with production START,
target SVC and END processing. Add `-Release` for the second profile. The
explicit mode cannot mix other fixture switches. The existing bounded timeout,
four protected worker loops, MPU mappings and protocol assertions remain.

Only counter reads use the existing trusted logical sequence (`test-io`): the
guest checks target R12 outcomes, pending ownership before/after blocking,
progress by all four roles and immutable frozen state. The runner requires one
complete `TIMING_SVC_ENVELOPE` receipt with conserved counts. Default timing
runs reject that receipt. This is CPU protocol coverage, not DWT/TIM2 frequency
or physical microsecond acceptance. The F411 hardware counter branch is unchanged.

