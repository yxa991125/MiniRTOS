#[path = "../../src/bsp/f411_lse_prepare_state.rs"]
mod protocol;

use protocol::*;

struct Fake {
    regs: [u32; 23],
    writes: Vec<(Reg, u32)>,
    delays: Vec<u32>,
    start_after: u32,
    stop_after: u32,
    pending_ready: Option<(u32, u32)>,
    drop_write: Option<(Reg, u32)>,
}

impl Fake {
    fn new() -> Self {
        let mut io = Self {
            regs: [0; 23], writes: vec![], delays: vec![],
            start_after: 2, stop_after: 6, pending_ready: None, drop_write: None,
        };
        io.set(Reg::Enable, 1 | (1 << 17));
        io.set(Reg::Sleep, TIMER | 1);
        io.set(Reg::Power, 0x4000);
        io
    }
    fn get(&self, reg: Reg) -> u32 { self.regs[reg as usize] }
    fn set(&mut self, reg: Reg, value: u32) { self.regs[reg as usize] = value; }
}

impl Io for Fake {
    fn read(&mut self, reg: Reg) -> u32 { self.get(reg) }
    fn write(&mut self, reg: Reg, value: u32) {
        self.writes.push((reg, value));
        if self.drop_write == Some((reg, value)) { return; }
        match reg {
            Reg::Backup => {
                assert_eq!(value & !1, 0, "no backup reset or unrelated writes");
                let ready = self.get(reg) & 2;
                self.set(reg, value | ready);
                self.pending_ready = Some(if value == 1 {
                    (self.start_after, 3)
                } else { (self.stop_after, 0) });
            }
            Reg::ClearPending => self.set(Reg::Pending, self.get(Reg::Pending) & !value),
            Reg::Egr => { self.set(reg, value); self.set(Reg::Sr, 1); }
            _ => self.set(reg, value),
        }
    }
    fn delay(&mut self, cycles: u32) {
        self.delays.push(cycles);
        if let Some((left, value)) = self.pending_ready {
            if left <= 1 {
                self.set(Reg::Backup, value);
                self.pending_ready = None;
            } else { self.pending_ready = Some((left - 1, value)); }
        }
    }
}

fn ready() -> (Fake, Owned) {
    let mut io = Fake::new();
    let mut owned = Owned::default();
    prepare(&mut io, &mut owned).unwrap();
    (io, owned)
}

#[test]
fn prepare_configures_without_starting_capture() {
    let (mut io, owned) = ready();
    assert_eq!(owned.stage, 3);
    assert_eq!(owned.power_gate, 0);
    assert_eq!(owned.power_cr, 0x4000);
    assert_eq!(validate(&mut io, &owned), Ok(()));
    assert_eq!(io.delays, [84_000, 84_000]);
    assert!(io.writes.iter().filter(|(r, _)| matches!(r, Reg::Dier | Reg::Ccer))
        .all(|(_, value)| *value == 0));
    assert_eq!(io.get(Reg::Sr), 0);
    assert_eq!(io.get(Reg::Cnt), 0);
}

#[test]
fn initial_conflicts_do_not_write_any_register() {
    for (reg, value) in [
        (Reg::Enable, TIMER), (Reg::Reset, TIMER), (Reg::Sleep, 0),
        (Reg::Backup, 1), (Reg::Backup, 2), (Reg::Backup, 0x8000),
        (Reg::Freeze, 1), (Reg::Freeze, 8), (Reg::Freeze, 0x800),
        (Reg::Freeze, 0x1000), (Reg::Pending, IRQ), (Reg::Active, IRQ),
    ] {
        let mut io = Fake::new();
        io.set(reg, value);
        let mut owned = Owned::default();
        assert_eq!(prepare(&mut io, &mut owned), Err(Error::InUse), "{reg:?}");
        assert_eq!(owned.stage, 0);
        assert!(io.writes.is_empty());
        release(&mut io, &mut owned).unwrap();
        assert!(io.writes.is_empty());
    }
}

#[test]
fn preparation_cannot_be_reentered() {
    let (mut io, mut owned) = ready();
    io.writes.clear();
    assert_eq!(prepare(&mut io, &mut owned), Err(Error::InUse));
    assert!(io.writes.is_empty());
}

#[test]
fn ready_lse_is_borrowed_without_backup_writes() {
    for gate in [0, POWER] {
        let mut io = Fake::new();
        io.set(Reg::Enable, io.get(Reg::Enable) | gate);
        io.set(Reg::Backup, 3);
        let mut owned = Owned::default();
        prepare(&mut io, &mut owned).unwrap();
        assert_eq!(owned.backup, 3);
        assert!(io.delays.is_empty());
        arm(&mut io, &owned).unwrap();
        release(&mut io, &mut owned).unwrap();
        assert_eq!(io.get(Reg::Backup), 3);
        assert_eq!(io.get(Reg::Enable) & (POWER | TIMER), gate);
        assert_eq!(io.get(Reg::Power), 0x4000);
        assert!(!io.writes.iter().any(|(reg, _)| *reg == Reg::Backup));
    }
}

