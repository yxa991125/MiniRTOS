# Context Evidence Reuse Checks

Offline only. Uses actual current Release context images and archived plans;
does not discover devices, flash, reset, open a serial port or rerun the hardware
batch. Supply an existing 16-image Debug/Release context matrix, prior accepted
batch result and the corrected successor runner.

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_context_reuse_tests.py `
  --build-matrix runs/mpu-current-context-refresh/20261101-v2/matrix.json `
  --prior-result runs/mpu-current-context-refresh/20261101-v1/result.json `
  --corrected-runner runs/mpu-current-context-refresh/20261101-v3/run.py
```

Results go to a new `runs/context-reuse-tests/<run-id>/` directory. A nonzero exit
or `status=failed` is not acceptance. `tests.log` preserves individual assertions;
`result.json` binds inputs and reports actual comparisons and mutation refusals.

The comparison normalizes only Python tuple/JSON array representation. It keeps
all inspection fields and the fixture protocol, does not coerce scalar types,
and refuses missing/empty/unserializable/nonfinite bindings. Every scalar in the
eight actual archived bindings is mutated to check refusal; layout/field removal
and altered protocols are also checked.

`same_observation_binding` is not a hardware attestation or the complete reuse
decision. Both plans and the original raw samples must independently validate,
and every file-backed Flash address/byte must match. The successor test checks
that these guards, pinning and fail-stop behavior remain unchanged. It never
rewrites historical execution counts or substitutes synthetic snapshots for MPU.
