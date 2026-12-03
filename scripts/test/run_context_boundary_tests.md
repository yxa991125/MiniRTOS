# Native PendSV Boundary Observer Tests

Run the reviewed Python with `scripts/test/run_context_boundary_tests.py`, passing
four `--build-meta <build_meta.json>` arguments: formal ContextProbe builds of
`pendsv-legal` and `pendsv-outside-stack`, each Debug and Release.

This entry performs no device discovery, serial opening, reset or flashing.
It validates actual ELF identity, descriptors, actor instructions, kernel object
DWARF, vectors and the MPU PendSV pre-save gate. It rejects the preserved images
which compiled without that gate. Synthetic snapshots test the observer's
refusal behavior, complete integer banks, exact software-rejection fault record,
sentinels, serial admission and fixed three-snapshot nonhalting observation.
Version2 additionally bounds the fixed legal saved-frame reply under the
unchanged16384-byte Tcl cap and rejects a different otherwise in-stack PSP.

Artifacts are append-only under `runs/context-boundary-tests/`. A passing offline
result is not CPU execution, F411 boundary acceptance, N18 or Goal completion.
Native variants 1-8 and QEMU cases 0-17 retain their original meanings.
