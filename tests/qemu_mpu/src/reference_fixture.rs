//! Fixed peer and trusted observations; all four task loops and kernel paths are production.
use crate::{
    kernel, reference_case as plan,
    task::{
        diagnostics::{ResetReason, TraceEvent, TraceEventKind},
        domain::TaskPrivilege,
        scheduler,
    },
    uart_io::{self, UartRole},
};
use core::{
    cell::RefCell,
    sync::atomic::{AtomicU32, Ordering},
};
use cortex_m::interrupt::{Mutex, free};
use cortex_m_semihosting::hprintln;
#[path = "../../../src/arch/cortex_m/mpu_region.rs"]
mod mpu_region;

static SELECTED: AtomicU32 = AtomicU32::new(u32::MAX);
static CREATED: AtomicU32 = AtomicU32::new(0);
static IDS: [AtomicU32; 4] = [const { AtomicU32::new(u32::MAX) }; 4];
static SHAPES: Mutex<RefCell<[[u32; 5]; 4]>> = Mutex::new(RefCell::new([[0; 5]; 4]));
static CALLS: [[AtomicU32; 30]; 4] = [const { [const { AtomicU32::new(0) }; 30] }; 4];
static SLEEPS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
#[cfg(feature="reference-authorization")]
static BLOCKS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
static FIRST_SWITCH: AtomicU32 = AtomicU32::new(u32::MAX);
static IRQ_PROBED: AtomicU32 = AtomicU32::new(0);
static FAST_IRQS: AtomicU32 = AtomicU32::new(0);
static DEFERRED_IRQS: AtomicU32 = AtomicU32::new(0);
#[cfg(feature="mpu-svc-envelope")]
static VIEW_PHASE:AtomicU32=AtomicU32::new(0);
#[cfg(feature="mpu-svc-envelope")]
static VIEW_BORROW:AtomicU32=AtomicU32::new(0);
#[cfg(feature="mpu-svc-envelope")]
static VIEW_FAST:AtomicU32=AtomicU32::new(0);
#[cfg(feature="mpu-svc-envelope")]
static VIEW_DEFERRED:AtomicU32=AtomicU32::new(0);
#[cfg(feature="mpu-svc-envelope")]
static VIEW_THREAD_DENIED:AtomicU32=AtomicU32::new(0);
#[cfg(feature="mpu-svc-envelope")]
static VIEW_IRQ_DENIED:AtomicU32=AtomicU32::new(0);
#[cfg(feature="mpu-svc-envelope")]
static VIEW_BOUNDS:AtomicU32=AtomicU32::new(0);
#[path = "../../../src/ipc/rx_stream.rs"]
mod rx_stream;
#[path = "../../../src/ipc/rx_spsc.rs"]
mod rx_spsc;
static IRQ_RX: rx_spsc::RxSpsc<8> = rx_spsc::RxSpsc::new();
const PENDING: u32 = (1 << 28) | (1 << 26);
const PAINT: u32 = 0xB007_C0DE;
static POLICY: kernel::InterruptPolicy = kernel::InterruptPolicy {
    implemented_bits: 8,
    irqs: &[
        kernel::IrqPriority { number: 38, priority: 0 },
        kernel::IrqPriority { number: 6, priority: 0x20 },
        #[cfg(feature="mpu-lse-reference")]
        kernel::IrqPriority { number: 50, priority: 0 },
    ],
};

fn probe_critical_restore() {
    let original = cortex_m::register::basepri::read();
    let primask = cortex_m::register::primask::read().is_active();
    let pending_before = read(0xE000_ED04) & PENDING;
    free(|_| {
        let pending = read(0xE000_ED04) & PENDING;
        for initial in [0, 8, 16, 32] {
            unsafe { cortex_m::register::basepri::write(initial); }
            let expected = if initial == 0 || initial > 16 { 16 } else { initial };
            crate::task::critical::free(|_| {
                assert_eq!(cortex_m::register::basepri::read(), expected);
                crate::task::critical::free(|_| {
                    assert_eq!(cortex_m::register::basepri::read(), expected);
                });
                assert_eq!(cortex_m::register::basepri::read(), expected);
            });
            assert_eq!(cortex_m::register::basepri::read(), initial);
            crate::task::critical::free(|_| {
                // The outer trusted PRIMASK guard keeps startup state excluded
                // while testing restoration after an unsafe callback change.
                unsafe { cortex_m::register::basepri::write(if initial == 0 { 32 } else { 0 }); }
            });
            assert_eq!(cortex_m::register::basepri::read(), initial);
            assert_eq!(read(0xE000_ED04) & PENDING, pending);
        }
        unsafe { cortex_m::register::basepri::write(original); }
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
    });
    assert_eq!(cortex_m::register::basepri::read(), original);
    assert_eq!(cortex_m::register::primask::read().is_active(), primask);
    assert_eq!(read(0xE000_ED04) & PENDING, pending_before);
    hprintln!("REFERENCE_CRITICAL cases=8 states=4 nested=true changed_restore=true pending_preserved=true valid=true");
}

