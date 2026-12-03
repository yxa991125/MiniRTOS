// SVC 1: R0 selector, R1 handle, R2 request address, R3 request byte count.
// Return R0 status (zero is success), R1 value/detail, never a mixed sentinel.
#![forbid(unsafe_code)]

use super::{service_policy, wait::Wait};

pub const MAGIC: u32 = 0x4358_0000;
pub const VERSION: u32 = 1;
pub const MAX_REQUEST_BYTES: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Operation {
    ClockNow = 1,
    ClockSleep = 2,
    ClockYield = 3,
    SignalWait = 4,
    SignalGive = 5,
    QueueSend = 6,
    QueueReceive = 7,
    QueueInspect = 8,
    RpcSubmit = 9,
    RpcAccept = 10,
    RpcReply = 11,
    RpcWait = 12,
    UartRead = 13,
    UartWrite = 14,
    UartWaitRx = 15,
    UartWaitTx = 16,
    UartStats = 17,
    UartDrain = 18,
    LogSubmit = 19,
    LogDrain = 20,
    LogInspect = 21,
    QueueReceiveBytes = 22,
    HeartbeatOwn = 23,
    WatchdogFeed = 24,
    HealthRead = 25,
    TaskDiagnostics = 26,
    LedSet = 27,
    PwmSet = 28,
    StackSample = 29,
    ProbeScalar = 240,
}

