# Current Reference UART and Runtime MSP Budget (2026-10-29)

## Scope

This record continues W01/N03/N18/N22 under the frozen manual. It adds no acceptance requirement and changes no firmware, build configuration, baseline document or existing log. The previous turn was progress: it repaired capture and obtained bounded F411 protocol/health evidence.

The inputs are the same ordinary role11 debug/release images used by the UART repair, with 155 native build inputs each. The existing extractor and concrete CFG/type inspectors were reused; the generic analyzer was not extended. The current image was read again, rather than assigning old costs to new addresses.

## Results

All numbers below are bytes, not cycles or microseconds.

| Current Native Resource | Release | Debug |
| --- | ---: | ---: |
| Flash loaded address span | 121956 | 351468 |
| Kernel allocated RAM | 28400 | 28564 |
| Sixteen concrete large owners | 26540 | 26540 |
| Remaining kernel statics | 1860 | 2024 |
| USART2 capture ordinary chain | 64 | 596 |
| SVC ordinary chain | 1476 | 5040 |
| SysTick ordinary chain | 620 | 1916 |
| EXTI0 completion ordinary chain | 604 | 1996 |
| Context-switch C chain | 136 | 764 |
| Fatal diagnostic C chain | 156 | 1364 |
| Conditional runtime MSP envelope | 1980 | 6076 |
| Difference to 8192-byte MSP capacity | 6212 | 2116 |

The two RX rings are 524 bytes each, still carrying at most 256 samples. Native DWARF/header checks retain four private arenas totaling 24576 bytes and the unallocated 32768-byte Sender reservation. Private state sizes remain command/RX/TX/health = 908/276/516/624 bytes. Stack reservations, 32-byte task guards, message-pool owners and the kernel64/USER56/MSP8 KiB partition are unchanged. The remaining-statics row is an aggregate account, not a claim of individual attribution for every small object.

## New Nesting

The actual native policy literal and launch reference contain USART2 IRQ38 at priority 0 and software-only EXTI0 IRQ6 at priority 32. Startup's source-bound validated policy uses SVC16 and effective SysTick/PendSV240, with four implemented priority bits and grouping zero. Actual vector targets and the established SVC/PendSV/fault/NMI entry instructions were rechecked. This batch does not claim a fresh hardware register measurement.

The runtime composition includes thirteen normal chains, including SVC to capture and SysTick/PendSV to completion to capture, plus fatal-after-discard. It does not invent asynchronous Handler-SVC nesting or allow SysTick and PendSV to preempt each other at equal priority. Each additional handler is conservatively charged 108 bytes of hardware frame/alignment, with the existing verified fatal/NMI reserves. The largest current chain is SVC to capture.

All five runtime parent C roots and the capture root are closed under the fixed valid-Rust/ABI/reference-configuration assumptions. Capture's resolved call graph contains no scheduler, synchronization, service or logger call. The separate driver capture model does not claim a time bound for atomic retry loops.

## Evidence and Refusals

- Raw extraction: `runs/mpu-fast-uart-budget/20261029-v1/{debug,release}/`, 21 actual roots each, including EXTI0.
- Capture: `capture-debug-final.json`, `capture-release-final.json` in that batch.
- Current runtime parents: `runtime-debug-v7.json`, `runtime-release-v9.json`.
- Storage and composition: `storage-v1.json`, `composition-v1.json`.
- Composition has 24 entry/vector/policy mutation refusals; the new concrete runtime contracts have 21 prefix/unresolved-edge/native-variant refusals. Capture additionally retains its nine debug prefix refusals. These are development-model checks, not CPU or competition counts.

Earlier refusals remain as separate JSON and checker-version snapshots. They arose from missing new atomic specializations, moved read-only panic Locations, changed UART/RPC frames and folded SVC tables. The Request/Action/Outcome/RpcError domains and current literal origins were checked before reusing the existing full-CFG stack calculation. ProbeScalar's denial path was retained, not dropped to shorten a table. No unknown call was assigned zero.

The current 155-input manifests and relevant prior host/QEMU receipts are rechecked in the batch summary. No Rust test, native build or hardware run was repeated here: production/test sources did not change. The last flashed board image remains the ordinary debug role11 SHA256 `7347501D74EE7EC925AEAC7D051D69207E768027ED08CB023DF89F5A104B12CB`; this batch does not certify its present live state.

## Remaining Work

This closes the **current runtime nesting** budget subtask, not the full 8 KiB lifecycle or resource acceptance. Current Reset/main/startup mask windows and the five basic PSP roots still need their affected bindings. The old complete-startup/PSP values are not transferred to this candidate. The capacity differences above are not accepted runtime safety margins or measured peaks.

The frozen permission/FP, performance, pressure, watchdog-fault and one-hour acceptance requirements remain intact. No N item or the overall goal is marked complete. Continue with the current startup/PSP bindings, not another review of these unchanged runtime roots.

Integrity and exact input/artifact index: [batch summary](../../runs/mpu-fast-uart-budget/20261029-v1/summary.json).
