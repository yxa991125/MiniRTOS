.syntax unified
.thumb
.fpu fpv4-sp-d16
.section .text
.align 2
.global __data_context_call
.type __data_context_call, %function
.thumb_func
__data_context_call:
    push {r4-r11, lr}
    sub sp, sp, #4
    ldr r1, [r0, #8]
    cbz r1, 1f
    vpush {s16-s31}
1:
    sub sp, sp, #96
    ldr r1, [r0, #12]
    sub sp, sp, r1
    str r0, [sp, #88]
    mov r12, r0
    ldr r1, [r12, #4]
    and r1, r1, #3
    mov r0, sp
    cmp r1, #2
    bhs 3f
    ldr r2, [r12, #8]
    cmp r2, #0
    ite eq
    moveq r2, #32
    movne r2, #104
    ldr r3, [r12, #12]
    add r2, r2, r3
    add r2, r2, #104
    ldr r3, [r12, #24]
    add r2, r2, r3
    sub r0, r0, r2
    add r0, r0, r1
    b 4f
3:
    cmp r1, #3
    it eq
    subeq r0, r0, #1
4:
    str r0, [r12, #56]
    movs r2, #0xCC
    strb r2, [r0, #-1]
    ldr r3, [r12, #24]
    strb r2, [r0, r3]
5:
    subs r3, r3, #1
    strb r2, [r0, r3]
    bne 5b
    ldr r2, [r12, #28]
    add r3, r12, #36
    str r0, [r3, r2, lsl #2]
    ldr r0, [r12, #8]
    cbz r0, 6f
    ldr r0, =data_fp_bank
    vldmia r0, {s0-s31}
    ldr r0, =0x00400001
    vmsr fpscr, r0
6:
    ldr r0, =data_gpr_bank
    ldmia r0, {r4-r11}
    ldr r0, [r12, #16]
    ldr r1, [r12, #20]
    add r2, r12, #36
    ldr r3, [r12, #32]
.global __data_context_svc
__data_context_svc:
    svc 1
.global __data_context_resume
__data_context_resume:
    ldr r12, [sp, #88]
    str r0, [r12, #60]
    str r1, [r12, #64]
    add r2, r12, #76
    stmia r2, {r4-r11}
    mrs r2, control
    str r2, [r12, #68]
    mov r2, sp
    str r2, [r12, #72]
    ldr r2, [r12, #8]
    cbz r2, 7f
    add r2, r12, #108
    vstmia r2!, {s0-s31}
    vmrs r3, fpscr
    str r3, [r2]
7:
    ldr r0, [r12, #56]
    add r1, r12, #240
    ldr r2, [r12, #24]
9:
    ldrb r3, [r0], #1
    strb r3, [r1], #1
    subs r2, r2, #1
    bne 9b
    ldr r2, [r12, #12]
    add sp, sp, r2
    add sp, sp, #96
    ldr r2, [r12, #8]
    cbz r2, 8f
    vpop {s16-s31}
8:
    add sp, sp, #4
    pop {r4-r11, pc}
.size __data_context_call, .-__data_context_call
.section .rodata
.align 2
data_gpr_bank:
.set i, 0
.rept 8
    .word 0x52000000 + i * 0x10101
    .set i, i+1
.endr
data_fp_bank:
.set i, 0
.rept 32
    .word 0x3E100000 + i * 0x10101
    .set i, i+1
.endr
