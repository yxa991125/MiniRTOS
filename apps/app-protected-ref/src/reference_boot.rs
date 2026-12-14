//! Trusted four-image publication using the existing all-resource transaction.
use crate::{
    app_state::{CommandPrivate, HealthPrivate, RxPrivate, TxPrivate},
    kernel::{self, BootError, BootImage, ImageError, ServicePolicyError},
    reference_app_config::{CHANNELS, DOMAINS, Manifest, PRIORITIES, TaskIds, UARTS},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Image(ImageError),
    Policy(ServicePolicyError),
    Boot(BootError),
}

#[inline(never)]
pub(crate) fn images() -> Result<[BootImage; 4], ImageError> {
    // These existing private types are all-zero-valid; only describe them here.
    // The kernel validates the entire batch before any arena is initialized.
    unsafe {
        Ok([
            BootImage::zeroed_static::<CommandPrivate>(DOMAINS[0], PRIORITIES[0])?,
            BootImage::zeroed_static::<RxPrivate>(DOMAINS[1], PRIORITIES[1])?,
            BootImage::zeroed_static::<TxPrivate>(DOMAINS[2], PRIORITIES[2])?,
            BootImage::zeroed_static::<HealthPrivate>(DOMAINS[3], PRIORITIES[3])?,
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

#[inline(never)]
pub(crate) fn publish(images: &[BootImage; 4]) -> Result<TaskIds, Error> {
    let planned = kernel::plan_protected_images(images).map_err(Error::Image)?;
    let ids = TaskIds::new(planned).map_err(Error::Policy)?;
    let manifest = Manifest::new(ids);
    commit(images, &planned, &manifest)?;
    Ok(ids)
}

#[inline(never)]
fn commit(images: &[BootImage; 4], planned: &[usize; 4], manifest: &Manifest) -> Result<(), Error> {
    let mut builder = const { kernel::ServicePolicyBuilder::<
        { kernel::MAX_SERVICE_OBJECTS }, { kernel::MAX_TASKS },
    >::new() };
    manifest.populate_policy(&mut builder).map_err(Error::Policy)?;
    kernel::create_protected_health_system(
        images,
        planned,
        builder.finish(),
        &CHANNELS,
        &manifest.rpcs,
        &UARTS,
        manifest.health,
    )
    .map_err(Error::Boot)?;
    Ok(())
}
