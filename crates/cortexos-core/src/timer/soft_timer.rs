use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::task::critical::free;
use cortex_m::interrupt::Mutex;

use super::systick;

pub use cortexos_types::config::SOFT_TIMER_SLOTS as MAX_TIMERS;
pub const MAX_PENDING: usize = MAX_TIMERS;

pub type TimerCallback = fn(usize);

#[derive(Clone, Copy)]
struct SoftTimer {
    expire_tick: u32,
    period_ticks: u32,
    // A null callback marks a free slot, independently of tick wraparound.
    callback: Option<TimerCallback>,
    arg: usize,
    periodic: bool,
}

impl SoftTimer {
    const EMPTY: Self = Self {
        expire_tick: 0,
        period_ticks: 0,
        callback: None,
        arg: 0,
        periodic: false,
    };
}

static TIMERS: Mutex<RefCell<[SoftTimer; MAX_TIMERS]>> =
    Mutex::new(RefCell::new([SoftTimer::EMPTY; MAX_TIMERS]));
static PENDING: Mutex<RefCell<PendingQueue>> = Mutex::new(RefCell::new(PendingQueue::new()));
static PENDING_READY: AtomicBool = AtomicBool::new(false);
// All writers hold the timer mask. A full pending queue leaves a due timer active.
static ACTIVE_COUNT: AtomicUsize = AtomicUsize::new(0);

pub fn init() {
    free(|cs| {
        let mut timers = TIMERS.borrow(cs).borrow_mut();
        for slot in timers.iter_mut() {
            slot.callback = None;
        }
        PENDING.borrow(cs).borrow_mut().clear();
        ACTIVE_COUNT.store(0, Ordering::Release);
        PENDING_READY.store(false, Ordering::Release);
    });
}

pub fn start_oneshot(delay_ms: u32, callback: TimerCallback, arg: usize) -> Option<usize> {
    start_internal(delay_ms, 0, false, callback, arg)
}

pub fn start_periodic(period_ms: u32, callback: TimerCallback, arg: usize) -> Option<usize> {
    if period_ms == 0 {
        return None;
    }
    start_internal(period_ms, period_ms, true, callback, arg)
}

pub fn cancel(handle: usize) -> bool {
    free(|cs| {
        let mut timers = TIMERS.borrow(cs).borrow_mut();
        if handle >= timers.len() {
            return false;
        }
        if timers[handle].callback.take().is_none() {
            return false;
        }
        ACTIVE_COUNT.store(ACTIVE_COUNT.load(Ordering::Relaxed) - 1, Ordering::Release);
        true
    })
}

pub fn on_tick(now_tick: u32) {
    if ACTIVE_COUNT.load(Ordering::Acquire) == 0 {
        return;
    }
    tick_active(now_tick);
}

#[inline(never)]
fn tick_active(now_tick: u32) {
    free(|cs| {
        let mut timers = TIMERS.borrow(cs).borrow_mut();
        let mut pending = PENDING.borrow(cs).borrow_mut();
        let mut retired = 0;
        for timer in timers.iter_mut() {
            let Some(callback) = timer.callback else {
                continue;
            };

            if time_after_eq(now_tick, timer.expire_tick) {
                let enqueued = pending.push((callback, timer.arg));

                if enqueued {
                    if timer.periodic {
                        timer.expire_tick = timer.expire_tick.wrapping_add(timer.period_ticks);
                    } else {
                        timer.callback = None;
                        retired += 1;
                    }
                }
            }
        }
        if retired != 0 {
            ACTIVE_COUNT.store(
                ACTIVE_COUNT.load(Ordering::Relaxed) - retired,
                Ordering::Release,
            );
        }
        if pending.len != 0 {
            PENDING_READY.store(true, Ordering::Release);
        }
    });
}

pub fn dispatch() {
    // Queue changes and this hint are published together under the same mask.
    if !PENDING_READY.load(Ordering::Acquire) {
        return;
    }
    dispatch_ready();
}

#[inline(never)]
fn dispatch_ready() {
    loop {
        let next = free(|cs| {
            let mut pending = PENDING.borrow(cs).borrow_mut();
            let next = pending.pop();
            if pending.len == 0 {
                PENDING_READY.store(false, Ordering::Release);
            }
            next
        });
        let Some((callback, arg)) = next else {
            break;
        };
        callback(arg);
    }
}

fn start_internal(
    first_ms: u32,
    period_ms: u32,
    periodic: bool,
    callback: TimerCallback,
    arg: usize,
) -> Option<usize> {
    let now = systick::now();
    let first_ticks = systick::ms_to_ticks(first_ms);
    let period_ticks = systick::ms_to_ticks(period_ms);

    let timer = SoftTimer {
        expire_tick: now.wrapping_add(first_ticks),
        period_ticks,
        callback: Some(callback),
        arg,
        periodic,
    };

    free(|cs| {
        let mut timers = TIMERS.borrow(cs).borrow_mut();
        if let Some((index, slot)) = timers
            .iter_mut()
            .enumerate()
            .find(|(_, slot)| slot.callback.is_none())
        {
            *slot = timer;
            ACTIVE_COUNT.store(ACTIVE_COUNT.load(Ordering::Relaxed) + 1, Ordering::Release);
            Some(index)
        } else {
            None
        }
    })
}

#[inline]
fn time_after_eq(now: u32, target: u32) -> bool {
    now.wrapping_sub(target) < 0x8000_0000
}

struct PendingQueue {
    buf: [Option<(TimerCallback, usize)>; MAX_PENDING],
    head: usize,
    tail: usize,
    len: usize,
}

impl PendingQueue {
    const fn new() -> Self {
        Self {
            buf: [const { None }; MAX_PENDING],
            head: 0,
            tail: 0,
            len: 0,
        }
    }

    fn clear(&mut self) {
        self.head = 0;
        self.tail = 0;
        self.len = 0;
    }

    fn push(&mut self, item: (TimerCallback, usize)) -> bool {
        if self.len >= MAX_PENDING {
            return false;
        }
        self.buf[self.tail] = Some(item);
        self.tail = (self.tail + 1) % MAX_PENDING;
        self.len += 1;
        true
    }

    fn pop(&mut self) -> Option<(TimerCallback, usize)> {
        if self.len == 0 {
            return None;
        }
        let item = self.buf[self.head].take();
        self.head = (self.head + 1) % MAX_PENDING;
        self.len -= 1;
        item
    }
}
