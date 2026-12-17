//! Five production workers with QEMU's unoptimized message fixture.
//! Build cortexos-qemu-reference with CORTEXOS_MPU_CASE=reference-app,
//! --no-default-features --features p4-parse-remote. Use reference-app 0/1
//! with the instruction clock; the standard runner expects four-worker receipts.
#![forbid(unsafe_code)]

use crate::{kernel, reference_app_config::*, reference_boot, task, uart_io};
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use cortex_m_semihosting::hprintln;

#[inline(never)]
fn reject_invalid_plans() {
    use kernel::{BootError, ServiceOperation, ServicePolicyBuilder};
    use task::image::{ImageError, ImageLayout};

    let images = reference_boot::images().unwrap();
    let ids = kernel::plan_protected_images(&images).unwrap();
    assert_eq!(ids, [1, 2, 3, 4, 5]);
    let manifest = Manifest::new(TaskIds::new(ids).unwrap());
    // A task with no room above the guard for the initial frame is invalid.
    let mut short = DOMAINS[4];
    short.stack.size = 128;
    assert_eq!(
        ImageLayout::for_state::<crate::app_state::ParserPrivate>(short),
        Err(ImageError::InvalidDomain)
    );
    for case in 0..3 {
        let mut planned = ids;
        let mut channels = CHANNELS;
        let mut builder = ServicePolicyBuilder::new();
        manifest.populate_policy(&mut builder).unwrap();
        match case {
            0 => builder
                .grant(5, HEALTH, ServiceOperation::WatchdogFeed)
                .unwrap(),
            1 => channels[0].max_payload = 512, // exceeds even the fixture pool
            _ => planned[4] = planned[0],
        }
        let expected = match case {
            0 => BootError::Services(task::protection::InstallError::InvalidResource),
            1 => BootError::Services(task::protection::InstallError::ResourceCapacity),
            _ => BootError::IdentityChanged,
        };
        assert_eq!(
            kernel::create_protected_health_system(
                &images,
                &planned,
                builder.finish(),
                &channels,
                &manifest.rpcs,
                &UARTS,
                manifest.health,
            ),
            Err(expected),
            "P4 case {case}"
        );
        assert_eq!(kernel::plan_protected_images(&images).unwrap(), ids);
        assert_eq!(uart_io::claimed_mask(), 0);
        assert_eq!(crate::health_io::watchdog_start_attempts(), 0);
    }
    hprintln!("P4_PREFLIGHT rejected=4 published=0");
}

pub fn run() -> ! {
    crate::protected_startup::launch(crate::protected_startup::initialize(), || {
        reject_invalid_plans();
        assert_eq!(
            reference_boot::register().unwrap().as_array(),
            [1, 2, 3, 4, 5]
        );
    })
}

static SUBMITTED: AtomicU32 = AtomicU32::new(0);
static WAITED: AtomicU32 = AtomicU32::new(0);

pub fn rpc(role: usize, op: usize, handle: u32) {
    match (role, op) {
        (0, 9) if handle == PARSE_REQ.raw() => {
            assert_eq!(SUBMITTED.fetch_add(1, Relaxed), WAITED.load(Relaxed));
        }
        (0, 12) if handle == PARSE_REP.raw() => {
            assert_eq!(WAITED.fetch_add(1, Relaxed) + 1, SUBMITTED.load(Relaxed));
        }
        (0 | 3, 9) => {
            assert_eq!(handle, RREQ.raw());
            if role == 0 {
                assert_eq!(WAITED.load(Relaxed), 15);
            }
        }
        (0 | 3, 12) => assert_eq!(handle, RREP.raw()),
        (1, 10) => assert_eq!(handle, RREQ.raw()),
        (1, 11) => assert_eq!(handle, RREP.raw()),
        (4, 10) => assert_eq!(handle, PARSE_REQ.raw()),
        (4, 11) => assert_eq!(handle, PARSE_REP.raw()),
        _ => panic!("wrong P4 RPC actor"),
    }
}

pub fn check_parser(calls: &[AtomicU32; 30]) {
    let t = task::scheduler::task_diagnostics_cached(5).unwrap();
    assert!(t.heartbeat_registered && !t.heartbeat_stale);
    assert_eq!(SUBMITTED.load(Relaxed), 15);
    assert_eq!(WAITED.load(Relaxed), 15);
    assert_eq!(calls[11].load(Relaxed), 15);
    let accepts = calls[10].load(Relaxed);
    assert!(accepts > 15 && calls[23].load(Relaxed) == accepts);
    hprintln!(
        "P4_PARSER pid=5 accepts={} replies=15 stack_free_words={}",
        accepts,
        t.stack_free_low_water_words
    );
}
