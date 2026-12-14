// Kernel-owned bounded copies. This is transport storage, not business state.
#![forbid(unsafe_code)]

pub use crate::config::{MESSAGE_MAX_DEPTH as MAX_DEPTH, MESSAGE_MAX_PAYLOAD as MAX_PAYLOAD};
#[cfg(not(feature = "message-fixture"))]
pub use crate::config::{MESSAGE_POOL_BYTES as POOL_BYTES, MESSAGE_POOL_SLOTS as POOL_SLOTS};
#[cfg(feature = "message-fixture")]
pub use crate::config::{
    FIXTURE_MESSAGE_POOL_BYTES as POOL_BYTES, FIXTURE_MESSAGE_POOL_SLOTS as POOL_SLOTS,
};

pub const HEADER_BYTES: usize = 8;
pub const STATS_BYTES: usize = 24;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_reply_matches_mailbox_peak_and_preserves_other_clients() {
        let mut bank = MessageBank::<1, 2, 16>::new();
        bank.configure(&[ChannelSpec { slot: 0, depth: 2, max_payload: 8 }]).unwrap();
        bank.configure_mailbox(0).unwrap();
        bank.mailbox_write(0, 0, 1, b"first").unwrap();
        let before = bank.stats(0).unwrap();
        assert_eq!(bank.account_mailbox_handoff(0, 0, 2, 0), Err(MessageError::Full));
        assert_eq!(bank.account_mailbox_handoff(0, 1, 0, 0), Err(MessageError::InvalidConfiguration));
        assert_eq!(bank.account_mailbox_handoff(0, 1, 2, 9), Err(MessageError::TooLong(8)));
        assert_eq!(bank.stats(0), Ok(before));
        bank.account_mailbox_handoff(0, 1, 2, 8).unwrap();
        assert_eq!(bank.stats(0), Ok(ChannelStats {
            queued: 1, high_water: 2, sent: 2, received: 1, dropped: 0, saturated: false,
        }));
        assert_eq!(bank.mailbox_front(0, 0, 1, 16).unwrap().bytes, b"first");
        assert!(matches!(bank.mailbox_front(0, 1, 2, 16), Err(MessageError::Empty)));
    }

    #[test]
    fn diagnostic_drop_counter_saturates_without_wrapping_or_changing_queue() {
        let mut bank = MessageBank::<1, 8, 4096>::new();
        bank.configure(&[ChannelSpec {
            slot: 0,
            depth: 8,
            max_payload: 512,
        }])
        .unwrap();
        bank.channels[0].dropped = u32::MAX - 1;
        bank.count_drop(0).unwrap();
        assert_eq!(bank.stats(0).unwrap().dropped, u32::MAX);
        assert!(!bank.stats(0).unwrap().saturated);
        bank.count_drop(0).unwrap();
        let stats = bank.stats(0).unwrap();
        assert_eq!((stats.dropped, stats.queued, stats.sent), (u32::MAX, 0, 0));
        assert!(stats.saturated);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelSpec {
    pub slot: usize,
    pub depth: usize,
    pub max_payload: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageError {
    InvalidConfiguration,
    Capacity,
    AlreadyConfigured,
    NotConfigured,
    TooLong(usize),
    Full,
    Empty,
    Short(usize),
    WrongMode,
}

#[derive(Clone, Copy)]
struct Channel {
    // A configured channel always has positive depth, even when its FIFO is empty.
    depth: usize,
    max_payload: usize,
    first_byte: usize,
    first_slot: usize,
    head: usize,
    len: usize,
    high_water: usize,
    sent: u32,
    received: u32,
    dropped: u32,
    saturated: bool,
    mailbox: bool,
}

impl Channel {
    const UNUSED: Self = Self {
        depth: 0,
        max_payload: 0,
        first_byte: 0,
        first_slot: 0,
        head: 0,
        len: 0,
        high_water: 0,
        sent: 0,
        received: 0,
        dropped: 0,
        saturated: false,
        mailbox: false,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelStats {
    pub queued: usize,
    pub high_water: usize,
    pub sent: u32,
    pub received: u32,
    pub dropped: u32,
    pub saturated: bool,
}

pub struct MessageView<'a> {
    pub tag: u32,
    pub extra: u32,
    pub bytes: &'a [u8],
}

impl ChannelStats {
    pub fn encode(self) -> [u8; STATS_BYTES] {
        let mut bytes = [0; STATS_BYTES];
        for (word, value) in bytes.chunks_exact_mut(4).zip([
            self.queued as u32,
            self.high_water as u32,
            self.sent,
            self.received,
            self.dropped,
            self.saturated as u32,
        ]) {
            word.copy_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != STATS_BYTES {
            return None;
        }
        let word = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        let (queued, high_water, saturated) = (word(0) as usize, word(4) as usize, word(20));
        if queued > high_water || high_water > MAX_DEPTH || saturated > 1 {
            return None;
        }
        Some(Self {
            queued,
            high_water,
            sent: word(8),
            received: word(12),
            dropped: word(16),
            saturated: saturated != 0,
        })
    }
}

pub struct MessageBank<const OBJECTS: usize, const SLOTS: usize, const BYTES: usize> {
    channels: [Channel; OBJECTS],
    tags: [u32; SLOTS],
    extra: [u32; SLOTS],
    lengths: [usize; SLOTS],
    bytes: [u8; BYTES],
    configured: bool,
}

impl<const O: usize, const S: usize, const B: usize> MessageBank<O, S, B> {
    pub const fn new() -> Self {
        Self {
            channels: [Channel::UNUSED; O],
            tags: [0; S],
            extra: [0; S],
            lengths: [0; S],
            bytes: [0; B],
            configured: false,
        }
    }

    pub fn validate_specs(&self, specs: &[ChannelSpec]) -> Result<(), MessageError> {
        if self.configured {
            return Err(MessageError::AlreadyConfigured);
        }
        let (mut slots, mut bytes) = (0usize, 0usize);
        for (index, spec) in specs.iter().enumerate() {
            if spec.slot >= O
                || spec.depth == 0
                || spec.max_payload == 0
                || specs[..index].iter().any(|other| other.slot == spec.slot)
            {
                return Err(MessageError::InvalidConfiguration);
            }
            if spec.depth > MAX_DEPTH || spec.max_payload > MAX_PAYLOAD {
                return Err(MessageError::Capacity);
            }
            slots = slots
                .checked_add(spec.depth)
                .ok_or(MessageError::Capacity)?;
            bytes = bytes
                .checked_add(
                    spec.depth
                        .checked_mul(spec.max_payload)
                        .ok_or(MessageError::Capacity)?,
                )
                .ok_or(MessageError::Capacity)?;
            if slots > S || bytes > B {
                return Err(MessageError::Capacity);
            }
        }
        Ok(())
    }

    /// Preflight before any mutation; never constructs a pool-sized temporary.
    pub fn configure(&mut self, specs: &[ChannelSpec]) -> Result<(), MessageError> {
        self.validate_specs(specs)?;
        let (mut first_slot, mut first_byte) = (0, 0);
        for spec in specs {
            self.channels[spec.slot] = Channel {
                depth: spec.depth,
                max_payload: spec.max_payload,
                first_slot,
                first_byte,
                ..Channel::UNUSED
            };
            first_slot += spec.depth;
            first_byte += spec.depth * spec.max_payload;
        }
        self.configured = true;
        Ok(())
    }

    fn channel(&self, slot: usize) -> Result<&Channel, MessageError> {
        self.channels
            .get(slot)
            .filter(|channel| channel.depth != 0)
            .ok_or(MessageError::NotConfigured)
    }
    pub fn limit(&self, slot: usize) -> Result<usize, MessageError> {
        Ok(self.channel(slot)?.max_payload)
    }
    pub fn has_space(&self, slot: usize) -> Result<bool, MessageError> {
        let c = self.channel(slot)?;
        Ok(c.len < c.depth)
    }
    pub fn is_empty(&self, slot: usize) -> Result<bool, MessageError> {
        Ok(self.channel(slot)?.len == 0)
    }
    pub fn account_direct_handoff(&mut self, slot: usize, len: usize) -> Result<(), MessageError> {
        let c = self.channel(slot)?;
        if c.mailbox { return Err(MessageError::WrongMode); }
        if len > c.max_payload { return Err(MessageError::TooLong(c.max_payload)); }
        if c.len != 0 { return Err(MessageError::Full); }
        self.account_transfer(slot);
        Ok(())
    }

    fn account_transfer(&mut self, slot: usize) {
        let c = &mut self.channels[slot];
        c.high_water = c.high_water.max(c.len + 1);
        c.saturated |= c.sent == u32::MAX || c.received == u32::MAX;
        c.sent = c.sent.saturating_add(1);
        c.received = c.received.saturating_add(1);
    }
    #[cfg(feature = "message-fixture")]
    pub fn storage_is_clear(&self) -> bool { self.bytes.iter().all(|&b| b == 0) }
    #[cfg(feature = "message-fixture")]
    pub fn seed_transfer_counts(&mut self, slot: usize, sent: u32, received: u32) {
        let c = &mut self.channels[slot];
        assert_ne!(c.depth, 0);
        c.sent = sent;
        c.received = received;
    }
    pub fn stats(&self, slot: usize) -> Result<ChannelStats, MessageError> {
        let c = self.channel(slot)?;
        Ok(ChannelStats {
            queued: c.len,
            high_water: c.high_water,
            sent: c.sent,
            received: c.received,
            dropped: c.dropped,
            saturated: c.saturated,
        })
    }

    pub fn send(&mut self, slot: usize, tag: u32, bytes: &[u8]) -> Result<(), MessageError> {
        self.send_meta(slot, tag, 0, bytes)
    }

    pub fn count_drop(&mut self, slot: usize) -> Result<(), MessageError> {
        let c = self
            .channels
            .get_mut(slot)
            .filter(|channel| channel.depth != 0)
            .ok_or(MessageError::NotConfigured)?;
        if c.mailbox {
            return Err(MessageError::WrongMode);
        }
        c.saturated |= c.dropped == u32::MAX;
        c.dropped = c.dropped.saturating_add(1);
        Ok(())
    }

    pub fn send_meta(
        &mut self,
        slot: usize,
        tag: u32,
        extra: u32,
        bytes: &[u8],
    ) -> Result<(), MessageError> {
        let c = self.channel(slot)?;
        if c.mailbox {
            return Err(MessageError::WrongMode);
        }
        if bytes.len() > c.max_payload {
            return Err(MessageError::TooLong(c.max_payload));
        }
        if c.len == c.depth {
            return Err(MessageError::Full);
        }
        let mut index = c.head + c.len;
        if index >= c.depth { index -= c.depth; }
        let meta = c.first_slot + index;
        let address = c.first_byte + index * c.max_payload;
        self.bytes[address..address + bytes.len()].copy_from_slice(bytes);
        self.tags[meta] = tag;
        self.extra[meta] = extra;
        self.lengths[meta] = bytes.len();
        let c = &mut self.channels[slot];
        c.len += 1;
        c.high_water = c.high_water.max(c.len);
        c.saturated |= c.sent == u32::MAX;
        c.sent = c.sent.saturating_add(1);
        Ok(())
    }

    pub fn front(&self, slot: usize, capacity: usize) -> Result<MessageView<'_>, MessageError> {
        let c = self.channel(slot)?;
        if c.mailbox {
            return Err(MessageError::WrongMode);
        }
        if c.len == 0 {
            return Err(MessageError::Empty);
        }
        let meta = c.first_slot + c.head;
        let len = self.lengths[meta];
        if capacity < HEADER_BYTES + len {
            return Err(MessageError::Short(HEADER_BYTES + len));
        }
        let start = c.first_byte + c.head * c.max_payload;
        Ok(MessageView {
            tag: self.tags[meta],
            extra: self.extra[meta],
            bytes: &self.bytes[start..start + len],
        })
    }

    pub fn pop(&mut self, slot: usize) -> Result<(), MessageError> {
        let c = *self.channel(slot)?;
        if c.mailbox {
            return Err(MessageError::WrongMode);
        }
        if c.len == 0 {
            return Err(MessageError::Empty);
        }
        let meta = c.first_slot + c.head;
        let start = c.first_byte + c.head * c.max_payload;
        let len = self.lengths[meta];
        self.bytes[start..start + len].fill(0);
        self.tags[meta] = 0;
        self.extra[meta] = 0;
        self.lengths[meta] = 0;
        let c = &mut self.channels[slot];
        let next = c.head + 1;
        c.head = if next == c.depth { 0 } else { next };
        c.len -= 1;
        c.saturated |= c.received == u32::MAX;
        c.received = c.received.saturating_add(1);
        Ok(())
    }

    pub fn depth(&self, slot: usize) -> Result<usize, MessageError> {
        Ok(self.channel(slot)?.depth)
    }
    pub fn configure_mailbox(&mut self, slot: usize) -> Result<(), MessageError> {
        let c = self.channel(slot)?;
        if c.len != 0 || c.mailbox {
            return Err(MessageError::WrongMode);
        }
        self.channels[slot].mailbox = true;
        Ok(())
    }
    fn mailbox_cell(
        &self,
        slot: usize,
        index: usize,
    ) -> Result<(usize, usize, usize), MessageError> {
        let c = self.channel(slot)?;
        if !c.mailbox || index >= c.depth {
            return Err(MessageError::WrongMode);
        }
        Ok((
            c.first_slot + index,
            c.first_byte + index * c.max_payload,
            c.max_payload,
        ))
    }
    fn vacant_mailbox(
        &self,
        slot: usize,
        index: usize,
        id: u32,
        len: usize,
    ) -> Result<(usize, usize), MessageError> {
        let (meta, start, limit) = self.mailbox_cell(slot, index)?;
        if id == 0 {
            return Err(MessageError::InvalidConfiguration);
        }
        if len > limit {
            return Err(MessageError::TooLong(limit));
        }
        if self.tags[meta] != 0 {
            return Err(MessageError::Full);
        }
        Ok((meta, start))
    }

    /// Each client owns a distinct cell. Account for the transient peak just
    /// as a write followed immediately by take, without staging any bytes.
    pub fn account_mailbox_handoff(
        &mut self,
        slot: usize,
        index: usize,
        id: u32,
        len: usize,
    ) -> Result<(), MessageError> {
        self.vacant_mailbox(slot, index, id, len)?;
        self.account_transfer(slot);
        Ok(())
    }

    pub fn mailbox_write(
        &mut self,
        slot: usize,
        index: usize,
        id: u32,
        bytes: &[u8],
    ) -> Result<(), MessageError> {
        let (meta, start) = self.vacant_mailbox(slot, index, id, bytes.len())?;
        self.bytes[start..start + bytes.len()].copy_from_slice(bytes);
        self.tags[meta] = id;
        self.lengths[meta] = bytes.len();
        let c = &mut self.channels[slot];
        c.len += 1;
        c.high_water = c.high_water.max(c.len);
        c.saturated |= c.sent == u32::MAX;
        c.sent = c.sent.saturating_add(1);
        Ok(())
    }
    pub fn mailbox_front(
        &self,
        slot: usize,
        index: usize,
        id: u32,
        capacity: usize,
    ) -> Result<MessageView<'_>, MessageError> {
        let (meta, start, _) = self.mailbox_cell(slot, index)?;
        if id == 0 || self.tags[meta] != id {
            return Err(MessageError::Empty);
        }
        let len = self.lengths[meta];
        if capacity < HEADER_BYTES + len {
            return Err(MessageError::Short(HEADER_BYTES + len));
        }
        Ok(MessageView {
            tag: id,
            extra: 0,
            bytes: &self.bytes[start..start + len],
        })
    }
    pub fn mailbox_take(&mut self, slot: usize, index: usize, id: u32) -> Result<(), MessageError> {
        let (meta, start, _) = self.mailbox_cell(slot, index)?;
        if id == 0 || self.tags[meta] != id {
            return Err(MessageError::Empty);
        }
        let len = self.lengths[meta];
        self.bytes[start..start + len].fill(0);
        self.tags[meta] = 0;
        self.lengths[meta] = 0;
        let c = &mut self.channels[slot];
        c.len -= 1;
        c.saturated |= c.received == u32::MAX;
        c.received = c.received.saturating_add(1);
        Ok(())
    }
}

pub fn header(tag: u32, len: usize) -> [u8; HEADER_BYTES] {
    let mut bytes = [0; HEADER_BYTES];
    bytes[..4].copy_from_slice(&tag.to_le_bytes());
    bytes[4..].copy_from_slice(&(len as u32).to_le_bytes());
    bytes
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Received {
    pub tag: u32,
    pub len: usize,
}
impl Received {
    pub fn decode(packet: &[u8], returned_len: u32) -> Option<Self> {
        let header = packet.get(..HEADER_BYTES)?;
        let tag = u32::from_le_bytes(header[..4].try_into().ok()?);
        let len = u32::from_le_bytes(header[4..].try_into().ok()?) as usize;
        if len > MAX_PAYLOAD
            || len != returned_len as usize
            || packet
                .get(HEADER_BYTES..HEADER_BYTES.checked_add(len)?)
                .is_none()
        {
            return None;
        }
        Some(Self { tag, len })
    }
    pub fn payload<'a>(&self, packet: &'a [u8]) -> Option<&'a [u8]> {
        packet.get(HEADER_BYTES..HEADER_BYTES.checked_add(self.len)?)
    }
}
