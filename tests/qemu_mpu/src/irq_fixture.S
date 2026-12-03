.syntax unified
.thumb
.fpu fpv4-sp-d16
.section .text
.align 2

#ifndef NESTED_HANDLER
#define NESTED_HANDLER DefaultHandler
#endif
#ifndef NESTED_PEND_ADDRESS
#define NESTED_PEND_ADDRESS 0xE000E204
#endif
#ifndef NESTED_PEND_MASK
#define NESTED_PEND_MASK 32
#endif

.macro actor name, arena, floating, bank
.global \name
.type \name, %function
.thumb_func
\name:
    ldr r1, =\arena
    str r0, [r1, #356]
    mrs r2, control
    str r2, [r1, #352]
    stmia r1, {r4-r11}
.if \floating
    add r2, r1, #32
    vstmia r2!, {s0-s31}
    vmrs r3, fpscr
    str r3, [r2]
.endif
    ldr r2, [r1, #348]
    cmp r2, #0
    it ne
    subne sp, sp, #4
    orr r2, r2, #0x80000000
    str r2, [r1, #348]
1:
    ldr r0, =\bank
    ldmia r0!, {r4-r11}
.if \floating
    ldr r0, =task_fp_bank
    vldmia r0!, {s0-s31}
    ldr r1, =0x00400001
    vmsr fpscr, r1
.endif
    ldr r0, =\arena
    ldr r1, [r0, #332]
    adds r1, #1
2:
    ldr r2, [r0, #332]
    cmp r2, r1
    blo 2b
    ldr r0, =0x43580102
    ldr r1, =0xC0010700
    ldr r2, =one_ms
    movs r3, #4
    svc 0
    ldr r1, =\arena
    str r0, [r1, #344]
    ldr r0, =0x43580102
    ldr r1, =0xC0010700
    ldr r2, =one_ms
    movs r3, #4
    svc 1
    ldr r1, =\arena
    str r0, [r1, #340]
    add r0, r1, #164
    stmia r0!, {r4-r11}
.if \floating
    add r0, r1, #196
    vstmia r0!, {s0-s31}
    vmrs r2, fpscr
    str r2, [r0]
.endif
    mrs r2, control
    str r2, [r1, #336]
    ldr r2, [r1, #328]
    adds r2, #1
    str r2, [r1, #328]
    b 1b
.size \name, .-\name
.endm

actor __nested_fp_entry, 0x20010000, 1, fp_gpr_bank
actor __nested_basic_entry, 0x20018000, 0, basic_gpr_bank

.global __nested_exercise
.type __nested_exercise, %function
.thumb_func
__nested_exercise:
    mrs r2, control
    str r2, [r0, #32]
    bic r2, r2, #4
    msr control, r2
    isb
    tst r1, #2
    beq 1f
    ldr r2, =kernel_fp_bank
    vldmia r2!, {s0-s15}
    ldr r2, =0x00C00002
    vmsr fpscr, r2
1:
    tst r1, #1
    it ne
    subne sp, sp, #4
    mrs r2, msp
    str r2, [r0]
    cpsid i
    ldr r12, =NESTED_PEND_ADDRESS
    movs r3, #NESTED_PEND_MASK
    str r3, [r12]
    dsb
    cpsie i
.global __nested_resume_begin
__nested_resume_begin:
    isb
    movw r3, #1024
2:
    ldr r2, [r0, #28]
    ldr r12, [r0, #116]
    cmp r2, r12
    bhs 3f
    subs r3, #1
    bne 2b
3:
.global __nested_resume_end
__nested_resume_end:
    mrs r2, msp
    str r2, [r0, #4]
    tst r1, #2
    beq 4f
    add r2, r0, #36
    vstmia r2!, {s0-s15}
    vmrs r3, fpscr
    str r3, [r2]
4:
    tst r1, #1
    it ne
    addne sp, sp, #4
    ldr r2, [r0, #32]
    msr control, r2
    isb
    bx lr
.size __nested_exercise, .-__nested_exercise

.global NESTED_HANDLER
.type NESTED_HANDLER, %function
.thumb_func
NESTED_HANDLER:
    mrs r0, msp
    mov r1, lr
    push {r3, lr}
    bl __nested_irq_observe
    pop {r3, lr}
    ldr r0, =irq_noise_bank
    vldmia r0!, {s0-s15}
    ldr r0, =0x00800010
    vmsr fpscr, r0
    movs r0, #0x11
    movs r1, #0x22
    movs r2, #0x33
    movs r3, #0x44
    mov r12, r3
    bx lr
.size NESTED_HANDLER, .-NESTED_HANDLER

.section .rodata
.align 2
one_ms: .word 1
fp_gpr_bank:
.set i, 0
.rept 8
    .word 0x41000000 + i * 0x10101
    .set i, i+1
.endr
basic_gpr_bank:
.set i, 0
.rept 8
    .word 0x52000000 + i * 0x10101
    .set i, i+1
.endr
task_fp_bank:
.set i, 0
.rept 32
    .word 0x3F100000 + i * 0x10101
    .set i, i+1
.endr
kernel_fp_bank:
.set i, 0
.rept 16
    .word 0x71000000 + i * 0x10101
    .set i, i+1
.endr
irq_noise_bank:
.set i, 0
.rept 16
    .word 0x99000000 + i * 0x10101
    .set i, i+1
.endr
