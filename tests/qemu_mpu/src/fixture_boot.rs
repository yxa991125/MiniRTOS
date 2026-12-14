//! Five-image transactional boot fixture; no task-side or SVC registration interface.
use crate::{
    app_state::{CommandPrivate, HealthPrivate, RxPrivate, TxPrivate},
    peer_state::PeerPrivate,
    kernel::{self, BootError, BootImage, F411_DOMAINS, ImageError, ServicePolicyError},
    fixture_policy::{CHANNELS, Manifest, TaskIds, UARTS},
};

impl kernel::StaticTask for PeerPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = peer;
}

pub fn peer(state: &'static mut PeerPrivate) -> ! {
    use crate::fixture_policy::{CLOCK, HEALTH};
    assert!(kernel::is_unprivileged_thread());
    assert_eq!(state.sequence, 0);
    loop {
        kernel::heartbeat_own(HEALTH).unwrap();
        state.sequence = state.sequence.wrapping_add(1);
        kernel::clock_sleep(CLOCK, 100).unwrap();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Image(ImageError),
    Policy(ServicePolicyError),
    Boot(BootError),
}

#[inline(never)]
pub(crate) fn images() -> Result<[BootImage; 5], ImageError> {
    // All five private types contain zero-valid integers/arrays/bools and the
    // existing zero-valid parser representations. These constructors
    // only describe images; the kernel validates the full batch before writes.
    unsafe {
        Ok([
            BootImage::zeroed_static::<CommandPrivate>(F411_DOMAINS[1], 1)?,
            BootImage::zeroed_static::<RxPrivate>(F411_DOMAINS[3], 2)?,
            BootImage::zeroed_static::<TxPrivate>(F411_DOMAINS[4], 3)?,
            BootImage::zeroed_static::<HealthPrivate>(F411_DOMAINS[2], 4)?,
            BootImage::zeroed_static::<PeerPrivate>(F411_DOMAINS[0], 5)?,
        ])
    }
}

#[inline(never)]
pub(crate) fn register() -> Result<TaskIds, Error> {
    let images = match images() {
        Ok(images) => images,
        Err(error) => return Err(Error::Image(error)),
    };
    publish(&images)
}

// A trusted test may substitute an image before commit; the same production
// preflight and policy binding apply. No caller-supplied callback runs here.
#[inline(never)]
pub(crate) fn publish(images: &[BootImage; 5]) -> Result<TaskIds, Error> {
    let planned = kernel::plan_protected_images(images).map_err(Error::Image)?;
    let ids = TaskIds::new(planned).map_err(Error::Policy)?;
    let manifest = Manifest::new(ids);
    commit(images, &planned, &manifest)?;
    Ok(ids)
}

#[inline(never)]
fn commit(images: &[BootImage; 5], planned: &[usize; 5], manifest: &Manifest) -> Result<(), Error> {
    // End metadata construction before materializing the owned policy; debug
    // Result temporaries must not multiply its copies on the exception stack.
    let policy = match manifest.policy() {
        Ok(policy) => policy,
        Err(error) => return Err(Error::Policy(error)),
    };
    kernel::create_protected_health_system(
        images,
        planned,
        policy,
        &CHANNELS,
        &manifest.rpcs,
        &UARTS,
        manifest.health,
    )
    .map_err(Error::Boot)?;
    Ok(())
}
