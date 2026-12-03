# F411 LSE Clock Capture

The `lse-capture` case is a trusted measurement fixture, separate from the
protected APP. It uses HSI/PLL and the production DWT/TIM2 initialization, then
captures LSE on TIM5 CH4 through the internal TI4 remap. It does not change HSI
trim, the PLL source, RTC selection, backup reset, GPIO routing or Option Bytes.

Build with `scripts/build/build_board.ps1 -Board f411-nucleo -Profile release
-Mode timing-probe -TimingCase lse-capture`. The ELF has role 9, variant 6;
variants 1 through 5 retain their existing identities.

Run offline controls with the project Python environment:

```powershell
python scripts/test/run_timing_lse_tests.py --build-meta <lse-build-meta> --output <new-runs-directory>
```

Use `scripts/test/run_mpu_hil.ps1` with `-TimingProbe -TimingLseCapture`,
explicit `-BuildMeta`, `-TimingRestoreBuildMeta`, `-Probe`, `-Port`,
`-OpenOcd`, `-OpenOcdScripts`, `-Python`, `-ConfirmF411` and
`-MotionDisconnected`. The current restore is the byte-identical ordinary
DB74 Release image with a current build source inventory.

The formal entry verifies sources, native identities, the fixture stack, the
selected endpoint and the complete Flash image. One checked reset precedes
one arm write to the fixture-owned record. There is no halt during acquisition.
LSE startup is limited to 504 million CPU cycles; capture is limited to 8.4
million cycles. There are 129 captures of every eighth rising edge, covering
1024 LSE periods. Overcapture and incomplete or unstable records are refused.
Owned TIM5/LSE/PWR fields are restored without backup reset. Ordinary APP
restoration includes complete Flash comparison and strict new-boot five-command
smoke. No measurement retry follows a failure.

The result preserves CCR/SR, DWT/TIM2 brackets and before/during/after registers.
It establishes a frequency ratio. A physical frequency interval additionally
needs an explicit applicable reference-error budget; unknown terms are not
filled with zero. It does not calibrate historical load windows or measure the
complete SVC processing path by itself.
