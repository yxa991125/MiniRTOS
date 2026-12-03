# Fixed CTS Observation Policy Tests

Run `run_reference_cts_tests.py` with the existing stack-audit Python environment
(pyelftools, capstone and tkinter). Results go to a new
`runs/reference-cts-tests/<timestamp-id>/` directory; old results are not changed.

This is an offline tool test, not an alternative hardware entry. It binds the
ordinary 43E Release ELF, native channel owner and scalar layout, and compares
them with the previous retained layout. Synthetic register words test exact
asynchronous mode, PA0/EXTI ownership, partial restoration and CTS-only status
clearing. All 1024 status combinations plus 3072 late flag arrivals are checked
under documented register semantics, not under an emulated USART.

The generated fixed read-only Tcl fragment is executed in a local Tcl interpreter
with synthetic `read_memory` and `get_reg`. It requires a previously owned,
halted, noncritical Thread boundary, rejects a borrowed channel owner, and
double-reads only the two fixed channel slots. Python independently rejects
missing/duplicate/reordered or changed receipts, bad word encodings, invalid
metadata, saturation, missing full-queue drops and reliable-output losses.

The library does not open an endpoint, halt the CPU, write a register or
provide a hardware CLI. It cannot establish exclusive hardware ownership or
that the CPU stayed halted between reads. The future formal `run_mpu_hil.ps1`
transaction must establish those facts, preserve the original serial deadlines,
bound the live hold and recovery, prove task/watchdog progress, and retain raw
serial accounting before hardware acceptance. No physical timing claim follows.
