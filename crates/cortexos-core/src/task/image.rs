// Typed, all-zero-valid task data and preflighted static boot images.
use cortexos_types::domain::{Domain, Region};
use core::mem::{align_of, size_of};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageError {
    PermissionDenied,
    AlreadyStarted,
    UnsupportedProtection,
    InvalidDomain,
    StateCapacity,
    InvalidPriority,
    InvalidEntry,
    Overlap,
    TaskCapacity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageLayout {
    pub header: Region,
    pub state: Region,
    pub stack: Region,
    pub data_capacity: usize,
}

const fn aligned(address: usize, alignment: usize) -> Option<usize> {
    match address.checked_add(alignment - 1) {
        Some(value) => Some(value & !(alignment - 1)),
        None => None,
    }
}

mod header {
    pub struct Bootstrap<T: 'static> {
        pub entry: fn(&'static mut T) -> !,
        pub state: *mut T,
    }
}
use header::Bootstrap;

#[cfg(target_arch = "arm")]
#[cfg(feature = "qemu-fixture")]
pub mod fixture {
    pub use super::header::Bootstrap;
    use super::*;

    /// Negative controls edit this copy, never a bootable descriptor.
    #[derive(Clone, Copy)]
    pub struct Binding {
        pub domain: Domain,
        pub priority: u8,
        pub layout: ImageLayout,
        pub trampoline: usize,
        pub entry_address: usize,
        pub initialize_header: usize,
    }

    pub fn static_trampoline<T: StaticTask>() -> usize {
        enter_static::<T> as usize
    }

    pub fn initializer<T: StaticTask>() -> usize {
        initialize::<T> as usize
    }

    impl BootImage {
        pub fn trampoline_address(&self) -> usize {
            self.trampoline as usize
        }

        pub fn set_priority(&mut self, priority: u8) {
            self.priority = priority;
        }

        pub fn binding(&self) -> Binding {
            Binding {
                domain: self.domain,
                priority: self.priority,
                layout: self.layout,
                trampoline: self.trampoline_address(),
                entry_address: self.entry_address,
                initialize_header: self.initialize_header as usize,
            }
        }
    }
}

/// A worker fixed by trusted firmware, not selected by a writable task header.
pub trait StaticTask: Sized + 'static {
    const ENTRY: fn(&'static mut Self) -> !;
}

impl ImageLayout {
    pub const fn for_state<T: 'static>(domain: Domain) -> Result<Self, ImageError> {
        if !domain.valid() || domain.stack.size - Domain::GUARD_BYTES < 52 * 4 {
            return Err(ImageError::InvalidDomain);
        }
        let Some(header_start) = aligned(domain.arena.start, align_of::<Bootstrap<T>>()) else {
            return Err(ImageError::StateCapacity);
        };
        let header = Region {
            start: header_start,
            size: size_of::<Bootstrap<T>>(),
        };
        let Some(header_end) = header.end() else {
            return Err(ImageError::StateCapacity);
        };
        let Some(state_start) = aligned(header_end, align_of::<T>()) else {
            return Err(ImageError::StateCapacity);
        };
        let state = Region {
            start: state_start,
            size: size_of::<T>(),
        };
        let Some(state_end) = state.end() else {
            return Err(ImageError::StateCapacity);
        };
        if state.size == 0 || state_end > domain.stack.start {
            return Err(ImageError::StateCapacity);
        }
        Ok(Self {
            header,
            state,
            stack: Region {
                start: domain.stack.start + Domain::GUARD_BYTES,
                size: domain.stack.size - Domain::GUARD_BYTES,
            },
            data_capacity: domain.stack.start - domain.arena.start,
        })
    }
}

#[derive(Clone, Copy)]
pub struct BootImage {
    pub(crate) domain: Domain,
    pub(crate) priority: u8,
    pub(crate) layout: ImageLayout,
    pub(crate) trampoline: fn(usize) -> !,
    entry_address: usize,
    #[cfg_attr(not(target_arch = "arm"), allow(dead_code))]
    initialize_header: unsafe fn(ImageLayout, usize),
}

impl BootImage {
    /// Describes a statically bound worker without touching RAM.
    ///
    /// # Safety
    /// All-zero bits must be a valid initial T, including its nested fields.
    /// Only trusted startup may publish or initialize this image.
    pub unsafe fn zeroed_static<T: StaticTask>(
        domain: Domain,
        priority: u8,
    ) -> Result<Self, ImageError> {
        Ok(Self {
            domain,
            priority,
            layout: ImageLayout::for_state::<T>(domain)?,
            trampoline: enter_static::<T>,
            entry_address: T::ENTRY as usize,
            initialize_header: initialize::<T>,
        })
    }

