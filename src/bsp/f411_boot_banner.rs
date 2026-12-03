//! Fixed-format protected startup diagnostics, without formatter callbacks.
#![forbid(unsafe_code)]

pub const MAX_BYTES: usize = 160;
pub const MAX_RESET_BYTES: usize = 9;
pub const RECORD_BOUNDARY: &[u8] = b"\n";

pub struct Snapshot {
    pub msp: u32,
    pub psp: u32,
    pub vtor: u32,
    pub pendsv: u32,
    pub systick: u32,
    pub cpu_hz: u32,
}

pub struct Banner {
    bytes: [u8; MAX_BYTES],
    used: usize,
}

impl Banner {
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.used]
    }

    fn text(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.bytes[self.used] = byte;
            self.used += 1;
        }
    }

    fn hex(&mut self, value: u32) {
        self.text(b"0x");
        for shift in (0..8).rev() {
            let digit = ((value >> (shift * 4)) & 15) as u8;
            self.text(&[if digit < 10 { b'0' + digit } else { b'a' + digit - 10 }]);
        }
    }

    fn decimal(&mut self, mut value: u32) {
        let mut digits = [0; 10];
        let mut start = digits.len();
        loop {
            start -= 1;
            digits[start] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        self.text(&digits[start..]);
    }
}

pub fn render(reset: &str, snapshot: Snapshot) -> Option<Banner> {
    if reset.len() > MAX_RESET_BYTES || !reset.is_ascii() {
        return None;
    }
    let mut banner = Banner { bytes: [0; MAX_BYTES], used: 0 };
    banner.text(b"boot ok (F411)\nreset=");
    banner.text(reset.as_bytes());
    banner.text(b"\nMSP=");
    banner.hex(snapshot.msp);
    banner.text(b" PSP=");
    banner.hex(snapshot.psp);
    banner.text(b" VTOR=");
    banner.hex(snapshot.vtor);
    banner.text(b"\nVEC PendSV=");
    banner.hex(snapshot.pendsv);
    banner.text(b" SysTick=");
    banner.hex(snapshot.systick);
    banner.text(b"\ncpu=");
    banner.decimal(snapshot.cpu_hz);
    banner.text(b"Hz\n");
    Some(banner)
}
