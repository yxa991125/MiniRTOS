#![forbid(unsafe_code)]

pub const MAX_GCODE_LINE_LEN: usize = 120;
#[cfg(board_f103)]
pub const MAX_JOB_LINES: usize = 16;
#[cfg(not(board_f103))]
pub const MAX_JOB_LINES: usize = 128;
#[cfg(board_f103)]
pub const JOB_ARENA_BYTES: usize = 512;
#[cfg(not(board_f103))]
pub const JOB_ARENA_BYTES: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreprocessError {
    Empty,
    TooLong,
}

pub fn preprocess_line(
    raw: &str,
    out: &mut [u8; MAX_GCODE_LINE_LEN],
) -> Result<usize, PreprocessError> {
    let mut len = 0usize;
    let mut paren_comment_depth = 0u8;

    for ch in raw.trim().chars() {
        if paren_comment_depth != 0 {
            if ch == ')' {
                paren_comment_depth = paren_comment_depth.saturating_sub(1);
            } else if ch == '(' {
                paren_comment_depth = paren_comment_depth.saturating_add(1);
            }
            continue;
        }

        match ch {
            ';' => break,
            '(' => {
                paren_comment_depth = 1;
            }
            _ => {
                let upper = ch.to_ascii_uppercase();
                let mut buf = [0u8; 4];
                let encoded = upper.encode_utf8(&mut buf).as_bytes();
                for &byte in encoded {
                    if len >= MAX_GCODE_LINE_LEN {
                        return Err(PreprocessError::TooLong);
                    }
                    out[len] = byte;
                    len += 1;
                }
            }
        }
    }

    let trimmed_len = trim_ascii_bytes(out, len);
    if trimmed_len == 0 {
        return Err(PreprocessError::Empty);
    }

    Ok(trimmed_len)
}

fn trim_ascii_bytes(buf: &mut [u8; MAX_GCODE_LINE_LEN], len: usize) -> usize {
    let mut start = 0usize;
    let mut end = len;

    while start < end && buf[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && buf[end - 1].is_ascii_whitespace() {
        end -= 1;
    }

    if start == 0 {
        return end;
    }

    let trimmed = end - start;
    let mut idx = 0usize;
    while idx < trimmed {
        buf[idx] = buf[start + idx];
        idx += 1;
    }

    trimmed
}
