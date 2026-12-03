#![forbid(unsafe_code)]

pub const CASES: usize = 2;
pub const STEPS: usize = 17;
pub const MIN_TICKS: u32 = 6000;
pub const DEADLINE_TICKS: u32 = 12000;

pub fn parse(bytes: &[u8]) -> Option<usize> {
    match bytes {
        b"reference-app 0" => Some(0),
        b"reference-app 1" => Some(1),
        _ => None,
    }
}

pub fn fragments(step: usize) -> usize {
    if step == 13 { 4 } else { 1 }
}

// Input to the test UART, not a second command implementation.
pub fn input(step: usize, fragment: usize, out: &mut [u8; 200]) -> Option<usize> {
    if step >= STEPS || fragment >= fragments(step) {
        return None;
    }
    if step == 14 || step == 15 {
        let xs = if step == 14 { 187 } else { 188 };
        out[..5].copy_from_slice(b"ECHO ");
        out[5..5 + xs].fill(b'x');
        out[5 + xs] = b'\n';
        if step == 15 {
            out[6 + xs..11 + xs].copy_from_slice(b"PING\n");
            return Some(11 + xs);
        }
        return Some(6 + xs);
    }
    let bytes: &[u8] = match step {
        0 => b"PING\n",
        1 => b"ECHO reference\n",
        2 => b"LED ON\n",
        3 => b"PWM 50\n",
        4 => b"PWM 101\n",
        5 => b"LED BAD\n",
        6 => b"CNC\n",
        7 => b"CNC LOAD BEGIN\n",
        8 => b"cNc STAT\n",
        9 => b"CNCX\n",
        10 => b"ok\n",
        11 => b"error:7\n",
        12 => b"PING\nECHO joined\n",
        13 => [b"ECHO ".as_slice(), b"sp", b"lit", b"\n"][fragment],
        16 => b"STAT\n",
        _ => return None,
    };
    out[..bytes.len()].copy_from_slice(bytes);
    Some(bytes.len())
}

pub fn expected(step: usize, reply: usize, line: &[u8]) -> bool {
    let wanted: &[u8] = match step {
        0 | 15 => b"PONG",
        1 => b"reference",
        2 | 3 => b"OK",
        4 => b"ERR pwm",
        5 => b"ERR led",
        6..=8 => b"ERR unsupported",
        9..=11 => b"ERR unknown",
        12 if reply == 0 => b"PONG",
        12 if reply == 1 => b"joined",
        13 => b"split",
        14 => return reply == 0 && line.len() == 187 && line.iter().all(|&b| b == b'x'),
        _ => return false,
    };
    (reply == 0 || step == 12 && reply == 1) && line == wanted
}
