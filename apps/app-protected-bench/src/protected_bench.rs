//! Lightweight STM32 protected-MPU microbenchmark (Phase 1 Step 1.3: C0 + M1..M5).
//! Uses free-running TIM2 (1:1 or 1:2 CPU cycles), mapped Priv-RW / Unpriv-RO.

use core::fmt::Write;
use core::sync::atomic::{AtomicU32, Ordering};

use cortex_m::peripheral::DWT;

use app_protected_ref::{
    kernel::{
        self, BENCH_DOMAINS, BootError, BootImage, ChannelSpec, Handle, ImageError, RpcSpec,
        ServiceObjectKind as Kind, ServiceOperation as Op, ServicePolicyBuilder,
        ServicePolicyError, StaticTask, TaskPrivilege, UartPort, UartSpec, Wait,
    },
    output::Record,
};

#[cfg(all(feature = "hybrid-m6", feature = "trace-counters"))]
compile_error!("hybrid-m6 uses slots 8/9; disable trace-counters");

// m6-peer-low-prio also enables hybrid-m6.
#[cfg(all(feature = "m6-local-only", feature = "hybrid-m6"))]
compile_error!("m6-local-only cannot be combined with hybrid-m6 or m6-peer-low-prio");
#[cfg(all(feature = "route-a-bench-l", feature = "hybrid-m6"))]
compile_error!("hybrid-m6 needs the larger route-a-bench-h pool");

#[cfg(any(feature = "hybrid-m6", feature = "m6-local-only"))]
#[path = "m6_hybrid.rs"]
mod m6;

const PEER_PRIO: u8 = if cfg!(feature = "m6-peer-low-prio") { 3 } else { 1 };
const SAMPLES: usize = 500;
const WARMUP: usize = 16;
const TIM2_BASE: usize = cortexos_bsp::BENCH_TIMER_REGION.start;
const TIM2_DIER_ADDR: usize = TIM2_BASE + 0x0C;
const TIM2_SR_ADDR: usize = TIM2_BASE + 0x10;
const TIM2_CNT_ADDR: usize = TIM2_BASE + 0x24;
const TIM2_CCR1_ADDR: usize = TIM2_BASE + 0x34;
const TIM2_CCR2_ADDR: usize = TIM2_BASE + 0x38;
const TIM2_CCR3_ADDR: usize = TIM2_BASE + 0x3C;
const TIM2_CCR4_ADDR: usize = TIM2_BASE + 0x40;
const TIM2_PERIOD_TICKS: u32 = cortexos_bsp::BENCH_TIM2_PERIOD_TICKS;
const M4_TARGET_SEQS: u32 = (WARMUP + SAMPLES) as u32;

const CLOCK: Handle = Handle::from_raw(0xC001_0700);
const APP: Handle = Handle::from_raw(0xC001_0301);
const SIG_TO_PEER: Handle = Handle::from_raw(0xC001_0102);
const SIG_IRQ: Handle = Handle::from_raw(0xC001_0103);
const SIG_IRQ_SLOT: usize = 3;
const Q_COPY: Handle = Handle::from_raw(0xC001_0204);
const Q_META: Handle = Handle::from_raw(0xC001_0205);
const RPC_REQ: Handle = Handle::from_raw(0xC001_0206);
const RPC_REP: Handle = Handle::from_raw(0xC001_0207);
#[cfg(feature = "trace-counters")]
const HEALTH: Handle = Handle::from_raw(0xC001_0508);

const CHANNELS: &[ChannelSpec] = &[
    ChannelSpec { slot: 4, depth: 4, max_payload: 512 },
    ChannelSpec { slot: 5, depth: 4, max_payload: 64 },
    ChannelSpec { slot: 6, depth: 2, max_payload: 96 },
    ChannelSpec { slot: 7, depth: 1, max_payload: 96 },
    #[cfg(feature = "hybrid-m6")]
    ChannelSpec { slot: 8, depth: 2, max_payload: 192 },
    #[cfg(feature = "hybrid-m6")]
    ChannelSpec { slot: 9, depth: 1, max_payload: 16 },
];
const UARTS: [UartSpec; 1] = [UartSpec { slot: 1, port: UartPort::App }];

