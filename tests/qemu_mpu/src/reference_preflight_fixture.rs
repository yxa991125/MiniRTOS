//! Real four-task boot transaction; failures precede every publication.
use crate::{kernel, reference_app_config as config, task, uart_io};
use cortex_m_semihosting::hprintln;
#[path = "reference_preflight_cases.rs"]
mod cases;

const PAINT: u32 = 0xB007_C0DE;

fn untouched() {
    for domain in crate::test_memory::F411_DOMAINS {
        for offset in (0..domain.arena.size).step_by(4) {
            assert_eq!(unsafe { ((domain.arena.start + offset) as *const u32).read_volatile() }, PAINT);
        }
    }
}

#[inline(never)]
fn attempt(case: usize) -> Result<[usize; 4], task::protection::BootError> {
    let mut images = crate::reference_boot::images().unwrap();
    let mut pids = kernel::plan_protected_images(&images).unwrap();
    let manifest = config::Manifest::new(config::TaskIds::new(pids).unwrap());
    let mut channels = config::CHANNELS;
    let mut rpcs = manifest.rpcs;
    let mut health = manifest.health;
    match case {
        0 => images[3] = images[0],
        1 => images[3].set_priority(8),
        2 => pids[3] = 7,
        3 => channels[4].depth = 0,
        4 => rpcs[0].server = 0,
        5 => uart_io::set_ready(uart_io::UartRole::AppUart, false),
        6 => health.members &= !(1 << pids[3]),
        7 => crate::health_io::set_watchdog_ready(false),
        _ => unreachable!(),
    }
    let result = kernel::create_protected_health_system(&images, &pids, manifest.policy().unwrap(),
        &channels, &rpcs, &config::UARTS, health);
    if case == 5 { uart_io::set_ready(uart_io::UartRole::AppUart, true); }
    if case == 7 { crate::health_io::set_watchdog_ready(true); }
    result
}

#[inline(never)]
fn refusals() {
    let trace = kernel::trace_counters();
    let masks = (cortex_m::register::basepri::read(), cortex_m::register::primask::read().is_active());
    let waits = task::protection::probe_wait_snapshot();
    for case in 0..cases::NAMES.len() {
        let expected = match case {
            0 => task::protection::BootError::Images(task::image::ImageError::Overlap),
            1 => task::protection::BootError::Images(task::image::ImageError::InvalidPriority),
            2 => task::protection::BootError::IdentityChanged,
            _ => task::protection::BootError::Services(task::protection::InstallError::InvalidResource),
        };
        assert_eq!(attempt(case), Err(expected));
        untouched();
        task::scheduler::reference_unpublished();
        task::protection::reference_uninstalled();
        assert_eq!(kernel::trace_counters(), trace);
        assert_eq!(task::protection::probe_wait_snapshot(), waits);
        assert_eq!(uart_io::claimed_mask(), 0);
        assert_eq!(crate::health_io::watchdog_start_attempts(), 0);
        assert!(!crate::monitor::watchdog_enabled());
        assert_eq!(kernel::plan_protected_images(&crate::reference_boot::images().unwrap()).unwrap(), [1,2,3,4]);
        assert_eq!((cortex_m::register::basepri::read(), cortex_m::register::primask::read().is_active()), masks);
        assert_eq!(crate::timer::systick::now(), 0);
        hprintln!("REFERENCE_PREFLIGHT case={} name={} rejected=true arena_words=14336 live=1 ready=0 services=0 waits=0 copies_zero=true claimed=0 starts=0 traces=0 tick=0 masks_restored=true valid=true", case, cases::name(case).unwrap());
    }
}

#[inline(never)]
fn committed(ids: config::TaskIds) {
    assert_eq!(ids.as_array(), [1,2,3,4]);
    assert!(task::protection::reference_installed());
    assert_eq!(uart_io::claimed_mask(), 1);
    assert_eq!(crate::health_io::watchdog_start_attempts(), 1);
    hprintln!("REFERENCE_PREFLIGHT_COMMIT rejected=8 images=4 services=true ids=1,2,3,4 claimed=1 starts=1 valid=true");
}

pub fn run() -> ! {
    let (policy, map) = crate::protected_startup::initialize();
    kernel::init_protection(map).expect("real MPU required");
    let prepared = kernel::prepare_start_with_interrupts(policy).unwrap();
    refusals();
    let ids = crate::reference_boot::register().unwrap();
    committed(ids);
    kernel::start_prepared(prepared)
}