pub fn probe_fast_irq_in_svc() {
    #[cfg(feature="mpu-timing")]
    crate::timing_fixture::svc_nested_probe();
    if IRQ_PROBED.swap(1, Ordering::AcqRel) != 0 { return; }
    #[cfg(feature="mpu-lse-reference")]
    crate::lse_fixture::svc_probe();
    assert_eq!(read(0xE000_ED04) & 0x1ff, 11);
    assert_eq!(cortex_m::register::basepri::read(), 0x10);
    assert!(cortex_m::register::primask::read().is_active());
    let pending = read(0xE000_ED04) & (1 << 28);
    crate::task::critical::free(|_| {
        assert_eq!(cortex_m::register::basepri::read(), 0x10);
        unsafe { (0xE000_E204 as *mut u32).write_volatile(1 << 6); }
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        assert_eq!(FAST_IRQS.load(Ordering::Acquire), 1);
        assert_eq!(DEFERRED_IRQS.load(Ordering::Acquire), 0);
        assert_eq!(read(0xE000_ED04) & (1 << 28), pending);
    });
    assert_eq!(cortex_m::register::basepri::read(), 0x10);
    assert_eq!(DEFERRED_IRQS.load(Ordering::Acquire), 0);
}

#[cfg(feature="mpu-svc-envelope")]
pub fn probe_svc_view_borrowed() {
    if DEFERRED_IRQS.load(Ordering::Acquire)!=1 ||
        VIEW_PHASE.compare_exchange(0,1,Ordering::AcqRel,Ordering::Acquire).is_err() {return}
    assert_eq!(read(0xE000_ED04)&0x1ff,11);
    assert_eq!(cortex_m::register::basepri::read(),0);
    assert!(cortex_m::register::primask::read().is_active());
    VIEW_BORROW.store(1,Ordering::Release);
    let pending=read(0xE000_ED04)&(1<<28);
    unsafe{(0xE000_E204 as *mut u32).write_volatile(1<<6);}
    cortex_m::asm::dsb();cortex_m::asm::isb();
    assert_eq!(VIEW_FAST.load(Ordering::Acquire),1);
    assert_eq!(VIEW_DEFERRED.load(Ordering::Acquire),0);
    assert_eq!(read(0xE000_ED04)&(1<<28),pending);
}

#[cfg(feature="mpu-svc-envelope")]
pub fn svc_view_released() {VIEW_BORROW.store(0,Ordering::Release);}

#[cfg(feature="mpu-svc-envelope")]
pub fn report_svc_view() {
    assert_eq!(VIEW_PHASE.load(Ordering::Acquire),2);
    assert_eq!(VIEW_FAST.load(Ordering::Acquire),1);
    assert_eq!(VIEW_DEFERRED.load(Ordering::Acquire),1);
    assert_eq!(VIEW_BORROW.load(Ordering::Acquire),0);
    assert_eq!(VIEW_THREAD_DENIED.load(Ordering::Acquire),1);
    assert_eq!(VIEW_IRQ_DENIED.load(Ordering::Acquire),1);
    assert_eq!(VIEW_BOUNDS.load(Ordering::Acquire),5);
    hprintln!("TIMING_SVC_VIEW fast=1 deferred=1 basepri=0 thread_denied=true irq_denied=true bounds=5 borrowed=true released=true source=test-io target_timing=false");
}

