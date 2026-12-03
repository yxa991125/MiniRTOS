# Reference Resource Observer Tests

Offline actual-ELF/DWARF, fixed transcript, cleanup/order and real PowerShell
entry refusal tests for `run_mpu_hil.ps1 -ReferenceResourceObservation`.
No probe enumeration, serial opening, target read, flash or reset occurs.
Reviewed OpenOCD paths are checked by the real offline backend preflight but
the executable is not launched. Probe/Powershell executables are resolved
locally for source/tool pinning.

```powershell
python scripts/test/run_reference_resource_tests.py --build-meta runs/build/<normal-release>/build_meta.json --budget runs/<supported-budget>/summary.json --evidence runs/<endurance>/closeout.json --openocd <reviewed-openocd.exe> --openocd-scripts <reviewed-config-directory> --output runs/<new-test-output>
```

Use a fresh output directory. Evidence must match the current formal normal
reference release receipt. Timing/fault identities and invalid build metadata
remain rejected. Synthetic two-copy snapshots and injected stage failures test
the reader/orchestrator only, not physical memory permissions or watermarks.
The earlier same-image short sample and dedicated CPU/native tests are not
reclassified as new executions.

The resource observer also accepts the separately identified
`ordinary-candidate-conditional-budgets-reviewed` artifact. It binds the actual
receipt, ELF and source inventory, all five basic PSP role capacities and the
conditional MSP bound. Its scope must remain basic contexts with the declared
empty-timer assumption; hardware, timing-instrumentation and overall resource
acceptance flags must remain false. It never impersonates the legacy paired
timing budget or satisfies its 64-byte instrumentation-difference gate.
The ordinary branch additionally requires the bound, healthy load summary for
Release (one hour) as well as Debug (60 seconds). Use the paired optional
`--debug-build-meta` / `--debug-evidence` arguments to exercise both profiles.
The same transcript/cleanup and real CLI refusal tests remain in force;
manifest coverage is checked by exact input-set equality, not file count.

## Explicit Release Resource Epoch

`run_reference_release_epoch_tests.py` exercises the separately versioned
`same-image-hour-with-independent-resource-epoch-v3` admission. Run it with the
project Python environment containing pyelftools:

```powershell
python scripts/test/run_reference_release_epoch_tests.py
```

This focused test retains its original candidate/budget/hour defaults. To test
another qualified candidate, provide all four selectors together:
`--build-meta`, `--budget`, `--evidence`, `--parent`. The epoch evidence may be
an explicitly labelled offline fixture; it does not become a physical sample.
The hour-duration assertion reads the bound parent receipt rather than assuming
the old sample's exact duration. All source, identity and raw-baseline checks
remain active. Outputs use a fresh
`runs/reference-resource-epoch-tests/` directory; mutated short-load copies
are explicitly named `runs/soak/epoch-offline-*`, never new physical samples.
It checks the unchanged full-hour admission, independent raw baseline,
wrong/missing/modified associations, reset/tick/health and journal rejection,
and both collectors' epoch selection using memory-only invocation substitutes.
Isolated baseline mutations cache an already validated parent; full parent
admission and parent-negative cases do not. No probe or serial I/O occurs.

Also run this entry's existing legacy suite and the formal backpressure HIL
offline suite. A v3 view used by the latter includes the parent's bound manifest
alongside the short-load files, so exact historical-input equality remains in
force. The old hour and its tick/reset are not rewritten. None of these host
tests accepts a new physical epoch, runtime margin or resource signoff.
