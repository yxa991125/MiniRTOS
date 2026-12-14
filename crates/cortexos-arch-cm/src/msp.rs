//! Privileged, bounded MSP observations; never a user-memory service.
use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, Ordering};
use cortex_m::interrupt::Mutex;
use crate::critical::free;
pub use cortexos_types::msp_state::Error;
use cortexos_types::msp_state::{COOKIE, Layout, SENTINEL};
use cortexos_types::slot::Slot;
use cortexos_types::stack_sample::{self, ReadWords, Sample};

unsafe extern "C" {
    static _stack_start: u8;
    static _stack_end: u8;
    static __cortexos_msp_size: u8;
    static __cortexos_msp_paint_cookie: u32;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Observation {
    pub total_words: u32,
    pub free_low_words: u32,
    pub cursor: u32,
    pub tick: u32,
    pub passes: u32,
    pub positions: u32,
    pub flags: u32,
    pub observer_boundary: bool,
}
impl Observation {
    pub fn valid(self) -> bool { self.flags & stack_sample::VALID != 0 }
}
struct State {
    sample: Sample,
    last: Slot<Observation>,
    observer_boundary: bool,
}
static STATE: Mutex<RefCell<State>> = Mutex::new(RefCell::new(State {
    sample: Sample::new(), last: Slot::Empty, observer_boundary: false,
}));
// Establish the initial watermark and confirm it at full tick rate. Thereafter
// the painted stack retains peaks between samples, even across tick wrap.
static WARM: AtomicBool = AtomicBool::new(false);
const SAMPLE_STRIDE: u32 = 8;

fn check_context() -> Result<(), Error> {
    let (exception, control): (u32, u32);
    unsafe {
        core::arch::asm!("mrs {0}, ipsr", "mrs {1}, control", out(reg) exception, out(reg) control, options(nostack, nomem));
    }
    if exception == 0 && control & 1 != 0 { Err(Error::WrongContext) } else { Ok(()) }
}
fn layout() -> Result<Layout, Error> {
    let layout = Layout::new(core::ptr::addr_of!(_stack_end) as usize,
        core::ptr::addr_of!(_stack_start) as usize,
        core::ptr::addr_of!(__cortexos_msp_size) as usize)?;
    let cookie = unsafe { core::ptr::addr_of!(__cortexos_msp_paint_cookie).read_volatile() };
    if cookie != COOKIE { return Err(Error::NotPainted); }
    if !layout.contains_sp(cortex_m::register::msp::read() as usize) { return Err(Error::InvalidStack); }
    Ok(layout)
}
struct Reader {
    layout: Layout,
    clipped: bool,
}
impl ReadWords for Reader {
    fn len(&self) -> usize { self.layout.words() }
    fn word(&mut self, index: usize) -> u32 {
        let address = self.layout.word_address(index).expect("MSP sample index");
        let (value, sp, loaded): (u32, u32, u32);
        // The comparison and load cannot be separated by a compiler stack
        // allocation. Normal IRQs are masked; fatal/NMI handlers never return.
        unsafe {
            core::arch::asm!(
                "mrs {sp}, msp", "cmp {address}, {sp}", "bhs 2f",
                "ldr {value}, [{address}]", "movs {loaded}, #1", "b 3f",
                "2:", "movs {value}, #0", "movs {loaded}, #0", "3:",
                sp = out(reg) sp, value = out(reg) value, loaded = out(reg) loaded,
                address = in(reg) address, options(nostack, readonly),
            );
        }
        let _ = sp;
        self.clipped |= loaded == 0;
        value
    }
}

#[inline(never)]
pub fn step(now: u32) -> Result<(), Error> {
    check_context()?;
    let layout = layout()?;
    free(|cs| {
        let mut state = STATE.borrow(cs).try_borrow_mut().map_err(|_| Error::Busy)?;
        let mut reader = Reader { layout, clipped: false };
        let result = state.sample.step(&mut reader, SENTINEL, now).ok_or(Error::InvalidLayout)?;
        state.observer_boundary |= reader.clipped;
        state.last = Slot::Occupied(Observation { total_words: result.total, free_low_words: result.free,
            cursor: result.cursor, tick: result.tick, passes: result.passes, positions: result.words_read,
            flags: result.flags, observer_boundary: state.observer_boundary });
        if result.complete() && result.passes >= 2 {
            WARM.store(true, Ordering::Relaxed);
        }
        Ok(())
    })
}
pub fn snapshot() -> Result<Option<Observation>, Error> {
    check_context()?;
    free(|cs| STATE.borrow(cs).try_borrow().map(|s| s.last.get()).map_err(|_| Error::Busy))
}
#[inline]
pub fn on_tick(now: u32) {
    if !WARM.load(Ordering::Relaxed) || now % SAMPLE_STRIDE == 0 {
        // Sampling is best effort: a rejected observation leaves the last
        // valid watermark intact, and the next scheduled step retries.
        if step(now).is_err() {
            WARM.store(false, Ordering::Relaxed);
        }
    }
}