#[unsafe(no_mangle)]
extern "C" fn DefaultHandler() {
    match read(0xE000_ED04) & 0x1ff {
        #[cfg(feature="mpu-lse-reference")]
        66 => crate::lse_fixture::irq(),
        54 => {
            #[cfg(feature="mpu-svc-envelope")]
            if VIEW_PHASE.load(Ordering::Acquire)==1 {
                assert_eq!(cortex_m::register::basepri::read(),0);
                assert_eq!(VIEW_BORROW.load(Ordering::Acquire),1);
                assert_eq!(scheduler::svc_frame_privilege(usize::MAX,32),None);
                VIEW_IRQ_DENIED.store(1,Ordering::Release);
                VIEW_FAST.fetch_add(1,Ordering::Release);
                unsafe{(0xE000_E200 as *mut u32).write_volatile(1<<6);}
                return
            }
            assert_eq!(cortex_m::register::basepri::read(), 0x10);
            assert_eq!(DEFERRED_IRQS.load(Ordering::Acquire), 0);
            assert!(IRQ_RX.push_sample(b'A', false));
            IRQ_RX.mark_gap();
            assert!(IRQ_RX.push_sample(b'B', false));
            FAST_IRQS.fetch_add(1, Ordering::Release);
            unsafe { (0xE000_E200 as *mut u32).write_volatile(1 << 6); }
        }
        22 => {
            #[cfg(feature="mpu-svc-envelope")]
            if VIEW_PHASE.load(Ordering::Acquire)==1 {
                assert_eq!(cortex_m::register::basepri::read(),0);
                assert_eq!(VIEW_FAST.load(Ordering::Acquire),1);
                assert_eq!(VIEW_BORROW.load(Ordering::Acquire),0);
                VIEW_DEFERRED.fetch_add(1,Ordering::Release);
                VIEW_PHASE.store(2,Ordering::Release);
                return
            }
            assert_eq!(cortex_m::register::basepri::read(), 0);
            assert_eq!(FAST_IRQS.load(Ordering::Acquire), 1);
            crate::task::critical::free(|_| {
                let mut bytes = [0xcc; 8];
                assert_eq!(IRQ_RX.read(&mut bytes), rx_stream::Read::Bytes(1));
                assert_eq!(bytes[0], b'A');
                assert_eq!(IRQ_RX.read(&mut bytes), rx_stream::Read::Gap);
                assert_eq!(IRQ_RX.read(&mut bytes), rx_stream::Read::Bytes(1));
                assert_eq!(bytes[0], b'B');
                assert_eq!(IRQ_RX.read(&mut bytes), rx_stream::Read::Bytes(0));
            });
            crate::task::protection::uart_irq(UartRole::AppUart);
            DEFERRED_IRQS.fetch_add(1, Ordering::Release);
        }
        _ => panic!("unexpected reference IRQ"),
    }
}

fn read(at: usize) -> u32 {
    unsafe { (at as *const u32).read_volatile() }
}
fn role(pid: usize) -> usize {
    IDS.iter()
        .position(|v| v.load(Ordering::Acquire) as usize == pid)
        .expect("unknown reference identity")
}
fn members() -> u32 {
    IDS.iter()
        .fold(0, |mask, v| mask | (1 << v.load(Ordering::Acquire)))
}
fn field(text: &str, key: &str, value: &str) -> bool {
    text.split_ascii_whitespace()
        .any(|word| word.strip_prefix(key) == Some(value))
}

