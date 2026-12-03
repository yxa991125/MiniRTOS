# Trusted Mixed Context Checks

The existing `fp-context` fixture now includes three protected actors, one
explicit Trusted thread and Idle. Other ContextCase values are unchanged.
No new product mode, ordinary application task, permission or identity is added.

The shared test module lives in `tests/fixtures/context_probe/src/mixed.rs` and
`mixed.S`, and runs in both the existing QEMU fp-context case and native F411
ContextProbe. The trusted task uses a212-byte kernel evidence object and a2048-
byte stack inside the existing64 KiB kernel partition. Protected arenas/guards,
the8 KiB MSP and original fixture deadline remain unchanged.

The naked thread seeds independent R4-R11/S0-S31/FPSCR values, then spins until
a production PendSV saves/restores that raw PC range. The test wrapper checks
both complete saved frames and calls the real context switch exactly once.
Assembly captures the registers before a Rust call; only then does the trusted
task block through the original scheduler sleep path. This is not an ABI-only
register-retention test. Require64 rounds and raw saves/restores, initial
CONTROL2/basic return and later CONTROL6/extended return. Original protected
first-use zero and private patterns, basic actor and Idle assertions remain.

Run offline tests with an existing current16-image context matrix:

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_context_mixed_tests.py `
  --build-matrix runs/mpu-trusted-mixed/20261101-v1/matrix.json
```

The six test methods bind actual Debug/Release ELF/DWARF/instructions and check
all41 captured bank words, counter/privilege/frame corruption, missing objects,
stale snapshots, legacy admission and descriptor/pattern changes. Results and
source hashes go to a fresh `runs/context-mixed-tests/<run-id>/` directory.
These are offline checks, not new hardware executions.

CPU checks use the existing `run_qemu_mpu.ps1 -Case fp-context -ClockMode
instruction`, with and without `-Release`. Physical validation uses the existing
explicit `run_mpu_hil.ps1 -ContextProbe` and a current release receipt. The native
positive observation protocol is `f411-fp-context-mixed-v2`; other variants keep
their original protocols. Three nonhalting snapshots also require the mixed
kernel object/stack to remain stable after publication.

Trusted FP initial privacy is not promised; it is a trusted thread. The protected
first-use privacy guarantee still requires all zero registers. This subcase does
not accept complete PSP/MSP worst-case budgets, all malicious frames, lazy FP,
microsecond performance, all N18 clauses or the whole MPU goal.
