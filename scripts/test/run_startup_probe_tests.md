# Startup Probe Observer Tests

`runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_startup_probe_tests.py --build-matrix <matrix.json>`

Requires ten explicit startup-probe cases in both debug/release from formal
builds. Binds actual ELF/DWARF workers, private kernel variables and commit
addresses; tests the fixed mutation, published headers/initial frames, phase,
old pending requests, conflicting byte-field aliases, exact serial and stable
stop refusal. Five offline groups never claim native arm or watchdog acceptance.
Artifacts/source hashes go to runs/startup-probe-tests, including failures.