static TIM2_M4_SEQ: AtomicU32 = AtomicU32::new(0);
#[cfg(any(feature = "hybrid-m6", feature = "m6-local-only"))]
static M6_IRQ_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(any(feature = "hybrid-m6", feature = "m6-local-only"))]
static M6_MODE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(any(feature = "hybrid-m6", feature = "m6-local-only"))]
const M6_IRQ_LIMIT: u32 = 1500;
static CPU_HZ: AtomicU32 =
    AtomicU32::new(TIM2_PERIOD_TICKS * 1_000 * cortexos_bsp::CPU_CYCLES_PER_TIM2_TICK);

// Keep the wire unit "cy" in CPU cycles. Unprivileged tasks cannot read
// the clock globals; both clock plans have an exact compile-time ratio.
#[inline(always)]
fn elapsed_cycles(end: u32, start: u32) -> u32 {
    end.wrapping_sub(start).wrapping_mul(cortexos_bsp::CPU_CYCLES_PER_TIM2_TICK)
}

#[inline(always)]
fn tim2_read(addr: usize) -> u32 {
    unsafe { (addr as *const u32).read_volatile() }
}

#[inline(always)]
fn tim2_cnt() -> u32 {
    tim2_read(TIM2_CNT_ADDR)
}

#[derive(Clone, Copy)]
struct StreamStats {
    min: u32,
    max: u32,
    sum: u64,
    count: u32,
}

impl StreamStats {
    const fn new() -> Self {
        Self { min: u32::MAX, max: 0, sum: 0, count: 0 }
    }
    fn push(&mut self, v: u32) {
        if v < self.min { self.min = v; }
        if v > self.max { self.max = v; }
        self.sum += u64::from(v);
        self.count += 1;
    }
    fn avg(&self) -> u32 {
        if self.count == 0 { 0 } else { (self.sum / u64::from(self.count)) as u32 }
    }
    fn min_val(&self) -> u32 {
        if self.count == 0 { 0 } else { self.min }
    }
}

fn sort_samples<T: Ord + Copy>(buf: &mut [T]) {
    let mut i = 1;
    while i < buf.len() {
        let key = buf[i];
        let mut j = i;
        while j > 0 && buf[j - 1] > key {
            buf[j] = buf[j - 1];
            j -= 1;
        }
        buf[j] = key;
        i += 1;
    }
}

fn percentiles(buf: &mut [u32]) -> (u32, u32, u32, u32, u32) {
    assert!(!buf.is_empty());
    let mut sum = 0u64;
    for &v in buf.iter() {
        sum += u64::from(v);
    }
    sort_samples(buf);
    let n = buf.len();
    let avg = (sum / n as u64) as u32;
    let p50 = buf[n / 2];
    let p95 = buf[(n * 95) / 100];
    (buf[0], avg, p50, p95, buf[n - 1])
}

static TIM2_HZ: AtomicU32 = AtomicU32::new(TIM2_PERIOD_TICKS * 1_000);

pub(crate) fn set_clocks(cpu_hz: u32, tim2_hz: u32) {
    assert_eq!(tim2_hz, TIM2_PERIOD_TICKS * 1_000);
    assert_eq!(cpu_hz, tim2_hz * cortexos_bsp::CPU_CYCLES_PER_TIM2_TICK);
    CPU_HZ.store(cpu_hz, Ordering::Relaxed);
    TIM2_HZ.store(tim2_hz, Ordering::Relaxed);
}

