# Timing Boundary Offline Tests

Run `run_timing_boundary_tests.py` with a current formal role8 `--build-meta` and explicit `--openocd`, `--openocd-scripts`, `--probe-rs` and `--powershell` paths. The suite binds the real image and sources but does not access hardware. PowerShell children only exercise early mode-conflict rejection with an empty PATH.

Simulated counters cover natural TIM2 rollover, production-anchor publication, CYCCNT decreases, missing successors, wrong clocks/boot/epoch, stopped or reset counters, bounded sampling, deadlines and transport failures without retry. A separate explicit reset transport has exactly one fixed `reset run` operation; the ordinary read-only transport cannot reset the target. Reset-command failure or an unhealthy new boot is not treated as a successful rejection.

Logs, inputs and tool hashes are retained under `runs/timing-boundary-tests/`. These tests are not hardware rollover or reset evidence. Actual execution must use `run_mpu_hil.ps1 -TimingCalibration -TimingProtocol endpoint-v2 -TimingBoundary reset|natural-wrap`, with current connection/safety checks. The natural-wrap experiment may take up to 75 minutes and never writes a counter to accelerate rollover.
