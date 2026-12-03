# Native Context Observer Tests

Run the reviewed Python with `scripts/test/run_context_probe_tests.py
--build-matrix <matrix.json>`. The matrix must bind the six actual formal F411
debug/release context-probe images, one of each explicit FP case per profile.
Results and original negative controls go to `runs/context-probe-tests/`.

This performs no device discovery, serial opening, reset, Flash or Option Bytes
operation. It checks actual descriptors, shared assembly, full-bank mutations,
CPU/record/source consistency, sample deadlines/progress/reset/transport failure,
strict serial shape, command allowlisting and formal-entry refusal boundaries.
Synthetic register values are parser controls, never hardware FP acceptance.
