//! Single SVC writer; UART priority zero never accesses this diagnostic bank.
//! The debugger may arm/reset only while halted, and read after disarming.
#[path = "../svc_stage_state.rs"]
pub mod state;
pub use state::Point;
#[cfg(all(feature = "svc-stages", feature = "test-io"))]
compile_error!("SVC stage cycles require the hardware DWT, not synthetic test I/O");

#[cfg(feature = "svc-stages")]
mod enabled {
    use super::state::{CAPACITY, Record};
    use core::{cell::UnsafeCell, sync::atomic::{AtomicU32, Ordering}};
    #[repr(C)]
    pub struct Capture {
        pub armed: AtomicU32,
        pub operation_filter: AtomicU32,
        pub count: AtomicU32,
        active: UnsafeCell<u32>,
        records: UnsafeCell<[Record; CAPACITY]>,
        calibration: UnsafeCell<[u32; 4]>,
    }
    unsafe impl Sync for Capture {}
    #[used]
    #[unsafe(no_mangle)]
    pub static CORTEXOS_SVC_STAGES: Capture = Capture {
        armed: AtomicU32::new(0), operation_filter: AtomicU32::new(1),
        count: AtomicU32::new(0), active: UnsafeCell::new(0),
        records: UnsafeCell::new([Record::new(); CAPACITY]),
        calibration: UnsafeCell::new([0; 4]),
    };
    const _: () = assert!(core::mem::size_of::<Capture>() == 992);
    #[inline(always)]
    pub fn with(f: impl FnOnce(&mut Record)) {
        let c = &CORTEXOS_SVC_STAGES;
        // No other CPU context writes the bank; count changes only in finish().
        if c.armed.load(Ordering::Relaxed) != 1 || unsafe { c.active.get().read() } == 0 { return; }
        let i = c.count.load(Ordering::Relaxed) as usize;
        if i < CAPACITY { f(unsafe { &mut (*c.records.get())[i] }); }
    }
    pub fn begin(cycles: u32) {
        let c = &CORTEXOS_SVC_STAGES;
        unsafe { c.active.get().write(0); }
        if c.armed.load(Ordering::Relaxed) != 1 { return; }
        let i = c.count.load(Ordering::Relaxed) as usize;
        if i >= CAPACITY { c.armed.store(0, Ordering::Release); return; }
        unsafe { c.active.get().write(1); }
        with(|r| { *r = Record::new(); r.stamp(super::Point::P1, cycles); });
    }
    pub fn identify(operation: u32, arena: u32) {
        let filter = CORTEXOS_SVC_STAGES.operation_filter.load(Ordering::Relaxed);
        if filter != 0 && filter != operation {
            unsafe { CORTEXOS_SVC_STAGES.active.get().write(0); }
            return;
        }
        with(|r| { r.operation = operation; r.arena = arena; });
    }
    pub fn discard() {
        unsafe { CORTEXOS_SVC_STAGES.active.get().write(0); }
    }
    pub fn boot_filter(operation: u32) {
        assert_eq!(CORTEXOS_SVC_STAGES.count.load(Ordering::Relaxed), 0);
        assert_eq!(unsafe { *CORTEXOS_SVC_STAGES.active.get() }, 0);
        CORTEXOS_SVC_STAGES.operation_filter.store(operation, Ordering::Release);
    }
    pub fn finish() {
        super::point(super::Point::P7);
        let c = &CORTEXOS_SVC_STAGES;
        let mut selected = false;
        with(|r| { selected = r.operation != 0; r.sequence = c.count.load(Ordering::Relaxed) + 1; });
        unsafe { c.active.get().write(0); }
        if selected {
            let next = c.count.load(Ordering::Relaxed) + 1;
            c.count.store(next, Ordering::Release);
            if next == CAPACITY as u32 { c.armed.store(0, Ordering::Release); }
        }
    }
    pub fn calibrate() {
        // Boot-only, before any task SVC or watchdog starts. These are observed
        // probe costs, not a correction to subtract from acceptance samples.
        let c = &CORTEXOS_SVC_STAGES;
        assert_eq!(c.armed.load(Ordering::Relaxed), 0);
        assert_eq!(c.count.load(Ordering::Relaxed), 0);
        let mut pair = (u32::MAX, 0);
        let mut hook = (u32::MAX, 0);
        c.armed.store(1, Ordering::Relaxed);
        unsafe { c.active.get().write(1); }
        for _ in 0..32 {
            let a = cortex_m::peripheral::DWT::cycle_count();
            let b = cortex_m::peripheral::DWT::cycle_count();
            let d = b.wrapping_sub(a);
            pair = (pair.0.min(d), pair.1.max(d));
            let a = cortex_m::peripheral::DWT::cycle_count();
            super::point(super::Point::P1);
            let b = cortex_m::peripheral::DWT::cycle_count();
            let d = b.wrapping_sub(a);
            hook = (hook.0.min(d), hook.1.max(d));
        }
        unsafe {
            c.calibration.get().write([pair.0, pair.1, hook.0, hook.1]);
            c.active.get().write(0);
        }
        // Collect the first eight ClockNow calls without a debugger halt after
        // TIM2/LSE initialization. Such a halt invalidates the timing window.
        c.armed.store(1, Ordering::Release);
    }
}
pub fn calibrate() {
    #[cfg(feature = "svc-stages")] enabled::calibrate();
}

