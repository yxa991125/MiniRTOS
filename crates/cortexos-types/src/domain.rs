// Architecture-independent protection descriptors and validation.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub start: usize,
    pub size: usize,
}

impl Region {
    pub const fn end(self) -> Option<usize> {
        self.start.checked_add(self.size)
    }

    pub const fn valid(self) -> bool {
        self.size >= 32
            && self.size.is_power_of_two()
            && self.start & (self.size - 1) == 0
            && self.end().is_some()
    }

    pub const fn contains(self, address: usize, len: usize) -> bool {
        match (self.end(), address.checked_add(len)) {
            (Some(end), Some(last)) => address >= self.start && last <= end,
            _ => false,
        }
    }

    pub const fn overlaps(self, other: Self) -> bool {
        match (self.end(), other.end()) {
            (Some(a), Some(b)) => self.start < b && other.start < a,
            _ => true,
        }
    }

    pub const fn size_encoding(self) -> Option<u32> {
        if self.valid() {
            Some((self.size.trailing_zeros() - 1) << 1)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Domain {
    pub arena: Region,
    pub stack: Region,
    pub permissions: u32,
}

impl Domain {
    pub const GUARD_BYTES: usize = 32;
    pub const CLOCK: u32 = 1;
    pub const ECHO: u32 = 2;
    pub const SIGNAL: u32 = 4;
    pub const PROBE: u32 = 8;
    /// Static hardware capability, independent of service/probe operation grants.
    pub const FPU: u32 = 16;

    pub const fn allows_fpu(self) -> bool {
        self.permissions & Self::FPU != 0
    }

    pub const fn valid(self) -> bool {
        self.arena.valid()
            && self.stack.valid()
            && self.stack.size >= 128
            && self.arena.contains(self.stack.start, self.stack.size)
            && self.permissions
                & !(Self::CLOCK | Self::ECHO | Self::SIGNAL | Self::PROBE | Self::FPU)
                == 0
    }

    pub const fn guard(self) -> Region {
        Region {
            start: self.stack.start,
            size: Self::GUARD_BYTES,
        }
    }

    pub const fn writable(self, address: usize, len: usize) -> bool {
        self.valid()
            && self.arena.contains(address, len)
            && (len == 0
                || !self.guard().overlaps(Region {
                    start: address,
                    size: len,
                }))
    }

    pub const fn stack_contains(self, address: usize, len: usize) -> bool {
        self.stack.contains(address, len) && self.writable(address, len)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskPrivilege {
    Trusted,
    Protected(Domain),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateError {
    PermissionDenied,
    UnsupportedProtection,
    InvalidMemory,
    InvalidPriority,
    OverlappingMemory,
    Capacity,
}

/// Static F411 migration budget, ordered reserved, command, health, RX, TX.
/// Stack reservations include the 32-byte no-access guard.
pub const F411_DOMAINS: [Domain; 5] = [
    Domain {
        arena: Region {
            start: 0x2001_0000,
            size: 32 * 1024,
        },
        stack: Region {
            start: 0x2001_6000,
            size: 8 * 1024,
        },
        permissions: 0,
    },
    Domain {
        arena: Region {
            start: 0x2001_8000,
            size: 8 * 1024,
        },
        stack: Region {
            start: 0x2001_9000,
            size: 4 * 1024,
        },
        permissions: 0,
    },
    Domain {
        arena: Region {
            start: 0x2001_A000,
            size: 8 * 1024,
        },
        stack: Region {
            start: 0x2001_B000,
            size: 4 * 1024,
        },
        permissions: 0,
    },
    Domain {
        arena: Region {
            start: 0x2001_C000,
            size: 4 * 1024,
        },
        stack: Region {
            start: 0x2001_C800,
            size: 2 * 1024,
        },
        permissions: 0,
    },
    Domain {
        arena: Region {
            start: 0x2001_D000,
            size: 4 * 1024,
        },
        stack: Region {
            start: 0x2001_D800,
            size: 2 * 1024,
        },
        permissions: 0,
    },
];

pub struct TaskSpec {
    pub entry: fn(usize) -> !,
    pub arg: usize,
    pub stack: &'static mut [u32],
    pub priority: u8,
    pub privilege: TaskPrivilege,
}

impl TaskSpec {
    pub fn trusted(
        entry: fn(usize) -> !,
        arg: usize,
        stack: &'static mut [u32],
        priority: u8,
    ) -> Self {
        Self {
            entry,
            arg,
            stack,
            priority,
            privilege: TaskPrivilege::Trusted,
        }
    }

    pub fn protected(
        entry: fn(usize) -> !,
        arg: usize,
        stack: &'static mut [u32],
        priority: u8,
        domain: Domain,
    ) -> Self {
        Self {
            entry,
            arg,
            stack,
            priority,
            privilege: TaskPrivilege::Protected(domain),
        }
    }
}

pub const fn reached(now: u32, deadline: u32) -> bool {
    now.wrapping_sub(deadline) < 0x8000_0000
}
