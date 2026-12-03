# SVC Tail Offline Controls

```powershell
python scripts/test/run_svc_tail_tests.py --build-meta <current-reference-timing-release>/build_meta.json
```

The entry accepts only the exact reviewed 6DA, C28, 6F8B or 39FBFD role13 Release image with
matching current sources. Each image has its own fixed instruction sites;
identities and sites cannot be mixed. Historical raw 6DA and C28 records are replayed
without treating their source inventory as a current live admission.
It checks the real executable/DWARF layout and the image-specific save/unwind instruction
signatures, then validates synthetic boundary snapshots and refusal controls.
Output goes to `runs/svc-tail-tests/`; synthetic counter differences are not CPU
measurements. No probe, serial connection, flash, QEMU or hardware transport is
opened. This is preparation for an explicitly owned two-breakpoint diagnostic,
not full SVC latency, WCET, physical clock or performance acceptance.

The 6F8B image binds `0x08018BBA` / `0x08018C1E` and pairs only with ordinary
D459 Release for restoration. The old 6DA/43E and C28/B8F pairs remain exact;
adding this mapping does not authorize device access from the offline entry.

The independent-observer 39FBFD image uses `0x08018C08` / `0x08000220`.
Its End stop has a 44 B callee frame plus an 8 B wrapper frame: saved
EXC_RETURN is at MSP+48, not MSP+40. The 32 B window's independent u16 maximum
may update before the owner is released; saturation, missing cold publication,
nonzero reserved bytes and a maximum below the original sample are refused.
Its D459 restoration uses the explicitly pinned 20261113_201508 receipt and
all 156 live source hashes. Historical receipt checks remain intact.
