# MPU Goal continuation checkpoint

## Goal and scope

The existing Goal is active; no replacement Goal was created. Its reference
documents remain frozen. SHA-256 was checked again during this checkpoint:

- `MPU_IMPLEMENTATION_TODO.md`: `AAC6FDF5AB667808B582E00A122D1A7C8C75138DE1B732078CDDF7A6A0AA8885`
- `MPU_NATIVE_ARCHITECTURE.md`: `24F5FF02A0FCB9CA506AF9C344BC78F34AA05F304B32C2A1D4802B0BE62227AC`

The first release remains the protected command, UART RX, UART TX and health
reference configuration, with trusted Idle. CNC remains optional. This note is
a checkpoint, not a changed acceptance contract or an N-item closure.

## Existing evidence retained

- [Current Release endurance](MPU_CURRENT_RELEASE_ENDURANCE_2026-11-03.md):
  3,601,599 ms, 30,552 successful commands, no unexpected error or retry;
  associated observed MSP usage 3,096 B.
- [Current Debug resource observation](MPU_CURRENT_DEBUG_RESOURCE_2026-11-03.md):
  two bounded loads passed; associated observed MSP usage 6,620 B.
- [Current pressure result](MPU_CURRENT_F411_PRESSURE_2026-11-03.md):
  Release SysTick maximum 125 us remains FAIL against the unchanged 100 us gate.
  Passing ordinary firmware loads do not cancel this failure.

## This checkpoint

The deferred native-DAP capability probe was checked with four passing offline
tests, then executed once against the identified F411 endpoint. Evidence is in
`runs/mpu-systick-attribution/20261103-v2/capability-fixed/`.

The probe read 25 fixed debug registers, found the CPU running and no active
watchpoint or breakpoint comparator, and verified the AP routing restoration
receipt. It did not request CPU examination, halt, reset or Flash programming;
it did not write target memory. Only AP routing was selected and restored.
Earlier unsuccessful probe records remain unchanged.

No production source, formal HIL entry, timing endpoint, threshold or frozen
document was changed. This observation does not freshly attest running firmware
identity, prove uninterrupted execution since the last smoke, attribute the
125 us sample, or satisfy physical performance acceptance.

## Next bounded step

Complete offline validation of a one-stop SysTick attribution capture and its
owned-debug-state cleanup before considering an intrusive hardware capture.
Reject ambiguous or out-of-range samples rather than reclassifying them as a
pass. Preserve the ordinary Release recovery procedure and all existing FAILs.
The full MPU Goal remains incomplete.
