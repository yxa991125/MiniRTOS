#![forbid(unsafe_code)]

pub const WINDOW_TICKS: u32 = 1000;
pub const WINDOWS: u32 = 10;
pub const DURATION: u32 = WINDOW_TICKS * WINDOWS;
pub const HOLD_TICKS: u32 = 400;
pub const PERIOD: u32 = 40;
pub const MAX_OUTSTANDING: usize = 8;
pub const PAYLOAD_BYTES: usize = 128;
pub const COMMAND_BYTES: usize = 5 + PAYLOAD_BYTES + 1;
pub const BAD_BYTES: usize = 194;
pub const DRAIN_TICKS: u32 = 2000;

pub fn held(elapsed: u32) -> bool {
    elapsed < DURATION && elapsed % WINDOW_TICKS < HOLD_TICKS
}
pub fn snapshot(index: usize) -> bool { index % 8 == 0 }
pub fn server_replies_pending(replies:usize,snapshots:usize,unknown:usize)->bool {
    replies < snapshots.checked_add(unknown).expect("joint reply count overflow")
}
pub fn background_health_line(text: &str) -> bool {
    ["health: ", "health_sample: ", "health_task ",
        "diag: health ", "diag: trace ", "diag: task "]
        .iter().any(|prefix| text.starts_with(prefix))
}
pub fn payload(index: usize, bytes: &mut [u8; PAYLOAD_BYTES]) {
    bytes.fill(b'x');
    bytes[..6].copy_from_slice(b"JOINT_");
    for digit in 0..8 {
        bytes[6 + digit] = b"0123456789ABCDEF"[(index >> ((7-digit)*4)) & 15];
    }
}
pub fn command(index: usize, bytes: &mut [u8; COMMAND_BYTES]) -> usize {
    if snapshot(index) {
        bytes[..9].copy_from_slice(b"CNC STAT\n");
        9
    } else {
        let mut body = [0; PAYLOAD_BYTES];
        payload(index, &mut body);
        bytes[..5].copy_from_slice(b"ECHO ");
        bytes[5..5+PAYLOAD_BYTES].copy_from_slice(&body);
        bytes[COMMAND_BYTES-1] = b'\n';
        COMMAND_BYTES
    }
}
