// Pure Armv7-M region encoding, shared with host validation.
#[derive(Clone, Copy)]
pub enum Access {
    ReadExecute,
    ReadWrite,
    NoAccess,
    PrivRwUnprivRoDevice,
}

pub const fn encode(start: u32, size: u32, access: Access) -> Option<(u32, u32)> {
    if size < 32
        || !size.is_power_of_two()
        || start & (size - 1) != 0
        || start as u64 + size as u64 > 1u64 << 32
    {
        return None;
    }
    let attributes = match access {
        Access::ReadExecute => (6 << 24) | (1 << 19),
        Access::ReadWrite => (1 << 28) | (3 << 24) | (1 << 19),
        Access::NoAccess => 1 << 28,
        Access::PrivRwUnprivRoDevice => (1 << 28) | (2 << 24) | (1 << 16),
    };
    Some((start, attributes | ((size.trailing_zeros() - 1) << 1) | 1))
}
