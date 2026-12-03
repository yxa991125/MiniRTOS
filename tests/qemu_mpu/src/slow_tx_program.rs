#![forbid(unsafe_code)]

pub const RECORDS: usize = 16;
pub const PAYLOAD_BYTES: usize = 176;
pub const WIRE_BYTES: usize = PAYLOAD_BYTES + 2;
pub const COMMAND_BYTES: usize = 5 + PAYLOAD_BYTES + 1;

pub fn payload(index: usize, out: &mut [u8; PAYLOAD_BYTES]) {
    assert!(index < RECORDS);
    out.fill(b'x');
    out[..8].copy_from_slice(b"SLOW_TX_");
    out[8] = b'0' + (index / 10) as u8;
    out[9] = b'0' + (index % 10) as u8;
    out[10] = b':';
}
pub fn command(index: usize, out: &mut [u8; 192]) -> usize {
    let mut bytes = [0; PAYLOAD_BYTES];
    payload(index, &mut bytes);
    out[..5].copy_from_slice(b"ECHO ");
    out[5..5 + PAYLOAD_BYTES].copy_from_slice(&bytes);
    out[COMMAND_BYTES - 1] = b'\n';
    COMMAND_BYTES
}
