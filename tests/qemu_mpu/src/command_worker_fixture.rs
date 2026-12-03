// Five production run loops with a fixed serial peer and test device backend.
use crate::{
    protected_app_config::TaskIds,
    task::protection as gate,
    uart_io::{self, UartRole},
};
use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};
use cortex_m_semihosting::hprintln;
use crate::baseline_ack_program::{self as ack_plan,Confirmation};

static IDS: Mutex<RefCell<Option<TaskIds>>> = Mutex::new(RefCell::new(None));
pub fn task_ids() -> TaskIds {
    free(|cs| IDS.borrow(cs).borrow().expect("boot identities installed"))
}
fn all_tasks() -> u32 {
    task_ids().members() | if crate::task::probe::CASE == "protected-startup" { 1 } else { 3 }
}
const PROGRAM: &[(&[u8], &str)] = &[
    (b"PING\n", "PONG"),
    (b"ECHO hello\n", "hello"),
    (b"LED ON\n", "OK"),
    (b"LED OFF\n", "OK"),
    (b"LED TOGGLE\n", "OK"),
    (b"PWM 50\n", "OK"),
    (b"PWM 101\n", "ERR pwm"),
    (b"LED BAD\n", "ERR led"),
    (b"BOGUS\n", "ERR unknown"),
    (b"CNC BAD\n", "ERR cnc"),
    (b"CNC LINK BRIDGE\n", "OK"),
    (b"CNC LOAD BEGIN\n", "OK"),
    (b"CNC LOAD LINE G1 X1\n", "OK"),
    (b"CNC LOAD LINE G1 X2\n", "OK"),
    (b"CNC LOAD END\n", "OK"),
    (b"CNC START NORESET\n", "OK"),
];
struct Capture {
    line: [u8; 512],
    len: usize,
    step: usize,
    sent: bool,
    stage: u8,
    lines: usize,
    ack_sent: usize,
    ack_replies: usize,
    triplet: u8,
    task_mask: u32,
    stat_header: bool,
    health_report: bool,
    bytes: usize,
    start: Option<u32>,
    confirm: Option<Confirmation>,
    unknown: usize,
    confirmed: usize,
    queries: usize,
    query_timeouts: usize,
    effects: [u8;ack_plan::EFFECTS],
    bridge_sequence: usize,
}
static CAPTURE: Mutex<RefCell<Capture>> = Mutex::new(RefCell::new(Capture {
    line: [0; 512],
    len: 0,
    step: 0,
    sent: false,
    stage: 0,
    lines: 0,
    ack_sent: 0,
    ack_replies: 0,
    triplet: 0,
    task_mask: 0,
    stat_header: false,
    health_report: false,
    bytes: 0,
    start: None,
    confirm: None, unknown: 0, confirmed: 0, queries: 0, query_timeouts: 0,
    effects: [0;ack_plan::EFFECTS],
    bridge_sequence: 0,
}));
impl Capture {
    fn advance(&mut self) {
        self.sent=false;
        if self.stage==0 {
            self.step+=1;
            if self.step==PROGRAM.len(){self.stage=1;}
        } else {
            assert_eq!(self.stage,1);assert_eq!(self.ack_sent,self.ack_replies+1);
            self.ack_replies+=1;
            if self.ack_replies==3 {
                assert_eq!(self.lines,2);self.stage=2;
                #[cfg(all(cortexos_case = "protected-startup", feature = "joint-load"))]
                crate::baseline_ack_fixture::finish();
            }
        }
    }
}
pub fn baseline_step()->Option<usize> {
    free(|cs| {let c=CAPTURE.borrow(cs).borrow();
        if c.confirm.is_some(){None}else if c.stage==0 && c.sent {Some(c.step)}
        else if c.stage==1 && c.sent {Some(16+c.ack_replies)}else{None}})
}
pub fn baseline_receipt() {
    free(|cs| {
        let c=CAPTURE.borrow(cs).borrow();
        for &count in &c.effects { assert_eq!(count,1); }
        assert_eq!(c.unknown,c.confirmed);
        assert!(c.confirm.is_none());
        hprintln!("BASELINE_ACK_RESULT effects=9 submissions=9 unknown={} confirmed={} queries={} query_timeouts={} replayed=0 valid=true",
            c.unknown,c.confirmed,c.queries,c.query_timeouts);
    });
    #[cfg(all(cortexos_case = "protected-startup", feature = "joint-load"))]
    crate::baseline_ack_fixture::receipt();
}
pub fn observe_byte(b: u8) {
    #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
    if crate::joint_load_fixture::active() {crate::joint_load_fixture::observe(b);return;}
    #[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::output_fairness() && !crate::output_fairness_fixture::done() {
        crate::output_fairness_fixture::observe_byte(b);
        return;
    }
    #[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::slow_tx() && !crate::slow_tx_fixture::done() {
        crate::slow_tx_fixture::observe_byte(b);
        return;
    }
    #[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::bridge_control() && !crate::bridge_control_fixture::done() {
        crate::bridge_control_fixture::observe_byte(b);
        return;
    }
    #[cfg(all(cortexos_case = "protected-startup",not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::capacity_limit().is_some() && !crate::capacity_fixture::done() {
        crate::capacity_fixture::observe_byte(b);
        return;
    }
    free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        c.bytes += 1;
        if b == b'\r' {
            return;
        }
        if b != b'\n' {
            let i = c.len;
            assert!(i < c.line.len());
            c.line[i] = b;
            c.len += 1;
            return;
        }
        let mut line = [0; 512];
        let n = c.len;
        line[..n].copy_from_slice(&c.line[..n]);
        c.len = 0;
        let text = core::str::from_utf8(&line[..n]).unwrap();
        assert!(!text.starts_with("SLOW_TX_"), "late duplicate slow TX reply");
        hprintln!("APP {}", text);
        if text.starts_with("health: ") {
            c.health_report = true;
        }
        if text.starts_with("health") || text.starts_with("diag:") {return;}
        if c.triplet != 0 {
            assert!(text.starts_with(if c.triplet == 1 {
                "CNC lines="
            } else {
                "CNC errors="
            }));
            c.triplet += 1;
            if c.triplet == 3 {
                c.triplet = 0;
                if c.stage == 2 {
                    c.stage = 3;
                    c.sent = false;
                }
            }
            return;
        }
        if text.starts_with("CNCOUT LINE ") || text.starts_with("CNCOUT RT ") {
            let base = 0;
            #[cfg(all(cortexos_case = "protected-startup",not(any(feature = "joint-load", feature = "timing-hooks"))))]
            let base = if crate::protected_startup_fixture::capacity_limit().is_some() {
                crate::capacity_fixture::last_sequence()
            } else if crate::protected_startup_fixture::bridge_control() {
                crate::bridge_control_fixture::last_sequence()
            } else { base };
            let realtime=text.starts_with("CNCOUT RT ");
            let (sequence, payload) = text.strip_prefix(if realtime {"CNCOUT RT "}else{"CNCOUT LINE "}).unwrap().split_once(' ').unwrap();
            assert_eq!(sequence.parse::<usize>().unwrap(), base + c.bridge_sequence + 1);c.bridge_sequence+=1;
            if realtime {assert_eq!(payload,"3F");return;}
            assert_eq!(payload, if c.lines == 0 { "G1 X1" } else { "G1 X2" });
            c.lines += 1;
            assert!(c.lines <= 2);
            return;
        }
        if let Some(confirm)=c.confirm.as_mut() {
            if text=="ERR outcome_unknown" && confirm.part()==0 {
                c.query_timeouts+=1;assert!(c.query_timeouts<=ack_plan::QUERY_RETRIES);
                c.sent=false;return;
            }
            if confirm.accept(text).expect("baseline effect not confirmed") {
                c.confirm=None;c.confirmed+=1;c.advance();
            }
            return;
        }
        if text=="ERR outcome_unknown" && c.sent && (c.stage==0 || c.stage==1) {
            let step=if c.stage==0 {c.step}else{16+c.ack_replies};
            c.confirm=Some(Confirmation::new(step).expect("unknown reply outside stateful baseline"));
            c.unknown+=1;c.sent=false;
            #[cfg(all(cortexos_case = "protected-startup", feature = "joint-load"))]
            hprintln!("BASELINE_ACK_UNKNOWN step={} opcode={} confirmed=false",step,ack_plan::opcode(step).unwrap());
            return;
        }
        if c.stage == 0 && c.sent && text == PROGRAM[c.step].1 {
            c.advance();
            return;
        }
        if c.stage == 1 && text == "OK" {
            assert!(c.sent);c.advance();
            return;
        }
        if c.stage==2 && text=="ERR outcome_unknown" && c.triplet==0 {
            c.query_timeouts+=1;assert!(c.query_timeouts<=ack_plan::QUERY_RETRIES);c.sent=false;
            return;
        }
        if c.stage == 2 && text.starts_with("CNC state=") {
            assert_eq!(
                text,
                "CNC state=completed machine=idle loading=0 runtime=online link=bridge"
            );
            c.triplet = 1;
            return;
        }
        if c.stage == 3 && text.starts_with("STAT ") {
            let line_drop = "line_drop=0";
            #[cfg(cortexos_case = "protected-startup")]
            let line_drop = if crate::protected_startup_fixture::output_fairness() { "line_drop=12" } else { line_drop };
            for key in [
                "uptime=",
                "reset=",
                "wd=true",
                "feeds=",
                if crate::task::probe::CASE == "protected-startup" { "live=6" } else { "live=7" },
                "hb=5",
                "stale=0",
                "rx_pending=",
                "tx_pending=",
                line_drop,
                "cmd_drop=0",
                "queue=",
            ] {
                assert!(text.contains(key));
            }
            assert!(text.split_ascii_whitespace().any(|field| field == line_drop));
            #[cfg(cortexos_case = "protected-startup")]
            assert!(text.contains("reset=software"));
            c.stat_header = true;
            return;
        }
        if c.stage == 3 && text.starts_with("CNC state=") {
            assert!(text.contains("loading=false"));
            c.triplet = 1;
            return;
        }
        if c.stage == 3 && text.starts_with("TASK pid=") {
            let pid = text[9..]
                .split_ascii_whitespace()
                .next()
                .unwrap()
                .parse::<u32>()
                .unwrap();
            assert!(pid < 8 && all_tasks() & (1 << pid) != 0);
            assert!(!text.contains("unavailable"));
            c.task_mask |= 1 << pid;
            if c.task_mask == all_tasks() {
                c.stage = 4;
            }
            return;
        }
        assert!(!text.starts_with("ERR "), "unexpected protocol error");
    });
}
pub fn on_tick(now: u32) {
    #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
    if crate::joint_load_fixture::active() {
        crate::joint_load_fixture::tick_begin(now);
        let done=crate::joint_load_fixture::on_tick(now);
        crate::joint_load_fixture::tick_end();
        if done {
            crate::joint_load_fixture::timing_receipt();
            free(|cs|CAPTURE.borrow(cs).borrow_mut().stage=5);
            crate::log::probe_result(0);
        }
        return;
    }
    #[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::output_fairness() && !crate::output_fairness_fixture::done() {
        crate::output_fairness_fixture::on_tick(now);
        return;
    }
    #[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::output_fairness() { crate::output_fairness_fixture::after_tick(now); }
    #[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::slow_tx() && !crate::slow_tx_fixture::done() {
        crate::slow_tx_fixture::on_tick(now);
        return;
    }
    #[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::bridge_control() && !crate::bridge_control_fixture::done() {
        crate::bridge_control_fixture::on_tick(now);
        return;
    }
    #[cfg(all(cortexos_case = "protected-startup",not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::capacity_limit().is_some() && !crate::capacity_fixture::done() {
        crate::capacity_fixture::on_tick();
        return;
    }
    if is_boot_test() && now == 1 {
        assert!(startup::completed());
        assert_eq!(read_basepri(), 0);
        reject_boot(StartError::WrongContext);
        BOOT_SEEN.fetch_or(1, Ordering::AcqRel);
    }
    uart_io::transmit();
    gate::uart_irq(UartRole::AppUart);
    gate::uart_irq(UartRole::CncUart);
    #[cfg(all(cortexos_case = "protected-startup", feature = "joint-load"))]
    crate::baseline_ack_fixture::start();
    let mut bytes = [0; 64];
    let n = free(|cs| {
        let mut c = CAPTURE.borrow(cs).borrow_mut();
        let start = *c.start.get_or_insert(now);
        let input = if c.confirm.is_some() && !c.sent {
            c.sent=true;c.queries+=1;Some(c.confirm.as_ref().unwrap().query())
        } else if c.stage == 0 && !c.sent {
            c.sent = true;
            if c.step>=10 {let i=c.step-10;c.effects[i]+=1;assert_eq!(c.effects[i],1);}
            Some(PROGRAM[c.step].0)
        } else if c.stage==1 && !c.sent && c.confirm.is_none() &&
            ((c.ack_sent<2 && c.lines>c.ack_sent) || c.ack_sent==2) {
            let i=6+c.ack_sent;c.effects[i]+=1;assert_eq!(c.effects[i],1);
            c.ack_sent += 1;
            c.sent=true;
            Some(if c.ack_sent == 3 {
                &b"<Idle|MPos:0,0,0>\n"[..]
            } else {
                &b"ok\n"[..]
            })
        } else if c.stage == 2 && !c.sent {
            c.sent = true;
            Some(&b"CNC STAT\n"[..])
        } else if c.stage == 3 && !c.sent {
            c.sent = true;
            Some(&b"STAT\n"[..])
        } else {
            None
        };
        let n = if let Some(input) = input {
            bytes[..input.len()].copy_from_slice(input);
            input.len()
        } else {
            0
        };
        if c.stage == 4 && c.health_report && now.wrapping_sub(start) >= 7500 && quiet_waits() {
            c.stage = 5;
            #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
            if crate::protected_startup_fixture::joint_load() {c.stage=6;}
        }
        n
    });
    if n != 0 {
        uart_io::receive(&bytes[..n]);
        gate::uart_irq(UartRole::AppUart);
    }
    #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
    if free(|cs|CAPTURE.borrow(cs).borrow().stage==6) {crate::joint_load_fixture::start(now);}
    if free(|cs| CAPTURE.borrow(cs).borrow().stage == 5) {
        #[cfg(feature="timing-hooks")]
        if !crate::timing_fixture::verify_frozen(){return}
        crate::log::probe_result(0);
    }
}
pub fn verified() -> bool {
    #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
    if crate::protected_startup_fixture::joint_load() && !crate::joint_load_fixture::verified() {return false;}
    #[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::output_fairness() && !crate::output_fairness_fixture::verified() {
        return false;
    }
    #[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::slow_tx() && !crate::slow_tx_fixture::verified() {
        return false;
    }
    #[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::bridge_control() && !crate::bridge_control_fixture::verified() {
        return false;
    }
    #[cfg(all(cortexos_case = "protected-startup",not(any(feature = "joint-load", feature = "timing-hooks"))))]
    if crate::protected_startup_fixture::capacity_limit().is_some() && !crate::capacity_fixture::verified() {
        return false;
    }
    let c = free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        c.stage == 5
            && c.step == PROGRAM.len()
            && c.lines == 2
            && c.ack_replies == 3
            && c.task_mask == all_tasks()
            && c.stat_header
            && c.health_report
    });
    let (led, pwm, percent, starts, feeds) = crate::health_io::app_stats();
    #[cfg(cortexos_case = "boot-pending")]
    let c = c && crate::task::image::bindings_verified();
    c && (!is_boot_test()
        || (BOOT_SEEN.load(Ordering::Acquire) == 7
            && BOOT_REJECTIONS.load(Ordering::Acquire) == 10))
        && quiet_waits()
        && boot_guard_intact()
        && led == 3
        && pwm == 1
        && percent == 50
        && starts == 1
        && feeds >= 20
        && crate::task::scheduler::probe_full_stack_scans() == 0
        && task_ids().as_array().into_iter().all(|pid| {
            crate::task::scheduler::task_diagnostics_cached(pid).is_some_and(|t| {
                t.heartbeat_registered
                    && t.heartbeat_age_ticks < 1000
                    && t.stack_free_low_water_words > 64
            })
        })
}
fn quiet_waits() -> bool {
    gate::probe_wait_snapshot().1 == 2
        && gate::queue_probe_waiting(task_ids().command(), 5)
        && (gate::queue_probe_waiting(task_ids().tx(), 8)
            || gate::queue_probe_waiting(task_ids().tx(), 9))
}
pub fn receipt() -> (usize, usize, u32) {
    free(|cs| {
        let c = CAPTURE.borrow(cs).borrow();
        (c.step, c.bytes, c.task_mask)
    })
}
pub fn register() {
    // Occupy a real slot before planning to catch assumed APP task numbers.
    #[repr(align(8))]
    struct ReservedStack([u32; 256]);
    let stack = cortex_m::singleton!(: ReservedStack = ReservedStack([0; 256])).unwrap();
    let reserved = crate::task::scheduler::create_task_spec(
        crate::task::domain::TaskSpec::trusted(reserved, 0, &mut stack.0, 7),
    )
    .unwrap();
    assert_eq!(reserved, 1);
    initialize_boot_guard();
    #[cfg(cortexos_case = "boot-rollback")]
    crate::boot_rollback::reject_configs();
    let ids = crate::protected_boot::register().unwrap();
    #[cfg(cortexos_case = "boot-rollback")]
    crate::boot_rollback::committed();
    assert!(ids.as_array().into_iter().all(|pid| matches!(
        crate::task::scheduler::task_privilege(pid),
        Some(crate::task::domain::TaskPrivilege::Protected(d)) if d.permissions == 0
    )));
    assert!(boot_guard_intact());
    hprintln!("APP_BOOT_MSP floor=0x2001e000 guard_bytes=128 intact=true");
    assert_eq!(ids.as_array(), [2, 3, 4, 5, 6]);
    free(|cs| *IDS.borrow(cs).borrow_mut() = Some(ids));
}
#[cfg(cortexos_case = "protected-startup")]
pub(crate) fn observe_registered(ids: TaskIds) {
    assert_eq!(ids.as_array(), [1, 2, 3, 4, 5]);
    free(|cs| {
        let mut stored = IDS.borrow(cs).borrow_mut();
        assert!(stored.is_none());
        *stored = Some(ids);
    });
}
fn reserved(_: usize) -> ! {
    #[cfg(cortexos_case = "boot-rollback")]
    crate::boot_rollback::after_start();
    loop {
        if is_boot_test() && BOOT_SEEN.load(Ordering::Acquire) & 4 == 0 {
            reject_boot(StartError::WrongContext);
            BOOT_SEEN.fetch_or(4, Ordering::AcqRel);
        }
        crate::task::scheduler::sleep_ms(1000);
    }
}
const MSP_FLOOR: usize = 0x2001_E000;
pub(crate) fn initialize_boot_guard() {
    let sp: usize;
    // Observe production pre-init paint; never repaint and hide earlier use.
    unsafe {
        core::arch::asm!("mrs {0}, msp", out(reg) sp, options(nostack));
        assert!(sp > MSP_FLOOR + 128);
        for word in 0..32 {
            assert_eq!(((MSP_FLOOR as *const u32).add(word)).read_volatile(), 0xA55A_B007);
        }
    }
}
pub(crate) fn boot_guard_intact() -> bool {
    (0..32)
        .all(|word| unsafe { ((MSP_FLOOR as *const u32).add(word)).read_volatile() == 0xA55A_B007 })
}
use crate::task::context::startup::{self, ClockStart, StartError};
use core::sync::atomic::{AtomicU32, Ordering};
static BOOT_SEEN: AtomicU32 = AtomicU32::new(0);
static BOOT_REJECTIONS: AtomicU32 = AtomicU32::new(0);
static BOOT_ENTRY: AtomicU32 = AtomicU32::new(0);
static FIRST_SWITCH_TICK: AtomicU32 = AtomicU32::new(0);
fn is_boot_test() -> bool {
    crate::task::probe::CASE == "boot-pending"
}
pub fn boot_receipt() -> (u32, u32, u32) {
    (
        BOOT_REJECTIONS.load(Ordering::Acquire),
        BOOT_SEEN.load(Ordering::Acquire),
        FIRST_SWITCH_TICK.load(Ordering::Acquire),
    )
}
fn read_basepri() -> u32 {
    let value: u32;
    unsafe {
        core::arch::asm!("mrs {0}, basepri", out(reg) value, options(nostack));
    }
    value
}
fn reject_boot(expected: StartError) {
    assert!(
        matches!(startup::prepare(ClockStart::StartConfigured), Err(error) if error == expected)
    );
    BOOT_REJECTIONS.fetch_add(1, Ordering::AcqRel);
}
fn boot_preflight() {
    unsafe {
        let aircr = 0xE000_ED0C as *mut u32;
        let original_group = aircr.read_volatile() & (7 << 8);
        aircr.write_volatile(0x05FA_0000 | (7 << 8));
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        reject_boot(StartError::InvalidPriorities);
        aircr.write_volatile(0x05FA_0000 | original_group);
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        let svc = 0xE000_ED1F as *mut u8;
        let original = svc.read_volatile();
        svc.write_volatile((0xE000_ED22 as *const u8).read_volatile());
        reject_boot(StartError::InvalidPriorities);
        svc.write_volatile(original);

        cortex_m::interrupt::disable();
        reject_boot(StartError::InterruptsMasked);
        cortex_m::interrupt::enable();

        core::arch::asm!("msr basepri, {0}", in(reg) 0xF0u32, options(nostack));
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        reject_boot(StartError::InterruptsMasked);
        core::arch::asm!("msr basepri, {0}", in(reg) 0u32, options(nostack));
        cortex_m::asm::dsb();
        cortex_m::asm::isb();

        let ctrl = 0xE000_E010 as *mut u32;
        let stopped = ctrl.read_volatile() & 4;
        ctrl.write_volatile(stopped | 1);
        reject_boot(StartError::ClockAlreadyRunning);
        let unchanged = startup::prepare(ClockStart::Unchanged).unwrap();
        drop(unchanged);
        assert_eq!(ctrl.read_volatile() & 7, stopped | 1);
        ctrl.write_volatile(stopped | 2);
        reject_boot(StartError::ClockAlreadyRunning);
        ctrl.write_volatile(stopped);

        let reload = 0xE000_E014 as *mut u32;
        let original = reload.read_volatile();
        reload.write_volatile(0);
        reject_boot(StartError::InvalidReload);
        reload.write_volatile(original);
    }
    let token = startup::prepare(ClockStart::StartConfigured).unwrap();
    assert_ne!(read_basepri(), 0);
    reject_boot(StartError::AlreadyPrepared);
    drop(token);
    assert_eq!(read_basepri(), 0);
    assert_eq!(crate::timer::systick::now(), 0);
    assert_eq!(BOOT_REJECTIONS.load(Ordering::Acquire), 8);
}
fn boot_trace(event: crate::task::diagnostics::TraceEvent) {
    if event.kind == crate::task::diagnostics::TraceEventKind::ContextSwitch
        && BOOT_SEEN.load(Ordering::Acquire) & 2 == 0
    {
        assert!(startup::completed());
        assert_eq!(read_basepri(), 0);
        assert_eq!(crate::task::scheduler::trace_counters().pendsv_requests, 0);
        let sp = cortex_m::register::psp::read() as usize;
        let first = crate::task::domain::F411_DOMAINS[1];
        assert_eq!(sp, first.stack.end().unwrap() - 32);
        assert!(first.stack_contains(sp, 32));
        let pc = unsafe { ((sp as *const u32).add(6)).read_volatile() };
        assert_eq!(pc & !1, BOOT_ENTRY.load(Ordering::Acquire) & !1);
        assert_eq!(unsafe { (sp as *const u32).read_volatile() } as usize, first.arena.start);
        #[cfg(cortexos_case = "boot-pending")]
        crate::task::image::assert_headers_unchanged();
        FIRST_SWITCH_TICK.store(event.tick, Ordering::Release);
        BOOT_SEEN.fetch_or(2, Ordering::AcqRel);
    }
}
#[inline(never)]
fn first_entry() -> u32 {
    crate::protected_boot::images().unwrap()[0].trampoline as usize as u32
}
fn configuration_preflight(scb: &mut cortex_m::peripheral::SCB, syst: &mut cortex_m::peripheral::SYST) {
    use startup::TickConfig;
    let tick = TickConfig::from_cycles(160_000).unwrap();
    fn registers() -> [u32; 6] {
        unsafe {
            [
                (0xE000_E010 as *const u32).read_volatile() & 7,
                (0xE000_E014 as *const u32).read_volatile(),
                (0xE000_ED1F as *const u8).read_volatile() as u32,
                (0xE000_ED22 as *const u8).read_volatile() as u32,
                (0xE000_ED23 as *const u8).read_volatile() as u32,
                (0xE000_ED24 as *const u32).read_volatile() & (7 << 16),
            ]
        }
    }
    let mut rejected = 0;
    let mut reject = |scb: &mut cortex_m::peripheral::SCB, syst: &mut cortex_m::peripheral::SYST, expected| {
        let before = registers();
        assert_eq!(startup::configure_systick(scb, syst, tick), Err(expected));
        assert_eq!(registers(), before);
        rejected += 1;
    };
    unsafe {
        let aircr = 0xE000_ED0C as *mut u32;
        let group = aircr.read_volatile() & (7 << 8);
        aircr.write_volatile(0x05FA_0000 | (7 << 8));
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        reject(scb, syst, StartError::InvalidPriorities);
        aircr.write_volatile(0x05FA_0000 | group);
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        cortex_m::interrupt::disable();
        reject(scb, syst, StartError::InterruptsMasked);
        cortex_m::interrupt::enable();
        core::arch::asm!("msr basepri, {0}", in(reg) 0xF0u32, options(nostack));
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        reject(scb, syst, StartError::InterruptsMasked);
        core::arch::asm!("msr basepri, {0}", in(reg) 0u32, options(nostack));
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
    }
    syst.enable_counter();
    reject(scb, syst, StartError::ClockAlreadyRunning);
    syst.disable_counter();
    syst.enable_interrupt();
    reject(scb, syst, StartError::ClockAlreadyRunning);
    syst.disable_interrupt();
    let token = startup::prepare(ClockStart::StartConfigured).unwrap();
    reject(scb, syst, StartError::AlreadyPrepared);
    drop(token);
    assert_eq!(rejected, 6);
    startup::configure_systick(scb, syst, tick).unwrap();
    assert_eq!(registers()[0], 4);
    assert_eq!(registers()[1], 159_999);
    assert_eq!(registers()[2], 0);
    assert_eq!(registers()[5], 7 << 16);
    assert_eq!(read_basepri(), 0);
    assert_eq!(crate::timer::systick::now(), 0);
    hprintln!("BOOT_CONFIG_RESULT rejected=6 unchanged=true cycles=160000 stopped=true svc=0 faults=7");
}