pub fn run() -> ! {
    let mut bytes = [0xA5; 64];
    let mut args = [bytes.as_mut_ptr() as usize, bytes.len()];
    let status = unsafe {
        cortex_m_semihosting::syscall1(
            cortex_m_semihosting::nr::GET_CMDLINE,
            args.as_mut_ptr() as usize,
        )
    };
    assert_eq!(status, 0);
    assert_eq!(args[0], bytes.as_mut_ptr() as usize);
    assert!(args[1] < bytes.len() && bytes[args[1]] == 0);
    #[cfg(not(feature="reference-isolation"))]
    let selected = plan::parse(&bytes[..args[1]]).expect("invalid reference selector");
    #[cfg(feature="reference-isolation")]
    let selected = crate::reference_isolation_fixture::parse(&bytes[..args[1]]);
    SELECTED.store(selected as u32, Ordering::Release);
    let images = crate::reference_boot::images().unwrap();
    free(|cs| {
        let mut shapes = SHAPES.borrow(cs).borrow_mut();
        for (row, image) in shapes.iter_mut().zip(images.iter()) {
            let layout = image.layout();
            *row = [
                layout.state.start as u32,
                layout.state.size as u32,
                layout.header.start as u32,
                image.trampoline as u32 | 1,
                layout.stack.start as u32,
            ];
        }
    });
    for domain in kernel::F411_DOMAINS {
        for word in 0..domain.arena.size / 4 {
            unsafe {
                (domain.arena.start as *mut u32)
                    .add(word)
                    .write_volatile(PAINT);
            }
        }
    }
    hprintln!(
        "REFERENCE_TARGET selector={} priority_bits=8 product_bits=4 test_io=true timing=logical probe_compiled=false",
        selected
    );
    #[cfg(feature="reference-preflight")]
    { crate::reference_preflight_fixture::run() }
    #[cfg(not(feature="reference-preflight"))]
    { crate::protected_startup::run() }
}

pub struct BoardContext;
impl BoardContext {
    #[cfg(feature="mpu-timing")]
    pub fn init_timing(&mut self,_:&mut cortex_m::peripheral::DCB,_:&mut cortex_m::peripheral::DWT) {
        crate::timing_fixture::initialize();
    }
    pub fn take() -> Option<Self> {
        let at = (0xE000_E400usize + 38) as *mut u8;
        unsafe {
            let old = at.read_volatile();
            at.write_volatile(0xFF);
            cortex_m::asm::dsb();
            assert_eq!(at.read_volatile(), 0xFF, "QEMU priority policy unsupported");
            at.write_volatile(old);
        }
        kernel::configure_irqs(POLICY.implemented_bits, POLICY.irqs).unwrap();
        unsafe {
            (0xE000_E104 as *mut u32).write_volatile(1 << 6);
            (0xE000_E100 as *mut u32).write_volatile(1 << 6);
            #[cfg(feature="mpu-lse-reference")]
            (0xE000_E104 as *mut u32).write_volatile(1 << 18);
        }
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        uart_io::set_ready(UartRole::CncUart, false);
        Some(Self)
    }
    pub fn emit_boot_banner(&self) {
        assert_eq!(crate::timer::systick::now(), 0);
    }
    pub fn sysclk_hz(&self) -> u32 {
        160_000_000
    }
    pub fn reset_reason(&self) -> ResetReason {
        #[cfg(feature="mpu-lse-reference")]
        crate::lse_fixture::thread_probe();
        #[cfg(feature="mpu-svc-envelope")]
        {
            assert_eq!(scheduler::svc_frame_privilege(usize::MAX,32),None);
            VIEW_THREAD_DENIED.store(1,Ordering::Release);
        }
        let mut ids = [usize::MAX; 8];
        assert_eq!(kernel::list_tasks(&mut ids), 1);
        assert_eq!(ids[0], 0);
        #[cfg(not(feature="mpu-queue-cost"))]
        kernel::set_trace_hook(Some(trace));
        ResetReason::Software
    }
    pub fn interrupt_policy(&self) -> &'static kernel::InterruptPolicy {
        &POLICY
    }
}

