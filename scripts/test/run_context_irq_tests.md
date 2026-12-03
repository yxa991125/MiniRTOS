# Native IRQ Observer Tests

`runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_context_irq_tests.py --build-matrix <matrix.json>`

Consumes eight successful formal context-probe builds: variants5..8, each debug
and release. Uses actual ELF/DWARF/vector/assembly inspection, then six offline
test groups for frame geometry and raw FP/GPR patterns, pre-first-instruction
tail-chain, private state, native interrupt policy, fixed serial and stable stop.
Malformed or incomplete evidence is rejected; no device access or IRQ acceptance
is claimed by synthetic snapshots. Results and source hashes go to `runs/`.

Handler privilege is established by IPSR, not by requiring CONTROL.nPRIV0.
CONTROL.SPSEL must read0 and match the assembly-restored snapshot. Tests accept
both Thread nPRIV values while rejecting a Thread-mode or SPSEL/reserved-bit
substitution. This corrects a native-oracle assumption, not the frozen contract.
