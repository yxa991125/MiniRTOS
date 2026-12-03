//! Configuration and bounded polling only; does not execute PAC/DWT or WFI.
#![allow(dead_code)]
#[path = "../../src/bsp/f411_timing_config.rs"]
mod config;
use config::*;

fn clocks() -> Clocks {
    Clocks { cr: (1 << 0) | (1 << 1) | (1 << 24) | (1 << 25),
        pllcfgr: 16 | (336 << 6) | (1 << 16), cfgr: 10 | (4 << 10), dckcfgr: 0 }
}
fn normal() -> Plan { plan(clocks(), 84_000_000).unwrap() }
fn timer() -> TimerReadback {
    TimerReadback { clock_enable: 1, sleep_enable: 1, cr1: 1,
        prescaler: 83, auto_reload: u32::MAX, ..TimerReadback::default() }
}

#[test]
fn normal_pll_and_apb_div2_produce_one_mhz_not_pclk_frequency() {
    assert_eq!(normal(), Plan { cpu_hz: 84_000_000, timer_hz: 84_000_000, prescaler: 83 });
    assert_eq!(normal().timer_hz / (normal().prescaler + 1), 1_000_000);
}
#[test]
fn all_apb_encodings_are_derived_or_explicitly_rejected() {
    for bits in 0..8 {
        let mut r = clocks(); r.cfgr = 10 | (bits << 10);
        let expected = match bits {
            0..=3 => Err(Error::Frequency), // APB1 would exceed 50 MHz.
            4 => Ok(Plan { cpu_hz: 84_000_000, timer_hz: 84_000_000, prescaler: 83 }),
            5 => Ok(Plan { cpu_hz: 84_000_000, timer_hz: 42_000_000, prescaler: 41 }),
            6 => Ok(Plan { cpu_hz: 84_000_000, timer_hz: 21_000_000, prescaler: 20 }),
            _ => Err(Error::TimerPrescaler), // 10.5 MHz cannot divide to 1 MHz.
        };
        assert_eq!(plan(r, 84_000_000), expected, "PPRE1 {bits}");
    }
}
#[test]
fn timpre_one_is_not_guessed_from_another_part_or_pac_comment() {
    let mut r = clocks(); r.dckcfgr = 1 << 24;
    assert_eq!(plan(r, 84_000_000), Err(Error::ClockSource));
}
#[test]
fn pending_source_switch_and_wrong_current_source_are_rejected() {
    for bits in 0..16 {
        let mut r = clocks(); r.cfgr = (r.cfgr & !15) | bits;
        assert_eq!(plan(r, 84_000_000).is_ok(), bits == 10, "SW/SWS {bits}");
    }
}
#[test]
fn each_hsi_or_pll_not_ready_or_disabled_bit_is_rejected() {
    for bit in [0, 1, 24, 25] {
        let mut r = clocks(); r.cr &= !(1 << bit);
        assert_eq!(plan(r, 84_000_000), Err(Error::ClockSource));
    }
}
#[test]
fn hse_and_any_ahb_divider_are_not_silently_interpreted_as_cpu_clock() {
    let mut r = clocks(); r.pllcfgr |= 1 << 22;
    assert_eq!(plan(r, 84_000_000), Err(Error::ClockSource));
    for bits in 1..16 {
        let mut r = clocks(); r.cfgr |= bits << 4;
        assert_eq!(plan(r, 84_000_000), Err(Error::ClockSource));
    }
}
#[test]
fn hal_frequency_disagreement_and_unfrozen_core_frequency_fail() {
    for hz in [0, 42_000_000, 83_999_999, 100_000_000, u32::MAX] {
        assert_eq!(plan(clocks(), hz), Err(Error::Frequency));
    }
    let mut r = clocks(); r.pllcfgr = 16 | (400 << 6) | (1 << 16);
    assert_eq!(plan(r, 100_000_000), Err(Error::Frequency));
}
#[test]
fn pll_invalid_divisors_and_vco_limits_fail_without_divide_by_zero() {
    for m in [0, 1, 2, 7, 17, 63] {
        let mut r = clocks(); r.pllcfgr = (r.pllcfgr & !63) | m;
        assert!(plan(r, 84_000_000).is_err(), "M {m}");
    }
    for n in [0, 49, 50, 99, 433, 511] {
        let mut r = clocks(); r.pllcfgr = (r.pllcfgr & !(511 << 6)) | n << 6;
        assert_eq!(plan(r, 84_000_000), Err(Error::Pll), "N {n}");
    }
}
#[test]
fn pll_non_integer_frequency_is_not_rounded_to_a_valid_plan() {
    let mut r = clocks(); r.pllcfgr = 15 | (337 << 6) | (1 << 16);
    assert_eq!(plan(r, 84_000_000), Err(Error::Pll));
}
#[test]
fn all_four_pllp_encodings_are_accounted_for() {
    for bits in 0..4 {
        let mut r = clocks(); r.pllcfgr = (r.pllcfgr & !(3 << 16)) | bits << 16;
        assert_eq!(plan(r, 84_000_000).is_ok(), bits == 1);
    }
}
#[test]
fn timer_readback_requires_running_upcounter_no_outputs_irq_or_dma() {
    validate_timer(normal(), timer()).unwrap();
    for bit in 1..16 {
        let mut r = timer(); r.cr1 |= 1 << bit;
        assert_eq!(validate_timer(normal(), r), Err(Error::TimerReadback));
    }
    let mut r = timer(); r.cr1 = 0;
    assert_eq!(validate_timer(normal(), r), Err(Error::TimerReadback));
    for bit in 0..16 {
        for which in 0..4 {
            let mut r = timer();
            match which { 0 => r.cr2 = 1 << bit, 1 => r.smcr = 1 << bit,
                2 => r.dier = 1 << bit, _ => r.ccer = 1 << bit }
            assert_eq!(validate_timer(normal(), r), Err(Error::TimerReadback));
        }
    }
}
#[test]
fn timer_must_be_clocked_through_sleep_and_out_of_reset() {
    let mut r = timer(); r.clock_enable = 0;
    assert_eq!(validate_timer(normal(), r), Err(Error::TimerReadback));
    let mut r = timer(); r.sleep_enable = 0;
    assert_eq!(validate_timer(normal(), r), Err(Error::TimerReadback));
    let mut r = timer(); r.reset = 1;
    assert_eq!(validate_timer(normal(), r), Err(Error::TimerReadback));
    let mut r = timer(); r.clock_enable = u32::MAX; r.sleep_enable = u32::MAX; r.reset = !1;
    validate_timer(normal(), r).unwrap(); // Unrelated peripheral bits are not owned.
}
#[test]
fn prescaler_and_full_32_bit_auto_reload_are_read_back_exactly() {
    for psc in [0, 41, 82, 84, 65_535, u32::MAX] {
        let mut r = timer(); r.prescaler = psc;
        assert_eq!(validate_timer(normal(), r), Err(Error::TimerReadback));
    }
    for arr in [0, 65_535, u32::MAX - 1] {
        let mut r = timer(); r.auto_reload = arr;
        assert_eq!(validate_timer(normal(), r), Err(Error::TimerReadback));
    }
}
#[test]
fn bounded_startup_progress_stops_at_first_change() {
    let values = [5, 5, 5, 6]; let mut reads = 0;
    assert_eq!(wait_for_progress(|| { let v = values[reads]; reads += 1; v }, 100), Ok(1));
    assert_eq!(reads, 4);
}
#[test]
fn stopped_counter_exhausts_only_the_fixed_read_budget() {
    let mut reads = 0;
    assert_eq!(wait_for_progress(|| { reads += 1; 19 }, 32), Err(Error::CounterStopped));
    assert_eq!(reads, 33);
}
#[test]
fn zero_budget_never_spins_or_fakes_progress() {
    let mut reads = 0;
    assert_eq!(wait_for_progress(|| { reads += 1; 0 }, 0), Err(Error::CounterStopped));
    assert_eq!(reads, 1);
}
#[test]
fn startup_progress_accepts_one_counter_wrap_but_is_not_a_long_interval_clock() {
    let mut first = true;
    assert_eq!(wait_for_progress(|| { if first { first = false; u32::MAX } else { 0 } }, 1), Ok(1));
}
