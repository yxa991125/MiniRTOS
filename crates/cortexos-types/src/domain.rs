// Architecture-independent protection descriptors and validation.

#[cfg(test)]
mod tests;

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
pub struct MemoryTopology {
    pub flash: Region,
    pub kernel_ram: Region,
    pub user_ram: Region,
    pub msp: Region,
    pub extra_ro_device: Option<Region>,
}

impl MemoryTopology {
    pub const fn valid(self) -> bool {
        // RAM partitions are bounds, not MPU regions; they need not be
        // powers of two or adjacent. Region::overlaps fails closed on overflow.
        self.flash.valid()
            && self.kernel_ram.size != 0
            && self.user_ram.size != 0
            && self.msp.size != 0
            && !self.kernel_ram.overlaps(self.user_ram)
            && !self.kernel_ram.overlaps(self.msp)
            && !self.user_ram.overlaps(self.msp)
            && self.outside_ram(self.flash)
            && match self.extra_ro_device {
                None => true,
                Some(dev) => dev.valid() && !dev.overlaps(self.flash) && self.outside_ram(dev),
            }
    }

    const fn outside_ram(self, region: Region) -> bool {
        !region.overlaps(self.kernel_ram)
            && !region.overlaps(self.user_ram)
            && !region.overlaps(self.msp)
    }

    pub const fn with_extra_ro_device(self, dev: Region) -> Self {
        Self {
            extra_ro_device: Some(dev),
            ..self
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

    /// Place the stack (including its guard) at the high end of the arena.
    pub const fn from_arena(start: usize, size: usize, stack_size: usize) -> Option<Self> {
        let arena = Region { start, size };
        let Some(end) = arena.end() else { return None };
        if stack_size > size {
            return None;
        }
        let domain = Self {
            arena,
            stack: Region {
                start: end - stack_size,
                size: stack_size,
            },
            permissions: 0,
        };
        if domain.valid() { Some(domain) } else { None }
    }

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
        self.valid() && self.task_writable(address, len)
    }

    /// Range check for an immutable domain validated at task creation.
    /// Untrusted descriptors must go through `writable`.
    pub const fn task_writable(self, address: usize, len: usize) -> bool {
        self.arena.contains(address, len)
            && (len == 0
                || !self.guard().overlaps(Region {
                    start: address,
                    size: len,
                }))
    }

    pub const fn stack_contains(self, address: usize, len: usize) -> bool {
        self.valid() && self.task_stack_contains(address, len)
    }

    /// As for `task_writable`, only for an installed task domain.
    pub const fn task_stack_contains(self, address: usize, len: usize) -> bool {
        self.stack.contains(address, len) && self.task_writable(address, len)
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
