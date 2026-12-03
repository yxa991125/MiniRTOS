#![forbid(unsafe_code)]

pub const ACTORS: [&str; 5] = ["command", "rx", "tx", "health", "sender"];
pub const CASES: [&str; 6] = ["peer-read", "peer-write", "kernel", "peripheral", "guard", "execute"];
pub const REFERENCE_CASES: [&str; 11] = ["peer-read", "peer-write", "kernel", "peripheral", "guard", "execute", "stale-addresses", "guard-stack", "table-held", "logger-held", "uart-disabled"];
pub const DOMAINS: [usize; 5] = [1, 3, 4, 2, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub actor: usize,
    pub case: usize,
}

impl Spec {
    pub fn named(actor: &str, case: &str) -> Option<Self> {
        Some(Self { actor: ACTORS.iter().position(|v| *v == actor)?, case: CASES.iter().position(|v| *v == case)? })
    }
    pub const fn decode(variant: u32) -> Option<Self> {
        if variant == 0 || variant > 30 { return None; }
        Some(Self { actor: ((variant - 1) / 6) as usize, case: ((variant - 1) % 6) as usize })
    }
    pub const fn variant(self) -> Option<u32> {
        if self.actor >= 5 || self.case >= 6 { return None; }
        Some(1 + self.actor as u32 * 6 + self.case as u32)
    }
    pub const fn domain(self) -> usize { DOMAINS[self.actor] }
    pub const fn peer_domain(self) -> usize { DOMAINS[(self.actor + 1) % 5] }
    pub const fn watchdog_ms(self) -> u32 { 0 }
    pub const fn clock_now_allowed(self) -> bool { true }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReferenceSpec {
    pub actor: usize,
    pub case: usize,
    pub watchdog: bool,
}

impl ReferenceSpec {
    pub fn named(actor: &str, case: &str, watchdog: &str) -> Option<Self> {
        let actor = ACTORS[..4].iter().position(|v| *v == actor)?;
        let case = REFERENCE_CASES.iter().position(|v| *v == case)?;
        let watchdog = match watchdog { "disabled" => false, "enabled" => true, _ => return None };
        if case >= 8 && (actor != 0 || case == 10 && watchdog) { return None; }
        Some(Self { actor, case, watchdog })
    }
    pub const fn decode(variant: u32) -> Option<Self> {
        if variant == 0 || variant > 69 { return None; }
        if variant >= 65 {
            return Some(Self { actor:0, case:8 + if variant >= 68 { (variant-68) as usize } else { (variant-65) as usize }, watchdog: variant >= 68 });
        }
        if variant >= 49 {
            let selection = (variant - 49) % 8;
            return Some(Self { actor: (selection / 2) as usize, case: 6 + (selection % 2) as usize, watchdog: variant >= 57 });
        }
        let selection = (variant - 1) % 24;
        Some(Self { actor: (selection / 6) as usize, case: (selection % 6) as usize, watchdog: variant > 24 })
    }
    pub const fn variant(self) -> Option<u32> {
        if self.actor >= 4 || self.case >= 11 { return None; }
        if self.case >= 8 {
            if self.actor != 0 || self.case == 10 && self.watchdog { return None; }
            return Some(if self.watchdog {68}else{65} + (self.case-8) as u32);
        }
        if self.case >= 6 { return Some(49 + self.actor as u32 * 2 + (self.case - 6) as u32 + if self.watchdog { 8 } else { 0 }); }
        Some(1 + self.actor as u32 * 6 + self.case as u32 + if self.watchdog { 24 } else { 0 })
    }
    pub const fn domain(self) -> usize { DOMAINS[self.actor] }
    pub const fn peer_domain(self) -> usize { DOMAINS[(self.actor + 1) % 4] }
    pub const fn watchdog_ms(self) -> u32 { if self.watchdog { 1500 } else { 0 } }
    pub const fn clock_now_allowed(self) -> bool { self.actor == 3 }
}
