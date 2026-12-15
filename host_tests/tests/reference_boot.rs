//! Real four-image assembly with pure planning and a recording commit double.
#![allow(dead_code)]
#[path = "../../apps/app-protected-ref/src/app_protocol.rs"]
mod app_protocol;
#[path = "../../apps/app-protected-ref/src/app_state.rs"]
mod app_state;
#[path = "../../tests/fixtures/f411_memory.rs"]
mod domain;
#[path = "../../crates/cortexos-bsp/src/f4_memory.rs"]
mod board_memory;
use cortexos_types::health;
use cortexos_core::task::image;
use cortexos_types::message;
#[path = "../../apps/app-protected-ref/src/reference_app_config.rs"]
mod reference_app_config;
#[path = "../../apps/app-protected-ref/src/reference_boot.rs"]
mod reference_boot;
use cortexos_types::rpc;
use cortexos_types::service_policy;
use cortexos_types::uart;

use domain::Region;
use std::cell::RefCell;

#[derive(Default)]
struct Fixture {
    calls: Vec<&'static str>,
    plan_error: Option<image::ImageError>,
    bad_ids: bool,
    boot_error: bool,
    full: bool,
    committed: Option<[usize; 4]>,
}
thread_local! { static STATE: RefCell<Fixture> = RefCell::new(Fixture::default()); }
fn reset() {
    STATE.with(|s| *s.borrow_mut() = Fixture::default());
}

fn unused_entry<T>(_: &'static mut T) -> ! {
    panic!("host must not enter protected tasks");
}
impl image::StaticTask for app_state::CommandPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = unused_entry::<Self>;
}
impl image::StaticTask for app_state::RxPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = unused_entry::<Self>;
}
impl image::StaticTask for app_state::TxPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = unused_entry::<Self>;
}
impl image::StaticTask for app_state::HealthPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = unused_entry::<Self>;
}

mod kernel {
    pub const MAX_TASKS: usize = 8;
    pub use crate::board_memory::REFERENCE_DOMAINS;
    pub use crate::domain::Domain;
    pub use crate::health::HealthSpec;
    pub use crate::image::{BootImage, ImageError};
    pub use crate::message::ChannelSpec;
    pub use crate::rpc::RpcSpec;
    pub use crate::service_policy::{
        Handle, MAX_SERVICE_OBJECTS, ObjectKind as ServiceObjectKind,
        Operation as ServiceOperation, PolicyBuilder as ServicePolicyBuilder,
        PolicyError as ServicePolicyError,
    };
    pub use crate::uart::{Port as UartPort, UartSpec};
    pub type ServicePolicy = crate::service_policy::Policy<16, 8>;
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum BootError {
        InvalidResource,
    }

    pub fn plan_protected_images<const N: usize>(
        images: &[BootImage; N],
    ) -> Result<[usize; N], ImageError> {
        let (error, bad_ids, full) = crate::STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.calls.push("plan");
            (s.plan_error, s.bad_ids, s.full)
        });
        if let Some(error) = error {
            return Err(error);
        }
        if bad_ids {
            return Ok([0; N]);
        }
        let mut allocations = [None; 8];
        // Reserve Idle and one unrelated trusted task: roles must not equal PIDs.
        for (pid, slot) in allocations
            .iter_mut()
            .enumerate()
            .take(if full { 7 } else { 2 })
        {
            *slot = Some(crate::Region {
                start: 0x2000_0000 + pid * 128,
                size: 128,
            });
        }
        crate::image::plan_batch(
            images,
            &allocations,
            8,
            crate::Region {
                start: 0x2001_0000,
                size: 56 * 1024,
            },
            crate::Region {
                start: 0,
                size: usize::MAX,
            },
        )
    }
    pub fn create_protected_health_system<const N: usize>(
        images: &[BootImage; N],
        planned: &[usize; N],
        policy: ServicePolicy,
        channels: &[ChannelSpec],
        rpcs: &[RpcSpec],
        uarts: &[UartSpec],
        health: HealthSpec,
    ) -> Result<[usize; N], BootError> {
        assert_eq!(N, 4);
        assert_eq!(&planned[..], &[2, 3, 4, 5]);
        for (i, image) in images.iter().enumerate() {
            assert_eq!(image.domain(), crate::reference_app_config::DOMAINS[i]);
            assert_eq!(image.priority(), crate::reference_app_config::PRIORITIES[i]);
        }
        assert_eq!(channels, &crate::reference_app_config::CHANNELS);
        assert_eq!(uarts, &crate::reference_app_config::UARTS);
        use cortexos_types::config::{MESSAGE_POOL_BYTES, MESSAGE_POOL_SLOTS};
        type ProductionBank =
            crate::message::MessageBank<MAX_SERVICE_OBJECTS, MESSAGE_POOL_SLOTS, MESSAGE_POOL_BYTES>;
        assert!(ProductionBank::new().validate_specs(channels).is_ok());
        assert!(
            crate::rpc::RpcTable::<2, 8>::new()
                .validate(rpcs, channels, &policy)
                .is_ok()
        );
        assert!(crate::uart::Bindings::new().validate(uarts, &policy));
        assert!(health.validate(&policy, (1 << 2) | (1 << 3) | (1 << 4) | (1 << 5)));
        assert_eq!(health.watchdog_ms, Some(1500));
        assert_eq!(
            rpcs,
            &[RpcSpec {
                request: 10,
                reply: 11,
                server: 3,
                clients: (1 << 2) | (1 << 5)
            }]
        );
        assert!(crate::health::validate_controls(&policy, true, true));
        for slot in [2, 6, 7] {
            assert_eq!(policy.kind_at(slot), None);
        }
        crate::STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.calls.push("commit");
            if s.boot_error {
                return Err(BootError::InvalidResource);
            }
            s.committed = Some([2, 3, 4, 5]);
            Ok(*planned)
        })
    }
}