pub(crate) fn on_tim2_irq() {
    let t_isr_entry = tim2_cnt();
    let sr = tim2_read(TIM2_SR_ADDR);
    #[cfg(any(feature = "hybrid-m6", feature = "m6-local-only"))]
    if M6_MODE.load(Ordering::Relaxed) {
        // Tasks have only a read-only TIM2 mapping. CC2 opens a bounded
        // interference window; mirror its actual CC1 count in unused CCR3.
        unsafe {
            if tim2_read(TIM2_DIER_ADDR) == 1 << 2 {
                if sr & (1 << 2) == 0 {
                    return;
                }
                (TIM2_CCR1_ADDR as *mut u32).write_volatile(t_isr_entry.wrapping_add(TIM2_PERIOD_TICKS));
                (TIM2_SR_ADDR as *mut u32).write_volatile(0);
                (TIM2_DIER_ADDR as *mut u32).write_volatile(1 << 1);
            } else if sr & (1 << 1) != 0 {
                (TIM2_SR_ADDR as *mut u32).write_volatile(!(1 << 1));
                let count = M6_IRQ_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
                (TIM2_CCR3_ADDR as *mut u32).write_volatile(count);
                let next = tim2_read(TIM2_CCR1_ADDR).wrapping_add(TIM2_PERIOD_TICKS);
                (TIM2_CCR1_ADDR as *mut u32).write_volatile(next);
                if count == M6_IRQ_LIMIT {
                    (TIM2_DIER_ADDR as *mut u32).write_volatile(0);
                }
            }
        }
        return;
    }
    if sr & (1 << 1) == 0 {
        return;
    }
    unsafe { (TIM2_SR_ADDR as *mut u32).write_volatile(!(1 << 1)); }
    let t_fire = tim2_read(TIM2_CCR1_ADDR);
    let woken = cortexos_services::protection::bench_signal_give_from_irq(SIG_IRQ_SLOT);
    let t_isr_exit = tim2_cnt();
    let next_fire = t_fire.wrapping_add(TIM2_PERIOD_TICKS);
    if woken {
        let seq = TIM2_M4_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
        unsafe {
            (TIM2_CCR2_ADDR as *mut u32).write_volatile(t_isr_entry);
            (TIM2_CCR3_ADDR as *mut u32).write_volatile(t_isr_exit);
            (TIM2_CCR4_ADDR as *mut u32).write_volatile(seq);
            (TIM2_CCR1_ADDR as *mut u32).write_volatile(next_fire);
        }
    } else if TIM2_M4_SEQ.load(Ordering::Relaxed) >= M4_TARGET_SEQS {
        unsafe {
            (TIM2_DIER_ADDR as *mut u32).write_volatile(0);
            #[cfg(any(feature = "hybrid-m6", feature = "m6-local-only"))]
            {
                // No polling interrupts during M1-M5 or M6-A/B.
                let start = tim2_cnt().wrapping_add(11_000 * TIM2_PERIOD_TICKS);
                (TIM2_CCR2_ADDR as *mut u32).write_volatile(start);
                (TIM2_CCR3_ADDR as *mut u32).write_volatile(0);
                (TIM2_SR_ADDR as *mut u32).write_volatile(0);
                M6_MODE.store(true, Ordering::Relaxed);
                (TIM2_DIER_ADDR as *mut u32).write_volatile(1 << 2);
            }
        }
    } else {
        let now = tim2_cnt();
        let target = if next_fire.wrapping_sub(now) < 0x8000_0000 {
            next_fire
        } else {
            now.wrapping_add(TIM2_PERIOD_TICKS)
        };
        unsafe {
            (TIM2_CCR1_ADDR as *mut u32).write_volatile(target);
        }
    }
}

fn boot_log(args: core::fmt::Arguments<'_>) {
    let mut buf = [0u8; 256];
    let mut rec = Record::new(&mut buf);
    let _ = rec.write_fmt(args);
    let _ = rec.write_str("\r\n");
    if let Ok(bytes) = rec.bytes() {
        cortexos_bsp::uart::boot_write_bytes(bytes);
    }
}