#[inline(always)]
pub fn point(point: Point) {
    #[cfg(feature = "svc-stages")]
    {
        core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
        let cycles = cortex_m::peripheral::DWT::cycle_count();
        enabled::with(|r| r.stamp(point, cycles));
        core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
    }
    #[cfg(not(feature = "svc-stages"))]
    let _ = point;
}
pub extern "C" fn begin(cycles: u32) {
    #[cfg(feature = "svc-stages")] enabled::begin(cycles);
    #[cfg(not(feature = "svc-stages"))] let _ = cycles;
}
pub extern "C" fn finish() {
    #[cfg(feature = "svc-stages")] enabled::finish();
}
pub extern "C" fn begin_before() { point(Point::BeginBefore); }
pub extern "C" fn begin_after() { point(Point::BeginAfter); }
pub extern "C" fn end_before() { point(Point::EndBefore); }
pub extern "C" fn end_after() { point(Point::EndAfter); }
pub extern "C" fn publish_after() { point(Point::PublishAfter); }
pub fn identify(operation: u32, arena: u32) {
    #[cfg(feature = "svc-stages")] enabled::identify(operation, arena);
    #[cfg(not(feature = "svc-stages"))] let _ = (operation, arena);
}
/// Discard a provisional entry without consuming a sample (fixture setup I/O).
pub fn discard() {
    #[cfg(feature = "svc-stages")]
    enabled::discard();
}
pub fn boot_filter(operation: u32) {
    #[cfg(feature = "svc-stages")]
    enabled::boot_filter(operation);
    #[cfg(not(feature = "svc-stages"))]
    let _ = operation;
}
pub fn request(payload: u32, kind: u32, ticks: u32) {
    #[cfg(feature = "svc-stages")]
    enabled::with(|r| { r.payload = payload; r.wait_kind = kind; r.wait_ticks = ticks; });
    #[cfg(not(feature = "svc-stages"))] let _ = (payload, kind, ticks);
}
pub fn result(status: u32, outcome: u32) {
    #[cfg(feature = "svc-stages")]
    enabled::with(|r| { r.status = status; r.outcome = outcome | (crate::envelope_phase() << 8); });
    #[cfg(not(feature = "svc-stages"))] let _ = (status, outcome);
}
pub fn mask(exit: bool) {
    #[cfg(feature = "svc-stages")]
    {
        let b = cortex_m::register::basepri::read() as u32;
        let p = u32::from(cortex_m::register::primask::read().is_inactive());
        enabled::with(|r| if exit { r.basepri_out = b; r.primask_out = p; }
            else { r.basepri_in = b; r.primask_in = p; });
    }
    #[cfg(not(feature = "svc-stages"))] let _ = exit;
}
pub fn work(kind: u32) {
    #[cfg(feature = "svc-stages")]
    enabled::with(|r| match kind {
        0 => r.expired += 1, 1 => r.queue_steps += 1, 2 => r.uart_steps += 1, _ => (),
    });
    #[cfg(not(feature = "svc-stages"))] let _ = kind;
}
