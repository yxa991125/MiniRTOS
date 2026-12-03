//! Trusted, fixed resource failures around the unchanged production APP register.
use crate::{
    protected_app_config::{CHANNELS, Manifest, TaskIds, UARTS},
    task::{domain::F411_DOMAINS, protection as gate, scheduler},
    uart_io::{self, UartRole},
};
use core::sync::atomic::{AtomicU32, Ordering};
use cortex_m_semihosting::hprintln;
static REJECTED: AtomicU32 = AtomicU32::new(0);
static TRACED: AtomicU32 = AtomicU32::new(0);
static CONTEXT: AtomicU32 = AtomicU32::new(0);
const CASES: usize = 14;
const SENTINEL: u32 = 0xB007_C0DE;

fn arenas(initialize: bool) {
    // No protected images have been initialized or borrowed yet. This trusted
    // observer checks every word, including each future stack and guard.
    for domain in F411_DOMAINS {
        for word in 0..domain.arena.size / 4 {
            let address = (domain.arena.start as *mut u32).wrapping_add(word);
            unsafe {
                if initialize {
                    address.write_volatile(SENTINEL);
                } else {
                    assert_eq!(address.read_volatile(), SENTINEL);
                }
            }
        }
    }
}
fn mask() -> u32 {
    let value: u32;
    unsafe {
        core::arch::asm!("mrs {0}, basepri", out(reg) value, options(nostack));
    }
    value
}
#[inline(never)]
fn preview() -> [usize; 5] {
    let images = crate::protected_boot::images().unwrap();
    crate::kernel::plan_protected_images(&images).unwrap()
}
#[inline(never)]
fn invalid_health() -> Result<(), gate::BootError> {
    let images = crate::protected_boot::images().unwrap();
    let pids = crate::kernel::plan_protected_images(&images).unwrap();
    let ids = TaskIds::new(pids).unwrap();
    let manifest = Manifest::new(ids);
    let policy = match manifest.policy() {
        Ok(p) => p,
        Err(_) => panic!("valid policy"),
    };
    let mut health = manifest.health;
    health.members &= !(1 << ids.sender());
    crate::kernel::create_protected_health_system(
        &images,
        &pids,
        policy,
        &CHANNELS,
        &manifest.rpcs,
        &UARTS,
        health,
    )
    .map(|_| ())
}

#[inline(never)]
fn invalid_resources(case: usize) -> Result<(), gate::BootError> {
    let images = crate::protected_boot::images().unwrap();
    let pids = crate::kernel::plan_protected_images(&images).unwrap();
    let manifest = Manifest::new(TaskIds::new(pids).unwrap());
    let mut channels = CHANNELS;
    let mut rpcs = manifest.rpcs;
    let mut uarts = UARTS;
    let mut count = channels.len();
    let mut health = Some(manifest.health);
    match case {
        7 => channels[4].depth = 7, // Log geometry is frozen, unlike a generic queue.
        8 => count -= 1,
        9 => channels[6].slot = 0,
        10 => rpcs[1].server = pids[0],
        11 => uarts[1].port = uarts[0].port,
        12 => channels[0].max_payload = 193, // Eight bytes over the exact byte pool.
        13 => health = None,
        _ => unreachable!(),
    }
    gate::create_boot_system_with_health(
        &images,
        &pids,
        manifest.policy().unwrap(),
        &channels[..count],
        &rpcs,
        &uarts,
        health,
    )
    .map(|_| ())
}

pub fn before_mpu() {
    assert!(!gate::available());
    arenas(true);
    let before = scheduler::trace_counters();
    let images = crate::protected_boot::images().unwrap();
    assert_eq!(
        crate::kernel::plan_protected_images(&images),
        Err(crate::task::image::ImageError::UnsupportedProtection)
    );
    assert_eq!(scheduler::trace_counters(), before);
    let mut ids = [usize::MAX; 8];
    assert_eq!(scheduler::list_tasks(&mut ids), 1);
    arenas(false);
    assert_eq!(CONTEXT.fetch_or(1, Ordering::AcqRel), 0);
    hprintln!("BOOT_PREFLIGHT_NO_MPU rejected=true arena_words=14336 live=1 traces=0 valid=true");
}

