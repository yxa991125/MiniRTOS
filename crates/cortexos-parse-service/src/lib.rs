#![no_std]
#![forbid(unsafe_code)]

use core::hint::black_box;
use cortexos_command_parser::{
    LedCommand, MAX_LINE_LEN, ParseError, ParsedCommand, ParsedSpan, parse_command,
    parse_command_spans,
};

pub const PROTOCOL_VERSION: u8 = 1;
pub const OP_PARSE_COMMAND: u32 = 1;
pub const REQUEST_MAX_LEN: usize = MAX_LINE_LEN;
pub const REPLY_LEN: usize = 16;

// Stable wire values, not Rust enum discriminants.
const PING: u8 = 1;
const ECHO: u8 = 2;
const LED: u8 = 3;
const PWM: u8 = 4;
const STAT: u8 = 5;
const EMPTY: u8 = 6;
const UNKNOWN: u8 = 7;
const INVALID_LED: u8 = 8;
const INVALID_PWM: u8 = 9;
const ON: u8 = 1;
const OFF: u8 = 2;
const TOGGLE: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseServiceError {
    PayloadTooLong,
    InvalidUtf8,
    BadOpcode,
    BadVersion,
    BadReplyLen,
    BadTag,
    BadEnum,
    NonZeroReserved,
    InvalidRange,
    InvalidUtf8Boundary,
    IdMismatch,
    StaleReply,
    Timeout,
    Unavailable,
}

use ParseServiceError as Error;

/// Only the inner result describes command grammar.
pub type ParseResult<'a> = Result<Result<ParsedCommand<'a>, ParseError>, ParseServiceError>;

pub trait ParseService {
    fn parse<'a>(&mut self, original: &'a [u8]) -> ParseResult<'a>;
}

fn request_text(payload: &[u8]) -> Result<&str, Error> {
    if payload.len() > REQUEST_MAX_LEN {
        return Err(Error::PayloadTooLong);
    }
    core::str::from_utf8(payload).map_err(|_| Error::InvalidUtf8)
}

/// The opcode and request ID belong to the transport, not the payload.
pub fn handle_request(opcode: u32, payload: &[u8]) -> Result<[u8; REPLY_LEN], Error> {
    if opcode != OP_PARSE_COMMAND {
        return Err(Error::BadOpcode);
    }
    let mut reply = [0; REPLY_LEN];
    reply[0] = PROTOCOL_VERSION;
    reply[1] = match parse_command_spans(request_text(payload)?) {
        Ok(ParsedSpan::Ping) => PING,
        Ok(ParsedSpan::Echo { start, len }) => {
            reply[4..6].copy_from_slice(&start.to_le_bytes());
            reply[6..8].copy_from_slice(&len.to_le_bytes());
            ECHO
        }
        Ok(ParsedSpan::Led(led)) => {
            reply[2] = match led {
                LedCommand::On => ON,
                LedCommand::Off => OFF,
                LedCommand::Toggle => TOGGLE,
            };
            LED
        }
        Ok(ParsedSpan::Pwm(percent)) => {
            reply[2] = percent;
            PWM
        }
        Ok(ParsedSpan::Stat) => STAT,
        Err(ParseError::Empty) => EMPTY,
        Err(ParseError::Unknown) => UNKNOWN,
        Err(ParseError::InvalidLed) => INVALID_LED,
        Err(ParseError::InvalidPwm) => INVALID_PWM,
    };
    Ok(reply)
}

