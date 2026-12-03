use crate::{app_state::*, ProbeSpec as Spec,
    kernel::{Domain, F411_DOMAINS, Region}, task::image::ImageLayout};
#[cfg(not(feature = "mpu-reference"))]
use crate::cnc_state::{SenderPrivate, RESPONSE_LINE_LEN};
use core::mem::offset_of;

#[repr(C)]
pub struct Row {
    pub words: [u32; 8],
}
const fn row<T: 'static>(domain: Domain, offset: usize, len: usize) -> Row {
    let layout = match ImageLayout::for_state::<T>(domain) { Ok(v) => v, Err(_) => panic!("state layout") };
    let scratch = Region { start: layout.state.start + offset, size: len };
    assert!(domain.writable(scratch.start, scratch.size));
    Row { words: [domain.arena.start as u32, domain.arena.size as u32,
        domain.stack.start as u32, domain.stack.size as u32,
        layout.state.start as u32, layout.state.size as u32, scratch.start as u32, scratch.size as u32] }
}
#[repr(C)]
pub struct Descriptor {
    pub schema: u32,
    pub variant: u32,
    pub actor: u32,
    pub case: u32,
    pub watchdog_ms: u32,
    pub rows: [Row; crate::ROLE_COUNT],
}
const SPEC: Spec = match Spec::decode(crate::VARIANT) { Some(s) => s, None => panic!("variant") };
#[used]
#[unsafe(no_mangle)]
pub static APP_ISOLATION_SPEC: Descriptor = Descriptor {
    schema: if cfg!(feature = "mpu-reference") { 2 } else { 1 },
    variant: crate::VARIANT, actor: SPEC.actor as u32, case: SPEC.case as u32, watchdog_ms: SPEC.watchdog_ms(),
    rows: [
        row::<CommandPrivate>(F411_DOMAINS[1], offset_of!(CommandPrivate, incoming), 200),
        row::<RxPrivate>(F411_DOMAINS[3], offset_of!(RxPrivate, input), RX_INPUT_BYTES),
        row::<TxPrivate>(F411_DOMAINS[4], offset_of!(TxPrivate, record), OUTPUT_RECORD_BYTES),
        row::<HealthPrivate>(F411_DOMAINS[2], offset_of!(HealthPrivate, output), OUTPUT_RECORD_BYTES),
        #[cfg(not(feature = "mpu-reference"))]
        row::<SenderPrivate>(F411_DOMAINS[0], offset_of!(SenderPrivate, core.response_buf), RESPONSE_LINE_LEN),
    ],
};
