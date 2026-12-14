.syntax unified
.thumb
.macro fault_handler name
.global \name
.type \name, %function
.thumb_func
\name:
    cpsid i
    tst lr, #4
    ite eq
    mrseq r0, msp
    mrsne r0, psp
    mov r1, lr
    /* Fatal path never resumes: keep the original frame pointer, discard MSP parents. */
    ldr r2, =_stack_start
    msr msp, r2
    isb
    b __cortexos_memory_fault
.size \name, . - \name
.endm

fault_handler MemoryManagement
fault_handler HardFault
fault_handler BusFault
fault_handler UsageFault
