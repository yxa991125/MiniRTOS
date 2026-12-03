#[allow(dead_code)]
#[path = "../../tests/fixtures/timing_probe/src/reference_contract.rs"]
mod reference;
use reference::*;

fn clocks() -> Clocks {
    Clocks { cr: (1 << 0) | (1 << 1) | (1 << 24) | (1 << 25),
        pllcfgr: 16 | (336 << 6) | (1 << 16) | (7 << 24),
        cfgr: 10 | (4 << 10), ..Clocks::default() }
}
fn context() -> Context {
    Context { dwt: 1, demcr: 1 << 24, ..Context::default() }
}
fn during() -> Clocks {
    let b = clocks();
    Clocks { cr: b.cr | HSE_ACTIVE, cfgr: b.cfgr | RTCPRE_BITS,
        apb2enr: b.apb2enr | TIM11_BIT, ..b }
}
fn samples() -> ([Sample; COUNT], Window) {
    let mut samples = [Sample::default(); COUNT];
    for (i, s) in samples.iter_mut().enumerate() {
        let ccr = (i as u32 + 1) * 2604;
        *s = Sample { ccr, status_before: CC1IF, status_after: 0, polls: 2,
            cycles_before: ccr + 12, cycles_after: ccr + 24,
            timer_before: ccr / 84, timer_after: (ccr + 12) / 84 };
    }
    (samples, Window { cycles_start: 0, timer_start_cycles_after: 6,
        timer_stop_cycles_before: 41_994, cycles_stop: 42_000,
        timer_start: 0, timer_stop: 500, counter_start: 0 })
}

#[test]
fn supported_hsi_pll_is_not_a_calibration_claim() {
    assert_eq!(preflight(context(), clocks()), Ok(()));
    let (samples, window) = samples();
    assert_eq!(validate(&samples, window), Ok(Ratio {
        counter_ticks: 39_060, reference_periods: 3720,
    }));
}

#[test]
fn refuses_wrong_context_and_frozen_or_absent_counter() {
    let good = context();
    for c in [Context { ipsr: 15, ..good }, Context { control: 1, ..good },
        Context { control: 2, ..good }, Context { primask: 1, ..good },
        Context { basepri: 128, ..good }, Context { faultmask: 1, ..good },
        Context { systick: 1, ..good }, Context { systick: 2, ..good },
        Context { dwt: 0, ..good }, Context { dwt: 1 | (1 << 25), ..good },
        Context { demcr: 0, ..good }, Context { debug_apb2: TIM11_BIT, ..good },
        Context { nvic_enabled: 1, ..good }]
    { assert_eq!(preflight(c, clocks()), Err(Error::Context)); }
}

#[test]
fn refuses_wrong_clock_sources_dividers_and_nominal_frequency() {
    let good = clocks();
    for r in [Clocks { cr: good.cr & !(1 << 25), ..good },
        Clocks { pllcfgr: good.pllcfgr | (1 << 22), ..good },
        Clocks { cfgr: good.cfgr | 1, ..good },
        Clocks { cfgr: good.cfgr | (8 << 4), ..good },
        Clocks { cfgr: good.cfgr | (4 << 13), ..good },
        Clocks { cfgr: 10 | (5 << 10), ..good },
        Clocks { dckcfgr: 1 << 24, ..good },
        Clocks { pllcfgr: 16 | (320 << 6) | (1 << 16), ..good }]
    { assert_eq!(preflight(context(), r), Err(Error::Clock)); }
}

#[test]
fn refuses_preexisting_reference_rtc_or_timer_ownership() {
    let good = clocks();
    for r in [Clocks { cr: good.cr | (1 << 16), ..good },
        Clocks { cr: good.cr | (1 << 17), ..good },
        Clocks { cr: good.cr | (1 << 18), ..good },
        Clocks { cr: good.cr | (1 << 19), ..good },
        Clocks { cfgr: good.cfgr | (2 << 16), ..good },
        Clocks { apb2enr: TIM11_BIT, ..good },
        Clocks { apb2rstr: TIM11_BIT, ..good }, Clocks { bdcr: 3 << 8, ..good }]
    { assert_eq!(preflight(context(), r), Err(Error::Busy)); }
}

#[test]
fn armed_clock_requires_exact_owned_changes_only() {
    let b = clocks(); let good = during();
    assert!(active(b, good));
    assert!(!active(b, b));
    for r in [Clocks { cr: good.cr ^ (1 << 18), ..good },
        Clocks { cr: good.cr | (1 << 19), ..good },
        Clocks { cfgr: good.cfgr ^ (1 << 16), ..good },
        Clocks { apb2rstr: TIM11_BIT, ..good }, Clocks { bdcr: 1, ..good }]
    { assert!(!active(b, r)); }
}

#[test]
fn cleanup_refuses_foreign_changes_instead_of_overwriting_them() {
    let b = clocks(); let good = during();
    assert!(owns_clock_fields(b, good));
    assert!(owns_clock_fields(b, b));
    for r in [Clocks { cr: good.cr | (1 << 19), ..good },
        Clocks { cr: good.cr ^ (1 << 3), ..good },
        Clocks { pllcfgr: good.pllcfgr ^ 1, ..good },
        Clocks { cfgr: good.cfgr ^ 1, ..good },
        Clocks { apb2enr: good.apb2enr | 1, ..good },
        Clocks { apb2rstr: TIM11_BIT, ..good }, Clocks { bdcr: 1, ..good }]
    { assert!(!owns_clock_fields(b, r)); }
}

