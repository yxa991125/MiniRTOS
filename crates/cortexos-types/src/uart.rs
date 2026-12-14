#![forbid(unsafe_code)]
use super::service_policy::{MAX_SERVICE_OBJECTS, ObjectKind, Policy};
use super::slot::Slot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UartRole {
    BootConsole,
    AppUart,
    #[cfg(any(test, feature = "aux-uart-fixture"))]
    AuxUart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UartStats {
    pub rx_bytes: u32,
    pub tx_bytes: u32,
    pub rx_overflows: u32,
    pub tx_overflows: u32,
    pub rx_errors: u32,
    pub tx_errors: u32,
    pub tx_recovers: u32,
    pub rx_pending: usize,
    pub tx_pending: usize,
}

pub const READ_BYTES: usize = 64;
pub const APP_WRITE_BYTES: usize = 512;
#[cfg(any(test, feature = "aux-uart-fixture"))]
pub const AUX_WRITE_BYTES: usize = 192;
pub const SNAPSHOT_BYTES: usize = 40;
pub const DRAIN_BYTES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Port {
    App,
    #[cfg(any(test, feature = "aux-uart-fixture"))]
    Aux,
}
impl Port {
    pub const fn write_limit(self) -> usize {
        match self {
            Self::App => APP_WRITE_BYTES,
            #[cfg(any(test, feature = "aux-uart-fixture"))]
            Self::Aux => AUX_WRITE_BYTES,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UartSpec {
    pub slot: usize,
    pub port: Port,
}
pub struct Bindings {
    ports: [Slot<Port>; MAX_SERVICE_OBJECTS],
}
impl Bindings {
    pub const fn new() -> Self {
        Self {
            ports: [Slot::Empty; MAX_SERVICE_OBJECTS],
        }
    }
    pub fn validate<const T: usize>(
        &self,
        specs: &[UartSpec],
        policy: &Policy<MAX_SERVICE_OBJECTS, T>,
    ) -> bool {
        if self.ports.iter().any(Slot::is_some) || specs.len() > 2 {
            return false;
        }
        for (i, spec) in specs.iter().enumerate() {
            if policy.kind_at(spec.slot) != Some(ObjectKind::Uart)
                || specs[..i]
                    .iter()
                    .any(|s| s.slot == spec.slot || s.port == spec.port)
            {
                return false;
            }
        }
        (0..MAX_SERVICE_OBJECTS).all(|slot| {
            policy.kind_at(slot) != Some(ObjectKind::Uart) || specs.iter().any(|s| s.slot == slot)
        })
    }
    pub fn install(&mut self, specs: &[UartSpec]) {
        for spec in specs {
            self.ports[spec.slot] = Slot::Occupied(spec.port);
        }
    }
    pub fn get(&self, slot: usize) -> Option<Port> {
        self.ports.get(slot)?.get()
    }
    pub fn slot(&self, port: Port) -> Option<usize> {
        self.ports.iter().position(|p| p.get() == Some(port))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UartSnapshot {
    pub ready: bool,
    pub rx_bytes: u32,
    pub tx_bytes: u32,
    pub rx_overflows: u32,
    pub tx_overflows: u32,
    pub rx_errors: u32,
    pub tx_errors: u32,
    pub tx_recovers: u32,
    pub rx_pending: u32,
    pub tx_pending: u32,
}
impl UartSnapshot {
    pub fn encode(self) -> [u8; SNAPSHOT_BYTES] {
        let mut out = [0; SNAPSHOT_BYTES];
        for (chunk, value) in out.chunks_exact_mut(4).zip([
            self.ready as u32,
            self.rx_bytes,
            self.tx_bytes,
            self.rx_overflows,
            self.tx_overflows,
            self.rx_errors,
            self.tx_errors,
            self.tx_recovers,
            self.rx_pending,
            self.tx_pending,
        ]) {
            chunk.copy_from_slice(&value.to_le_bytes());
        }
        out
    }
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != SNAPSHOT_BYTES {
            return None;
        }
        let word = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        if word(0) > 1 || word(32) > 256 || word(36) > 1024 {
            return None;
        }
        Some(Self {
            ready: word(0) != 0,
            rx_bytes: word(4),
            tx_bytes: word(8),
            rx_overflows: word(12),
            tx_overflows: word(16),
            rx_errors: word(20),
            tx_errors: word(24),
            tx_recovers: word(28),
            rx_pending: word(32),
            tx_pending: word(36),
        })
    }
}
