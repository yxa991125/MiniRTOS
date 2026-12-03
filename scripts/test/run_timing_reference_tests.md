# Reference Capture Offline Tests

Run the explicit `TimingReference` host suite first, then pass its archived
`result.json` and a Release `reference-capture` build receipt to:

```powershell
python scripts/test/run_timing_reference_tests.py --build-meta <build_meta.json> --host-result <result.json>
```

The runner validates the actual ELF identity/DWARF record, current source hashes
and Rust-produced synthetic packet, then runs independent positive/refusal
controls. Logs, packet copy and input hashes go to `runs/timing-reference-tests/`.
It never connects, flashes, resets or runs a CPU fixture. Legacy fixtures and
normal APPs are refused; success is not physical calibration, HIL readiness,
resource/performance acceptance or Goal completion.