#[test]
fn timer_requires_input_divide_eight_without_filter_irq_or_dma() {
    let good = Timer { cr1: 1, dier: 0, ccmr1: 13, ccer: 1,
        psc: 0, arr: 65_535, remap: 2 };
    assert!(armed(good));
    for t in [Timer { cr1: 0, ..good }, Timer { cr1: 129, ..good },
        Timer { dier: 2, ..good }, Timer { dier: 1 << 9, ..good },
        Timer { ccmr1: 1, ..good }, Timer { ccmr1: 29, ..good },
        Timer { ccer: 3, ..good }, Timer { psc: 1, ..good },
        Timer { arr: 65_534, ..good }, Timer { remap: 1, ..good }]
    { assert!(!armed(t)); }
}

#[test]
fn missing_extra_stopped_or_overlong_windows_are_not_samples() {
    let (s, w) = samples();
    assert_eq!(validate(&s[..15], w), Err(Error::InvalidCapture));
    let mut extra = s.to_vec(); extra.push(s[15]);
    assert_eq!(validate(&extra, w), Err(Error::InvalidCapture));
    for span in [0, MAX_WINDOW_CYCLES + 1, 65_536, u32::MAX] {
        assert_eq!(validate(&s, Window { cycles_stop: span, ..w }), Err(Error::InvalidCapture));
    }
    assert!(validate(&s, Window { cycles_stop: MAX_WINDOW_CYCLES, ..w }).is_ok());
}

#[test]
fn overcapture_is_rejected_on_both_sides_of_ccr_read() {
    let (good, w) = samples();
    for status in [CC1OF, 1 << 2, 1 << 31] {
        for before in [true, false] {
            let mut s = good;
            if before { s[7].status_before |= status; } else { s[7].status_after |= status; }
            assert_eq!(validate(&s, w), Err(Error::InvalidCapture));
        }
    }
}

#[test]
fn update_and_next_pending_capture_are_not_silently_cleared() {
    let (mut s, w) = samples();
    for sample in &mut s { sample.status_before |= 1; sample.status_after = CC1IF | 1; }
    assert!(validate(&s, w).is_ok());
}

#[test]
fn refuses_absent_event_bad_width_and_unbounded_poll_count() {
    let (good, w) = samples();
    for bad in [Sample { status_before: 0, ..good[7] },
        Sample { ccr: 65_536, ..good[7] }, Sample { polls: 0, ..good[7] },
        Sample { polls: MAX_POLLS + 1, ..good[7] }]
    { let mut s = good; s[7] = bad; assert_eq!(validate(&s, w), Err(Error::InvalidCapture)); }
}

#[test]
fn refuses_duplicate_reordered_or_out_of_window_captures() {
    let (good, w) = samples();
    for value in [0, good[6].ccr, good[6].ccr - 1, 60_000] {
        let mut s = good; s[7].ccr = value;
        assert_eq!(validate(&s, w), Err(Error::InvalidCapture));
    }
    let mut s = good; s.swap(6, 7);
    assert_eq!(validate(&s, w), Err(Error::InvalidCapture));
}

#[test]
fn cycle_counter_wrap_is_legal_but_bracket_reversal_is_not() {
    let (mut s, mut w) = samples();
    let start = u32::MAX - 100;
    for v in &mut s {
        v.cycles_before = v.cycles_before.wrapping_add(start);
        v.cycles_after = v.cycles_after.wrapping_add(start);
    }
    w.cycles_start = start; w.cycles_stop = w.cycles_stop.wrapping_add(start);
    w.timer_start_cycles_after = w.timer_start_cycles_after.wrapping_add(start);
    w.timer_stop_cycles_before = w.timer_stop_cycles_before.wrapping_add(start);
    assert!(validate(&s, w).is_ok());
    s[7].cycles_after = s[7].cycles_before.wrapping_sub(1);
    assert_eq!(validate(&s, w), Err(Error::InvalidCapture));
}

#[test]
fn counter_wrap_needs_bounded_whole_window_and_known_start() {
    let (mut s, mut w) = samples();
    w.counter_start = 65_000;
    for v in &mut s { v.ccr = (v.ccr as u16).wrapping_add(w.counter_start) as u32; }
    assert_eq!(validate(&s, w).unwrap().counter_ticks, 39_060);
    w.cycles_stop = 65_536;
    assert_eq!(validate(&s, w), Err(Error::InvalidCapture));
}

#[test]
fn tim2_bracket_accepts_sub_us_and_wrap_not_incoherent_progress() {
    let (mut s, mut w) = samples();
    let start = u32::MAX - 5;
    for v in &mut s {
        v.timer_before = v.timer_before.wrapping_add(start);
        v.timer_after = v.timer_after.wrapping_add(start);
    }
    w.timer_start = start; w.timer_stop = w.timer_stop.wrapping_add(start);
    assert!(validate(&s, w).is_ok());
    s[7].timer_after = s[7].timer_before.wrapping_add(2);
    assert!(validate(&s, w).is_ok());
    s[7].timer_after = s[7].timer_before.wrapping_add(3);
    assert_eq!(validate(&s, w), Err(Error::InvalidCapture));
}

#[test]
fn whole_window_crosscheck_refuses_stopped_or_wrong_rate_tim2() {
    let (s, w) = samples();
    for stop in [0, 400, 502, u32::MAX] {
        assert_eq!(validate(&s, Window { timer_stop: stop, ..w }), Err(Error::InvalidCapture));
    }
    assert_eq!(validate(&s, Window { timer_stop_cycles_before: 60_001, ..w }), Err(Error::InvalidCapture));
}

#[test]
fn ratio_does_not_assume_8mhz_or_impose_a_performance_threshold() {
    let (mut s, w) = samples();
    for (i, v) in s.iter_mut().enumerate() { v.ccr = (i as u32 + 1) * 2000; }
    assert_eq!(validate(&s, w).unwrap().counter_ticks, 30_000);
}
