# Reference Fault Boundary Fixtures

This supplements the build/HIL companion documentation without changing either
frozen MPU goal document. These are dedicated role14 fixtures, not normal APP.

## Selection

`build_board.ps1 -Board f411-nucleo -Profile release -Mode reference-fault-probe`
requires explicit `-AppActor command|rx|tx|health`, `-FaultCase` and
`-WatchdogPolicy disabled|enabled`. Existing variants1-48 keep their meaning.
The new variants49-56 are four roles times stale-addresses/guard-stack with
watchdog disabled;57-64 use the corresponding enabled policy. Role10 rejects
both new cases. Production grants, private types, stack sizes and arenas remain
the normal four-role reference configuration.

## Stimuli

- `stale-addresses`: trusted boot attempts distinct nonzero MMFAR/BFAR seeds while
  CFSR is clear. The chosen protected role performs the existing own-memory and
  service prechecks, then UDF2. Expect actual UsageFault/CFSR0x10000, exact UDF PC,
  nonzero raw hardware values, but neither valid address flag in the published
  record. Invalid payloads must be zero; serial diagnostics show None.
- `guard-stack`: after the same legal prechecks, a dedicated naked function moves
  the protected PSP to guard+16 and executes SVC1. Expect actual MemManage
  stacking error/CFSR0x10 and frame_sp/PSP=guard-16. The production fault handler
  must not read that failed frame: PC and fault addresses are invalid/zero, while
  task and arena identity remain available. The SVC is not a simulated fault.

Diagnostic observation protocol v2 does not require the invalid hardware values
to retain software seeds or differ from each other. Cortex-M4 shares MMFAR/BFAR
physical storage; address interpretation depends on the respective validity bit.
Both nonzero values are retained raw, never followed as pointers. The original
v1 physical failure is preserved rather than relabeled. See
[ARM DDI0439B Table4-1 footnote b](https://documentation-service.arm.com/static/5f19da2a20b7cf4bc524d99a)
and [ST PM0214 sections4.4.12-4.4.16](https://www.st.com/resource/en/programming_manual/pm0214-stm32-cortexm4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf).

Exact instructions, descriptor rows, watchdog policy and private DWARF layouts
are checked before hardware. Preseeding and naked code exist only in this
trusted diagnostic fixture; tasks receive no register-access grant or new SVC.

## Observation

Variants65/66/67 add command-selected table-held/logger-held/UART-disabled with
watchdog disabled;68/69 add watchdog-enabled table/logger cases. Other actors
and enabled UART-disabled are rejected, not silently remapped. A dedicated
linker wrap calls the real bootstrap validator, then injects the table/logger
UDF from trusted SVC context before any protected thread starts. This is not a
task privilege grant. Expect Handler/MSP returnF1 and no guessed PC; a borrowed
task table also makes domain metadata unavailable.

Only these five dedicated images use fixture module bindings that include the
production scheduler, mutex and logger implementations. An atomic32-byte state
observes first-record publication, actual held borrow at output and return from
the unchanged production fault formatter. Normal firmware has none of these
bindings/wrappers. UART-disabled turns off actual USART2 APB1 clock at bootstrap,
then causes real protected UDF2; boot-only serial is allowed only alongside its
exact RAM record/state and >=10s stable stop. The silent enabled-watchdog
combination is rejected because the current reset observer cannot prove its
initial fault. Ordinary timing/performance contracts remain unchanged.

Use only the formal `run_mpu_hil.ps1 -ReferenceFaultProbe` entry. The existing
unique endpoint, software-IWDG, complete Flash readback, independent reset, owned
serial and fixed read-only RAM observations apply unchanged. The selected case
determines expected exception/validity/frame; no failed-frame dereference or
pointer-following command is added. Disabled policy requires unchanged counters
and record over at least ten conservative host seconds. Enabled policy requires
the initial fault, one real IWDG reset, then ordinary production-worker progress.

The after-IWDG worker selection is test startup behavior, not fault-domain
recovery. These cases do not prove held-table/logger or failed physical UART
behavior, arbitrary malformed contexts, full nesting/stack margin or performance.
Builds and offline/model checks alone are not hardware acceptance. Actual batch
evidence is stored under runs/mpu-reference-diagnostic-boundaries/.
