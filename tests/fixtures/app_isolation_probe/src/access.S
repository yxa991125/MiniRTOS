.syntax unified
.thumb
.section .text.app_isolation_access,"ax",%progbits
.balign 2
.global app_isolation_read
.type app_isolation_read,%function
.thumb_func
app_isolation_read:
    ldr r0, [r0]
    bx lr
.size app_isolation_read, .-app_isolation_read
.global app_isolation_write
.type app_isolation_write,%function
.thumb_func
app_isolation_write:
    str r1, [r0]
    bx lr
.size app_isolation_write, .-app_isolation_write
.global app_isolation_execute
.type app_isolation_execute,%function
.thumb_func
app_isolation_execute:
    bx r0
.size app_isolation_execute, .-app_isolation_execute
.global app_isolation_failed
.type app_isolation_failed,%function
.thumb_func
app_isolation_failed:
    udf #1
    b app_isolation_failed
.size app_isolation_failed, .-app_isolation_failed
#ifdef CORTEXOS_REFERENCE_FAULT
.global app_isolation_usage
.type app_isolation_usage,%function
.thumb_func
app_isolation_usage:
    udf #2
    b .
.size app_isolation_usage, .-app_isolation_usage
.global app_isolation_stack
.type app_isolation_stack,%function
.thumb_func
app_isolation_stack:
    mov sp, r0
    svc #1
    udf #3
    b .
.size app_isolation_stack, .-app_isolation_stack
.global app_isolation_kernel_fault
.type app_isolation_kernel_fault,%function
.thumb_func
app_isolation_kernel_fault:
    udf #4
    b .
.size app_isolation_kernel_fault, .-app_isolation_kernel_fault
#endif