fn run_privileged_pre_bench() {
    // Clock ratio check: DWT vs TIM2 across ~10,000 NOPs
    let d0 = DWT::cycle_count();
    let t0 = tim2_cnt();
    for _ in 0..10_000u32 {
        cortex_m::asm::nop();
    }
    let d1 = DWT::cycle_count();
    let t1 = tim2_cnt();
    boot_log(format_args!(
        "bench:clock_ratio cpu_hz={} dwt_delta={} tim2_delta={}",
        CPU_HZ.load(Ordering::Relaxed),
        d1.wrapping_sub(d0),
        t1.wrapping_sub(t0),
    ));
    boot_log(format_args!(
        "bench:clocks cpu_hz={} tim2_hz={}",
        CPU_HZ.load(Ordering::Relaxed),
        TIM2_HZ.load(Ordering::Relaxed),
    ));

    // C0: DWT & TIM2 consecutive read overhead (privileged)
    let mut dwt_c0 = StreamStats::new();
    let mut tim2_c0 = StreamStats::new();
    for i in 0..(WARMUP + SAMPLES) {
        let a = DWT::cycle_count();
        let b = DWT::cycle_count();
        let c = tim2_cnt();
        let d = tim2_cnt();
        if i >= WARMUP {
            dwt_c0.push(b.wrapping_sub(a));
            tim2_c0.push(elapsed_cycles(d, c));
        }
    }
    boot_log(format_args!(
        "bench:c0_dwt_pair count={} min={}cy avg={}cy max={}cy",
        dwt_c0.count, dwt_c0.min_val(), dwt_c0.avg(), dwt_c0.max
    ));
    boot_log(format_args!(
        "bench:c0_tim2_priv_pair count={} min={}cy avg={}cy max={}cy",
        tim2_c0.count, tim2_c0.min_val(), tim2_c0.avg(), tim2_c0.max
    ));

    // M1a / M1b: standalone MPU activate cost (production 3-region vs bench 4-region)
    let dom = TaskPrivilege::Protected(BENCH_DOMAINS[0]);
    let mut m1a = StreamStats::new();
    let mut m1b = StreamStats::new();
    for i in 0..(WARMUP + SAMPLES) {
        let a = DWT::cycle_count();
        cortexos_services::protection::activate_production_3region(dom);
        let b = DWT::cycle_count();
        if i >= WARMUP {
            m1a.push(b.wrapping_sub(a));
        }
    }
    for i in 0..(WARMUP + SAMPLES) {
        let a = DWT::cycle_count();
        cortexos_services::protection::activate(dom);
        let b = DWT::cycle_count();
        if i >= WARMUP {
            m1b.push(b.wrapping_sub(a));
        }
    }
    cortexos_services::protection::activate(TaskPrivilege::Trusted);
    boot_log(format_args!(
        "bench:m1a_mpu_activate_3region count={} min={}cy avg={}cy max={}cy",
        m1a.count, m1a.min_val(), m1a.avg(), m1a.max
    ));
    boot_log(format_args!(
        "bench:m1b_mpu_activate_4region count={} min={}cy avg={}cy max={}cy",
        m1b.count, m1b.min_val(), m1b.avg(), m1b.max
    ));
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Error {
    Image(ImageError),
    Policy(ServicePolicyError),
    Boot(BootError),
}

pub(crate) struct DriverPrivate {
    #[cfg(any(feature = "hybrid-m6", feature = "m6-local-only"))]
    m6: m6::Storage,
    samples: [u32; SAMPLES],
    tx_buf: [u8; 512],
    rx_pkt: [u8; 520],
    line: [u8; 256],
}

pub(crate) struct PeerPrivate {
    #[cfg(feature = "hybrid-m6")]
    parse_pkt: [u8; 204],
    e2e_samples: [u32; SAMPLES],
    rpc_pkt: [u8; 96],
    rpc_rep: [u8; 64],
}

const _: () = {
    use cortexos_core::task::image::ImageLayout;
    assert!(ImageLayout::for_state::<DriverPrivate>(BENCH_DOMAINS[0]).is_ok());
    assert!(ImageLayout::for_state::<PeerPrivate>(BENCH_DOMAINS[1]).is_ok());
};

impl StaticTask for DriverPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = driver_task;
}
impl StaticTask for PeerPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = peer_task;
}

