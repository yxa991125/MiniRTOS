// Pure full-range checks. Only the architecture/gate layer performs the copy.
#![forbid(unsafe_code)]
use super::{
    domain::{Domain, Region},
    syscall_abi::{Error, ErrorCode},
};

#[derive(Clone, Copy)]
pub enum Access {
    Read,
    Write,
}

// PendSV stores R4-R11, CONTROL, EXC_RETURN and up to S16-S31 below
// the hardware frame. Deferred service output must not overwrite that prefix.
pub const PENDSV_SOFTWARE_BYTES: usize = (10 + 16) * 4;

pub fn validate(
    domain: Domain,
    flash: Region,
    live_frame: Region,
    address: usize,
    len: usize,
    access: Access,
    alignment: usize,
) -> Result<(), Error> {
    if !domain.valid() {
        return Err(Error::new(ErrorCode::BadAddress));
    }
    validate_for_task(domain, flash, live_frame, address, len, access, alignment)
}

/// The gate supplies an immutable, already validated task domain. Address,
/// alignment, live frame and PendSV exclusion checks are still per access.
pub fn validate_for_task(
    domain: Domain,
    flash: Region,
    live_frame: Region,
    address: usize,
    len: usize,
    access: Access,
    alignment: usize,
) -> Result<(), Error> {
    if !alignment.is_power_of_two()
        || address & (alignment - 1) != 0
        || address.checked_add(len).is_none()
    {
        return Err(Error::new(ErrorCode::BadAddress));
    }
    if len == 0 && address == 0 {
        return Ok(());
    }
    let own = domain.task_writable(address, len);
    if len != 0 && live_frame.size != 0 && matches!(access, Access::Write) {
        let start = live_frame
            .start
            .checked_sub(PENDSV_SOFTWARE_BYTES)
            .ok_or(Error::new(ErrorCode::BadAddress))?;
        let size = live_frame
            .size
            .checked_add(PENDSV_SOFTWARE_BYTES)
            .ok_or(Error::new(ErrorCode::BadAddress))?;
        if (Region { start, size }).overlaps(Region {
            start: address,
            size: len,
        }) {
            return Err(Error::new(ErrorCode::BadAddress));
        }
    }
    let permitted = own || matches!(access, Access::Read) && flash.contains(address, len);
    if !permitted
        || len != 0
            && live_frame.overlaps(Region {
                start: address,
                size: len,
            })
    {
        return Err(Error::new(ErrorCode::BadAddress));
    }
    Ok(())
}