#[test]
fn reset_with_retained_lse_can_create_a_fresh_timer_owner() {
    let (old_io, _) = ready();
    let mut io = Fake::new();
    io.set(Reg::Backup, old_io.get(Reg::Backup));
    let mut owned = Owned::default();
    prepare(&mut io, &mut owned).unwrap();
    assert_eq!(owned.stage, 3);
    assert_eq!(owned.backup, 3);
    release(&mut io, &mut owned).unwrap();
    assert_eq!(io.get(Reg::Backup), 3);
}

#[test]
fn borrowed_reference_with_failed_timer_setup_is_not_disabled() {
    let mut io = Fake::new();
    io.set(Reg::Backup, 3);
    io.drop_write = Some((Reg::Ccmr2, 0x0d01));
    let mut owned = Owned::default();
    assert_eq!(prepare(&mut io, &mut owned), Err(Error::Readback));
    release(&mut io, &mut owned).unwrap();
    assert_eq!(io.get(Reg::Backup), 3);
    assert!(!io.writes.iter().any(|(reg, _)| *reg == Reg::Backup));
}

#[test]
fn borrowing_still_refuses_rtc_bypass_and_starting_crystals() {
    for backup in [1, 2, 7, 0x103, 0x8003, 0x10003] {
        let mut io = Fake::new();
        io.set(Reg::Backup, backup);
        assert_eq!(prepare(&mut io, &mut Owned::default()), Err(Error::InUse));
        assert!(io.writes.is_empty());
    }
}

#[test]
fn changed_borrowed_crystal_is_not_restarted_or_stopped() {
    let mut io = Fake::new();
    io.set(Reg::Backup, 3);
    let mut owned = Owned::default();
    prepare(&mut io, &mut owned).unwrap();
    io.set(Reg::Backup, 1);
    io.writes.clear();
    assert_eq!(release(&mut io, &mut owned), Err(Error::Changed));
    assert!(!io.writes.iter().any(|(reg, _)| *reg == Reg::Backup));
}

#[test]
fn arm_enables_interrupt_before_channel_and_rejects_second_arm() {
    let (mut io, owned) = ready();
    io.writes.clear();
    // UIF from a free-running counter is harmless; capture flags are not.
    io.set(Reg::Sr, 1);
    arm(&mut io, &owned).unwrap();
    assert_eq!(io.writes, [(Reg::Dier, 16), (Reg::Ccer, 4096)]);
    io.writes.clear();
    assert_eq!(arm(&mut io, &owned), Err(Error::Readback));
    assert!(io.writes.is_empty());
}

#[test]
fn arm_rejects_changed_configuration_before_any_write() {
    for (reg, value) in CONFIG {
        let (mut io, owned) = ready();
        io.set(reg, value ^ 2);
        io.writes.clear();
        assert_eq!(arm(&mut io, &owned), Err(Error::Readback), "{reg:?}");
        assert!(io.writes.is_empty());
    }
    for (reg, value) in [
        (Reg::Enable, POWER), (Reg::Reset, TIMER), (Reg::Sleep, 0),
        (Reg::Backup, 1), (Reg::Power, DBP), (Reg::Freeze, 8),
        (Reg::Sr, 16), (Reg::Sr, 1 << 12), (Reg::Pending, IRQ), (Reg::Active, IRQ),
    ] {
        let (mut io, owned) = ready();
        io.set(reg, value);
        io.writes.clear();
        assert_eq!(arm(&mut io, &owned), Err(Error::Changed), "{reg:?}");
        assert!(io.writes.is_empty());
    }
}

#[test]
fn dropped_interrupt_enable_never_enables_channel() {
    let (mut io, owned) = ready();
    io.drop_write = Some((Reg::Dier, 16));
    io.writes.clear();
    assert_eq!(arm(&mut io, &owned), Err(Error::Readback));
    assert_eq!(io.writes, [(Reg::Dier, 16)]);
    assert_eq!(io.get(Reg::Ccer), 0);
}

#[test]
fn failed_channel_enable_is_releasable() {
    let (mut io, mut owned) = ready();
    io.drop_write = Some((Reg::Ccer, 4096));
    assert_eq!(arm(&mut io, &owned), Err(Error::Readback));
    release(&mut io, &mut owned).unwrap();
    assert_eq!(owned.stage, 4);
    assert_eq!(io.get(Reg::Enable) & (TIMER | POWER), 0);
}

