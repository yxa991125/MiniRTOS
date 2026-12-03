//! Opt-in measurement markers. No counter is exposed in a task MPU region.
use super::{BasicFrame, Reply, TaskPrivilege, hardware, scheduler};
use cortexos_timing_runtime as observer;

unsafe extern "C" {
    fn __cortexos_timing_fixture_sequence()->u32;
    static CORTEXOS_TIMING_WINDOW:u8;
    static CORTEXOS_TIMING_SVC_DEFERRED:u8;
}

#[inline(always)]
pub(super) fn call(selector:u32, handle:u32, pointer:usize, len:usize)->Reply {
    let result=unsafe{observer::envelope_call(selector,handle,pointer as u32,len as u32)};
    Reply{status:result as u32,value:(result>>32)as u32}
}

#[unsafe(naked)]
#[unsafe(no_mangle)]
unsafe extern "C" fn __cortexos_svc_marker() {
    core::arch::naked_asm!(
        "push {{r4,lr}}",
        ".if {stages}","ldr r0, =0xe0001004","ldr r0, [r0]","bl {stage_begin}",".endif",
        // END is read before validation; validation may only add positive cost
        // after the sample. START is sampled after validation and mask release.
        ".if {test_io}",
        "bl {sequence}","mov r3, r0","movs r2, #84","mul r2, r3, r2",
        "mrs r0, psp","ldr r1, [sp, #4]",
        ".else",
        "mrs r0, psp",
        ".if {stages}","ldr r1, [sp, #4]",".else","mov r1, lr",".endif",
        "ldr r2, =0xe0001004","ldr r2, [r2]",
        "ldr r3, =CORTEXOS_TIMING_SOURCE","ldr r3, [r3]",
        "cbz r3, 1f","ldr r3, [r3]","1:",
        ".endif",
        "mov r4, r2","bl {dispatch}",
        "cmp r0, #1","beq 8f","pop.w {{r4,lr}}","cbz r0, 9f",
        ".if {test_io}",
        "push {{r0,lr}}","bl {sequence}","mov r2, r0","movs r3, #84","mul r3, r2, r3",
        "pop.w {{r0,lr}}","str r2, [r0, #4]","str r3, [r0]",
        ".else",
        "ldr r1, =CORTEXOS_TIMING_SOURCE","ldr r1, [r1]","ldr r1, [r1]",
        "str r1, [r0, #4]","ldr r1, =0xe0001004","ldr r1, [r1]",
        "str r1, [r0]",
        ".endif","9:","bx lr",
        // Retain the original r4/EXC_RETURN while the original service returns
        // normally here. Its argument remains the authentic EXC_RETURN.
        "8:","mrs r0, psp","ldr r1, [sp, #4]","bl __cortexos_syscall",
        ".if {test_io}",
        "bl {sequence}","movs r1, #84","mul r0, r0, r1",
        ".else","ldr r0, =0xe0001004","ldr r0, [r0]",".endif",
        "subs r0, r0, r4","mrs r1, psp","ldr r1, [r1, #16]",
        "bl {handler}",
        ".if {stages}","bl {stage_handler}",".endif",
        // This additive read follows the original handler publisher. Keep each
        // count in its armed task page until that task reaches its END marker.
        ".if {test_io}",
        "bl {sequence}","movs r1, #84","mul r0, r0, r1",
        ".else","ldr r0, =0xe0001004","ldr r0, [r0]",".endif",
        "subs r0, r0, r4",
        "ldr r2, ={window}","ldrb.w r3, [r2, #{phase}]","dmb",
        "cmp r3, #2","beq 6f","cmp r3, #3","bne 7f",
        "6:","mrs r1, psp","ubfx r1, r1, #12, #3",
        "ldr r2, ={deferred}","ldr.w r3, [r2, r1, lsl #2]","cbz r3, 7f",
        "cmn r3, #1","it ne","mvnne r0, #1",
        "str.w r0, [r2, r1, lsl #2]",
        "7:",".if {queue_cost}","bl {queue_handler}",".endif",
        ".if {stages}","bl {stage_finish}",".endif","pop.w {{r4,lr}}","bx lr",
        dispatch=sym dispatch,handler=sym observer::__cortexos_svc_handler_report,
        window=sym CORTEXOS_TIMING_WINDOW,phase=const observer::DEFERRED_PHASE_OFFSET,
        deferred=sym CORTEXOS_TIMING_SVC_DEFERRED,
        test_io=const observer::TEST_IO as u32,sequence=sym __cortexos_timing_fixture_sequence,
        stages=const cfg!(feature="mpu-svc-stages") as u32,
        stage_begin=sym observer::stages::begin,stage_finish=sym observer::stages::finish,
        stage_handler=sym stage_handler,
        queue_cost=const cfg!(feature="mpu-queue-cost") as u32,
        queue_handler=sym queue_handler,
    );
}