    /// Describes a static image without touching RAM.
    ///
    /// # Safety
    /// All-zero bits must be a valid initial T, including its nested fields.
    /// This is a trusted boot API, not a task-side callback registration gate.
    pub unsafe fn zeroed<T: 'static>(
        domain: Domain,
        priority: u8,
        entry: fn(&'static mut T) -> !,
    ) -> Result<Self, ImageError> {
        Ok(Self {
            domain,
            priority,
            layout: ImageLayout::for_state::<T>(domain)?,
            trampoline: enter::<T>,
            entry_address: entry as usize,
            initialize_header: initialize::<T>,
        })
    }

    pub fn domain(self) -> Domain {
        self.domain
    }

    pub fn priority(self) -> u8 {
        self.priority
    }

    pub fn layout(self) -> ImageLayout {
        self.layout
    }

    /// # Safety
    /// The complete batch has passed preflight and exclusively owns writable RAM.
    #[cfg_attr(not(target_arch = "arm"), allow(dead_code))]
    pub(crate) unsafe fn initialize(self) {
        // Initialize writable arena bytes in place, leaving the guard untouched.
        unsafe {
            core::ptr::write_bytes(
                self.domain.arena.start as *mut u8,
                0,
                self.layout.data_capacity,
            );
            core::ptr::write_bytes(
                self.layout.stack.start as *mut u8,
                0,
                self.domain.arena.size - self.layout.data_capacity - Domain::GUARD_BYTES,
            );
            (self.initialize_header)(self.layout, self.entry_address);
        }
    }
}

// The binding probe compares the exact function pointer across codegen units.
#[cfg_attr(feature = "qemu-fixture", inline(never))]
unsafe fn initialize<T: 'static>(layout: ImageLayout, entry: usize) {
    unsafe {
        let entry = core::mem::transmute::<usize, fn(&'static mut T) -> !>(entry);
        (layout.header.start as *mut Bootstrap<T>).write(Bootstrap {
            entry,
            state: layout.state.start as *mut T,
        });
    }
}

fn enter<T: 'static>(argument: usize) -> ! {
    // The kernel invokes this first-entry trampoline once, already on the task
    // PSP and at its selected privilege. No user function runs in a handler.
    let bootstrap = unsafe { (argument as *const Bootstrap<T>).read() };
    (bootstrap.entry)(unsafe { &mut *bootstrap.state })
}

fn enter_static<T: StaticTask>(argument: usize) -> ! {
    // Keep the existing header/data layout, but never load its mutable entry.
    // Like the legacy entry, this runs once on the selected task PSP.
    let state = unsafe { core::ptr::addr_of!((*(argument as *const Bootstrap<T>)).state).read() };
    (T::ENTRY)(unsafe { &mut *state })
}

/// Validates the entire transaction before any task memory or queue is changed.
pub fn validate_batch(
    images: &[BootImage],
    slots: usize,
    priorities: usize,
    ram: Region,
    flash: Region,
    existing: &[Region],
) -> Result<(), ImageError> {
    if images.is_empty() || images.len() > slots {
        return Err(ImageError::TaskCapacity);
    }
    for (index, image) in images.iter().enumerate() {
        if !image.domain.valid() || !ram.contains(image.domain.arena.start, image.domain.arena.size)
        {
            return Err(ImageError::InvalidDomain);
        }
        if image.priority as usize >= priorities {
            return Err(ImageError::InvalidPriority);
        }
        if !flash.contains((image.trampoline as usize) & !1, 2)
            || !flash.contains(image.entry_address & !1, 2)
        {
            return Err(ImageError::InvalidEntry);
        }
        if images[..index]
            .iter()
            .any(|other| image.domain.arena.overlaps(other.domain.arena))
            || existing
                .iter()
                .any(|&other| image.domain.arena.overlaps(other))
        {
            return Err(ImageError::Overlap);
        }
    }
    Ok(())
}

/// Produces candidate identities without reserving slots or touching task RAM.
/// The commit path must recheck this plan under its boot critical section.
pub fn plan_batch<const N: usize, const TASKS: usize>(
    images: &[BootImage; N],
    allocations: &[Option<Region>; TASKS],
    priorities: usize,
    ram: Region,
    flash: Region,
) -> Result<[usize; N], ImageError> {
    let mut existing = [Region { start: 0, size: 0 }; TASKS];
    let mut used = 0;
    for allocation in allocations.iter().flatten() {
        existing[used] = *allocation;
        used += 1;
    }
    validate_batch(
        images,
        TASKS - used,
        priorities,
        ram,
        flash,
        &existing[..used],
    )?;
    let mut pids = [0; N];
    for (out, pid) in pids.iter_mut().zip(
        allocations
            .iter()
            .enumerate()
            .filter_map(|(pid, slot)| slot.is_none().then_some(pid)),
    ) {
        *out = pid;
    }
    Ok(pids)
}