fn trace(event: TraceEvent) {
    #[cfg(feature="mpu-svc-envelope")]
    if event.kind==TraceEventKind::ContextSwitch {
        crate::svc_envelope_fixture::switched(event.pid,event.aux);
    }
    #[cfg(feature="reference-rpc-late")]
    crate::reference_rpc_late_fixture::trace(event);
    #[cfg(feature="reference-pressure")]
    crate::reference_pressure_fixture::trace(event);
    if event.kind == TraceEventKind::TaskCreate {
        assert!((1..=4).contains(&event.aux));
        let index = event.aux - 1;
        assert_eq!(
            IDS[index].swap(event.pid as u32, Ordering::AcqRel),
            u32::MAX
        );
        let count = CREATED.fetch_add(1, Ordering::AcqRel) + 1;
        if count == 4 {
            let priorities = scheduler::task_priorities();
            for (pid, priority) in priorities.iter().enumerate() {
                assert_eq!(*priority, scheduler::task_priority(pid).unwrap_or(u8::MAX));
            }
            assert_eq!(priorities.iter().filter(|p| **p != u8::MAX).count(), 5);
            hprintln!("REFERENCE_PRIORITIES slots=8 occupied=5 missing=3 scalar_equivalent=true");
            assert_eq!(event.tick, 0);
            assert_eq!(kernel::trace_counters().pendsv_requests, 0);
            assert_eq!(uart_io::claimed_mask(), 1);
            free(|cs| {
                for (index, shape) in SHAPES.borrow(cs).borrow().iter().enumerate() {
                    let d = crate::reference_app_config::DOMAINS[index];
                    assert_eq!(
                        kernel::task_priority(IDS[index].load(Ordering::Acquire) as usize),
                        Some((index + 1) as u8)
                    );
                    for offset in 0..shape[1] as usize {
                        assert_eq!(
                            unsafe { (shape[0] as *const u8).add(offset).read_volatile() },
                            0
                        );
                    }
                    for offset in (0..kernel::Domain::GUARD_BYTES).step_by(4) {
                        assert_eq!(read(d.guard().start + offset), PAINT,
                            "boot initialization changed a reference guard");
                    }
                    assert_eq!(read(d.stack.end().unwrap() - 8), shape[3]);
                    assert_eq!(read(d.stack.end().unwrap() - 32), shape[2]);
                }
            });
            assert_eq!(kernel::trace_counters().context_switches, 0);
            if SELECTED.load(Ordering::Acquire) == 1 {
                cortex_m::peripheral::SCB::set_pendsv();
                cortex_m::peripheral::SCB::set_pendst();
                cortex_m::asm::dsb();
                cortex_m::asm::isb();
                assert_eq!(read(0xE000_ED04) & PENDING, PENDING);
            }
            probe_critical_restore();
        }
    } else if event.kind == TraceEventKind::ContextSwitch {
        if FIRST_SWITCH
            .compare_exchange(u32::MAX, event.tick, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
            && SELECTED.load(Ordering::Acquire) == 1
        {
            let pid = IDS[0].load(Ordering::Acquire) as usize;
            assert_eq!((event.pid, event.aux), (pid, pid));
            // SysTick may re-pend before lower-priority PendSV under host timing.
            // Prove pre-entry tail-chaining by the saved frame and zero new requests.
            assert_eq!(kernel::trace_counters().pendsv_requests, 0);
            assert!(
                CALLS
                    .iter()
                    .flatten()
                    .all(|count| count.load(Ordering::Relaxed) == 0)
            );
            let top = crate::reference_app_config::DOMAINS[0].stack.end().unwrap();
            let pc = free(|cs| SHAPES.borrow(cs).borrow()[0][3]);
            assert_eq!(read(top - 8) & !1, pc & !1);
            assert_eq!(read(top - 40), 3);
            assert_eq!(read(top - 36), 0xFFFF_FFFD);
        }
    } else if event.kind == TraceEventKind::TaskSleep {
        SLEEPS[role(event.pid)].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(feature="reference-authorization")]
    if event.kind == TraceEventKind::TaskBlock {
        BLOCKS[role(event.pid)].fetch_add(1, Ordering::Relaxed);
    }
}

pub fn before_svc(sp: *mut u32, exc: u32) {
    let pid = kernel::current_pid().unwrap();
    let r = role(pid);
    let domain = crate::reference_app_config::DOMAINS[r];
    #[cfg(feature="mpu-svc-envelope")]
    if VIEW_BOUNDS.compare_exchange(0,u32::MAX,Ordering::AcqRel,Ordering::Acquire).is_ok() {
        assert_eq!(scheduler::svc_frame_privilege(sp as usize,32),Some(TaskPrivilege::Protected(domain)));
        for (address,bytes) in [(usize::MAX-7,32),(sp as usize,usize::MAX),
            (domain.stack.start-8,32),(domain.stack.end().unwrap()-24,32),(sp as usize+4,32)] {
            assert_eq!(scheduler::svc_frame_privilege(address,bytes),None);
        }
        VIEW_BOUNDS.store(5,Ordering::Release);
    }
    assert_eq!(kernel::task_priority(pid), Some((r + 1) as u8));
    assert!(
        matches!(scheduler::current_privilege(), Some(TaskPrivilege::Protected(d)) if d == domain)
    );
    assert_eq!(exc, 0xFFFF_FFFD);
    assert_eq!(sp as usize & 7, 0);
    assert!(domain.stack_contains(sp as usize, 32));
    assert!(
        cortex_m::register::control::read()
            .npriv()
            .is_unprivileged()
    );
    // Inspect mappings, never read a no-access guard (privileged reads also fault).
    free(|_| unsafe {
        assert_eq!(read(0xE000_ED94), 5);
        let selected = read(0xE000_ED98);
        for (index, (region, access)) in [
            (
                crate::task::protection::flash(),
                mpu_region::Access::ReadExecute,
            ),
            (domain.arena, mpu_region::Access::ReadWrite),
            (domain.guard(), mpu_region::Access::NoAccess),
        ]
        .into_iter()
        .enumerate()
        {
            (0xE000_ED98 as *mut u32).write_volatile(index as u32);
            let (base, attributes) =
                mpu_region::encode(region.start as u32, region.size as u32, access).unwrap();
            assert_eq!(read(0xE000_ED9C) & !31, base);
            assert_eq!(read(0xE000_EDA0), attributes);
        }
        for index in 3..((read(0xE000_ED90) >> 8) & 255) {
            (0xE000_ED98 as *mut u32).write_volatile(index);
            assert_eq!(read(0xE000_EDA0), 0);
        }
        (0xE000_ED98 as *mut u32).write_volatile(selected);
    });
    let selector = read(sp as usize);
    #[cfg(feature="svc-entry-scratch")]
    crate::svc_entry_scratch::ordinary_selector(selector);
    let op = crate::task::syscall_abi::operation(selector).expect("invalid production selector")
        as usize;
    assert!((1..=29).contains(&op));
    if op == 9 || op == 12 {
        assert!(r == 0 || r == 3);
        assert_eq!(
            read(sp as usize + 4),
            if op == 9 {
                crate::reference_app_config::RREQ.raw()
            } else {
                crate::reference_app_config::RREP.raw()
            }
        );
    }
    CALLS[r][op].fetch_add(1, Ordering::Relaxed);
}

struct Capture {
    line: [u8; 512],
    len: usize,
    step: usize,
    fragments: usize,
    replies: usize,
    task_mask: u32,
    stat_header: bool,
    health: bool,
    sample: bool,
    drops: u32,
    reliable: u32,
    last_reliable: u32,
    last_fragment: u32,
}
static CAPTURE: Mutex<RefCell<Capture>> = Mutex::new(RefCell::new(Capture {
    line: [0; 512],
    len: 0,
    step: 0,
    fragments: 0,
    replies: 0,
    task_mask: 0,
    stat_header: false,
    health: false,
    sample: false,
    drops: 0,
    reliable: 0,
    last_reliable: 0,
    last_fragment: 0,
}));

pub fn observe_byte(byte: u8) {
    #[cfg(feature="reference-rpc-late")]
    if crate::reference_rpc_late_fixture::active(){crate::reference_rpc_late_fixture::observe_byte(byte);return;}
    #[cfg(feature="reference-pressure")]
    if crate::reference_pressure_fixture::active(){crate::reference_pressure_fixture::observe(byte);return;}
    free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        if byte == b'\r' {
            return;
        }
        if byte != b'\n' {
            let len = c.len;
            assert!(len < c.line.len());
            c.line[len] = byte;
            c.len += 1;
            return;
        }
        let mut line = [0; 512];
        let len = c.len;
        line[..len].copy_from_slice(&c.line[..len]);
        c.len = 0;
        let text = core::str::from_utf8(&line[..len]).unwrap();
        hprintln!("REFERENCE_LINE {}", text);
        if text == "ERR line_drop" {
            c.drops += 1;
            assert_eq!(c.drops, 1);
            return;
        }
        if text.starts_with("health:") {
            assert!(
                field(text, "wd=", "true")
                    && field(text, "live=", "5")
                    && field(text, "hb=", "4")
                    && field(text, "stale=", "0")
            );
            c.health |= field(text, "line_drop=", "1");
            return;
        }
        if text.starts_with("health_sample:") {
            c.sample = true;
            return;
        }
        if text.starts_with("diag: ") {
            return;
        }
        assert!(c.step < plan::STEPS, "late or duplicate reliable reply");
        assert_eq!(
            c.fragments,
            plan::fragments(c.step),
            "reply before complete input"
        );
        c.reliable += 1;
        c.last_reliable = crate::timer::systick::now();
        if c.step == 16 {
            if !c.stat_header {
                assert!(text.starts_with("STAT "));
                for (key, value) in [
                    ("wd=", "true"),
                    ("live=", "5"),
                    ("hb=", "4"),
                    ("stale=", "0"),
                    ("line_drop=", "1"),
                    ("cmd_drop=", "0"),
                ] {
                    assert!(field(text, key, value));
                }
                c.stat_header = true;
            } else {
                let rest = text
                    .strip_prefix("TASK pid=")
                    .expect("non-reference STAT record");
                let pid: u32 = rest
                    .split_ascii_whitespace()
                    .next()
                    .unwrap()
                    .parse()
                    .unwrap();
                assert!(pid < 8 && text.contains(" state="));
                let bit = 1 << pid;
                assert_ne!((members() | 1) & bit, 0);
                assert_eq!(c.task_mask & bit, 0);
                c.task_mask |= bit;
                if c.task_mask == members() | 1 {
                    c.step += 1;
                }
            }
        } else {
            assert!(
                plan::expected(c.step, c.replies, &line[..len]),
                "wrong reference reply"
            );
            c.replies += 1;
            if c.replies == if c.step == 12 { 2 } else { 1 } {
                c.step += 1;
                c.fragments = 0;
                c.replies = 0;
            }
        }
    });
}

