.syntax unified
.thumb

.section .text.__wrap_Reset,"ax",%progbits
.global __wrap_Reset
.type __wrap_Reset, %function
.thumb_func
__wrap_Reset:
    cpsid i
1:  wfi
    b 1b
.size __wrap_Reset, . - __wrap_Reset

/* Keep the real startup graph, but never branch to it from the audit vector. */
.section .rodata.cortexos_entry_audit,"a",%progbits
.balign 4
.global CORTEXOS_ENTRY_AUDIT_RESET
.type CORTEXOS_ENTRY_AUDIT_RESET, %object
CORTEXOS_ENTRY_AUDIT_RESET:
    .word __real_Reset
    .asciz "CORTEXOS_LINK_AUDIT_ONLY_V1"
    .asciz "CORTEXOS_NORMAL_ENTRY_AUDIT_V1"
.size CORTEXOS_ENTRY_AUDIT_RESET, . - CORTEXOS_ENTRY_AUDIT_RESET
