//! Fixed native-word packet; this is not the legacy 144-word WFI record.
#![forbid(unsafe_code)]
use super::reference_contract::{self as contract, Clocks, Observation, Sample};

pub const WORDS: usize = 192;
pub const SAMPLE_START: usize = 64;

fn clock_words(r: Clocks) -> [u32; 7] {
    [r.cr, r.pllcfgr, r.cfgr, r.dckcfgr, r.apb2enr, r.apb2rstr, r.bdcr]
}

pub fn encode(o: Observation, samples: &[Sample; contract::COUNT], initialization_error: u32) -> [u32; WORDS] {
    let mut w = [0; WORDS];
    let error = if o.error == 0 && initialization_error != 0 {
        contract::Error::Clock as u32
    } else if o.error == 0 && o.cleanup_error == 0 && !contract::successful(o, samples) {
        contract::Error::InvalidCapture as u32
    } else { o.error };
    let terminal = if o.cleanup_error != 0 { o.cleanup_error } else { error };
    w[..8].copy_from_slice(&[if terminal == 0 { 2 } else { 0x8000_0000 | terminal },
        1, 5, error, o.completed, o.cleanup_error, WORDS as u32, 0]);
    for (start, r) in [(8, o.before), (15, o.during), (22, o.after)] {
        w[start..start + 7].copy_from_slice(&clock_words(r));
    }
    let t = o.timer;
    w[29..36].copy_from_slice(&[t.cr1, t.dier, t.ccmr1, t.ccer, t.psc, t.arr, t.remap]);
    let b = o.window;
    w[36..45].copy_from_slice(&[b.cycles_start, b.timer_start_cycles_after,
        b.timer_stop_cycles_before, b.cycles_stop, b.timer_start, b.timer_stop,
        b.counter_start as u32, o.ratio.counter_ticks, o.ratio.reference_periods]);
    let c = o.context;
    w[45..55].copy_from_slice(&[c.ipsr, c.control, c.primask, c.basepri, c.faultmask,
        c.systick, c.dwt, c.demcr, c.debug_apb2, c.nvic_enabled]);
    w[55..60].copy_from_slice(&[o.phase, contract::MAX_WINDOW_CYCLES,
        contract::MAX_POLLS, 84_000_000, initialization_error]);
    for (i, s) in samples.iter().enumerate() {
        let start = SAMPLE_START + i * 8;
        w[start..start + 8].copy_from_slice(&[s.ccr, s.status_before, s.status_after,
            s.polls, s.cycles_before, s.cycles_after, s.timer_before, s.timer_after]);
    }
    w
}
