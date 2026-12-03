# Native Interrupt Policy Controls

Run the reviewed Python with `scripts/test/run_context_policy_tests.py
--build-matrix <matrix.json>` after both formal debug/release irq-policy builds.
Results go to `runs/context-policy-tests/`. No device or serial operation occurs.

The inspector binds the actual 516-byte kernel object through the descriptor,
symbol, DWARF and current source manifest. Five tests validate all20 recorded
mutations, refusal reasons, restores, DebugMonitor support, old FP requirements,
strict serial and immutable nonhalting observation. Synthetic values do not
establish hardware support. Run the existing context observer suite separately
for the six unchanged-meaning FP images; it is not replaced by this suite.
