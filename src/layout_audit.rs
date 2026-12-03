//! Link-only roots for the real protected APP. Never starts BSP or tasks.
use crate::{
    app_state::{CommandPrivate, HealthPrivate, RxPrivate, TxPrivate},
    bsp::current::BoardContext,
    cnc_state::SenderPrivate,
    kernel::{self, Domain, F411_DOMAINS},
    protected_app, protected_boot,
    task::image::ImageLayout,
};
#[path = "arch/cortex_m/task_frame.rs"]
mod frame;

#[repr(C)]
pub(crate) struct ContextLayout {
    magic: u32,
    version: u32,
    basic_software_bytes: u32,
    basic_hardware_bytes: u32,
    extended_software_bytes: u32,
    extended_hardware_bytes: u32,
    max_alignment_bytes: u32,
    reserved: u32,
}
const BASIC: frame::Layout = frame::Layout::new(true, false);
const EXTENDED: frame::Layout = frame::Layout::new(true, true);
const _: () = assert!(core::mem::size_of::<ContextLayout>() == 32);
const _: () = assert!(EXTENDED.software_words * 4 == crate::task::user_buffer::PENDSV_SOFTWARE_BYTES);

// Padding is at most one word for Cortex-M4's optional 8-byte exception alignment.
#[unsafe(no_mangle)]
pub(crate) static CORTEXOS_CONTEXT_LAYOUT: ContextLayout = ContextLayout {
    magic: 0x4358_4652,
    version: 1,
    basic_software_bytes: (BASIC.software_words * 4) as u32,
    basic_hardware_bytes: (BASIC.hardware_words * 4) as u32,
    extended_software_bytes: (EXTENDED.software_words * 4) as u32,
    extended_hardware_bytes: (EXTENDED.hardware_words * 4) as u32,
    max_alignment_bytes: 4,
    reserved: 0,
};

#[repr(C)]
pub(crate) struct DomainRecord {
    arena: u32,
    arena_bytes: u32,
    stack: u32,
    stack_bytes: u32,
    state_bytes: u32,
    state_alignment: u32,
    guard_bytes: u32,
    permissions: u32,
    header_start: u32,
    header_bytes: u32,
    state_start: u32,
    state_end: u32,
    header_padding_bytes: u32,
    state_padding_bytes: u32,
    data_used_bytes: u32,
    data_free_bytes: u32,
}

impl DomainRecord {
    const fn of<T: 'static>(domain: Domain) -> Self {
        let layout = match ImageLayout::for_state::<T>(domain) {
            Ok(layout) => layout,
            Err(_) => panic!("Invalid protected APP image layout"),
        };
        let state_end = match layout.state.end() {
            Some(end) => end,
            None => panic!("Image state address overflow"),
        };
        Self {
            arena: domain.arena.start as u32,
            arena_bytes: domain.arena.size as u32,
            stack: domain.stack.start as u32,
            stack_bytes: domain.stack.size as u32,
            state_bytes: core::mem::size_of::<T>() as u32,
            state_alignment: core::mem::align_of::<T>() as u32,
            guard_bytes: Domain::GUARD_BYTES as u32,
            permissions: domain.permissions,
            header_start: layout.header.start as u32,
            header_bytes: layout.header.size as u32,
            state_start: layout.state.start as u32,
            state_end: state_end as u32,
            header_padding_bytes: (layout.header.start - domain.arena.start) as u32,
            state_padding_bytes: (layout.state.start - layout.header.start - layout.header.size)
                as u32,
            data_used_bytes: (state_end - domain.arena.start) as u32,
            data_free_bytes: (domain.stack.start - state_end) as u32,
        }
    }
}

#[repr(C)]
pub(crate) struct LayoutRecords {
    magic: u32,
    version: u32,
    count: u32,
    record_words: u32,
    domains: [DomainRecord; 5],
}
const _: () = assert!(core::mem::size_of::<LayoutRecords>() == 336);

// Fixed little-endian u32 schema, read by the formal build report, not a SVC ABI.
#[unsafe(no_mangle)]
pub(crate) static CORTEXOS_LAYOUT_RECORDS: LayoutRecords = LayoutRecords {
    magic: 0x4358_4F53,
    version: 2,
    count: 5,
    record_words: 16,
    domains: [
        DomainRecord::of::<SenderPrivate>(F411_DOMAINS[0]),
        DomainRecord::of::<CommandPrivate>(F411_DOMAINS[1]),
        DomainRecord::of::<HealthPrivate>(F411_DOMAINS[2]),
        DomainRecord::of::<RxPrivate>(F411_DOMAINS[3]),
        DomainRecord::of::<TxPrivate>(F411_DOMAINS[4]),
    ],
};

#[cfg(feature = "mpu-entry-layout")]
#[used]
#[unsafe(no_mangle)]
pub(crate) static CORTEXOS_LAYOUT_ROOT: fn() -> ! = halt;

pub(crate) fn halt() -> ! {
    // Expose addresses to the opaque barrier so LTO/section GC retain the real
    // call graph without running any initializer, user callback or watchdog.
    core::hint::black_box([
        BoardContext::take as usize,
        BoardContext::emit_boot_banner as usize,
        crate::log::init as usize,
        kernel::init as usize,
        kernel::init_protection as usize,
        kernel::configure_systick as usize,
        kernel::prepare_start_with_systick as usize,
        kernel::prepare_start_with_interrupts as usize,
        kernel::start_prepared as usize,
        crate::protected_startup::initialize as usize,
        crate::protected_startup::run as usize,
        protected_boot::register as usize,
        protected_app::command as usize,
        protected_app::rx as usize,
        protected_app::tx as usize,
        protected_app::health as usize,
        protected_app::sender as usize,
    ]);
    core::hint::black_box((&CORTEXOS_LAYOUT_RECORDS, &CORTEXOS_CONTEXT_LAYOUT));
    core::hint::black_box(b"CORTEXOS_LINK_AUDIT_ONLY_V1".as_slice());
    loop {
        cortex_m::asm::wfi();
    }
}
