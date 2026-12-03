.syntax unified
.thumb
.section .text

/* Reference-only observer. The exclusion interval is the union of PRIMASK and
 * BASEPRI, not one sample for each nested write. No kernel bank is touched by
 * the priority-zero capture IRQ. Callee-saved registers and 8-byte SP alignment
 * are preserved across the out-of-line, optimized observer. */
.macro apply_mask kind
    .if \kind == 0
        cpsid i
    .elseif \kind == 1
        cpsie i
    .elseif \kind == 2
        msr basepri_max, r6
    .else
        msr basepri, r6
    .endif
    dsb
    isb
.endm

.macro observe_mask name,kind
.global \name
.type \name,%function
.thumb_func
\name:
    push {r4-r6,lr}
    sub sp,#16
    uxtb r6,r0
    mrs r4,primask
    mrs r5,basepri
    orrs r4,r5
    cmp r4,#0
    it ne
    movne r4,#1
    .if \kind == 0
        movs r5,#1
    .elseif \kind == 1
        mrs r5,basepri
    .elseif \kind == 2
        orr r5,r4,r6
    .else
        mrs r5,primask
        orrs r5,r6
    .endif
    cmp r5,#0
    it ne
    movne r5,#1
    cmp r4,#0
    beq .Lnot_masked\@
    cmp r5,#0
    beq .Lleave\@
.Lenter\@:
    cbnz r4,.Lnested\@
    mov r0,sp
    mov r1,r4
    bl __cortexos_timing_mask_before
    orr r4,r4,r0,lsl #8
.Lapply\@:
    apply_mask \kind
    tst r4,#2
    bne .Lreturn\@
    mov r0,sp
    mov r1,r4
    bl __cortexos_timing_mask_begin
    b .Lreturn\@
.Lnot_masked\@:
    cmp r5,#0
    bne .Lenter\@
    apply_mask \kind
    b .Lreturn\@
.Lnested\@:
    /* A true result proves that begin(1) has no state change in this SVC.
     * All other states retain the original validation and failure path. */
    bl __cortexos_timing_svc_nested_ready
    orr r4,r4,r0,lsl #1
    b .Lapply\@
.Lleave\@:
    movs r0,#1
    bl __cortexos_timing_mask_take
    mov r4,r0
    apply_mask \kind
    cmp r4,#0
    beq .Lreturn\@
    mov r0,sp
    movs r1,#1
    bl __cortexos_timing_mask_capture
    orr r1,r4,r0,lsl #8
    mov r0,sp
    bl __cortexos_timing_mask_end
.Lreturn\@:
    add sp,#16
    pop {r4-r6,pc}
.size \name,.-\name
.endm

observe_mask __wrap___cpsid,0
observe_mask __wrap___cpsie,1
observe_mask __wrap___basepri_max,2
observe_mask __wrap___basepri_w,3
