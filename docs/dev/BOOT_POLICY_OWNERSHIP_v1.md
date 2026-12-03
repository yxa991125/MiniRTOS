# Boot Policy Ownership

The public trusted boot APIs still consume a `ServicePolicy` by value. Task-side
creation, reconfiguration and policy installation remain forbidden after boot.
No new policy storage or service operation is introduced.

`install_services_with_channels` and `create_boot_system_with_health` retain that
owned value in one local `Option`. Preflight borrows it immutably; critical-section
closures capture a reference rather than carrying the entire policy by value.
This avoids large owned closure environments remaining on MSP during nested
preflight and stack sampling in debug builds.

Only `commit_services` takes the policy from that local owner into the existing
`SERVICES` slot. It requires both an empty destination and a present source before
performing channel/UART installation. The destination is still published under
the same enclosing critical section. All recoverable errors precede arena/task/
service publication; rejected transactions do not install a partial policy. A
violated internal commit invariant remains fatal rather than returning a partial
boot. Deep stack sampling, health installation and trace ordering are unchanged.

No arena, guard, task/object/channel capacity, priority, watchdog contract or
timing endpoint/threshold is changed. Stack deltas require actual linked ELF
evidence; local-frame reductions alone do not prove a complete lifecycle budget
or acceptable margin. New production firmware hashes require separately tracked
physical revalidation rather than inheriting historical hardware passes.

Batch records live under `runs/mpu-boot-policy-ownership/`; the frozen goal and
architecture documents are not edited by this change.
