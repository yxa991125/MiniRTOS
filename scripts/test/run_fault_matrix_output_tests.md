# Fault Matrix Receipt Tests

Run `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_fault_matrix_output_tests.ps1`.
This is an offline validator unit suite, not a firmware or device entry. It
extracts only `Test-FaultMatrixOutput` from the formal QEMU runner AST without
executing that runner, building firmware or accessing hardware. Canonical rows
cover all eighteen selectors; negative rows cover foreign/duplicate/missing records,
business continuation, invalid addresses/flags/PC, missing diagnostic return,
tick/feed progress and false immutable claims. Results and source hashes are
written to `runs/fault-matrix-output-tests/`. It does not prove the CPU stimulus.
Injected-context receipts additionally require the exact SP/EXC_RETURN
transformation, an aligned fully bounded original basic frame, an even Flash PC,
explicit trusted injection and unknown published PC. Oversized addresses,
missing/duplicate context markers and context markers on old selectors fail.
PendSV execution receipts require actual MPU mapping, PendSV origin, exact frame
geometry, zero changed marker words, distinct legal/rejection outcomes and real
save/restore progress. Missing/duplicate markers, wrong permission/return values,
out-of-stack-write outcomes and forged progress fail. These offline parser checks
are separate from actual QEMU CPU executions.