/// Validate the transport envelope and recover Echo only from the caller's bytes.
/// This checks structural validity, not whether the server classified correctly.
pub fn decode_and_recover<'a>(
    original: &'a [u8],
    expected_req_id: u32,
    reply_req_id: u32,
    reply: &[u8],
) -> ParseResult<'a> {
    if expected_req_id != reply_req_id {
        return Err(Error::IdMismatch);
    }
    if reply.len() != REPLY_LEN {
        return Err(Error::BadReplyLen);
    }
    if reply[0] != PROTOCOL_VERSION {
        return Err(Error::BadVersion);
    }
    let tag = reply[1];
    let value = reply[2];
    if reply[3] != 0 || reply[8..] != [0; 8] || (!matches!(tag, LED | PWM) && value != 0) {
        return Err(Error::NonZeroReserved);
    }
    let start = u16::from_le_bytes([reply[4], reply[5]]);
    let len = u16::from_le_bytes([reply[6], reply[7]]);
    if (tag != ECHO || len == 0) && (start, len) != (0, 0) {
        return Err(Error::InvalidRange);
    }
    let text = request_text(original)?;
    Ok(match tag {
        PING => Ok(ParsedCommand::Ping),
        ECHO => {
            let end = usize::from(start.checked_add(len).ok_or(Error::InvalidRange)?);
            let start = usize::from(start);
            if end > text.len() {
                return Err(Error::InvalidRange);
            }
            if !text.is_char_boundary(start) || !text.is_char_boundary(end) {
                return Err(Error::InvalidUtf8Boundary);
            }
            Ok(ParsedCommand::Echo(&text[start..end]))
        }
        LED => Ok(ParsedCommand::Led(match value {
            ON => LedCommand::On,
            OFF => LedCommand::Off,
            TOGGLE => LedCommand::Toggle,
            _ => return Err(Error::BadEnum),
        })),
        PWM if value <= 100 => Ok(ParsedCommand::Pwm(value)),
        PWM => return Err(Error::BadEnum),
        STAT => Ok(ParsedCommand::Stat),
        EMPTY => Err(ParseError::Empty),
        UNKNOWN => Err(ParseError::Unknown),
        INVALID_LED => Err(ParseError::InvalidLed),
        INVALID_PWM => Err(ParseError::InvalidPwm),
        _ => return Err(Error::BadTag),
    })
}

/// One ID namespace per caller. Never recycle IDs within a session: after
/// exhaustion a new session requires a transport drained of late replies.
#[derive(Default)]
pub struct CallerSession {
    last_id: u32,
}

impl CallerSession {
    pub fn submit<'a>(&mut self, original: &'a [u8]) -> Result<InFlight<'_, 'a>, Error> {
        self.last_id = self.last_id.checked_add(1).ok_or(Error::Unavailable)?;
        Ok(InFlight {
            session: self,
            original: Some(original),
        })
    }
}

/// The exclusive session borrow prevents overlapping submissions. Dropping
/// or abandoning this handle retires its ID, even on timeout.
pub struct InFlight<'s, 'a> {
    session: &'s mut CallerSession,
    original: Option<&'a [u8]>,
}

impl<'a> InFlight<'_, 'a> {
    pub fn request_id(&self) -> u32 {
        self.session.last_id
    }

    pub fn abandon(&mut self) {
        self.original = None;
    }

    pub fn receive(&mut self, reply_req_id: u32, reply: &[u8]) -> ParseResult<'a> {
        let original = self.original.ok_or(Error::StaleReply)?;
        let id = self.request_id();
        if reply_req_id < id {
            return Err(Error::StaleReply);
        }
        // A foreign or malformed reply must not consume the pending request.
        let result = decode_and_recover(original, id, reply_req_id, reply)?;
        self.original = None;
        Ok(result)
    }
}

#[derive(Default)]
pub struct LocalDirectAdapter;

impl ParseService for LocalDirectAdapter {
    fn parse<'a>(&mut self, original: &'a [u8]) -> ParseResult<'a> {
        Ok(black_box(parse_command(request_text(black_box(original))?)))
    }
}

#[derive(Default)]
pub struct LocalWireAdapter {
    session: CallerSession,
}

impl ParseService for LocalWireAdapter {
    fn parse<'a>(&mut self, original: &'a [u8]) -> ParseResult<'a> {
        let mut pending = self.session.submit(original)?;
        // Keep the loopback boundary opaque to LTO, including the metadata.
        let (id, opcode, payload) = black_box((pending.request_id(), OP_PARSE_COMMAND, original));
        let reply = black_box(handle_request(opcode, payload)?);
        black_box(pending.receive(id, &reply))
    }
}

#[cfg(test)]
mod tests;
