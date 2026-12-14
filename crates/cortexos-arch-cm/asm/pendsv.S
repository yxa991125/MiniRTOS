.syntax unified
.thumb

.extern __cortexos_switch_context

.global PendSV
.type PendSV, %function
.thumb_func
PendSV:
    mrs r0, psp
    isb
#ifdef CORTEXOS_MPU
    mrs r2, control
    orr r2, r2, #2
    /* Exception entry clears live FPCA; an eager extended return must restore it. */
    tst lr, #0x10
    it eq
    orreq r2, r2, #4
    mov r1, lr
    mrs r3, primask
    cpsid i
    /* Aligned MSP scratch: no outgoing-task write or FP instruction before validation. */
    stmdb sp!, {r0-r12, lr}
    bl __cortexos_validate_outgoing
    cmp r0, #1
    beq .Lsave_validated
    cmp r0, #2
    beq .Ldiscard_deleted
    ldr r0, [sp]
    ldr r1, [sp, #4]
    /* Fail-stop on the trusted exception stack, retaining the authentic PSP/return. */
    ldr r2, =_stack_start
    msr msp, r2
    isb
    b __cortexos_memory_fault
.Lsave_validated:
    ldmia sp!, {r0-r12, lr}
#endif
#if defined(__ARM_FP) && (__ARM_FP > 0)
    tst lr, #0x10
    it eq
    vstmdbeq r0!, {s16-s31}
#endif
#ifndef CORTEXOS_MPU
    mrs r2, control
    /* Handler reads SPSEL as zero; this saved context always returns on PSP. */
    orr r2, r2, #2
#endif
    stmdb r0!, {r2, lr}
    stmdb r0!, {r4-r11}
#ifdef CORTEXOS_MPU
    msr primask, r3
.Lswitch:
#endif
    push {r3, lr}
    bl __cortexos_switch_context
    pop {r3, lr}
    ldmia r0!, {r4-r11}
    ldmia r0!, {r2, lr}
#if defined(__ARM_FP) && (__ARM_FP > 0)
    tst lr, #0x10
    it eq
    vldmiaeq r0!, {s16-s31}
#endif
    msr psp, r0
    msr control, r2
    isb
    bx lr
#ifdef CORTEXOS_MPU
.Ldiscard_deleted:
    ldmia sp!, {r0-r12, lr}
    /* A trusted self-deleted task has no TCB and will never be restored. */
    movs r0, #0
    msr primask, r3
    b .Lswitch
#endif
.size PendSV, . - PendSV
