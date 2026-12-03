// Task-owned RX statistics; the kernel transports opaque copies only.
#![forbid(unsafe_code)]

use crate::app_state::RxPrivate;

#[cfg(feature = "mpu")]
#[path = "rx_stats_services.rs"]
pub(crate) mod services;

pub(crate) const OPCODE: u32 = 1;
pub(crate) const REQUEST_BYTES: usize = 4;
pub(crate) const REQUEST_LIMIT: usize = 16;
pub(crate) const RESPONSE_BYTES: usize = 16;
pub(crate) const RESPONSE_LIMIT: usize = 32;
const VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InvalidEncoding;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Request;

impl Request {
    pub fn encode(self) -> [u8; REQUEST_BYTES] {
        [1, 0, 0, 0]
    }

    pub fn decode(opcode: u32, bytes: &[u8]) -> Result<Self, InvalidEncoding> {
        if opcode != OPCODE || bytes != Self.encode() {
            return Err(InvalidEncoding);
        }
        Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub line_drops: u32,
    pub command_drops: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Response {
    Snapshot(Snapshot),
    Rejected,
}

impl Response {
    pub fn encode(self) -> [u8; RESPONSE_BYTES] {
        let mut bytes = [0; RESPONSE_BYTES];
        bytes[..2].copy_from_slice(&VERSION.to_le_bytes());
        match self {
            Self::Snapshot(s) => {
                bytes[4..8].copy_from_slice(&s.line_drops.to_le_bytes());
                bytes[8..12].copy_from_slice(&s.command_drops.to_le_bytes());
            }
            Self::Rejected => bytes[2] = 1,
        }
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, InvalidEncoding> {
        if bytes.len() != RESPONSE_BYTES
            || bytes[..2] != VERSION.to_le_bytes()
            || bytes[3] != 0
            || bytes[12..] != [0; 4]
        {
            return Err(InvalidEncoding);
        }
        let snapshot = Snapshot {
            line_drops: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
            command_drops: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        };
        match bytes[2] {
            0 => Ok(Self::Snapshot(snapshot)),
            1 if snapshot.line_drops == 0 && snapshot.command_drops == 0 => Ok(Self::Rejected),
            _ => Err(InvalidEncoding),
        }
    }
}

pub(crate) fn respond(state: &RxPrivate, opcode: u32, request: &[u8]) -> Response {
    match Request::decode(opcode, request) {
        Ok(_) => Response::Snapshot(Snapshot {
            line_drops: state.line_drops,
            command_drops: state.command_drops,
        }),
        Err(_) => Response::Rejected,
    }
}
