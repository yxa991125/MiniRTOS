# Reference Capture HIL Offline Controls

```powershell
python scripts/test/run_timing_reference_hil_tests.py --openocd <openocd.exe> --openocd-scripts <scripts-directory> --probe-rs <probe-rs.exe> --powershell <powershell.exe>
```

Uses the exact archived reference image, stack proof, ordinary restore receipt
and Rust synthetic packet. Tests fixed read ranges, bounded/stable publication,
live-state refusal, source pins, exclusive entry and restore ownership/order.
Native Jim tests use `noinit`, no interface and fully stubbed target commands;
they are interpreter controls, not CPU or device runs. Source snapshots and raw
output go to `runs/timing-reference-hil-tests/`. A passing result does not accept
physical calibration, actual cleanup, performance or the overall MPU goal.
