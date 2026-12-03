.syntax unified
.thumb
.section .text.__wrap_SVCall,"ax",%progbits
.global __wrap_SVCall
.type __wrap_SVCall,%function
.thumb_func
__wrap_SVCall:
    tst lr, #4
    beq 1f
    push {r0-r3,r12,lr}
    mrs r0, psp
    mov r1, lr
    bl __qemu_svc_entry_scratch
    cmp r0, #0
    pop.w {r0-r3,r12,lr}
    ittt ne
    movne r0, #0
    ldrne r12, =__qemu_svc_entry_live_r0
    strne r0, [r12]
    dmb
1:
    b __real_SVCall
.size __wrap_SVCall,.-__wrap_SVCall
