//! Serial job with one line fitting, but two lines exceeding, the GRBL window.
#![forbid(unsafe_code)]
pub const LINES: usize = 32;
pub const LINE_BYTES: usize = 64;
pub fn line(index: usize, out: &mut [u8; LINE_BYTES]) {
    assert!(index < LINES);
    out.fill(b'0');
    out[..4].copy_from_slice(b"G1 X");
    out[LINE_BYTES - 2] = b'0' + (index / 10) as u8;
    out[LINE_BYTES - 1] = b'0' + (index % 10) as u8;
}
pub fn load(index: usize, out: &mut [u8; 192]) -> usize {
    let mut payload = [0; LINE_BYTES];
    line(index, &mut payload);
    let prefix = b"CNC LOAD LINE ";
    out[..prefix.len()].copy_from_slice(prefix);
    out[prefix.len()..prefix.len() + LINE_BYTES].copy_from_slice(&payload);
    out[prefix.len() + LINE_BYTES] = b'\n';
    prefix.len() + LINE_BYTES + 1
}
