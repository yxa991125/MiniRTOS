# Boot Policy Population

Normal four-role reference startup constructs a fresh `ServicePolicyBuilder` in
`reference_boot::commit`. `Manifest::populate_policy` defines the same objects and
grants by mutable reference, returning only `Result<(), ServicePolicyError>`.
The caller finishes the builder only after population succeeds, then enters the
existing all-resource boot transaction.

This separates grant construction from the large `Result<ServicePolicy, _>`
return and transfer temporaries that otherwise remain resident together in debug
MSP frames. The returning `Manifest::policy` API is retained and delegates to the
same population helper. The helper is trusted boot configuration, not a new
task-side system call or a callback registered by an application task. Its caller
must supply a fresh builder; both production entry paths do so.

Objects, grant directions, identity validation, capacities, service installation,
preflight errors and atomic publication semantics do not change. Partial local
builder contents on failure are not installed. No static scratch policy, heap
allocation, shared application state, unsafe code or expanded mapping is added.

The host regression checks both construction routes against the independent
allowlist for all 840 valid role/PID assignments. Actual native ELF evidence and
existing concrete stack inspectors are needed to claim any stack-bound change;
local frame savings and a single path contribution are not full resource or
physical acceptance. Records are under `runs/mpu-boot-policy-budget/`.
