#![forbid(unsafe_code)]

pub const ROUNDS: u32 = 64;
pub const PROOF_WORDS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Case(pub u32);
impl Case {
    pub const fn decode(variant: u32) -> Option<Self> {
        if variant >= 1 && variant <= 10 { Some(Self(variant)) } else { None }
    }
    pub fn named(name: &str) -> Option<Self> {
        match name { "fp-context" => Some(Self(1)), "fp-denied" => Some(Self(2)),
            "fp-revoked" => Some(Self(3)), "irq-policy" => Some(Self(4)),
            "irq-basic-aligned" => Some(Self(5)), "irq-basic-padded" => Some(Self(6)),
            "irq-fp-aligned" => Some(Self(7)), "irq-fp-padded" => Some(Self(8)),
            "pendsv-legal" => Some(Self(9)), "pendsv-outside-stack" => Some(Self(10)), _ => None }
    }
    pub const fn count(self) -> usize { if self.0>=9 {1} else if self.0 >= 5 {2} else if self.0 == 2 { 1 } else { 3 } }
    pub const fn floating(self, role: usize) -> bool {
        if self.0>=9 {false} else if self.0>=5 {role==0} else {self.0 != 2 && (role == 0 || role == 1 && self.positive())}
    }
    pub const fn positive(self)->bool { self.0==1 || self.0>=4 && self.0<=9 }
}

#[repr(C)]
pub struct State {
    pub initial: [u32; 33],
    pub actual: [u32; 33],
    pub rounds: u32,
    pub mismatches: u32,
    pub before: u32,
    pub after: u32,
    pub status: u32,
    pub initialized: u32,
    pub role: u32,
    pub go: u32,
    pub waiting: u32,
}
const _: () = {
    assert!(core::mem::size_of::<State>() == 300);
    assert!(core::mem::offset_of!(State, rounds) == 264);
    assert!(core::mem::offset_of!(State, before) == 272);
    assert!(core::mem::offset_of!(State, role) == 288);
    assert!(core::mem::offset_of!(State, waiting) == 296);
};

pub const fn pattern(role: u32, register: usize) -> u32 {
    if register == 32 { return if role == 1 { 0x0040_0001 } else { 0x0080_0010 }; }
    (if role == 1 { 0x1100_0000u32 } else { 0x5500_0000 }).wrapping_add(register as u32 * 0x10101)
}
