//! First-fault publication. Independent of task tables, formatting and devices.
#![forbid(unsafe_code)]
use core::sync::atomic::{AtomicU32, Ordering};
#[path = "../arch/cortex_m/fault_state.rs"]
mod state;
pub use state::{Registers, thread_frame_bytes};

pub const MAGIC: u32 = 0x4358_464C;
pub const VERSION: u32 = 1;
pub const WORDS: usize = 18;
pub const PID: u32 = 1;
pub const DOMAIN: u32 = 2;
pub const ADDRESS: u32 = 4;
pub const BUS_ADDRESS: u32 = 8;
pub const PC: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub registers: Registers,
    pub exc_return: u32,
    pub frame_sp: u32,
    pub valid: u32,
    pub pid: u32,
    pub arena: [u32; 3],
    pub pc: u32,
}
impl Record {
    pub fn new(mut registers: Registers, exc_return: u32, frame_sp: u32,
        pid: Option<u32>, arena: Option<[u32; 3]>, pc: Option<u32>) -> Self {
        let mut valid = 0;
        if pid.is_some() { valid |= PID; }
        if arena.is_some() { valid |= DOMAIN; }
        if registers.cfsr & 0x80 != 0 { valid |= ADDRESS; } else { registers.mmfar = 0; }
        if registers.cfsr & (1 << 15) != 0 { valid |= BUS_ADDRESS; } else { registers.bfar = 0; }
        if pc.is_some() { valid |= PC; }
        Self { registers, exc_return, frame_sp, valid, pid: pid.unwrap_or(u32::MAX),
            arena: arena.unwrap_or([0; 3]), pc: pc.unwrap_or(0) }
    }
    fn words(self) -> [u32; WORDS] {
        let r = self.registers;
        [MAGIC, VERSION, self.valid, r.exception, r.cfsr, r.hfsr, self.exc_return,
            self.frame_sp, r.control, self.pid, self.arena[0], self.arena[1], self.arena[2],
            r.mmfar, r.bfar, self.pc, r.msp, r.psp]
    }
    fn decode(w: [u32; WORDS]) -> Option<Self> {
        if w[0] != MAGIC || w[1] != VERSION || w[2] & !31 != 0 { return None; }
        Some(Self {
            registers: Registers { exception:w[3], cfsr:w[4], hfsr:w[5], control:w[8],
                mmfar:w[13], bfar:w[14], msp:w[16], psp:w[17] },
            exc_return:w[6], frame_sp:w[7], valid:w[2], pid:w[9],
            arena:[w[10],w[11],w[12]], pc:w[15],
        })
    }
}

// Stable debugger layout: status word (0 empty, 1 writing, 2 ready), then
// MAGIC/version/validity and the fixed 18-word record. RAM is reset at boot.
#[repr(C)]
pub struct Store {
    status: AtomicU32,
    words: [AtomicU32; WORDS],
}
const _: () = assert!(core::mem::size_of::<Store>() == (WORDS + 1) * 4);
impl Store {
    pub const fn new() -> Self {
        Self { status:AtomicU32::new(0), words:[const { AtomicU32::new(0) }; WORDS] }
    }
    pub fn claim(&self) -> Option<Claim<'_>> {
        self.status.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire).ok()?;
        Some(Claim(self))
    }
    pub fn snapshot(&self) -> Option<Record> {
        if self.status.load(Ordering::Acquire) != 2 { return None; }
        Record::decode(core::array::from_fn(|i| self.words[i].load(Ordering::Relaxed)))
    }
}
pub struct Claim<'a>(&'a Store);
impl Claim<'_> {
    pub fn publish(self, record: Record) {
        for (target, value) in self.0.words.iter().zip(record.words()) {
            target.store(value, Ordering::Relaxed);
        }
        self.0.status.store(2, Ordering::Release);
    }
}
// A dropped/interrupted claim stays writing: a nested fault never waits or
// overwrites the first record, and an incomplete record is never reported ready.
pub(crate) static RECORD: Store = Store::new();
