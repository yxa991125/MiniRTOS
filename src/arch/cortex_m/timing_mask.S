.syntax unified
.thumb
.section .text
.global __wrap___cpsid
.type __wrap___cpsid,%function
.thumb_func
__wrap___cpsid:
    push {r4,lr}
    sub sp,#16
    mrs r4,primask
    mov r1,r4
    mov r0,sp
    bl __cortexos_timing_mask_before
    orr r4,r4,r0,lsl #8
    cpsid i
    mov r0,sp
    mov r1,r4
    bl __cortexos_timing_mask_begin
    add sp,#16
    pop {r4,pc}
.size __wrap___cpsid,.-__wrap___cpsid
.global __wrap___cpsie
.type __wrap___cpsie,%function
.thumb_func
__wrap___cpsie:
    push {r4,lr}
    sub sp,#16
    mrs r0,primask
    bl __cortexos_timing_mask_take
    mov r4,r0
    cpsie i
    cmp r4,#0
    beq 1f
    mov r0,sp
    movs r1,#1
    bl __cortexos_timing_mask_capture
    orr r1,r4,r0,lsl #8
    mov r0,sp
    bl __cortexos_timing_mask_end
1:
    add sp,#16
    pop {r4,pc}
.size __wrap___cpsie,.-__wrap___cpsie
