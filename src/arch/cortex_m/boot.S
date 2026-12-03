.syntax unified
.thumb

.global __cortexos_first_sp
.section .bss
.align 3                 /* 8-byte alignment */
__cortexos_first_sp:
    .word 0

.section .text
.align 2

.global __start_first_task
.type   __start_first_task, %function
__start_first_task:
    /* r0 = software frame base: R4-R11, CONTROL, EXC_RETURN. */
    ldr r1, =__cortexos_first_sp
    str r0, [r1]

    svc 0

1:  b 1b
.size __start_first_task, . - __start_first_task

/* Export both names to match cortex-m-rt expectations */
.global SVCall
.global SVCall_Handler
.type   SVCall, %function
.type   SVCall_Handler, %function

.thumb_func
SVCall_Handler:
SVCall:
    /* A PSP caller cannot enter the one-shot MSP bootstrap path. */
    tst lr, #4
    bne 2f
    push {r3, lr}
    bl __cortexos_validate_bootstrap
    pop {r3, lr}
    /* --- 兜底修正 MSP：从向量表首项读取初始 MSP --- */
    ldr r1, =0x08000000     /* 向量表基址在 Flash */
    ldr r1, [r1]            /* 取 vector[0] = 初始 MSP */
    msr msp, r1
    isb

    /* load first_sp */
    ldr r0, =__cortexos_first_sp
    ldr r0, [r0]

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
    /* Only now may pending SysTick/PendSV tail-chain onto the valid PSP. */
    movs r1, #0
    msr basepri, r1
    dsb
    isb
    bx  lr
2:
#ifdef CORTEXOS_SVC_ENVELOPE
    /* Tail-chaining need not restore live argument registers. */
    b __cortexos_svc_marker
#else
    mrs r0, psp
    mov r1, lr
    b __cortexos_syscall
#endif

.size SVCall, . - SVCall
.size SVCall_Handler, . - SVCall_Handler
