// Immutable boot-defined service objects and per-task operation grants.
// Handles identify objects, not authority: the kernel supplies the caller ID.
#![forbid(unsafe_code)]

pub use crate::config::MAX_SERVICE_OBJECTS;
const HANDLE_PREFIX: u32 = 0xC001_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ObjectKind {
    Signal = 1,
    MessageQueue = 2,
    Uart = 3,
    Controls = 4,
    Health = 5,
    Log = 6,
    Clock = 7,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle(u32);

impl Handle {
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Operation {
    SignalWait,
    SignalGive,
    QueueSend,
    QueueReceive,
    QueueInspect,
    UartRead,
    UartWrite,
    UartWaitRx,
    UartWaitTx,
    UartStats,
    UartDrain,
    LedSet,
    PwmSet,
    HealthRead,
    TaskDiagnostics,
    WatchdogFeed,
    HeartbeatOwn,
    LogSubmit,
    LogDrain,
    ClockNow,
    ClockSleep,
    ClockYield,
    RpcSubmit,
    RpcAccept,
    RpcReply,
    RpcWait,
    LogInspect,
}

impl Operation {
    pub const fn kind(self) -> ObjectKind {
        match self {
            Self::SignalWait | Self::SignalGive => ObjectKind::Signal,
            Self::QueueSend
            | Self::QueueReceive
            | Self::QueueInspect
            | Self::RpcSubmit
            | Self::RpcAccept
            | Self::RpcReply
            | Self::RpcWait => ObjectKind::MessageQueue,
            Self::UartRead
            | Self::UartWrite
            | Self::UartWaitRx
            | Self::UartWaitTx
            | Self::UartStats
            | Self::UartDrain => ObjectKind::Uart,
            Self::LedSet | Self::PwmSet => ObjectKind::Controls,
            Self::HealthRead | Self::TaskDiagnostics | Self::WatchdogFeed | Self::HeartbeatOwn => {
                ObjectKind::Health
            }
            Self::LogSubmit | Self::LogDrain | Self::LogInspect => ObjectKind::Log,
            Self::ClockNow | Self::ClockSleep | Self::ClockYield => ObjectKind::Clock,
        }
    }

    const fn mask(self) -> u32 {
        1 << self as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolicyError {
    InvalidHandle,
    InvalidPrincipal,
    WrongType,
    Denied,
    Capacity,
    AlreadyDefined,
}

pub struct Policy<const OBJECTS: usize, const TASKS: usize> {
    objects: [Option<ObjectKind>; OBJECTS],
    grants: [[u32; OBJECTS]; TASKS],
}

impl<const OBJECTS: usize, const TASKS: usize> Policy<OBJECTS, TASKS> {
    fn object(&self, handle: Handle) -> Result<(usize, ObjectKind), PolicyError> {
        if handle.raw() & 0xFFFF_0000 != HANDLE_PREFIX {
            return Err(PolicyError::InvalidHandle);
        }
        let slot = (handle.raw() & 255) as usize;
        let kind = self
            .objects
            .get(slot)
            .copied()
            .flatten()
            .ok_or(PolicyError::InvalidHandle)?;
        if (handle.raw() >> 8) as u8 != kind as u8 {
            return Err(PolicyError::WrongType);
        }
        Ok((slot, kind))
    }

    pub fn authorize(
        &self,
        caller: usize,
        handle: Handle,
        operation: Operation,
    ) -> Result<usize, PolicyError> {
        let grants = self
            .grants
            .get(caller)
            .ok_or(PolicyError::InvalidPrincipal)?;
        let (slot, kind) = self.object(handle)?;
        if kind != operation.kind() {
            return Err(PolicyError::WrongType);
        }
        if grants[slot] & operation.mask() == 0 {
            return Err(PolicyError::Denied);
        }
        Ok(slot)
    }

    pub fn has_grants(&self, caller: usize) -> bool {
        self.grants
            .get(caller)
            .is_some_and(|grants| grants.iter().any(|&bits| bits != 0))
    }

    pub fn has_operation(&self, operation: Operation) -> bool {
        self.grants
            .iter()
            .any(|grants| grants.iter().any(|&bits| bits & operation.mask() != 0))
    }

    /// Boot-time grant inspection by resource slot, without forging a handle.
    pub fn granted_at(&self, caller: usize, slot: usize, operation: Operation) -> bool {
        self.grants
            .get(caller)
            .and_then(|grants| grants.get(slot))
            .is_some_and(|bits| bits & operation.mask() != 0)
    }

    pub fn kind_at(&self, slot: usize) -> Option<ObjectKind> {
        self.objects.get(slot).copied().flatten()
    }
}

pub struct PolicyBuilder<const OBJECTS: usize, const TASKS: usize> {
    policy: Policy<OBJECTS, TASKS>,
}

impl<const OBJECTS: usize, const TASKS: usize> PolicyBuilder<OBJECTS, TASKS> {
    pub const fn new() -> Self {
        Self {
            policy: Policy {
                objects: [None; OBJECTS],
                grants: [[0; OBJECTS]; TASKS],
            },
        }
    }

    pub fn define(&mut self, slot: usize, kind: ObjectKind) -> Result<Handle, PolicyError> {
        if slot > u8::MAX as usize {
            return Err(PolicyError::Capacity);
        }
        let object = self
            .policy
            .objects
            .get_mut(slot)
            .ok_or(PolicyError::Capacity)?;
        if object.is_some() {
            return Err(PolicyError::AlreadyDefined);
        }
        *object = Some(kind);
        Ok(Handle(HANDLE_PREFIX | (kind as u32) << 8 | slot as u32))
    }

    pub fn grant(
        &mut self,
        caller: usize,
        handle: Handle,
        operation: Operation,
    ) -> Result<(), PolicyError> {
        let (slot, kind) = self.policy.object(handle)?;
        if kind != operation.kind() {
            return Err(PolicyError::WrongType);
        }
        let grants = self
            .policy
            .grants
            .get_mut(caller)
            .ok_or(PolicyError::InvalidPrincipal)?;
        grants[slot] |= operation.mask();
        Ok(())
    }

    // Consuming the builder leaves no runtime mutation API on the installed policy.
    pub fn finish(self) -> Policy<OBJECTS, TASKS> {
        self.policy
    }
}