#[test]
fn four_image_descriptions_keep_typed_layouts_and_never_enter_tasks() {
    let images = reference_boot::images().unwrap();
    let sizes = [
        core::mem::size_of::<app_state::CommandPrivate>(),
        core::mem::size_of::<app_state::RxPrivate>(),
        core::mem::size_of::<app_state::TxPrivate>(),
        core::mem::size_of::<app_state::HealthPrivate>(),
    ];
    for (i, image) in images.iter().enumerate() {
        assert_eq!(image.domain(), reference_app_config::DOMAINS[i]);
        assert_eq!(image.priority(), reference_app_config::PRIORITIES[i]);
        assert_eq!(image.layout().state.size, sizes[i]);
        assert_eq!(image.domain().permissions, 0);
    }
}
#[test]
fn register_binds_actual_identities_and_passes_all_resources_in_one_commit() {
    reset();
    assert_eq!(reference_boot::register().unwrap().as_array(), [2, 3, 4, 5]);
    STATE.with(|s| {
        let s = s.borrow();
        assert_eq!(s.calls, ["plan", "commit"]);
        assert_eq!(s.committed, Some([2, 3, 4, 5]));
    });
}
#[test]
fn planning_or_principal_error_never_calls_commit() {
    reset();
    STATE.with(|s| s.borrow_mut().plan_error = Some(image::ImageError::UnsupportedProtection));
    assert_eq!(
        reference_boot::register(),
        Err(reference_boot::Error::Image(
            image::ImageError::UnsupportedProtection
        ))
    );
    STATE.with(|s| assert_eq!(s.borrow().calls, ["plan"]));
    reset();
    STATE.with(|s| s.borrow_mut().bad_ids = true);
    assert_eq!(
        reference_boot::register(),
        Err(reference_boot::Error::Policy(
            service_policy::PolicyError::InvalidPrincipal
        ))
    );
    STATE.with(|s| assert_eq!(s.borrow().calls, ["plan"]));
}
#[test]
fn last_image_overlap_and_task_capacity_are_rejected_before_commit() {
    reset();
    let mut images = reference_boot::images().unwrap();
    images[3] = images[0];
    assert_eq!(
        reference_boot::publish(&images),
        Err(reference_boot::Error::Image(image::ImageError::Overlap))
    );
    STATE.with(|s| assert_eq!(s.borrow().calls, ["plan"]));
    reset();
    STATE.with(|s| s.borrow_mut().full = true);
    assert_eq!(
        reference_boot::register(),
        Err(reference_boot::Error::Image(
            image::ImageError::TaskCapacity
        ))
    );
    STATE.with(|s| assert_eq!(s.borrow().calls, ["plan"]));
}
#[test]
fn rejected_commit_propagates_error_and_repaired_config_can_be_retried() {
    reset();
    STATE.with(|s| s.borrow_mut().boot_error = true);
    assert_eq!(
        reference_boot::register(),
        Err(reference_boot::Error::Boot(
            kernel::BootError::InvalidResource
        ))
    );
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        assert_eq!(s.committed, None);
        s.boot_error = false;
    });
    assert_eq!(reference_boot::register().unwrap().as_array(), [2, 3, 4, 5]);
    STATE.with(|s| assert_eq!(s.borrow().calls, ["plan", "commit", "plan", "commit"]));
}
