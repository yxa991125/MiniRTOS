# Serial Byte Diagnostic Tests

Offline only; neither entry opens a real serial port or accesses a probe.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_app_serial_byte_tests.ps1
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_serial_byte_tests.py
```

The PowerShell suite uses scripted byte reads for fragment/CRLF boundaries,
Latin1 preservation, timeout prefixes, startup tails, exclusive ownership,
buffer limits, strict invalid-character rejection and the unchanged default
ReadLine path. It does not emulate the Windows UART/USB driver.

The Python suite verifies contiguous raw-byte/line correspondence, damaged
record refusal, fixed candidate preparation, ordinary-resource separation and
formal mode exclusivity. Test source hashes and original failures remain under
`runs/app-serial-byte-tests/` and `runs/serial-byte-tests/`.