pub fn after_start() {
    cortex_m::interrupt::free(|_| {
        assert!(scheduler::current_pid() == Some(1));
        let before = scheduler::trace_counters();
        let waits = gate::probe_wait_snapshot();
        assert!(
            scheduler::preview_boot_images::<0>(&[])
                == Err(crate::task::image::ImageError::AlreadyStarted)
        );
        assert!(scheduler::trace_counters() == before);
        assert!(gate::probe_wait_snapshot() == waits);
        assert_eq!(uart_io::claimed_mask(), 3);
        assert_eq!(crate::health_io::watchdog_start_attempts(), 1);
    });
    assert_eq!(CONTEXT.fetch_or(2, Ordering::AcqRel), 1);
}
fn trace(event: crate::task::diagnostics::TraceEvent) {
    if event.kind != crate::task::diagnostics::TraceEventKind::TaskCreate {
        return;
    }
    assert!((2..=6).contains(&event.pid));
    let mut tasks = [usize::MAX; 8];
    assert_eq!(scheduler::list_tasks(&mut tasks), 7);
    assert!(gate::probe_services_installed());
    assert_eq!(uart_io::claimed_mask(), 3);
    assert!(crate::monitor::watchdog_enabled());
    assert_eq!(crate::health_io::watchdog_start_attempts(), 1);
    assert_eq!(crate::health_io::app_stats().3, 1);
    TRACED.fetch_add(1, Ordering::AcqRel);
}
pub fn reject_configs() {
    arenas(true);
    assert_eq!(preview(), [2, 3, 4, 5, 6]);
    scheduler::set_trace_hook(Some(trace));
    let before = scheduler::trace_counters();
    let basepri = mask();
    assert_ne!(basepri, 0);
    for case in 0..CASES {
        match case {
            0 => uart_io::set_ready(UartRole::AppUart, false),
            1 => uart_io::set_ready(UartRole::CncUart, false),
            3 | 4 => crate::health_io::set_watchdog_ready(false),
            5 => crate::health_io::set_controls_ready(false, true),
            6 => crate::health_io::set_controls_ready(true, false),
            _ => {}
        }
        hprintln!("BOOT_ROLLBACK_ATTEMPT case={}", case);
        let error = gate::BootError::Services(if case == 12 {
            gate::InstallError::ResourceCapacity
        } else {
            gate::InstallError::InvalidResource
        });
        if case == 2 {
            assert_eq!(invalid_health(), Err(error));
        } else if case >= 7 {
            assert_eq!(invalid_resources(case), Err(error));
        } else {
            assert_eq!(
                crate::protected_boot::register(),
                Err(crate::protected_boot::Error::Boot(error))
            );
        }
        arenas(false);
        scheduler::assert_unpublished_app();
        assert_eq!(scheduler::trace_counters(), before);
        assert!(!gate::probe_services_installed());
        assert_eq!(uart_io::claimed_mask(), 0);
        assert!(!crate::monitor::watchdog_enabled());
        assert_eq!(crate::health_io::watchdog_start_attempts(), 0);
        assert_eq!(crate::health_io::app_stats(), (0, 0, 0, 0, 0));
        assert_eq!(gate::probe_wait_snapshot().1, 0);
        assert_eq!(preview(), [2, 3, 4, 5, 6]);
        assert_eq!(mask(), basepri);
        assert_eq!(crate::timer::systick::now(), 0);
        unsafe {
            assert_eq!((0xE000_E010 as *const u32).read_volatile() & 3, 0);
            assert_eq!(
                (0xE000_ED04 as *const u32).read_volatile() & ((1 << 28) | (1 << 26)),
                0
            );
        }
        assert_eq!(TRACED.load(Ordering::Acquire), 0);
        REJECTED.fetch_add(1, Ordering::AcqRel);
        hprintln!(
            "BOOT_ROLLBACK case={} rejected=true arena_words=14336 live=2 claimed=0 starts=0 traces=0 tick=0",
            case
        );
        if case >= 7 {
            hprintln!(
                "BOOT_PREFLIGHT_RESOURCE case={} error={} restored=true valid=true",
                case,
                if case == 12 {
                    "ResourceCapacity"
                } else {
                    "InvalidResource"
                }
            );
        }
        match case {
            0 => uart_io::set_ready(UartRole::AppUart, true),
            1 => uart_io::set_ready(UartRole::CncUart, true),
            4 => crate::health_io::set_watchdog_ready(true),
            5 | 6 => crate::health_io::set_controls_ready(true, true),
            _ => {}
        }
    }
}
pub fn committed() {
    assert_eq!(REJECTED.load(Ordering::Acquire), CASES as u32);
    assert_eq!(TRACED.load(Ordering::Acquire), 5);
    assert_eq!(uart_io::claimed_mask(), 3);
    assert_eq!(crate::health_io::watchdog_start_attempts(), 1);
    scheduler::set_trace_hook(None);
    hprintln!("BOOT_ROLLBACK_COMMIT rejections=14 traces_after_commit=5 claimed=3 starts=1");
}
pub fn verified() -> bool {
    if CONTEXT.load(Ordering::Acquire) == 3 {
        hprintln!("BOOT_PREFLIGHT_RUNNING rejected=true task=1 state_unchanged=true valid=true");
    }
    let coordinator = scheduler::task_diagnostics_cached(1).unwrap();
    let stack_ok =
        coordinator.stack_size_words == 256 && coordinator.stack_free_low_water_words > 64;
    hprintln!(
        "BOOT_PREFLIGHT_COORDINATOR total_words=256 free_low_words={} warn=false valid={}",
        coordinator.stack_free_low_water_words,
        stack_ok
    );
    REJECTED.load(Ordering::Acquire) == CASES as u32
        && TRACED.load(Ordering::Acquire) == 5
        && CONTEXT.load(Ordering::Acquire) == 3
        && stack_ok
        && crate::health_io::watchdog_start_attempts() == 1
}
