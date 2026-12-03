.syntax unified
.thumb
.fpu fpv4-sp-d16
.section .text
.align 2

.global __fp_seed_and_start
.type __fp_seed_and_start, %function
.thumb_func
__fp_seed_and_start:
    ldr r0, =boot_bank
    vldmia r0!, {s0-s31}
    ldr r0, =0x00c00002
    vmsr fpscr, r0
    b __fp_trusted_start

.global __fp_first_entry
.type __fp_first_entry, %function
.thumb_func
__fp_first_entry:
    mov r4, r0
    mrs r1, control
    str r1, [r4, #272]
    b capture_first

.global __fp_second_entry
.type __fp_second_entry, %function
.thumb_func
__fp_second_entry:
    mov r4, r0
    mrs r1, control
    str r1, [r4, #272]
    movs r1, #1
    str r1, [r4, #296]
1:  ldr r1, [r4, #292]
    cmp r1, #0
    beq 1b

capture_first:
    mov r0, r4
    vstmia r0!, {s0-s31}
    vmrs r1, fpscr
    str r1, [r0]
    mrs r1, control
    str r1, [r4, #276]
    mov r0, r4
    movs r1, #1
    bl __fp_captured

fp_loop:
    ldr r1, [r4, #288]
    cmp r1, #1
    ite eq
    ldreq r0, =first_bank
    ldrne r0, =second_bank
    vldmia r0!, {s0-s31}
    ldr r1, [r0]
    vmsr fpscr, r1
    bl sleep_one
    add r0, r4, #132
    vstmia r0!, {s0-s31}
    vmrs r1, fpscr
    str r1, [r0]
    mrs r1, control
    str r1, [r4, #276]
    mov r0, r4
    movs r1, #0
    bl __fp_captured
    b fp_loop

.global __fp_basic_entry
.type __fp_basic_entry, %function
.thumb_func
__fp_basic_entry:
    mov r4, r0
    mrs r1, control
    str r1, [r4, #272]
    movs r1, #1
    str r1, [r4, #284]
2:  bl sleep_one
    mrs r1, control
    str r1, [r4, #276]
    ldr r1, [r4, #264]
    adds r1, #1
    str r1, [r4, #264]
    b 2b

.thumb_func
sleep_one:
    ldr r0, =0x43580102
    ldr r1, =0xc0010700
    ldr r2, =one_ms
#ifdef CORTEXOS_FP_IDLE_WINDOW
    ldr r3, [r4, #264]
    cmp r3, #CORTEXOS_FP_IDLE_AFTER
    it hs
    ldrhs r2, =__fp_idle_ms
#endif
    movs r3, #4
    svc 1
    str r0, [r4, #280]
    bx lr

.global __fp_irq_noise
.type __fp_irq_noise, %function
.thumb_func
__fp_irq_noise:
    ldr r0, =boot_bank
    vldmia r0!, {s0-s15}
    ldr r0, =0x00c00002
    vmsr fpscr, r0
    bx lr

.section .rodata
.align 2
one_ms: .word 1
#ifdef CORTEXOS_FP_IDLE_WINDOW
.global __fp_idle_ms
.type __fp_idle_ms,%object
__fp_idle_ms: .word CORTEXOS_FP_IDLE_MS
.size __fp_idle_ms, .-__fp_idle_ms
#endif
first_bank:
.set i, 0
.rept 32
    .word 0x11000000 + i * 0x10101
    .set i, i + 1
.endr
    .word 0x00400001
second_bank:
.set i, 0
.rept 32
    .word 0x55000000 + i * 0x10101
    .set i, i + 1
.endr
    .word 0x00800010
boot_bank:
.set i, 0
.rept 32
    .word 0x99000000 + i * 0x10101
    .set i, i + 1
.endr
