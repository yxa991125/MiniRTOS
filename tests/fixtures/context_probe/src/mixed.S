.syntax unified
.thumb
.fpu fpv4-sp-d16
.section .text.__mixed_entry_raw,"ax",%progbits
.align 2
.global __mixed_entry_raw
.type __mixed_entry_raw,%function
.thumb_func
__mixed_entry_raw:
    ldr r0, =MIXED_STATE
    mrs r1, control
    str r1, [r0]
1:
    ldr r1, [r0, #12]
    adds r1, #1
    str r1, [r0, #28]
    ldr r1, =__mixed_gpr_bank
    ldmia r1, {r4-r11}
    ldr r1, =__mixed_fp_bank
    vldmia r1!, {s0-s31}
    ldr r2, [r1]
    vmsr fpscr, r2
.global __mixed_spin_begin
__mixed_spin_begin:
    ldr r1, [r0, #12]
    ldr r2, [r0, #28]
    cmp r1, r2
    blo __mixed_spin_begin
.global __mixed_spin_end
__mixed_spin_end:
    add r1, r0, #48
    stmia r1, {r4-r11}
    add r1, r0, #80
    vstmia r1!, {s0-s31}
    vmrs r2, fpscr
    str r2, [r1]
    mrs r2, control
    str r2, [r0, #4]
    bl __mixed_cycle
    cmp r0, #0
    bne __mixed_park
    ldr r0, =MIXED_STATE
    b 1b
.size __mixed_entry_raw, .-__mixed_entry_raw
.section .rodata.__mixed_banks,"a",%progbits
.align 2
.global __mixed_gpr_bank
.type __mixed_gpr_bank,%object
__mixed_gpr_bank:
.set i,0
.rept 8
    .word 0x77000000 + i * 0x10101
    .set i,i+1
.endr
.size __mixed_gpr_bank, .-__mixed_gpr_bank
.global __mixed_fp_bank
.type __mixed_fp_bank,%object
__mixed_fp_bank:
.set i,0
.rept 32
    .word 0x66000000 + i * 0x10101
    .set i,i+1
.endr
    .word 0x00c00002
.size __mixed_fp_bank, .-__mixed_fp_bank
