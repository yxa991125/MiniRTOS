# Native Context Stack Observation

Use the existing `run_mpu_hil.ps1` entry with `-ContextProbe -ContextResourceEvidence <resource-index-v2.json>`.
The evidence must bind the exact successful build receipt, profile, ELF and already reviewed static MSP/PSP budgets.
Only the mixed `fp-context` and four native IRQ cases are accepted. Debug is accepted only by this explicit resource extension;
the original context HIL remains Release-only.

The entry preserves the normal endpoint, source, software-watchdog, flash/readback, reset and owned serial checks.
The original three nonhalting context samples and their limits are unchanged. After that terminal workload,
the observer halts the CPU, reads the full bound stack ranges twice in 64-word chunks, restores debug freeze state and resumes.
It does not rebuild firmware, repaint stack memory, change Option Bytes or measure physical execution time.

IRQ fixtures intentionally own the lowest 128 MSP bytes as a test sentinel. Those bytes must remain intact and
are reported separately, not mistaken for naturally used stack. The remaining MSP paint and complete registered PSP ranges
are scanned from their lower boundary. Canary-derived use is an observed lower bound, not WCET or a proof against collisions.
Idle is observed but has no per-fixture static PSP certificate in this batch; it remains an explicit resource gap.

The fixed batch stops on the first failure, preserves all raw data and does not retry another profile to obtain a pass.
Normal APP restoration is a separate flash/readback/new-boot smoke operation. Unknown process ownership blocks subsequent device work.
Do not treat a successful stack observation as N18, full resource, performance or first-release acceptance.

Evidence and the bounded batch driver: `runs/mpu-native-context-watermarks/20261104-v1/`.
The old formal entry source is retained at
`runs/mpu-native-fp-resource/20261103-v1/source-current/scripts/test/run_mpu_hil.ps1`.
Removing the three explicit resource-option additions leaves that version textually unchanged; historical evidence is not rewritten.
