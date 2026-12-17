// Test devices only; CPU protection, health policy and monitor remain production.
use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};
#[derive(Default)]
struct State {
    led: bool,
    pwm: u8,
    led_calls: u32,
    pwm_calls: u32,
    starts: u32,
    feeds: u32,
    watchdog_ready: bool,
    start_attempts: u32,
    led_ready: bool,
    pwm_ready: bool,
}
static STATE: Mutex<RefCell<State>> = Mutex::new(RefCell::new(State {
    led: false,
    pwm: 0,
    led_calls: 0,
    pwm_calls: 0,
    starts: 0,
    feeds: 0,
    watchdog_ready: true,
    start_attempts: 0,
    led_ready: true,
    pwm_ready: true,
}));
pub mod controls {
    use super::*;
    pub fn led_available() -> bool {
        free(|cs| STATE.borrow(cs).borrow().led_ready)
    }
    pub fn pwm_available() -> bool {
        free(|cs| STATE.borrow(cs).borrow().pwm_ready)
    }
    pub fn set_led(on: bool) -> bool {
        free(|cs| {
            let mut s = STATE.borrow(cs).borrow_mut();
            if !s.led_ready { return false; }
            s.led = on;
            s.led_calls += 1;
            true
        })
    }
    pub fn toggle_led() -> bool {
        free(|cs| {
            let mut s = STATE.borrow(cs).borrow_mut();
            if !s.led_ready { return false; }
            s.led = !s.led;
            s.led_calls += 1;
            true
        })
    }
    pub fn set_pwm_percent(p: u8) -> bool {
        free(|cs| {
            let mut s = STATE.borrow(cs).borrow_mut();
            if !s.pwm_ready { return false; }
            assert!(p <= 100);
            s.pwm = p;
            s.pwm_calls += 1;
            true
        })
    }
}
pub mod watchdog {
    use super::*;
    #[inline(never)]
    fn assert_stacks_primed() {
        use crate::task::scheduler;
        let scans = scheduler::probe_full_stack_scans();
        for pid in 0..scheduler::MAX_TASKS {
            if scheduler::task_privilege(pid).is_some() {
                let cached = scheduler::task_diagnostics_cached(pid)
                    .expect("stack samples must be primed before watchdog start");
                assert!(cached.stack_size_words > 0);
                assert!(cached.stack_free_low_water_words <= cached.stack_size_words);
            }
        }
        assert_eq!(scheduler::probe_full_stack_scans(), scans);
    }
    pub mod kernel {
        use super::*;
        pub fn ready() -> bool {
            free(|cs| STATE.borrow(cs).borrow().watchdog_ready)
        }
    }
    pub fn start(ms: u32) -> bool {
        assert_eq!(ms, 1500);
        assert_stacks_primed();
        free(|cs| {
            let mut state = STATE.borrow(cs).borrow_mut();
            state.start_attempts += 1;
            if !state.watchdog_ready { return false; }
            state.starts += 1;
            true
        })
    }
    pub fn feed() -> bool {
        free(|cs| STATE.borrow(cs).borrow_mut().feeds += 1);
        true
    }
}
#[cfg(any(cortexos_case = "boot-rollback", feature="reference-preflight"))]
pub fn set_watchdog_ready(ready: bool) {
    assert!(crate::task::scheduler::current_pid().is_none());
    free(|cs| {
        let mut state = STATE.borrow(cs).borrow_mut();
        assert_eq!(state.starts, 0);
        state.watchdog_ready = ready;
    });
}
#[cfg(any(cortexos_case = "boot-rollback", cortexos_case = "protected-startup"))]
pub fn set_controls_ready(led: bool, pwm: bool) {
    assert!(crate::task::scheduler::current_pid().is_none());
    free(|cs| {
        let mut state = STATE.borrow(cs).borrow_mut();
        assert_eq!(state.start_attempts, 0);
        state.led_ready = led;
        state.pwm_ready = pwm;
    });
}
#[cfg(any(cortexos_case = "boot-rollback", cortexos_case = "protected-startup", feature="reference-preflight", feature="p4-parse-remote"))]
pub fn watchdog_start_attempts() -> u32 {
    free(|cs| STATE.borrow(cs).borrow().start_attempts)
}
pub fn verified() -> bool {
    free(|cs| {
        let s = STATE.borrow(cs).borrow();
        crate::task::scheduler::probe_full_stack_scans() == 2
            && !s.led
            && s.pwm == 100
            && s.led_calls == 3
            && s.pwm_calls == 2
            && s.starts == 1
            && s.feeds == 2
    })
}
pub fn worker_verified()->bool {
    free(|cs| {
        let s=STATE.borrow(cs).borrow();
        crate::task::scheduler::probe_full_stack_scans()==0 && s.starts==1 && s.feeds>10 && s.led_calls==0 && s.pwm_calls==0
    })
}
pub fn worker_stats()->(u32,u32,u32) {
    free(|cs|{
        let s=STATE.borrow(cs).borrow();
        (s.starts,s.feeds,crate::task::scheduler::probe_full_stack_scans())
    })
}
pub fn app_stats()->(u32,u32,u8,u32,u32) {free(|cs|{let s=STATE.borrow(cs).borrow();(s.led_calls,s.pwm_calls,s.pwm,s.starts,s.feeds)})}
#[cfg(cortexos_case="normal-abi")]
pub fn normal_led()->bool{free(|cs|STATE.borrow(cs).borrow().led)}