pub(crate) fn register() -> Result<(), Error> {
    run_privileged_pre_bench();
    let images = unsafe {
        [
            BootImage::zeroed_static::<DriverPrivate>(BENCH_DOMAINS[0], 2).map_err(Error::Image)?,
            BootImage::zeroed_static::<PeerPrivate>(BENCH_DOMAINS[1], PEER_PRIO).map_err(Error::Image)?,
        ]
    };
    let planned = kernel::plan_protected_images(&images).map_err(Error::Image)?;
    let [driver, peer] = planned;
    let mut b = const {
        ServicePolicyBuilder::<{ kernel::MAX_SERVICE_OBJECTS }, { kernel::MAX_TASKS }>::new()
    };
    let err = Error::Policy;
    assert_eq!(b.define(0, Kind::Clock).map_err(err)?, CLOCK);
    assert_eq!(b.define(1, Kind::Uart).map_err(err)?, APP);
    assert_eq!(b.define(2, Kind::Signal).map_err(err)?, SIG_TO_PEER);
    assert_eq!(b.define(3, Kind::Signal).map_err(err)?, SIG_IRQ);
    assert_eq!(b.define(4, Kind::MessageQueue).map_err(err)?, Q_COPY);
    assert_eq!(b.define(5, Kind::MessageQueue).map_err(err)?, Q_META);
    assert_eq!(b.define(6, Kind::MessageQueue).map_err(err)?, RPC_REQ);
    assert_eq!(b.define(7, Kind::MessageQueue).map_err(err)?, RPC_REP);

    for pid in [driver, peer] {
        b.grant(pid, CLOCK, Op::ClockNow).map_err(err)?;
        b.grant(pid, CLOCK, Op::ClockSleep).map_err(err)?;
        b.grant(pid, CLOCK, Op::ClockYield).map_err(err)?;
    }
    b.grant(driver, APP, Op::UartWrite).map_err(err)?;
    b.grant(driver, APP, Op::UartWaitTx).map_err(err)?;
    b.grant(driver, APP, Op::UartDrain).map_err(err)?;
    b.grant(driver, SIG_TO_PEER, Op::SignalGive).map_err(err)?;
    b.grant(peer, SIG_TO_PEER, Op::SignalWait).map_err(err)?;
    b.grant(peer, SIG_IRQ, Op::SignalWait).map_err(err)?;
    b.grant(driver, Q_COPY, Op::QueueSend).map_err(err)?;
    b.grant(driver, Q_COPY, Op::QueueReceive).map_err(err)?;
    b.grant(peer, Q_META, Op::QueueSend).map_err(err)?;
    b.grant(driver, Q_META, Op::QueueReceive).map_err(err)?;
    b.grant(driver, RPC_REQ, Op::RpcSubmit).map_err(err)?;
    b.grant(driver, RPC_REP, Op::RpcWait).map_err(err)?;
    b.grant(peer, RPC_REQ, Op::RpcAccept).map_err(err)?;
    b.grant(peer, RPC_REP, Op::RpcReply).map_err(err)?;

    #[cfg(feature = "hybrid-m6")]
    {
        assert_eq!(b.define(8, Kind::MessageQueue).map_err(err)?, m6::PARSE_REQ);
        assert_eq!(b.define(9, Kind::MessageQueue).map_err(err)?, m6::PARSE_REP);
        b.grant(driver, m6::PARSE_REQ, Op::RpcSubmit).map_err(err)?;
        b.grant(driver, m6::PARSE_REP, Op::RpcWait).map_err(err)?;
        b.grant(peer, m6::PARSE_REQ, Op::RpcAccept).map_err(err)?;
        b.grant(peer, m6::PARSE_REP, Op::RpcReply).map_err(err)?;
    }
    let rpcs = [
        RpcSpec { request: 6, reply: 7, server: peer, clients: 1 << driver },
        #[cfg(feature = "hybrid-m6")]
        RpcSpec { request: 8, reply: 9, server: peer, clients: 1 << driver },
    ];
    #[cfg(not(feature = "trace-counters"))]
    kernel::create_protected_device_system(&images, &planned, b.finish(), CHANNELS, &rpcs, &UARTS)
        .map_err(Error::Boot)?;
    #[cfg(feature = "trace-counters")]
    {
        // The driver cannot load kernel RAM. Use the existing HealthRead grant
        // and validated output buffer, with no watchdog running in the bench.
        assert_eq!(b.define(8, Kind::Health).map_err(err)?, HEALTH);
        for pid in planned {
            b.grant(pid, HEALTH, Op::HeartbeatOwn).map_err(err)?;
        }
        b.grant(driver, HEALTH, Op::WatchdogFeed).map_err(err)?;
        b.grant(driver, HEALTH, Op::HealthRead).map_err(err)?;
        let health = kernel::HealthSpec {
            slot: 8,
            members: (1 << driver) | (1 << peer),
            manager: driver,
            heartbeat_ms: cortexos_types::health::HEARTBEAT_MS,
            watchdog_ms: None,
        };
        kernel::create_protected_health_system(
            &images, &planned, b.finish(), CHANNELS, &rpcs, &UARTS, health,
        )
        .map_err(Error::Boot)?;
    }

    // Arm TIM2 CC1 compare interrupt 5 ms ahead so M4 runs first, then auto-disables.
    let first_fire = tim2_cnt().wrapping_add(TIM2_PERIOD_TICKS * 5);
    unsafe {
        (TIM2_CCR1_ADDR as *mut u32).write_volatile(first_fire);
        (TIM2_SR_ADDR as *mut u32).write_volatile(!(1 << 1));
        (TIM2_DIER_ADDR as *mut u32).write_volatile(1 << 1);
    }
    Ok(())
}