extern "C" fn stage_handler() { observer::stages::point(observer::stages::Point::HandlerPublished); }
extern "C" fn queue_handler(cycles: u32) {
    #[cfg(feature="mpu-queue-cost")]
    crate::queue_cost_fixture::handler(cycles);
    #[cfg(not(feature="mpu-queue-cost"))]
    let _ = cycles;
}

extern "C" fn dispatch(sp:*mut u32,exc_return:u32,end:u32,end_ticks:u32)->*mut BasicFrame {
    // A tag, never dereferenced: forward to the original checked SVC gate.
    const FORWARD:*mut BasicFrame=1usize as *mut BasicFrame;
    let bytes=if exc_return&16==0{104}else{32};
    let Some(privilege)=scheduler::svc_frame_privilege(sp as usize,bytes) else {return FORWARD};
    let frame=unsafe{&mut *sp.cast::<BasicFrame>()};
    if !matches!(frame.r0,250|251) {return FORWARD}
    let TaskPrivilege::Protected(domain)=privilege else {
        observer::envelope_fail(); return core::ptr::null_mut()
    };
    let expected=if domain.allows_fpu(){0xffff_ffed}else{0xffff_fffd};
    let total=bytes+if frame.xpsr&(1<<9)!=0{4}else{0};
    let instruction=(frame.pc as usize).checked_sub(2);
    if exc_return!=expected || !domain.stack_contains(sp as usize,total)
        || !instruction.is_some_and(|pc|pc&1==0 && hardware::FLASH.contains(pc,2)
            && unsafe{(pc as *const u16).read()}==0xdf01)
    {
        observer::envelope_fail(); return core::ptr::null_mut()
    }
    match frame.r0 {
        250=>{
            #[cfg(feature="mpu-queue-cost")]
            crate::queue_cost_fixture::start_marker(domain.arena.start,scheduler::envelope_switch_count());
            frame.r0=0;frame.r1=0;
            frame.r2=u32::from(observer::envelope_start(domain.arena.start,scheduler::envelope_switch_count()));
            if frame.r2==1 { frame as *mut BasicFrame } else {core::ptr::null_mut()}
        }
        251=>{
            let result=frame.r3;
            #[cfg(feature="mpu-queue-cost")]
            crate::queue_cost_fixture::end_marker(domain.arena.start,
                end.wrapping_sub(frame.r1),end_ticks.wrapping_sub(frame.r2),result,scheduler::envelope_switch_count());
            if result&!0x103!=0 || result&3==3 {observer::envelope_fail()}
            else if result&0x100!=0 && result&3!=2 {
                observer::envelope_finish(domain.arena.start,
                    end.wrapping_sub(frame.r1),end_ticks.wrapping_sub(frame.r2),scheduler::envelope_switch_count());
            }
            core::ptr::null_mut()
        }
        _=>{observer::envelope_fail();core::ptr::null_mut()}
    }
}
