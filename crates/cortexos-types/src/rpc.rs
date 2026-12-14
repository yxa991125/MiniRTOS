// Routing/lifecycle metadata only; request and reply bytes stay in MessageBank.
#![forbid(unsafe_code)]
use super::{
    message::{ChannelSpec, MessageBank},
    service_policy::{Handle, ObjectKind, Operation, Policy},
    slot::Slot,
};

pub use crate::config::{MAX_RPC_SERVICES as MAX_SERVICES, RPC_MAX_PAYLOAD as MAX_PAYLOAD};
pub const REQUEST_HEADER: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RpcSpec {
    pub request: usize,
    pub reply: usize,
    pub server: usize,
    pub clients: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestId(u32);
impl RequestId {
    pub const fn from_raw(raw: u32) -> Option<Self> {
        if raw == 0 { None } else { Some(Self(raw)) }
    }
    pub const fn raw(self) -> u32 {
        self.0
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RpcError {
    Configuration,
    Capacity,
    Denied,
    Busy,
    Stale,
    NotReady,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Reserved,
    Submitted,
    Dispatched,
    Replied,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    pub id: RequestId,
    pub service: usize,
    pub opcode: u32,
    pub phase: Phase,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    pub client: usize,
    pub index: usize,
}
pub struct RpcTable<const SERVICES: usize, const TASKS: usize> {
    specs: [Option<RpcSpec>; SERVICES],
    calls: [Slot<Call>; TASKS],
    sequence: u32,
}
impl<const S: usize, const T: usize> RpcTable<S, T> {
    pub const fn new() -> Self {
        Self {
            specs: [None; S],
            calls: [Slot::Empty; T],
            sequence: 0,
        }
    }
    pub fn validate<const O: usize>(
        &self,
        specs: &[RpcSpec],
        channels: &[ChannelSpec],
        policy: &Policy<O, T>,
    ) -> Result<(), RpcError> {
        if specs.len() > S || T > 32 || self.specs.iter().any(Option::is_some) {
            return Err(RpcError::Capacity);
        }
        for (i, spec) in specs.iter().enumerate() {
            if spec.request == spec.reply
                || spec.server >= T
                || spec.clients == 0
                || (T < 32 && spec.clients >> T != 0)
                || spec.clients & (1 << spec.server) != 0
                || specs[..i].iter().any(|p| {
                    [p.request, p.reply].contains(&spec.request)
                        || [p.request, p.reply].contains(&spec.reply)
                })
            {
                return Err(RpcError::Configuration);
            }
            let request = channels
                .iter()
                .find(|c| c.slot == spec.request)
                .ok_or(RpcError::Configuration)?;
            let reply = channels
                .iter()
                .find(|c| c.slot == spec.reply)
                .ok_or(RpcError::Configuration)?;
            if request.max_payload > MAX_PAYLOAD
                || reply.max_payload > MAX_PAYLOAD
                || reply.depth != spec.clients.count_ones() as usize
            {
                return Err(RpcError::Configuration);
            }
            for slot in [spec.request, spec.reply] {
                if policy.kind_at(slot) != Some(ObjectKind::MessageQueue) {
                    return Err(RpcError::Configuration);
                }
                let h = Handle::from_raw(0xC001_0200 | slot as u32);
                for pid in 0..T {
                    for op in [
                        Operation::QueueSend,
                        Operation::QueueReceive,
                        Operation::QueueInspect,
                        Operation::RpcSubmit,
                        Operation::RpcAccept,
                        Operation::RpcReply,
                        Operation::RpcWait,
                    ] {
                        let client = spec.clients & (1 << pid) != 0;
                        let required = match op {
                            Operation::RpcSubmit => slot == spec.request && client,
                            Operation::RpcAccept => slot == spec.request && pid == spec.server,
                            Operation::RpcReply => slot == spec.reply && pid == spec.server,
                            Operation::RpcWait => slot == spec.reply && client,
                            _ => false,
                        };
                        if policy.authorize(pid, h, op).is_ok() != required {
                            return Err(RpcError::Configuration);
                        }
                    }
                }
            }
        }
        for slot in 0..O {
            if specs.iter().any(|s| s.request == slot || s.reply == slot) {
                continue;
            }
            let h = Handle::from_raw(0xC001_0200 | slot as u32);
            for pid in 0..T {
                for op in [
                    Operation::RpcSubmit,
                    Operation::RpcAccept,
                    Operation::RpcReply,
                    Operation::RpcWait,
                ] {
                    if policy.authorize(pid, h, op).is_ok() {
                        return Err(RpcError::Configuration);
                    }
                }
            }
        }
        Ok(())
    }
    pub fn configure(&mut self, specs: &[RpcSpec]) {
        assert!(specs.len() <= S && self.specs.iter().all(Option::is_none));
        for (out, spec) in self.specs.iter_mut().zip(specs) {
            *out = Some(*spec);
        }
    }
    pub fn request(&self, slot: usize) -> Option<(usize, RpcSpec)> {
        self.specs
            .iter()
            .enumerate()
            .find_map(|(i, s)| s.filter(|s| s.request == slot).map(|s| (i, s)))
    }
    pub fn reply(&self, slot: usize) -> Option<(usize, RpcSpec)> {
        self.specs
            .iter()
            .enumerate()
            .find_map(|(i, s)| s.filter(|s| s.reply == slot).map(|s| (i, s)))
    }
    pub fn bound(&self, slot: usize) -> bool {
        self.request(slot).is_some() || self.reply(slot).is_some()
    }
    pub fn call(&self, client: usize) -> Option<Call> {
        self.calls.get(client)?.get()
    }
    pub fn spec(&self, index: usize) -> RpcSpec {
        self.specs[index].unwrap()
    }
    pub fn reserve(
        &mut self,
        client: usize,
        slot: usize,
        opcode: u32,
    ) -> Result<RequestId, RpcError> {
        let (service, spec) = self.request(slot).ok_or(RpcError::Configuration)?;
        if client >= T || spec.clients & (1 << client) == 0 {
            return Err(RpcError::Denied);
        }
        if self.calls[client].is_some() {
            return Err(RpcError::Busy);
        }
        let id = self
            .sequence
            .checked_add(1)
            .and_then(RequestId::from_raw)
            .ok_or(RpcError::Capacity)?;
        self.sequence = id.raw();
        self.calls[client] = Slot::Occupied(Call {
            id,
            service,
            opcode,
            phase: Phase::Reserved,
        });
        Ok(id)
    }
    pub fn submitted(&mut self, client: usize, id: RequestId) {
        let call = self.calls[client].as_mut().unwrap();
        assert_eq!(call.id, id);
        assert_eq!(call.phase, Phase::Reserved);
        call.phase = Phase::Submitted;
    }
    pub fn accepted(&mut self, server: usize, slot: usize, id: RequestId) -> Result<(), RpcError> {
        let (service, spec) = self.request(slot).ok_or(RpcError::Configuration)?;
        if spec.server != server {
            return Err(RpcError::Denied);
        }
        if let Some(call) = self.calls.iter_mut().filter_map(Slot::as_mut).find(|c| c.id == id) {
            if call.service != service || call.phase != Phase::Submitted {
                return Err(RpcError::Stale);
            }
            call.phase = Phase::Dispatched;
        }
        // A submitted request remains executable after the client abandoned it.
        Ok(())
    }
    pub fn route(&self, server: usize, slot: usize, id: RequestId) -> Result<Route, RpcError> {
        let (service, spec) = self.reply(slot).ok_or(RpcError::Configuration)?;
        if server != spec.server {
            return Err(RpcError::Denied);
        }
        let (client, _) = self
            .calls
            .iter()
            .enumerate()
            .find(|(_, c)| {
                c.as_ref().is_some_and(|c| {
                    c.id == id && c.service == service && c.phase == Phase::Dispatched
                })
            })
            .ok_or(RpcError::Stale)?;
        Ok(Route {
            client,
            index: (spec.clients & ((1u32 << client) - 1)).count_ones() as usize,
        })
    }
    pub fn waiting(
        &self,
        client: usize,
        slot: usize,
        id: RequestId,
    ) -> Result<(Call, usize), RpcError> {
        let call = self
            .call(client)
            .filter(|c| c.id == id)
            .ok_or(RpcError::Stale)?;
        let spec = self.spec(call.service);
        if spec.reply != slot || call.phase == Phase::Reserved {
            return Err(RpcError::Stale);
        }
        Ok((
            call,
            (spec.clients & ((1u32 << client) - 1)).count_ones() as usize,
        ))
    }
    pub fn replied(&mut self, client: usize) {
        self.calls[client].as_mut().unwrap().phase = Phase::Replied;
    }
    pub fn clear(&mut self, client: usize, id: RequestId) -> Result<Call, RpcError> {
        let call = self
            .call(client)
            .filter(|c| c.id == id)
            .ok_or(RpcError::Stale)?;
        self.calls[client] = Slot::Empty;
        Ok(call)
    }
    #[cfg(any(test, feature = "rpc-identity-fixture"))]
    pub fn seed_identity_for_test(&mut self, value: u32) {
        assert!(self.calls.iter().all(Slot::is_none));
        self.sequence = value;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RpcRequest {
    pub id: RequestId,
    pub opcode: u32,
    pub len: usize,
}
impl RpcRequest {
    pub fn decode(packet: &[u8], len: u32) -> Option<Self> {
        let h = packet.get(..REQUEST_HEADER)?;
        let id = RequestId::from_raw(u32::from_le_bytes(h[..4].try_into().ok()?))?;
        let opcode = u32::from_le_bytes(h[4..8].try_into().ok()?);
        let size = u32::from_le_bytes(h[8..12].try_into().ok()?) as usize;
        if size != len as usize
            || size > MAX_PAYLOAD
            || packet.get(REQUEST_HEADER..REQUEST_HEADER + size).is_none()
        {
            return None;
        }
        Some(Self {
            id,
            opcode,
            len: size,
        })
    }
    pub fn payload<'a>(&self, packet: &'a [u8]) -> Option<&'a [u8]> {
        packet.get(REQUEST_HEADER..REQUEST_HEADER.checked_add(self.len)?)
    }
}
pub fn request_header(id: RequestId, opcode: u32, len: usize) -> [u8; REQUEST_HEADER] {
    let mut header = [0; REQUEST_HEADER];
    header[..4].copy_from_slice(&id.raw().to_le_bytes());
    header[4..8].copy_from_slice(&opcode.to_le_bytes());
    header[8..].copy_from_slice(&(len as u32).to_le_bytes());
    header
}

// Installs mailbox modes only after the complete boot preflight succeeded.
pub fn install_mailboxes<const O: usize, const S: usize, const B: usize>(
    bank: &mut MessageBank<O, S, B>,
    specs: &[RpcSpec],
) {
    for spec in specs {
        bank.configure_mailbox(spec.reply)
            .expect("preflighted RPC mailbox");
    }
}
