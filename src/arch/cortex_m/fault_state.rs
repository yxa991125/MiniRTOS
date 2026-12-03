//! Raw fault registers and exception-frame shape; no task or device policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Registers {
    pub exception: u32,
    pub control: u32,
    pub msp: u32,
    pub psp: u32,
    pub cfsr: u32,
    pub hfsr: u32,
    pub mmfar: u32,
    pub bfar: u32,
}

pub fn thread_frame_bytes(exc_return: u32, cfsr: u32) -> Option<usize> {
    if cfsr & 0x3838 != 0 { return None; }
    match exc_return {
        0xFFFF_FFFD => Some(32),
        0xFFFF_FFED => Some(104),
        _ => None,
    }
}