#[inline(never)]
fn irq_configuration_preflight() {
    use startup::IrqPriority;
    const PLAN: [IrqPriority; 2] = [
        IrqPriority {number:37,priority:0},
        IrqPriority {number:38,priority:0},
    ];
    const BITS: u32 = (1 << 5) | (1 << 6);
    fn registers() -> [u32; 11] {
        unsafe {
            [
                (0xE000_E425 as *const u8).read_volatile() as u32,
                (0xE000_E426 as *const u8).read_volatile() as u32,
                (0xE000_E104 as *const u32).read_volatile(),
                (0xE000_E204 as *const u32).read_volatile(),
                (0xE000_ED04 as *const u32).read_volatile() & ((1 << 28) | (1 << 26)),
                (0xE000_ED0C as *const u32).read_volatile(),
                (0xE000_ED1F as *const u8).read_volatile() as u32,
                (0xE000_ED22 as *const u8).read_volatile() as u32,
                (0xE000_ED23 as *const u8).read_volatile() as u32,
                (0xE000_E010 as *const u32).read_volatile() & 7,
                (0xE000_E014 as *const u32).read_volatile(),
            ]
        }
    }
    let mut rejected = 0;
    let mut reject = |bits, plan: &[IrqPriority], expected| {
        let before = registers();
        let basepri = read_basepri();
        let primask = cortex_m::register::primask::read();
        assert_eq!(startup::configure_irqs(bits, plan), Err(expected));
        assert_eq!(registers(), before);
        assert_eq!(read_basepri(), basepri);
        assert_eq!(cortex_m::register::primask::read(), primask);
        rejected += 1;
    };
    assert_eq!(registers()[2] & BITS, 0);
    unsafe {
        (0xE000_E425 as *mut u8).write_volatile(0x80);
        (0xE000_E426 as *mut u8).write_volatile(0x90);
        (0xE000_E204 as *mut u32).write_volatile(BITS);
    }
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
    reject(2, &PLAN, StartError::InvalidIrqConfiguration);
    reject(4, &[PLAN[0], IrqPriority {number:38,priority:1}], StartError::InvalidIrqConfiguration);
    reject(4, &[PLAN[0], IrqPriority {number:496,priority:0}], StartError::InvalidIrqConfiguration);
    reject(4, &[PLAN[0], PLAN[0]], StartError::InvalidIrqConfiguration);
    unsafe {
        let aircr = 0xE000_ED0C as *mut u32;
        aircr.write_volatile(0x05FA_0100);
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        reject(4, &PLAN, StartError::InvalidPriorities);
        aircr.write_volatile(0x05FA_0000);
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        cortex_m::interrupt::disable();
        reject(4, &PLAN, StartError::InterruptsMasked);
        cortex_m::interrupt::enable();
        core::arch::asm!("msr basepri, {0}", in(reg) 0x80u32, options(nostack));
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        reject(4, &PLAN, StartError::InterruptsMasked);
        core::arch::asm!("msr basepri, {0}", in(reg) 0u32, options(nostack));
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
    }
    let prepared = startup::prepare(ClockStart::StartConfigured).unwrap();
    unsafe { (0xE000_ED04 as *mut u32).write_volatile((1 << 28) | (1 << 26)) };
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
    reject(4, &PLAN, StartError::AlreadyPrepared);
    // Drop correctly refuses pending PendSV, so clear only the test stimulus first.
    unsafe { (0xE000_ED04 as *mut u32).write_volatile((1 << 27) | (1 << 25)) };
    drop(prepared);
    let before = registers();
    startup::configure_irqs(4, &PLAN).unwrap();
    let after = registers();
    assert_eq!(&after[..2], &[0, 0]);
    assert_eq!(&after[2..], &before[2..]);
    assert_eq!(after[3] & BITS, BITS);
    unsafe {
        (0xE000_E284 as *mut u32).write_volatile(BITS);
        (0xE000_E425 as *mut u8).write_volatile(0x80);
        (0xE000_E426 as *mut u8).write_volatile(0x90);
        // The invalid last entry must not change the first IRQ's priority.
        (0xE000_E104 as *mut u32).write_volatile(1 << 6);
    }
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
    reject(4, &PLAN, StartError::InterruptAlreadyEnabled);
    unsafe { (0xE000_E184 as *mut u32).write_volatile(1 << 6) };
    startup::configure_irqs(4, &PLAN).unwrap();
    assert_eq!(registers()[..4], [0, 0, 0, 0]);
    assert_eq!(rejected, 9);
    assert_eq!(read_basepri(), 0);
    hprintln!("BOOT_IRQ_CONFIG_RESULT rejections=9 irqs=2 group=0 priorities=0,0 pending_preserved=true unchanged=true");
}

