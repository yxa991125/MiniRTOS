// Pure Armv7-M region encoding, shared with host validation.
#[derive(Clone, Copy)]
pub enum Access {
    ReadExecute,
    ReadWrite,
    NoAccess,
    #[cfg(feature = "mpu-bench")]
    PrivRwUnprivRoDevice,
}

pub fn encode(start: u32, size: u32, access: Access) -> Option<(u32, u32)> {
    if size < 32
        || !size.is_power_of_two()
        || start & (size - 1) != 0
        || u64::from(start) + u64::from(size) > 1u64 << 32
    {
        return None;
    }
    let attributes = match access {
        Access::ReadExecute => (6 << 24) | (1 << 19),
        Access::ReadWrite => (1 << 28) | (3 << 24) | (1 << 19),
        Access::NoAccess => 1 << 28,
        #[cfg(feature = "mpu-bench")]
        Access::PrivRwUnprivRoDevice => (1 << 28) | (2 << 24) | (1 << 16),
    };
    Some((start, attributes | ((size.trailing_zeros() - 1) << 1) | 1))
}
