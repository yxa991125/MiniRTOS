# Reference Fault HIL Offline Controls

```powershell
runs/tooling/stack-audit-py312/Scripts/python.exe scripts/test/run_reference_fault_hil_tests.py --build-matrix <current-role14-matrix> --powershell <powershell.exe> --openocd <reviewed-openocd.exe> --openocd-scripts <reviewed-scripts> --probe-rs <probe-rs.exe>
```

Requires the 69 actual release selections from the formal build entry. All plans
bind actual ELF/DWARF, private domains, fault sites, reset-reason discriminants,
boot vectors and current source inventories. No hardware is accessed.

Nine test bodies cover all actual plans with synthetic RAM/serial observations,
policy confusion, unchanged disabled-stop timing, reset cause/clear fault/MPU and
feed progress, truncated/corrupt UART data, extra resets, late/incomplete transport,
owned serial cleanup and the real PowerShell collector with a fake SerialPort.
That fake responds only to the expected IO.Ports.SerialPort constructor; its
ready/arm/stop sequence verifies the 100 ms quiet drain without opening a device.

Actual reference backend preflight remains offline. Real PowerShell entry checks
reject mixed modes before process/device selection. The existing legacy HIL and
observation suites must also be run against current role10 representatives after
changes to shared helpers. Synthetic success is not a hardware reset or stop.

The appended diagnostic cases reject a guessed PC/address for failed stacking,
a frame different from guard-16, absent nonzero invalid-address stimulus or incorrect
exception/validity bits. These are synthetic negative controls, not CPU evidence.
Protocol v2 also accepts nonseed/aliased raw invalid values, since Cortex-M4 does
not provide two independently retained software-seed registers. The published
record must still contain neither invalid payload nor validity flag.

The five appended trusted-boundary plans also require record-before-output,
actual held-borrow observations and return from the production fault formatter.
The UART-disabled case requires the actual clock off and boot-only serial plus
RAM evidence; adding a serial fault record is rejected. Enabled UART-disabled
is not supported by this protocol and must be rejected before any device action.

The enabled fixture injects on software boot and uses normal reference workers
after an IWDG cause. UART health stack samples before the explicit 15-second
warmup are retained but not counted as complete accepted samples. Both the UART
and RAM halves, original reset/readback evidence and clean owned-process shutdown
are required by formal HIL. This suite alone closes no N entry or whole Goal.