pub fn on_tick(now: u32) {
    #[cfg(feature="reference-rpc-late")]
    if crate::reference_rpc_late_fixture::active(){crate::reference_rpc_late_fixture::on_tick(now);return;}
    #[cfg(feature="reference-authorization")]
    if crate::reference_authorization_fixture::active() {
        crate::reference_authorization_fixture::on_tick(now);
        uart_io::transmit();
        task_event();
        return;
    }
    #[cfg(feature="reference-isolation")]
    if crate::reference_isolation_fixture::active() {
        crate::reference_isolation_fixture::on_tick(now);
        uart_io::transmit();
        task_event();
        return;
    }
    #[cfg(feature="reference-pressure")]
    if crate::reference_pressure_fixture::active(){crate::reference_pressure_fixture::on_tick(now);return;}
    uart_io::transmit();
    assert!(now <= plan::DEADLINE_TICKS, "reference execution deadline");
    free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        if c.step < plan::STEPS
            && c.fragments < plan::fragments(c.step)
            && now >= 5
            && now - c.last_fragment >= 2
        {
            let mut bytes = [0; 200];
            let n = plan::input(c.step, c.fragments, &mut bytes).unwrap();
            uart_io::receive(&bytes[..n]);
            c.fragments += 1;
            c.last_fragment = now;
        }
    });
    task_event();
    let ready = free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        now >= plan::MIN_TICKS
            && c.step == plan::STEPS
            && c.health
            && c.sample
            && c.drops == 1
            && c.len == 0
            && now - c.last_reliable >= 100
    });
    if ready && uart_io::app_stats().tx_pending == 0 {
        let (_, pending) = crate::task::protection::probe_wait_snapshot();
        let health = IDS[3].load(Ordering::Acquire) as usize;
        if pending == 2
            && matches!(
                scheduler::task_diagnostics_cached(health).unwrap().state,
                crate::task::tcb::TaskState::Sleeping
            )
            && CALLS[0][9].load(Ordering::Relaxed) == CALLS[0][12].load(Ordering::Relaxed)
            && CALLS[3][9].load(Ordering::Relaxed) == CALLS[3][12].load(Ordering::Relaxed)
        {
            #[cfg(feature="mpu-timing")]
            if !crate::timing_fixture::verify_frozen(){return}
            receipt(now);
        }
    }
}
fn task_event() {
    crate::task::protection::uart_irq(UartRole::AppUart);
}