fn write_line(line: &mut [u8; 256], args: core::fmt::Arguments<'_>) {
    let mut rec = Record::new(line);
    let _ = rec.write_fmt(args);
    let _ = rec.write_str("\r\n");
    if let Ok(bytes) = rec.bytes() {
        let mut off = 0;
        while off < bytes.len() {
            let n = kernel::uart_write(APP, &bytes[off..], Wait::Forever)
                .expect("protected_bench uart_write failed");
            off += n;
        }
        // Let the 115200-baud TX ring drain (~87 us/byte; <=100 B => <=9 ms)
        // so UART TXE IRQs do not perturb the next measurement loop.
        let _ = kernel::clock_sleep(CLOCK, 12);
    }
}

fn report_samples(line: &mut [u8; 256], name: &str, samples: &mut [u32; SAMPLES]) {
    let (min, avg, p50, p95, max) = percentiles(samples);
    write_line(
        line,
        format_args!(
            "bench:{} count={} min={}cy avg={}cy p50={}cy p95={}cy max={}cy",
            name, SAMPLES, min, avg, p50, p95, max
        ),
    );
}

fn peer_task(state: &'static mut PeerPrivate) -> ! {
    assert!(kernel::is_unprivileged_thread());

    // Phase M4: hardware TIM2 IRQ -> unprivileged high-priority task wakeup
    let mut entry_st = StreamStats::new();
    let mut unblock_st = StreamStats::new();
    let mut exit_st = StreamStats::new();
    let mut idx = 0usize;
    let mut bad_seq = 0u32;
    let mut last_seq = 0u32;

    while idx < WARMUP + SAMPLES {
        kernel::wait_signal(SIG_IRQ, Wait::Forever).expect("m4 wait_signal failed");
        let t_task = tim2_cnt();
        let seq = tim2_read(TIM2_CCR4_ADDR);
        let t_isr_entry = tim2_read(TIM2_CCR2_ADDR);
        let t_isr_exit = tim2_read(TIM2_CCR3_ADDR);
        let t_fire = tim2_read(TIM2_CCR1_ADDR).wrapping_sub(TIM2_PERIOD_TICKS);
        let seq_after = tim2_read(TIM2_CCR4_ADDR);
        if seq != seq_after || seq == last_seq {
            bad_seq += 1;
            continue;
        }
        last_seq = seq;
        if idx >= WARMUP {
            let s_idx = idx - WARMUP;
            entry_st.push(elapsed_cycles(t_isr_entry, t_fire));
            unblock_st.push(elapsed_cycles(t_isr_exit, t_isr_entry));
            exit_st.push(elapsed_cycles(t_task, t_isr_exit));
            state.e2e_samples[s_idx] = elapsed_cycles(t_task, t_fire);
        }
        idx += 1;
    }

    // Send M4 summary (15 u32 = 60 bytes) to Driver via Q_META
    let (e_min, e_avg, e_p50, e_p95, e_max) = percentiles(&mut state.e2e_samples);
    let words: [u32; 15] = [
        entry_st.min_val(), entry_st.avg(), entry_st.max,
        unblock_st.min_val(), unblock_st.avg(), unblock_st.max,
        exit_st.min_val(), exit_st.avg(), exit_st.max,
        e_min, e_avg, e_p50, e_p95, e_max, bad_seq,
    ];
    let mut meta = [0u8; 60];
    for (i, w) in words.iter().enumerate() {
        meta[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    kernel::queue_send(Q_META, 4, &meta, Wait::Forever).expect("m4 send meta failed");

    // Phase M1c/M1d: Signal wake partner (Peer prio 1 preempts Driver prio 2)
    for _ in 0..(WARMUP + SAMPLES) {
        kernel::wait_signal(SIG_TO_PEER, Wait::Forever).expect("m1 wait_signal failed");
        let t_wake = tim2_cnt();
        kernel::queue_send(Q_META, 1, &t_wake.to_le_bytes(), Wait::Forever)
            .expect("m1 send wake stamp failed");
    }

    // Phase M5: RPC 64-byte server partner
    for i in 0..64 {
        state.rpc_rep[i] = (i as u8).wrapping_mul(3);
    }
    for _ in 0..(WARMUP + SAMPLES) {
        let req = kernel::rpc_accept(RPC_REQ, &mut state.rpc_pkt, Wait::Forever)
            .expect("m5 rpc_accept failed");
        kernel::rpc_reply(RPC_REP, req.id, &state.rpc_rep).expect("m5 rpc_reply failed");
    }
    #[cfg(feature = "hybrid-m6")]
    m6::serve(&mut state.parse_pkt);

    loop {
        let _ = kernel::clock_sleep(CLOCK, 1000);
    }
}

fn driver_task(state: &'static mut DriverPrivate) -> ! {
    assert!(kernel::is_unprivileged_thread());

    // Wait for Peer to finish M4 (TIM2 IRQ auto-disables after M4_TARGET_SEQS)
    let m4_msg = kernel::queue_receive(Q_META, &mut state.rx_pkt, Wait::Forever)
        .expect("driver recv m4 meta failed");
    let m4_bytes = m4_msg.payload(&state.rx_pkt).expect("driver m4 payload");
    let word = |i: usize| -> u32 {
        u32::from_le_bytes([
            m4_bytes[i * 4], m4_bytes[i * 4 + 1], m4_bytes[i * 4 + 2], m4_bytes[i * 4 + 3],
        ])
    };
    write_line(
        &mut state.line,
        format_args!(
            "bench:m4_tim2_irq_entry count={} min={}cy avg={}cy max={}cy bad_seq={}",
            SAMPLES, word(0), word(1), word(2), word(14)
        ),
    );
    write_line(
        &mut state.line,
        format_args!(
            "bench:m4_tim2_isr_unblock count={} min={}cy avg={}cy max={}cy",
            SAMPLES, word(3), word(4), word(5)
        ),
    );
    write_line(
        &mut state.line,
        format_args!(
            "bench:m4_tim2_isr_exit_to_task count={} min={}cy avg={}cy max={}cy",
            SAMPLES, word(6), word(7), word(8)
        ),
    );
    write_line(
        &mut state.line,
        format_args!(
            "bench:m4_tim2_irq_to_task_e2e count={} min={}cy avg={}cy p50={}cy p95={}cy max={}cy",
            SAMPLES, word(9), word(10), word(11), word(12), word(13)
        ),
    );

    // Wait 3 ms so TIM2 sees woken==false after M4_TARGET_SEQS and shuts CC1IE off cleanly.
    let _ = kernel::clock_sleep(CLOCK, 3);

    // C0 unprivileged TIM2 read pair
    for i in 0..(WARMUP + SAMPLES) {
        let a = tim2_cnt();
        let b = tim2_cnt();
        if i >= WARMUP {
            state.samples[i - WARMUP] = elapsed_cycles(b, a);
        }
    }
    report_samples(&mut state.line, "c0_tim2_unpriv_pair", &mut state.samples);

    // M2: minimal authorized SVC (ClockNow: 0 copy, 0 block)
    for i in 0..(WARMUP + SAMPLES) {
        let a = tim2_cnt();
        let _ = kernel::clock_now(CLOCK).expect("m2 clock_now failed");
        let b = tim2_cnt();
        if i >= WARMUP {
            state.samples[i - WARMUP] = elapsed_cycles(b, a);
        }
    }
    report_samples(&mut state.line, "m2_svc_clock_now", &mut state.samples);

    // M1c: SignalGive from Driver (prio 2) -> immediate preemptive switch to Peer (prio 1)
    let mut rt_stats = StreamStats::new();
    for i in 0..(WARMUP + SAMPLES) {
        let t0 = tim2_cnt();
        kernel::give_signal(SIG_TO_PEER).expect("m1 give_signal failed");
        let t2 = tim2_cnt();
        let rec = kernel::queue_receive(Q_META, &mut state.rx_pkt, Wait::Forever)
            .expect("m1 recv wake stamp failed");
        let p = rec.payload(&state.rx_pkt).expect("m1 payload");
        let t1 = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        if i >= WARMUP {
            state.samples[i - WARMUP] = elapsed_cycles(t1, t0);
            rt_stats.push(elapsed_cycles(t2, t0));
        }
    }
    report_samples(&mut state.line, "m1c_signal_give_to_peer_wake", &mut state.samples);
    write_line(
        &mut state.line,
        format_args!(
            "bench:m1d_signal_roundtrip_incl_meta_send count={} min={}cy avg={}cy max={}cy",
            rt_stats.count, rt_stats.min_val(), rt_stats.avg(), rt_stats.max
        ),
    );

    // M3: QueueSend + QueueReceive across payload gradient (0 / 64 / 192 / 512 B)
    for (idx, b) in state.tx_buf.iter_mut().enumerate() {
        *b = (idx as u8).wrapping_mul(7);
    }
    let sizes: [(usize, &str, &str); 4] = [
        (0, "m3_queue_send_0b", "m3_queue_recv_0b"),
        (64, "m3_queue_send_64b", "m3_queue_recv_64b"),
        (192, "m3_queue_send_192b", "m3_queue_recv_192b"),
        (512, "m3_queue_send_512b", "m3_queue_recv_512b"),
    ];
    for (len, send_name, recv_name) in sizes {
        let mut recv_st = StreamStats::new();
        for i in 0..(WARMUP + SAMPLES) {
            let t0 = tim2_cnt();
            kernel::queue_send(Q_COPY, 1, &state.tx_buf[..len], Wait::Poll)
                .expect("m3 queue_send failed");
            let t1 = tim2_cnt();
            let _ = kernel::queue_receive(Q_COPY, &mut state.rx_pkt, Wait::Poll)
                .expect("m3 queue_receive failed");
            let t2 = tim2_cnt();
            if i >= WARMUP {
                state.samples[i - WARMUP] = elapsed_cycles(t1, t0);
                recv_st.push(elapsed_cycles(t2, t1));
            }
        }
        report_samples(&mut state.line, send_name, &mut state.samples);
        write_line(
            &mut state.line,
            format_args!(
                "bench:{} count={} min={}cy avg={}cy max={}cy",
                recv_name, recv_st.count, recv_st.min_val(), recv_st.avg(), recv_st.max
            ),
        );
    }

    // M5: Cross-domain 64-byte RPC round-trip (Driver prio 2 <-> Peer prio 1)
    for i in 0..(WARMUP + SAMPLES) {
        let t0 = tim2_cnt();
        let req_id = kernel::rpc_submit(RPC_REQ, 1, &state.tx_buf[..64], Wait::Forever)
            .expect("m5 rpc_submit failed");
        let _ = kernel::rpc_wait_reply(RPC_REP, req_id, &mut state.rx_pkt[..96], Wait::Forever)
            .expect("m5 rpc_wait_reply failed");
        let t1 = tim2_cnt();
        if i >= WARMUP {
            state.samples[i - WARMUP] = elapsed_cycles(t1, t0);
        }
    }
    report_samples(&mut state.line, "m5_rpc_rtt_64b", &mut state.samples);

    #[cfg(any(feature = "hybrid-m6", feature = "m6-local-only"))]
    m6::run(state);

    #[cfg(feature = "trace-counters")]
    {
        let t = cortexos_services::protection::bench_trace(HEALTH).expect("bench trace read");
        write_line(
            &mut state.line,
            format_args!(
                "bench:trace basepri={} primask={} svc_in={} svc_out={} errors={} switches={} begin={} granted={} timeout={} cancelled={} failed={}",
                t.irq_mask_basepri, t.irq_mask_primask, t.svc_enter, t.svc_exit, t.svc_errors,
                t.context_switches, t.wait_begin, t.wait_granted, t.wait_timed_out,
                t.wait_cancelled, t.wait_failed,
            ),
        );
    }
    write_line(&mut state.line, format_args!("bench complete"));
    let _ = kernel::clock_sleep(CLOCK, 100);
    loop {
        let _ = kernel::clock_sleep(CLOCK, 1000);
    }
}
