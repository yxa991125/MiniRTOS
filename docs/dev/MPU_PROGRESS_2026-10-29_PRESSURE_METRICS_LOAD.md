# Reference Timing Load Integration and Target-Link Result

## Scope

This checkpoint adds a bounded pressure load to the existing role13 metrics HIL. It changes host PowerShell/Python tooling only. No firmware, scheduler policy, MPU mapping, native build or ARM QEMU execution changed in this checkpoint. Frozen Goal/architecture documents and the existing root documentation remain unchanged.

## Implementation

- `scripts/lib/app_pressure.ps1` sends four STAT requests in one 20-byte write and requires four complete five-role responses under one shared 3000 ms deadline. Partial frames, duplicates, invalid roles, errors and uncertain writes stop the session without replay.
- `scripts/test/soak_default_app.ps1 -TimingPressure` retains the original startup, admission and 15-second health warmup, followed by a 60-second response-paced body and strict idle reads. Burst-body lines enter the same raw journal and session counters as other lines.
- `scripts/lib/timing_metrics_pressure.py` and `timing_metrics_load.py` validate exact request/frame accounting, occupancy, diagnostic loss samples and candidate identity. The existing owned-process/CAPTURE/FROZEN protocol is reused.
- The formal HIL now accepts the explicit pressure load. Actual UART-space blocking, queue occupancy and log submit/drain samples are required before it reports an observed pressure path. Host read pauses alone are not proof of MCU backpressure.
- Only pressure mode may account for observed monotonic diagnostic drop counters. Ordinary zero-error health validation is unchanged. A diagnostic drop delta is not a complete-window loss census or full log-saturation acceptance.

## Offline Results

| Suite | Result | Receipt |
| --- | --- | --- |
| Actual release/debug ELF metrics integration | 168 passed | `runs/timing-metrics-tests/20261029-233731-e9e09d` |
| Pressure state machine and wire ownership | 29 passed | `runs/app-pressure-tests/20261029-233641-4f1bb4` |
| Existing health parser | 77 passed | `runs/app-health-tests/20261029-234219-90eeb1` |
| Existing protocol parser | 108 passed | `runs/app-protocol-tests/20261029-234222-875b75` |
| Existing image/entry guards | 199 passed | `runs/app-image-tests/20261029-234406-246b3a` |
| Formal HIL, role13 / legacy role8 | 38 / 38 passed | `runs/timing-hil-tests/20261029-234927-49678e`, `20261029-235012-62b5ee` |

Source hashes were checked against the tested files by `runs/mpu-timing-pressure-load/20261029-v1/seal.py`. The resulting summary binds 227 inputs. These tests are offline controls, not hardware workload or isolation acceptance.

Initial failures remain intact: `runs/app-pressure-tests/20261029-232826-6389bf` had an overly narrow test expectation for a correctly rejected control byte; `runs/timing-metrics-tests/20261029-233144-3cd360` had a synthetic fixture declaring 12 health samples while supplying two. Expectations/fixtures were corrected, not production acceptance relaxed. Review also found missing burst-body session logging; that implementation defect was fixed and tested before the passing runs.

## USB Reconnection and One Hardware Attempt

After the user checked connections and reconnected USB, one new formal normal-load attempt was made with the unchanged release ELF `E77A3AD8746695CCD223314D0F2507D47F75658C382E4206631B5E368221D144`.

- Plan: `runs/mpu-timing-normal-load/20261029-v2/plan.json`.
- HIL: `runs/mpu-timing-metrics-hil/20261029-235111-d16a34`.
- Flash receipt: `runs/flash/20261029_235118_f411-nucleo`.
- The unique ST-Link and COM6 parent matched `02290191523200213638414B`; COM6 was not opened.
- Probe open again reported `JtagNoDeviceConnected`, surfaced while setting the requested 1800 kHz protocol speed. This does not establish that the speed itself is unsupported.
- The flash stage exited 1 before programming began. There was no Flash readback, new-epoch reset, runtime observer, serial load or metrics capture.
- Owned stage process exited, with no timeout, live parent or unknown process tree. Recorded board state remains `flash-attempted-state-unverified`; no assertion is made about the currently running firmware.
- No second attempt, pressure/error hardware batch or automatic firmware restoration followed.

USB enumeration works, but target SWD access remains unresolved. These logs neither identify the electrical/reset/probe cause nor demonstrate a firmware/MPU failure. The next hardware step must resolve target debug access as a separate bounded diagnostic, not repeat workload flashing until it passes.

## Remaining Acceptance

Normal/errors/pressure runtime evidence for this candidate, full pressure/log-saturation coverage, physical timing calibration and final performance/resource acceptance remain pending. No frozen task is newly signed off and the overall Goal is not complete. No existing release baseline, README, TESTING or root log update is warranted by an offline tooling change and a failed target connection; this separate report records both.
