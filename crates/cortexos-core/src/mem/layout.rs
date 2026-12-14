#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemLayout {
    pub flash_start: usize,
    pub flash_size: usize,
    pub ram_start: usize,
    pub ram_size: usize,
    pub stack_start: usize,
}

impl MemLayout {
    pub const fn new(
        flash_start: usize,
        flash_size: usize,
        ram_start: usize,
        ram_size: usize,
        stack_start: usize,
    ) -> Self {
        Self {
            flash_start,
            flash_size,
            ram_start,
            ram_size,
            stack_start,
        }
    }

    #[inline]
    pub const fn flash_end(&self) -> usize {
        self.flash_start + self.flash_size
    }

    #[inline]
    pub const fn ram_end(&self) -> usize {
        self.ram_start + self.ram_size
    }
}

unsafe extern "C" {
    static __cortexos_flash_start: u8;
    static __cortexos_flash_size: u8;
    static __cortexos_ram_start: u8;
    static __cortexos_ram_size: u8;
    static _stack_start: u8;
}

pub fn layout() -> MemLayout {
    // Absolute linker symbols: their addresses are the values, not storage.
    MemLayout::new(
        &raw const __cortexos_flash_start as usize,
        &raw const __cortexos_flash_size as usize,
        &raw const __cortexos_ram_start as usize,
        &raw const __cortexos_ram_size as usize,
        &raw const _stack_start as usize,
    )
}

#[cfg(feature = "mpu")]
pub fn protected_topology() -> cortexos_types::domain::MemoryTopology {
    use cortexos_types::domain::{MemoryTopology, Region};
    unsafe extern "C" {
        static __cortexos_user_start: u8;
        static __cortexos_user_size: u8;
        static _stack_end: u8;
    }
    let linked = layout();
    let low = &raw const _stack_end as usize;
    MemoryTopology {
        flash: Region {
            start: linked.flash_start,
            size: linked.flash_size,
        },
        kernel_ram: Region {
            start: linked.ram_start,
            size: linked.ram_size,
        },
        user_ram: Region {
            start: &raw const __cortexos_user_start as usize,
            size: &raw const __cortexos_user_size as usize,
        },
        msp: Region {
            start: low,
            size: linked
                .stack_start
                .checked_sub(low)
                .expect("invalid linked MSP"),
        },
        extra_ro_device: None,
    }
}
