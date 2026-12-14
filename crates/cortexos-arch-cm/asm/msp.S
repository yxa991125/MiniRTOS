.syntax unified
.thumb

.section .uninit.cortexos_msp_paint,"aw",%nobits
.align 2
.global __cortexos_msp_paint_cookie
__cortexos_msp_paint_cookie:
    .space 4

.section .text.__cortexos_msp_paint,"ax",%progbits
.align 2
.global __pre_init
.global __cortexos_msp_paint
.type __pre_init, %function
.type __cortexos_msp_paint, %function
.thumb_func
__pre_init:
.thumb_func
__cortexos_msp_paint:
    mrs r0, ipsr
    cbnz r0, 3f
    mrs r0, control
    tst r0, #3
    bne 3f
    ldr r0, =_stack_end
    ldr r1, =_stack_start
    subs r2, r1, r0
    bls 4f
    tst r1, #7
    bne 4f
    ldr r3, =__cortexos_msp_size
    cmp r2, r3
    bne 4f
    mrs r12, msp
    cmp r12, r0
    blo 4f
    cmp r12, r1
    bhi 4f
    tst r0, #7
    bne 4f
    tst r12, #7
    bne 4f
    ldr r3, =__cortexos_msp_paint_cookie
    movs r2, #0
    str r2, [r3]
    ldr r2, =0xA55AB007
1:
    cmp r0, r12
    bhs 2f
    str r2, [r0], #4
    b 1b
2:
    ldr r2, =0x4D535031
    str r2, [r3]
    dmb
3:
    bx lr
4:
    cpsid i
    wfi
    b 4b
.size __pre_init, . - __pre_init
.size __cortexos_msp_paint, . - __cortexos_msp_paint
