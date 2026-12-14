#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Case {
    Normal,
    CoreTaken,
    BadClock,
    BadPolicy,
    MissingUart,
    MissingLed,
    Pending,
    LatePrimask,
    LateFaultmask,
    LateBasepri,
    LateSvc,
    LateCounter,
    LateInterrupt,
    LateReload,
    LateSource,
    LateIrq,
    SlowTx = 20,
}
pub const COUNT: u8 = 17;
impl Case {
    pub const fn from_index(index: u8) -> Option<Self> {
        Some(match index {
            0 => Self::Normal, 1 => Self::CoreTaken, 2 => Self::BadClock,
            3 => Self::BadPolicy, 4 => Self::MissingUart, 5 => Self::MissingLed,
            6 => Self::Pending, 7 => Self::LatePrimask, 8 => Self::LateFaultmask,
            9 => Self::LateBasepri, 10 => Self::LateSvc, 11 => Self::LateCounter,
            12 => Self::LateInterrupt, 13 => Self::LateReload, 14 => Self::LateSource,
            15 => Self::LateIrq, 20 => Self::SlowTx, _ => return None,
        })
    }
    pub fn parse(command: &[u8]) -> Option<Self> {
        let digit = command.strip_prefix(b"protected-startup ")?;
        if digit.is_empty() || digit.len() > 2 || (digit.len() > 1 && digit[0] == b'0') { return None; }
        let mut index = 0;
        for byte in digit {
            if !byte.is_ascii_digit() { return None; }
            index = index * 10 + byte - b'0';
        }
        Self::from_index(index)
    }
    pub const fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal", Self::CoreTaken => "core-taken",
            Self::BadClock => "bad-clock", Self::BadPolicy => "bad-policy",
            Self::MissingUart => "missing-uart", Self::MissingLed => "missing-led",
            Self::Pending => "pending",
            Self::LatePrimask => "late-primask", Self::LateFaultmask => "late-faultmask",
            Self::LateBasepri => "late-basepri", Self::LateSvc => "late-svc",
            Self::LateCounter => "late-counter", Self::LateInterrupt => "late-interrupt",
            Self::LateReload => "late-reload", Self::LateSource => "late-source",
            Self::LateIrq => "late-irq",
            Self::SlowTx => "slow-tx",
        }
    }
    pub const fn failure_stage(self) -> Option<u32> {
        match self {
            Self::CoreTaken => Some(1), Self::BadClock => Some(4), Self::BadPolicy => Some(11),
            Self::MissingUart | Self::MissingLed => Some(12),
            Self::Normal | Self::Pending | Self::SlowTx => None,
            _ => Some(14),
        }
    }
    pub const fn is_late(self) -> bool { matches!(self.failure_stage(), Some(14)) }
}
