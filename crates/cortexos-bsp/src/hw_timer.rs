use crate::pac::{self, interrupt};
#[cfg(not(feature = "f303"))]
use core::cell::RefCell;

#[cfg(not(feature = "f303"))]
use cortex_m::interrupt::Mutex;
#[cfg(not(feature = "f303"))]
use cortexos_arch_cm::critical::free;

#[cfg(not(feature = "f303"))]
use crate::device::timer::{HalTimerHz, HardwareTimer, TimerMode};

pub type HwTimerCallback = fn();

#[cfg(not(feature = "mpu-bench"))]
struct Tim2State {
    timer: HalTimerHz<pac::TIM2>,
    callback: HwTimerCallback,
}

#[cfg(not(feature = "mpu-bench"))]
static TIM2_STATE: Mutex<RefCell<Option<Tim2State>>> = Mutex::new(RefCell::new(None));
#[cfg(not(feature = "f303"))]
static TIM3_STATE: Mutex<RefCell<Option<Tim3State>>> = Mutex::new(RefCell::new(None));

#[cfg(not(feature = "f303"))]
struct Tim3State {
    timer: HalTimerHz<pac::TIM3>,
    callback: HwTimerCallback,
}

#[cfg(not(feature = "mpu-bench"))]
pub fn init_tim2(
    tim2: pac::TIM2,
    rcc: &mut stm32f4xx_hal::rcc::Rcc,
    freq_hz: u32,
    mode: TimerMode,
    callback: HwTimerCallback,
) {
    let mut timer = HalTimerHz::new(tim2, rcc);
    timer.configure(freq_hz, mode);
    timer.listen_update();
    timer.start();

    free(|cs| {
        *TIM2_STATE.borrow(cs).borrow_mut() = Some(Tim2State { timer, callback });
    });

    unsafe {
        cortex_m::peripheral::NVIC::unmask(pac::Interrupt::TIM2);
    }
}

#[cfg(not(feature = "f303"))]
pub fn init_tim3(
    tim3: pac::TIM3,
    rcc: &mut stm32f4xx_hal::rcc::Rcc,
    freq_hz: u32,
    mode: TimerMode,
    callback: HwTimerCallback,
) {
    let mut timer = HalTimerHz::new(tim3, rcc);
    timer.configure(freq_hz, mode);
    timer.listen_update();
    timer.start();

    free(|cs| {
        *TIM3_STATE.borrow(cs).borrow_mut() = Some(Tim3State { timer, callback });
    });

    unsafe {
        cortex_m::peripheral::NVIC::unmask(pac::Interrupt::TIM3);
    }
}

#[interrupt]
fn TIM2() {
    #[cfg(feature = "mpu-bench")]
    {
        fast::dispatch();
    }
    #[cfg(not(feature = "mpu-bench"))]
    free(|cs| {
        if let Some(state) = TIM2_STATE.borrow(cs).borrow_mut().as_mut() {
            if state.timer.wait().is_ok() {
                (state.callback)();
            }
        }
    });
}

#[cfg(not(feature = "f303"))]
#[interrupt]
fn TIM3() {
    free(|cs| {
        if let Some(state) = TIM3_STATE.borrow(cs).borrow_mut().as_mut() {
            if state.timer.wait().is_ok() {
                (state.callback)();
            }
        }
    });
}

#[cfg(feature = "mpu-bench")]
pub use fast::set_tim2_fast_handler;

#[cfg(feature = "mpu-bench")]
mod fast {
    use core::sync::atomic::{AtomicPtr, Ordering};

    fn unregistered() {
        panic!("missing TIM2 fast handler")
    }
    static HANDLER: AtomicPtr<()> = AtomicPtr::new(unregistered as *mut ());

    /// Install the ISR before enabling the timer. No lock on the interrupt path.
    pub fn set_tim2_fast_handler(handler: fn()) {
        HANDLER.store(handler as *mut (), Ordering::Release);
    }

    #[inline(always)]
    pub(super) fn dispatch() {
        // Only fn() pointers are stored, including the initial fail-fast handler.
        let f: fn() = unsafe { core::mem::transmute(HANDLER.load(Ordering::Acquire)) };
        f();
    }
}

#[cfg(feature = "mpu-bench")]
pub(crate) fn free_running(
    timer: pac::TIM2,
    dcb: &mut cortex_m::peripheral::DCB,
    dwt: &mut cortex_m::peripheral::DWT,
) {
    dcb.enable_trace();
    dwt.enable_cycle_counter();
    let rcc = unsafe { &*pac::RCC::ptr() };
    #[cfg(feature = "f303")]
    {
        rcc.apb1enr.modify(|_, w| w.tim2en().set_bit());
        rcc.apb1enr.read();
        rcc.apb1rstr.modify(|_, w| w.tim2rst().set_bit());
        rcc.apb1rstr.modify(|_, w| w.tim2rst().clear_bit());
        timer.psc.reset();
        timer.arr.write(|w| w.bits(u32::MAX));
        timer.egr.write(|w| w.ug().set_bit());
        timer.sr.reset();
        timer.cr1.write(|w| w.cen().set_bit());
        unsafe { cortex_m::peripheral::NVIC::unmask(pac::Interrupt::TIM2) };
    }
    #[cfg(not(feature = "f303"))]
    unsafe {
        rcc.apb1enr().modify(|r, w| w.bits(r.bits() | 1));
        let _ = rcc.apb1enr().read();
        rcc.apb1lpenr().modify(|r, w| w.bits(r.bits() | 1));
        rcc.apb1rstr().modify(|r, w| w.bits(r.bits() | 1));
        rcc.apb1rstr().modify(|r, w| w.bits(r.bits() & !1));
        timer.cr1().write(|w| w.bits(0));
        timer.cr2().write(|w| w.bits(0));
        timer.smcr().write(|w| w.bits(0));
        timer.dier().write(|w| w.bits(0));
        timer.ccer().write(|w| w.bits(0));
        timer.psc().write(|w| w.bits(0)); // Count at the APB1 timer clock.
        timer.arr().write(|w| w.bits(u32::MAX));
        timer.egr().write(|w| w.bits(1));
        timer.sr().write(|w| w.bits(0));
        timer.cnt().write(|w| w.bits(0));
        timer.ccr1().write(|w| w.bits(0));
        timer.ccr2().write(|w| w.bits(0));
        timer.ccr3().write(|w| w.bits(0));
        timer.ccr4().write(|w| w.bits(0));
        timer.cr1().write(|w| w.bits(1));
        cortex_m::peripheral::NVIC::unmask(pac::Interrupt::TIM2);
    }
}
