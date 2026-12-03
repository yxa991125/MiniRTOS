# Native Fixture Save Gates

Run the reviewed Python with `scripts/test/run_fixture_save_gate_tests.py
--build-matrix <representative-matrix.json> --baseline <before-baseline.json>`.
The matrix binds one actual Debug/Release image from startup, native UART,
reference-fault and legacy app-isolation. The baseline binds four preserved
pre-fix images. Results are append-only under `runs/fixture-save-gate-tests/`.

The five controls verify the real pre-save gate, reject old images without the
assembly define, refuse modified mask/call/rebase instructions, retain the
default wrapped ContextProbe binding and check unchanged ordinary build inputs.
This performs no device discovery or hardware work, and does not replace the
existing full per-family observer matrices or resource/hardware prerequisites.