pub fn prepare(scb: &mut cortex_m::peripheral::SCB, syst: &mut cortex_m::peripheral::SYST) -> crate::kernel::PreparedStart {
    if is_boot_test() {
        configuration_preflight(scb, syst);
        irq_configuration_preflight();
        boot_preflight();
        BOOT_ENTRY.store(first_entry(), Ordering::Release);
        #[cfg(cortexos_case = "boot-pending")]
        return crate::interrupt_policy_fixture::prepare();
    }
    crate::kernel::prepare_start_with_systick().unwrap()
}
pub fn start(prepared: crate::kernel::PreparedStart) -> ! {
    if !is_boot_test() {
        crate::kernel::start_prepared(prepared);
    }
    #[cfg(cortexos_case = "boot-pending")]
    crate::task::image::assert_production_bindings(task_ids());
    assert!(boot_guard_intact());
    crate::task::scheduler::set_trace_hook(Some(boot_trace));
    let pending = (1 << 28) | (1 << 26);
    unsafe {
        (0xE000_ED04 as *mut u32).write_volatile(pending);
    }
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
    for _ in 0..32 {
        cortex_m::asm::nop();
    }
    assert_eq!(crate::timer::systick::now(), 0);
    assert_eq!(crate::task::scheduler::trace_counters().context_switches, 0);
    assert_eq!(
        unsafe { (0xE000_ED04 as *const u32).read_volatile() } & pending,
        pending
    );
    hprintln!("BOOT_PENDING_ARMED systick=true pendsv=true tick=0 switches=0");
    crate::kernel::start_prepared(prepared)
}
