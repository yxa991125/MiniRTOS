# Current Reference Watchdog Admission

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_reference_current_watchdog_tests.py
```

The runner uses the ordinary B8F Release receipt, actual ELF/map/DWARF and all
156 compiled inputs. It checks the image-bound member/health sleep sites and
fixed native capture/read layouts, then reuses existing legacy policy,
transaction, observer and orchestration controls. Current-image synthetic
transactions repeat the complete transaction suite, including each-write
failure cleanup and isolated OpenOCD Jim `noinit` execution.

The legacy 43E binary/layout cases remain unchanged. Its stale compiled source
manifest is deliberately rejected; the current receipt replaces only the old
literal assertion in the HIL test selection. No production admission rule is
mocked to make an ELF pass. Mock registers, reset timelines and serial are
labelled synthetic; they are not hardware watchdog, UART or timing evidence.

Results and source snapshots are under `runs/reference-current-watchdog-tests/`.
No board interface, flash, reset or QEMU is used. Physical loss/reset/recovery
must still run separately through `run_mpu_hil.ps1` with the exact current image.

An explicit `--build-meta <D459-build>/build_meta.json` selects the reviewed
D459 ordinary Release instead. Its RX worker is `0x08014666` / 942 bytes and
the selected ClockSleep SVC is `0x0801489A`; health remains `0x08001B22`.
The RX function contains another identical prefix at `0x08014876`, which is
not the reviewed stimulus site and must be refused. The new selection uses
labelled synthetic warm-smoke data, not a successful D459 board record.
The same image/source admission also supports the existing sampling suite's
`--build-meta` option; sample bounds and observation windows are unchanged.