impl Operation {
    pub const fn selector(self) -> u32 {
        MAGIC | VERSION << 8 | self as u32
    }
    pub const fn request_bytes(self) -> usize {
        match self {
            Self::ClockSleep
            | Self::ProbeScalar
            | Self::UartDrain
            | Self::LedSet
            | Self::PwmSet => 4,
            Self::SignalWait
            | Self::UartWaitRx
            | Self::UartStats
            | Self::LogSubmit
            | Self::LogInspect
            | Self::HealthRead
            | Self::TaskDiagnostics => 8,
            Self::StackSample => 8,
            Self::QueueSend | Self::RpcSubmit | Self::RpcWait => 20,
            Self::QueueReceive
            | Self::RpcAccept
            | Self::UartRead
            | Self::UartWrite
            | Self::LogDrain
            | Self::QueueReceiveBytes => 16,
            Self::RpcReply => 12,
            Self::UartWaitTx => 12,
            _ => 0,
        }
    }
    pub const fn permission(self) -> Option<service_policy::Operation> {
        Some(match self {
            Self::ClockNow => service_policy::Operation::ClockNow,
            Self::ClockSleep => service_policy::Operation::ClockSleep,
            Self::ClockYield => service_policy::Operation::ClockYield,
            Self::SignalWait => service_policy::Operation::SignalWait,
            Self::SignalGive => service_policy::Operation::SignalGive,
            Self::QueueSend => service_policy::Operation::QueueSend,
            Self::QueueReceive => service_policy::Operation::QueueReceive,
            Self::QueueInspect => service_policy::Operation::QueueInspect,
            Self::RpcSubmit => service_policy::Operation::RpcSubmit,
            Self::RpcAccept => service_policy::Operation::RpcAccept,
            Self::RpcReply => service_policy::Operation::RpcReply,
            Self::RpcWait => service_policy::Operation::RpcWait,
            Self::UartRead => service_policy::Operation::UartRead,
            Self::UartWrite => service_policy::Operation::UartWrite,
            Self::UartWaitRx => service_policy::Operation::UartWaitRx,
            Self::UartWaitTx => service_policy::Operation::UartWaitTx,
            Self::UartStats => service_policy::Operation::UartStats,
            Self::UartDrain => service_policy::Operation::UartDrain,
            Self::LogSubmit => service_policy::Operation::LogSubmit,
            Self::LogDrain => service_policy::Operation::LogDrain,
            Self::LogInspect => service_policy::Operation::LogInspect,
            Self::QueueReceiveBytes => service_policy::Operation::QueueReceive,
            Self::HeartbeatOwn => service_policy::Operation::HeartbeatOwn,
            Self::WatchdogFeed => service_policy::Operation::WatchdogFeed,
            Self::HealthRead => service_policy::Operation::HealthRead,
            Self::TaskDiagnostics => service_policy::Operation::TaskDiagnostics,
            Self::LedSet => service_policy::Operation::LedSet,
            Self::PwmSet => service_policy::Operation::PwmSet,
            Self::StackSample => service_policy::Operation::TaskDiagnostics,
            Self::ProbeScalar => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ErrorCode {
    UnsupportedVersion = 1,
    UnsupportedOperation = 2,
    Denied = 3,
    InvalidHandle = 4,
    WrongType = 5,
    InvalidArgument = 6,
    BadAddress = 7,
    TimedOut = 8,
    Busy = 9,
    Capacity = 10,
    Cancelled = 11,
    WrongContext = 12,
    Protocol = 13,
    BufferTooSmall = 14,
    TimeoutNotSubmitted = 15,
    NotConfigured = 16,
    OutcomeUnknown = 17,
    StaleRequest = 18,
    NotReady = 19,
    DeviceUnavailable = 20,
    RxDiscontinuity = 21,
}

impl ErrorCode {
    pub const fn from_raw(value: u32) -> Option<Self> {
        Some(match value {
            1 => Self::UnsupportedVersion,
            2 => Self::UnsupportedOperation,
            3 => Self::Denied,
            4 => Self::InvalidHandle,
            5 => Self::WrongType,
            6 => Self::InvalidArgument,
            7 => Self::BadAddress,
            8 => Self::TimedOut,
            9 => Self::Busy,
            10 => Self::Capacity,
            11 => Self::Cancelled,
            12 => Self::WrongContext,
            13 => Self::Protocol,
            14 => Self::BufferTooSmall,
            15 => Self::TimeoutNotSubmitted,
            16 => Self::NotConfigured,
            17 => Self::OutcomeUnknown,
            18 => Self::StaleRequest,
            19 => Self::NotReady,
            20 => Self::DeviceUnavailable,
            21 => Self::RxDiscontinuity,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    pub code: ErrorCode,
    pub detail: u32,
}
impl Error {
    pub const fn new(code: ErrorCode) -> Self {
        Self { code, detail: 0 }
    }
    pub const fn detail(code: ErrorCode, detail: u32) -> Self {
        Self { code, detail }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reply {
    pub status: u32,
    pub value: u32,
}
impl Reply {
    pub const fn success(value: u32) -> Self {
        Self { status: 0, value }
    }
    pub const fn error(error: Error) -> Self {
        Self {
            status: error.code as u32,
            value: error.detail,
        }
    }
    pub const fn decode(self) -> Result<u32, Error> {
        if self.status == 0 {
            return Ok(self.value);
        }
        match ErrorCode::from_raw(self.status) {
            Some(code) => Err(Error::detail(code, self.value)),
            None => Err(Error::detail(ErrorCode::Protocol, self.status)),
        }
    }
}

pub const fn is_versioned(selector: u32) -> bool {
    selector & 0xFFFF_0000 == MAGIC
}

pub const fn operation(selector: u32) -> Result<Operation, Error> {
    if !is_versioned(selector) {
        return Err(Error::new(ErrorCode::UnsupportedOperation));
    }
    let version = (selector >> 8) & 255;
    if version != VERSION {
        return Err(Error::detail(ErrorCode::UnsupportedVersion, version));
    }
    Ok(match selector & 255 {
        1 => Operation::ClockNow,
        2 => Operation::ClockSleep,
        3 => Operation::ClockYield,
        4 => Operation::SignalWait,
        5 => Operation::SignalGive,
        6 => Operation::QueueSend,
        7 => Operation::QueueReceive,
        8 => Operation::QueueInspect,
        9 => Operation::RpcSubmit,
        10 => Operation::RpcAccept,
        11 => Operation::RpcReply,
        12 => Operation::RpcWait,
        13 => Operation::UartRead,
        14 => Operation::UartWrite,
        15 => Operation::UartWaitRx,
        16 => Operation::UartWaitTx,
        17 => Operation::UartStats,
        18 => Operation::UartDrain,
        19 => Operation::LogSubmit,
        20 => Operation::LogDrain,
        21 => Operation::LogInspect,
        22 => Operation::QueueReceiveBytes,
        23 => Operation::HeartbeatOwn,
        24 => Operation::WatchdogFeed,
        25 => Operation::HealthRead,
        26 => Operation::TaskDiagnostics,
        27 => Operation::LedSet,
        28 => Operation::PwmSet,
        29 => Operation::StackSample,
        240 => Operation::ProbeScalar,
        _ => return Err(Error::new(ErrorCode::UnsupportedOperation)),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    StackSample {
        pid: u32,
        address: usize,
    },
    HeartbeatOwn,
    WatchdogFeed,
    HealthRead {
        kind: u32,
        address: usize,
    },
    TaskDiagnostics {
        pid: u32,
        address: usize,
    },
    LedSet(u32),
    PwmSet(u32),
    ClockNow,
    ClockSleep(u32),
    ClockYield,
    SignalWait(Wait),
    SignalGive,
    UartRead {
        address: usize,
        capacity: usize,
        wait: Wait,
    },
    UartWrite {
        address: usize,
        len: usize,
        wait: Wait,
    },
    UartWaitRx(Wait),
    UartWaitTx {
        space: usize,
        wait: Wait,
    },
    UartStats {
        address: usize,
        capacity: usize,
    },
    UartDrain(usize),
    LogSubmit {
        address: usize,
        len: usize,
    },
    LogDrain {
        address: usize,
        capacity: usize,
        wait: Wait,
    },
    LogInspect {
        address: usize,
        capacity: usize,
    },
    QueueReceiveBytes {
        address: usize,
        capacity: usize,
        wait: Wait,
    },
    QueueSend {
        address: usize,
        len: usize,
        tag: u32,
        wait: Wait,
    },
    QueueReceive {
        address: usize,
        capacity: usize,
        wait: Wait,
    },
    QueueInspect,
    RpcSubmit {
        address: usize,
        len: usize,
        opcode: u32,
        wait: Wait,
    },
    RpcAccept {
        address: usize,
        capacity: usize,
        wait: Wait,
    },
    RpcReply {
        id: u32,
        address: usize,
        len: usize,
    },
    RpcWait {
        id: u32,
        address: usize,
        capacity: usize,
        wait: Wait,
    },
    ProbeScalar(u32),
}

impl Request {
    pub fn decode(operation: Operation, bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() != operation.request_bytes() {
            return Err(Error::detail(
                ErrorCode::InvalidArgument,
                operation.request_bytes() as u32,
            ));
        }
        let word = |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        Ok(match operation {
            Operation::StackSample => Self::StackSample {
                pid: word(0),
                address: word(4) as usize,
            },
            Operation::HeartbeatOwn => Self::HeartbeatOwn,
            Operation::WatchdogFeed => Self::WatchdogFeed,
            Operation::HealthRead => Self::HealthRead {
                kind: word(0),
                address: word(4) as usize,
            },
            Operation::TaskDiagnostics => Self::TaskDiagnostics {
                pid: word(0),
                address: word(4) as usize,
            },
            Operation::LedSet => {
                let value = word(0);
                if value > 2 {
                    return Err(Error::new(ErrorCode::InvalidArgument));
                }
                Self::LedSet(value)
            }
            Operation::PwmSet => {
                let value = word(0);
                if value > 100 {
                    return Err(Error::new(ErrorCode::InvalidArgument));
                }
                Self::PwmSet(value)
            }
            Operation::ClockNow => Self::ClockNow,
            Operation::ClockSleep => Self::ClockSleep(word(0)),
            Operation::ClockYield => Self::ClockYield,
            Operation::SignalGive => Self::SignalGive,
            Operation::ProbeScalar => Self::ProbeScalar(word(0)),
            Operation::UartRead => Self::UartRead {
                address: word(0) as usize,
                capacity: word(4) as usize,
                wait: decode_wait(word(8), word(12))?,
            },
            Operation::UartWrite => Self::UartWrite {
                address: word(0) as usize,
                len: word(4) as usize,
                wait: decode_wait(word(8), word(12))?,
            },
            Operation::UartWaitRx => Self::UartWaitRx(decode_wait(word(0), word(4))?),
            Operation::UartWaitTx => Self::UartWaitTx {
                space: word(0) as usize,
                wait: decode_wait(word(4), word(8))?,
            },
            Operation::UartStats => Self::UartStats {
                address: word(0) as usize,
                capacity: word(4) as usize,
            },
            Operation::UartDrain => Self::UartDrain(word(0) as usize),
            Operation::LogSubmit => Self::LogSubmit {
                address: word(0) as usize,
                len: word(4) as usize,
            },
            Operation::LogDrain => Self::LogDrain {
                address: word(0) as usize,
                capacity: word(4) as usize,
                wait: decode_wait(word(8), word(12))?,
            },
            Operation::LogInspect => Self::LogInspect {
                address: word(0) as usize,
                capacity: word(4) as usize,
            },
            Operation::QueueReceiveBytes => Self::QueueReceiveBytes {
                address: word(0) as usize,
                capacity: word(4) as usize,
                wait: decode_wait(word(8), word(12))?,
            },
            Operation::QueueSend => Self::QueueSend {
                address: word(0) as usize,
                len: word(4) as usize,
                tag: word(8),
                wait: decode_wait(word(12), word(16))?,
            },
            Operation::QueueReceive => Self::QueueReceive {
                address: word(0) as usize,
                capacity: word(4) as usize,
                wait: decode_wait(word(8), word(12))?,
            },
            Operation::QueueInspect => Self::QueueInspect,
            Operation::RpcSubmit => Self::RpcSubmit {
                address: word(0) as usize,
                len: word(4) as usize,
                opcode: word(8),
                wait: decode_wait(word(12), word(16))?,
            },
            Operation::RpcAccept => Self::RpcAccept {
                address: word(0) as usize,
                capacity: word(4) as usize,
                wait: decode_wait(word(8), word(12))?,
            },
            Operation::RpcReply => Self::RpcReply {
                id: word(0),
                address: word(4) as usize,
                len: word(8) as usize,
            },
            Operation::RpcWait => Self::RpcWait {
                id: word(0),
                address: word(4) as usize,
                capacity: word(8) as usize,
                wait: decode_wait(word(12), word(16))?,
            },
            Operation::SignalWait => {
                let wait = decode_wait(word(0), word(4))?;
                Self::SignalWait(wait)
            }
        })
    }
}

fn decode_wait(mode: u32, ticks: u32) -> Result<Wait, Error> {
    Ok(match (mode, ticks) {
        (0, 0) | (1, 0) => Wait::Poll,
        (1, ticks) if ticks <= i32::MAX as u32 => Wait::For(ticks),
        (2, 0) => Wait::Forever,
        _ => return Err(Error::new(ErrorCode::InvalidArgument)),
    })
}

pub fn encode_send(address: usize, len: usize, tag: u32, wait: Wait) -> Result<[u8; 20], Error> {
    let mut bytes = [0; 20];
    bytes[..4].copy_from_slice(
        &u32::try_from(address)
            .map_err(|_| Error::new(ErrorCode::BadAddress))?
            .to_le_bytes(),
    );
    bytes[4..8].copy_from_slice(
        &u32::try_from(len)
            .map_err(|_| Error::new(ErrorCode::InvalidArgument))?
            .to_le_bytes(),
    );
    bytes[8..12].copy_from_slice(&tag.to_le_bytes());
    bytes[12..].copy_from_slice(&encode_wait(wait)?);
    Ok(bytes)
}

pub fn encode_receive(address: usize, capacity: usize, wait: Wait) -> Result<[u8; 16], Error> {
    let mut bytes = [0; 16];
    bytes[..4].copy_from_slice(
        &u32::try_from(address)
            .map_err(|_| Error::new(ErrorCode::BadAddress))?
            .to_le_bytes(),
    );
    bytes[4..8].copy_from_slice(
        &u32::try_from(capacity)
            .map_err(|_| Error::new(ErrorCode::InvalidArgument))?
            .to_le_bytes(),
    );
    bytes[8..].copy_from_slice(&encode_wait(wait)?);
    Ok(bytes)
}

pub fn encode_wait(wait: Wait) -> Result<[u8; 8], Error> {
    wait.validate()
        .map_err(|_| Error::new(ErrorCode::InvalidArgument))?;
    let (mode, ticks): (u32, u32) = match wait {
        Wait::Poll | Wait::For(0) => (0, 0),
        Wait::For(ticks) => (1, ticks),
        Wait::Forever => (2, 0),
    };
    let mut bytes = [0; 8];
    bytes[..4].copy_from_slice(&mode.to_le_bytes());
    bytes[4..].copy_from_slice(&ticks.to_le_bytes());
    Ok(bytes)
}

pub fn encode_rpc_wait(
    id: u32,
    address: usize,
    capacity: usize,
    wait: Wait,
) -> Result<[u8; 20], Error> {
    let encoded = encode_receive(address, capacity, wait)?;
    let mut bytes = [0; 20];
    bytes[..4].copy_from_slice(&id.to_le_bytes());
    bytes[4..].copy_from_slice(&encoded);
    Ok(bytes)
}
pub fn encode_rpc_reply(id: u32, address: usize, len: usize) -> Result<[u8; 12], Error> {
    // A reply has no wait word; avoid building a larger send request on PSP.
    let address = u32::try_from(address)
        .map_err(|_| Error::new(ErrorCode::BadAddress))?
        .to_le_bytes();
    let len = u32::try_from(len)
        .map_err(|_| Error::new(ErrorCode::InvalidArgument))?
        .to_le_bytes();
    let id = id.to_le_bytes();
    Ok([
        id[0], id[1], id[2], id[3],
        address[0], address[1], address[2], address[3],
        len[0], len[1], len[2], len[3],
    ])
}