#[test]
fn release_restores_owned_bits_and_preserves_other_peripherals() {
    for power_gate in [0, POWER] {
        for power_cr in [0x4000, 0x4000 | DBP] {
            let mut io = Fake::new();
            io.set(Reg::Enable, io.get(Reg::Enable) | power_gate);
            io.set(Reg::Power, power_cr);
            let original_enable = io.get(Reg::Enable);
            let mut owned = Owned::default();
            prepare(&mut io, &mut owned).unwrap();
            arm(&mut io, &owned).unwrap();
            io.set(Reg::Pending, IRQ);
            io.set(Reg::Reset, 1 << 17);
            io.set(Reg::Enable, io.get(Reg::Enable) | (1 << 21));
            io.writes.clear();
            release(&mut io, &mut owned).unwrap();
            assert_eq!(&io.writes[..4], &[(Reg::Dier, 0), (Reg::Ccer, 0),
                (Reg::Sr, 0), (Reg::ClearPending, IRQ)]);
            assert_eq!(io.get(Reg::Enable), original_enable | (1 << 21));
            assert_eq!(io.get(Reg::Reset), 1 << 17);
            assert_eq!(io.get(Reg::Power), power_cr);
            assert_eq!(io.get(Reg::Backup), 0);
            assert_eq!(io.get(Reg::Cr1), 0);
            assert_eq!(owned.stage, 4);
            assert!(io.delays.ends_with(&[84; 6]));
        }
    }
}

#[test]
fn start_timeout_is_bounded_and_partial_state_can_be_released() {
    let mut io = Fake::new();
    io.start_after = u32::MAX;
    let mut owned = Owned::default();
    assert_eq!(prepare(&mut io, &mut owned), Err(Error::StartTimeout));
    assert_eq!(owned.stage, 2);
    assert_eq!(io.delays.len(), START_POLLS as usize);
    assert_eq!(io.get(Reg::Enable) & TIMER, 0);
    release(&mut io, &mut owned).unwrap();
    assert_eq!(io.get(Reg::Power), 0x4000);
    assert_eq!(io.get(Reg::Enable) & POWER, 0);
}

#[test]
fn stop_timeout_keeps_power_access_and_does_not_publish_released() {
    let (mut io, mut owned) = ready();
    io.stop_after = u32::MAX;
    io.delays.clear();
    assert_eq!(release(&mut io, &mut owned), Err(Error::StopTimeout));
    assert_eq!(io.delays.len(), STOP_POLLS as usize);
    assert_eq!(owned.stage, 3);
    assert_ne!(io.get(Reg::Enable) & POWER, 0);
    assert_ne!(io.get(Reg::Power) & DBP, 0);
    assert_eq!(io.get(Reg::Enable) & TIMER, 0);
}

#[test]
fn preparation_readback_failures_are_explicit() {
    for dropped in [(Reg::Enable, 1 | (1 << 17) | POWER),
        (Reg::Power, 0x4000 | DBP), (Reg::Ccmr2, 0x0d01), (Reg::Cr1, 1)] {
        let mut io = Fake::new();
        io.drop_write = Some(dropped);
        let mut owned = Owned::default();
        assert_eq!(prepare(&mut io, &mut owned), Err(Error::Readback));
        assert_ne!(owned.stage, 0);
    }
}

#[test]
fn failed_dbp_acquisition_can_restore_without_timer_access() {
    let mut io = Fake::new();
    io.drop_write = Some((Reg::Power, 0x4000 | DBP));
    let mut owned = Owned::default();
    assert_eq!(prepare(&mut io, &mut owned), Err(Error::Readback));
    assert_eq!(owned.stage, 2);
    release(&mut io, &mut owned).unwrap();
    assert_eq!(io.get(Reg::Enable) & POWER, 0);
    assert!(!io.writes.iter().any(|(r, _)| *r == Reg::Cr1));
}

#[test]
fn changed_backup_or_power_controls_are_not_overwritten_by_release() {
    for (reg, value) in [(Reg::Backup, 0x8003), (Reg::Power, 0x4200 | DBP)] {
        let (mut io, mut owned) = ready();
        io.set(reg, value);
        io.writes.clear();
        assert_eq!(release(&mut io, &mut owned), Err(Error::Changed));
        assert_eq!(io.get(reg), value);
        assert!(!io.writes.iter().any(|(r, _)| matches!(r, Reg::Backup | Reg::Power)));
    }
}

#[test]
fn active_timer_irq_prevents_clock_removal() {
    let (mut io, mut owned) = ready();
    io.set(Reg::Active, IRQ);
    io.writes.clear();
    assert_eq!(release(&mut io, &mut owned), Err(Error::Changed));
    assert_ne!(io.get(Reg::Enable) & TIMER, 0);
    assert!(!io.writes.iter().any(|(r, _)| matches!(r, Reg::Reset | Reg::Enable)));
}

#[test]
fn disabled_channel_readback_is_required_before_clock_removal() {
    let (mut io, mut owned) = ready();
    arm(&mut io, &owned).unwrap();
    io.drop_write = Some((Reg::Ccer, 0));
    assert_eq!(release(&mut io, &mut owned), Err(Error::Readback));
    assert_ne!(io.get(Reg::Enable) & TIMER, 0);
}

#[test]
fn completed_release_cannot_be_reused_as_a_fresh_owner() {
    let (mut io, mut owned) = ready();
    release(&mut io, &mut owned).unwrap();
    io.writes.clear();
    assert_eq!(prepare(&mut io, &mut owned), Err(Error::InUse));
    assert_eq!(release(&mut io, &mut owned), Err(Error::Changed));
    assert!(io.writes.is_empty());
}