fn receipt(now: u32) {
    assert_eq!(FAST_IRQS.load(Ordering::Acquire), 1);
    assert_eq!(DEFERRED_IRQS.load(Ordering::Acquire), 1);
    hprintln!("REFERENCE_IRQ fast=1 deferred=1 svc_priority=16 basepri=16 pendsv_preserved=true ring=true valid=true");
    assert_eq!(CREATED.load(Ordering::Acquire), 4);
    assert_ne!(read(0xE000_ED94) & 1, 0);
    let mut ids = [usize::MAX; 8];
    assert_eq!(kernel::list_tasks(&mut ids), 5);
    assert_eq!(uart_io::claimed_mask(), 1);
    let (led, pwm, percent, starts, feeds) = crate::health_io::app_stats();
    assert_eq!((led, pwm, percent, starts), (1, 1, 50, 1));
    assert!(feeds > 10);
    assert_eq!(scheduler::probe_full_stack_scans(), 0);
    for r in 0..4 {
        let pid = IDS[r].load(Ordering::Acquire) as usize;
        let t = scheduler::task_diagnostics_cached(pid).unwrap();
        let sleep = SLEEPS[r].load(Ordering::Relaxed);
        assert!(sleep > 0 && t.heartbeat_registered && !t.heartbeat_stale);
        assert!(CALLS[r][23].load(Ordering::Relaxed) > 0);
        assert!(CALLS[r][2].load(Ordering::Relaxed) > 0);
        hprintln!(
            "REFERENCE_TASK role={} pid={} sleeps={} heartbeat_calls={} stack_total={} stack_free={} valid=true",
            r,
            pid,
            sleep,
            CALLS[r][23].load(Ordering::Relaxed),
            t.stack_size_words,
            t.stack_free_low_water_words
        );
    }
    for word in 0..kernel::F411_DOMAINS[0].arena.size / 4 {
        assert_eq!(read(kernel::F411_DOMAINS[0].arena.start + word * 4), PAINT);
    }
    for r in [0, 3] {
        let submit = CALLS[r][9].load(Ordering::Relaxed);
        let wait = CALLS[r][12].load(Ordering::Relaxed);
        assert!(submit > 0 && submit == wait);
        hprintln!(
            "REFERENCE_RPC role={} submitted={} waited={} valid=true",
            r,
            submit,
            wait
        );
    }
    let (w, pending) = crate::task::protection::probe_wait_snapshot();
    assert_eq!(
        w.started,
        w.granted + w.timed_out + w.failed + w.cancelled + pending as u32
    );
    assert!(w.granted > 0 && w.failed == 0 && w.cancelled == 0);
    let (reliable, task_mask) = free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        (c.reliable, c.task_mask)
    });
    assert_eq!(reliable, 23);
    hprintln!(
        "REFERENCE_RESULT selector={} steps=17 reliable={} task_mask={} members={} feeds={} ticks={} pending={} granted={} timed_out={} failed=0 prototype_permissions=0 sender_untouched=true valid=true",
        SELECTED.load(Ordering::Acquire),
        reliable,
        task_mask,
        members(),
        feeds,
        now,
        pending,
        w.granted,
        w.timed_out
    );
    hprintln!(
        "REFERENCE_PENDING selector={} first_switch_tick={} requests_preserved=true valid=true",
        SELECTED.load(Ordering::Acquire),
        FIRST_SWITCH.load(Ordering::Acquire)
    );
    #[cfg(feature="reference-pressure")]
    crate::reference_pressure_fixture::start(now,IDS.each_ref().map(|id|id.load(Ordering::Acquire)as usize),SELECTED.load(Ordering::Acquire)as usize);
    #[cfg(feature="reference-isolation")]
    crate::reference_isolation_fixture::start(now);
    #[cfg(feature="reference-authorization")]
    crate::reference_authorization_fixture::start(now);
    #[cfg(feature="reference-rpc-late")]
    crate::reference_rpc_late_fixture::start(now,IDS.each_ref().map(|id|id.load(Ordering::Acquire)as usize),SELECTED.load(Ordering::Acquire)as usize);
    #[cfg(not(any(feature="reference-pressure",feature="reference-isolation",feature="reference-authorization",feature="reference-rpc-late")))]
    {hprintln!("PASS MPU case=reference-app result=0");crate::finish(true)}
}

#[cfg(feature="reference-authorization")]
pub fn authorization_progress() -> [[u32; 2]; 4] {
    core::array::from_fn(|role| [CALLS[role][23].load(Ordering::Acquire),
        SLEEPS[role].load(Ordering::Acquire) + BLOCKS[role].load(Ordering::Acquire)])
}
