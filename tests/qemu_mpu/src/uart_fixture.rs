use crate::{
    app_state::CommandPrivate,
    task::{
        domain::{Domain, F411_DOMAINS},
        image::BootImage,
        protection as gate,
        service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder},
        wait::Wait,
    },
    uart_io,
};
use core::cell::RefCell;
use cortex_m::interrupt::Mutex;
#[cfg(cortexos_uart_deadline_fixture)]
use crate::uart_io::UartRole;
#[cfg(cortexos_case = "uart")]
use cortex_m::interrupt::free;
const APP: Handle = Handle::from_raw(0xC001_0300);
const CNC: Handle = Handle::from_raw(0xC001_0301);
const CLOCK: Handle = Handle::from_raw(0xC001_0702);
#[derive(Clone, Copy)]
struct Stimulus {
    rx_due: u32,
    rx_late: bool,
    drain: bool,
    drain_started: bool,
}
static IO: Mutex<RefCell<Stimulus>> = Mutex::new(RefCell::new(Stimulus {
    rx_due: 0,
    rx_late: false,
    drain: false,
    drain_started: false,
}));
fn policy() -> gate::ServicePolicy {
    let mut b = PolicyBuilder::<MAX_SERVICE_OBJECTS, 8>::new();
    b.define(0, ObjectKind::Uart).unwrap();
    b.define(1, ObjectKind::Uart).unwrap();
    b.define(2, ObjectKind::Clock).unwrap();
    for op in [
        Operation::UartRead,
        Operation::UartWrite,
        Operation::UartWaitRx,
        Operation::UartWaitTx,
        Operation::UartStats,
        Operation::UartDrain,
    ] {
        b.grant(1, APP, op).unwrap();
    }
    b.grant(1, CNC, Operation::UartWrite).unwrap();
    for op in [Operation::ClockNow, Operation::ClockSleep] {
        b.grant(1, CLOCK, op).unwrap();
    }
    b.finish()
}
const SPECS: [gate::UartSpec; 2] = [
    gate::UartSpec {
        slot: 0,
        port: gate::UartPort::App,
    },
    gate::UartSpec {
        slot: 1,
        port: gate::UartPort::Cnc,
    },
];
pub fn register() {
    let mut domain = F411_DOMAINS[1];
    domain.permissions = Domain::PROBE | Domain::CLOCK;
    let images = [unsafe { BootImage::zeroed(domain, 1, client).unwrap() }];
    let pids = crate::task::scheduler::preview_boot_images(&images).unwrap();
    assert_eq!(pids, [1]);
    reject(&images, &pids);
    gate::create_boot_system_with_devices(&images, &pids, policy(), &[], &[], &SPECS).unwrap();
    #[cfg(cortexos_case="uart-wrap")]
    unsafe{core::ptr::addr_of_mut!((*(images[0].layout().state.start as *mut CommandPrivate)).request_sequence).write(crate::uart_deadline_fixture::selected() as u32);}
    #[cfg(cortexos_uart_deadline_fixture)]
    crate::uart_deadline_fixture::register();
}
#[inline(never)]
fn reject(images: &[BootImage; 1], pids: &[usize; 1]) {
    let header = images[0].layout().header.start as *mut u32;
    unsafe {
        header.write_volatile(0x1234ABCD);
    }
    for case in 0..4 {
        reject_one(images, pids, case);
        let mut ids = [0; 8];
        assert_eq!(crate::task::scheduler::list_tasks(&mut ids), 1);
        assert_eq!(unsafe { header.read_volatile() }, 0x1234ABCD);
    }
}
#[inline(never)]
fn reject_one(images: &[BootImage; 1], pids: &[usize; 1], case: usize) {
    let mut specs = SPECS;
    let mut count = 2;
    match case {
        0 => count = 1,
        1 => specs[1].port = gate::UartPort::App,
        2 => specs[1].slot = 0,
        3 => specs[1].slot = 2,
        _ => unreachable!(),
    }
    assert_eq!(
        gate::create_boot_system_with_devices(images, pids, policy(), &[], &[], &specs[..count]),
        Err(gate::BootError::Services(
            gate::InstallError::InvalidResource
        ))
    );
}
pub fn on_tick(now: u32) {
    #[cfg(cortexos_case="wait-wrap")]
    crate::wait_wrap_fixture::on_tick(now);
    #[cfg(cortexos_case="queue-wrap")]
    crate::queue_wrap_fixture::on_tick(now);
    #[cfg(cortexos_case="uart-wrap")]
    wrap_on_tick(now);
    #[cfg(cortexos_case = "rpc-submit")]
    crate::rpc_submit_fixture::on_tick(now);
    #[cfg(cortexos_case = "rpc-accept")]
    crate::rpc_accept_fixture::on_tick(now);
    #[cfg(cortexos_case = "uart-multi")]
    crate::uart_multi_fixture::on_tick(now);
    #[cfg(cortexos_case = "msp-watermark")]
    crate::msp_fixture::on_tick(now);
    #[cfg(cortexos_rpc_deadline_fixture)]
    crate::rpc_deadline_fixture::on_tick(now);
    #[cfg(cortexos_case = "irq-context")]
    crate::irq_fixture::on_tick(now);
    #[cfg(cortexos_case = "protected-startup")]
    crate::protected_startup_fixture::on_tick();
    let _ = now;
    #[cfg(cortexos_fp_fixture)]
    crate::fp_fixture::on_tick(now);
    #[cfg(cortexos_command_worker_fixture)]
    crate::command_worker_fixture::on_tick(now);
    #[cfg(cortexos_rx_worker_fixture)]
    crate::rx_worker_fixture::on_tick(now);
    #[cfg(cortexos_case = "sender-worker")]
    crate::sender_worker_fixture::on_tick();
    #[cfg(cortexos_case = "tx-worker")]
    crate::tx_worker_fixture::on_tick(now);
    #[cfg(cortexos_case = "output")]
    crate::output_fixture::on_tick();
    #[cfg(cortexos_case = "uart")]
    legacy_on_tick(now);
}
#[cfg(cortexos_case="uart-wrap")]
fn wrap_on_tick(now:u32){
    let exception:u32;unsafe{core::arch::asm!("mrs {0}, ipsr",out(reg)exception,options(nostack));}assert_eq!(exception,15);
    crate::uart_deadline_fixture::observe_tick(now);
    if let Some(command)=uart_io::control(){match command{
        0x70=>{},value if (0x80..0x8C).contains(&value)||(0x40..0x4C).contains(&value)=>crate::uart_deadline_fixture::control(value),
        _=>panic!("bad UART wrap control"),
    }}
    crate::uart_deadline_fixture::before_irq(now);gate::uart_irq(UartRole::AppUart);crate::uart_deadline_fixture::after_irq(now);
}
#[cfg(cortexos_case = "uart")]
fn legacy_on_tick(now: u32) {
    let exception: u32;
    unsafe {
        core::arch::asm!("mrs {0}, ipsr",out(reg) exception,options(nostack));
    }
    assert_eq!(exception, 15);
    free(|cs| {
        let mut io = IO.borrow(cs).borrow_mut();
        if let Some(command) = uart_io::control() {
            match command {
                1 => {
                    io.rx_due = now + 1;
                    io.rx_late = false;
                }
                2 => io.drain = true,
                3 => {
                    io.rx_due = now + 3;
                    io.rx_late = true;
                }
                0x70 => {io.rx_due=0;io.drain=false;io.drain_started=false;}
                value if (0x80..0x8C).contains(&value) || (0x40..0x4C).contains(&value) => {
                    crate::uart_deadline_fixture::control(value);
                }
                value if (0x90..0x94).contains(&value) || (0x50..0x54).contains(&value) => {
                    crate::uart_rewait_fixture::control(value);
                }
                _ => panic!("bad fixture control"),
            }
        }
        if io.rx_due != 0 && now >= io.rx_due && (io.rx_late || gate::uart_probe_pending(false)) {
            if io.rx_late {
                uart_io::receive(b"late");
                uart_io::receive_error();
                uart_io::receive(b"tail");
            } else {
                uart_io::receive(&[0x61; 64]);
            }
            io.rx_due = 0;
        }
        if io.drain && gate::uart_probe_pending(true) {
            io.drain_started = true;
        }
        if io.drain_started {
            uart_io::transmit();
        }
    });
    crate::uart_deadline_fixture::before_irq(now);
    crate::uart_rewait_fixture::before_irq(now);
    gate::uart_irq(UartRole::AppUart);
    crate::uart_deadline_fixture::after_irq(now);
    crate::uart_rewait_fixture::after_irq(now);
}
pub fn verified() -> bool {
    #[cfg(cortexos_case="uart-wrap")]
    return crate::uart_deadline_fixture::verified();
    #[cfg(not(cortexos_case="uart-wrap"))]
    {
    let stats=uart_io::app_stats();
    #[cfg(cortexos_case = "uart")]
    let extra=(crate::uart_deadline_case::REWAIT_CHECKSUM,crate::uart_deadline_case::REWAIT_TX_BYTES);
    #[cfg(not(cortexos_case = "uart"))]
    let extra=(0,0);
    let valid=uart_io::checksum() == (1024 + 6*1024) * 0x5a + 512 * 0x33 + 277 + 2*319
        + extra.0
        && stats.tx_bytes == 7692+extra.1 && stats.tx_pending == 0 && stats.rx_pending == 0;
    #[cfg(cortexos_case = "uart")]
    let valid=valid && crate::uart_rewait_fixture::verified();
    #[cfg(cortexos_case = "uart")]
    let valid = {
        let empty_preserved = gate::uart_probe_idle_irq_preserves();
        let (skipped, serviced) = gate::uart_probe_irq_work();
        cortex_m_semihosting::hprintln!("UART_IRQ_WORK skipped={} serviced={} empty_preserved={}", skipped, serviced, empty_preserved);
        valid && skipped > 0 && serviced > 0 && empty_preserved
    };
    valid
    }
}
fn check(ok: bool, code: u32) {
    if !ok {
        let _ = gate::call(gate::PROBE_RESULT, code, 0, 0);
        panic!("fixture failure");
    }
}
fn control(value: u8) {
    gate::uart_write(CNC, &[value], Wait::Poll).unwrap();
}
#[inline(never)]
fn receive(state: &mut CommandPrivate) {
    state.incoming.fill(0xCC);
    control(1);
    check(
        gate::uart_read(APP, &mut state.incoming[..64], Wait::For(100)) == Ok(64),
        500,
    );
    check(
        state.incoming[..64] == [0x61; 64] && state.incoming[64..].iter().all(|b| *b == 0xCC),
        501,
    );
    check(gate::uart_wait_rx(APP, Wait::Poll).is_err(), 502);
}
#[inline(never)]
fn transmit(state: &mut CommandPrivate) {
    state.output.fill(0x5A);
    gate::uart_write(APP, &state.output, Wait::Poll).unwrap();
    gate::uart_write(APP, &state.output, Wait::Poll).unwrap();
    check(gate::uart_drain(APP, 64) == Ok(0), 503);
    check(
        gate::uart_write(APP, b"expired", Wait::For(1))
            .unwrap_err()
            .code
            == crate::task::syscall_abi::ErrorCode::TimeoutNotSubmitted,
        504,
    );
    check(gate::uart_stats(APP).unwrap().tx_pending == 1024, 505);
    state.output.fill(0x33);
    control(2);
    check(
        gate::uart_write(APP, &state.output, Wait::For(100)) == Ok(512),
        506,
    );
    state.output.fill(0xEE);
    gate::clock_sleep(CLOCK, 40).unwrap();
    let stats = gate::uart_stats(APP).unwrap();
    check(stats.tx_bytes == 1536 && stats.tx_pending == 0, 507);
}
#[inline(never)]
fn late(state: &mut CommandPrivate) {
    state.incoming.fill(0xCC);
    control(3);
    check(
        gate::uart_read(APP, &mut state.incoming[..64], Wait::For(1))
            .unwrap_err()
            .code
            == crate::task::syscall_abi::ErrorCode::TimedOut,
        508,
    );
    check(state.incoming.iter().all(|b| *b == 0xCC), 509);
    gate::clock_sleep(CLOCK, 5).unwrap();
    gate::uart_wait_rx(APP, Wait::Poll).unwrap();
    check(
        gate::uart_read(APP, &mut state.incoming[..64], Wait::Poll) == Ok(4),
        510,
    );
    check(
        &state.incoming[..4] == b"late" && state.incoming[4..].iter().all(|b| *b == 0xCC),
        511,
    );
    state.incoming.fill(0xCC);
    check(gate::uart_read(APP, &mut state.incoming[..64], Wait::Poll).unwrap_err().code
        == crate::task::syscall_abi::ErrorCode::RxDiscontinuity, 523);
    check(state.incoming.iter().all(|b| *b == 0xCC), 524);
    check(gate::uart_read(APP, &mut state.incoming[..64], Wait::Poll) == Ok(4), 525);
    check(&state.incoming[..4] == b"tail" && state.incoming[4..].iter().all(|b| *b == 0xCC), 526);
}
#[inline(never)]
fn rejected(state: &mut CommandPrivate) {
    use crate::task::syscall_abi::ErrorCode as E;
    check(
        gate::uart_read(CNC, &mut state.incoming[..1], Wait::Poll)
            .unwrap_err()
            .code
            == E::Denied,
        512,
    );
    check(
        gate::uart_write(CNC, b"x", Wait::For(1)).unwrap_err().code == E::Denied,
        513,
    );
    check(
        gate::uart_write(CNC, &state.incoming[..193], Wait::Poll)
            .unwrap_err()
            .code
            == E::InvalidArgument,
        514,
    );
    check(
        gate::uart_read(APP, &mut state.incoming[..65], Wait::Poll)
            .unwrap_err()
            .code
            == E::InvalidArgument,
        515,
    );
    check(
        gate::uart_wait_tx(APP, 0, Wait::Poll).unwrap_err().code == E::InvalidArgument,
        516,
    );
    check(gate::uart_write(APP, &[], Wait::Poll) == Ok(0), 517);
    let request = crate::task::syscall_abi::encode_receive(0x20000000, 1, Wait::Poll).unwrap();
    check(
        gate::call_versioned(
            crate::task::syscall_abi::Operation::UartWrite.selector(),
            APP.raw(),
            request.as_ptr() as usize,
            16,
        ).decode().unwrap_err().code == E::BadAddress,
        527,
    );
    let request = crate::task::syscall_abi::encode_receive(
        state.output.as_ptr() as usize, 513, Wait::Poll,
    ).unwrap();
    check(
        gate::call_versioned(
            crate::task::syscall_abi::Operation::UartWrite.selector(),
            APP.raw(),
            request.as_ptr() as usize,
            16,
        ).decode().unwrap_err().code == E::InvalidArgument,
        528,
    );
    let request = crate::task::syscall_abi::encode_receive(0x20000000, 64, Wait::Poll).unwrap();
    check(
        gate::call_versioned(
            crate::task::syscall_abi::Operation::UartRead.selector(),
            APP.raw(),
            request.as_ptr() as usize,
            16,
        )
        .decode()
        .unwrap_err()
        .code
            == E::BadAddress,
        518,
    );
    gate::uart_wait_tx(APP, 512, Wait::Poll).unwrap();
    let mut request = crate::task::syscall_abi::encode_receive(0, 1, Wait::Poll).unwrap();
    let status: u32;
    // This basic-frame actor targets one byte wholly inside PendSV's actual
    // 40-byte save prefix, below and disjoint from the 32-byte hardware frame.
    unsafe {
        core::arch::asm!("mov r12, sp", "sub r12, r12, #40", "str r12, [r2]", "svc 1",
            inout("r0") crate::task::syscall_abi::Operation::UartRead.selector()=>status,
            inout("r1") APP.raw()=>_, in("r2") request.as_mut_ptr(), in("r3") 16u32,
            lateout("r12") _, options(nostack));
    }
    check(status == E::BadAddress as u32, 522);
}
fn client(state: &'static mut CommandPrivate) -> ! {
    check(
        cortex_m::register::control::read()
            .npriv()
            .is_unprivileged(),
        519,
    );
    #[cfg(cortexos_case="uart-wrap")]
    {
        crate::uart_deadline_fixture::run(state);
        let _=gate::call(gate::PROBE_RESULT,0,0,0);loop{core::hint::spin_loop();}
    }
    #[cfg(not(cortexos_case="uart-wrap"))]
    {
    check(gate::call(gate::PROBE_START, 0, 0, 0) == 0, 520);
    receive(state);
    transmit(state);
    late(state);
    rejected(state);
    check(
        gate::call(gate::PROBE_WAIT_STATS, 0, 0, 0) == 4
            && gate::call(gate::PROBE_WAIT_STATS, 1, 0, 0) == 2,
        521,
    );
    #[cfg(cortexos_case = "uart")]
    crate::uart_deadline_fixture::run(state);
    #[cfg(cortexos_case = "uart")]
    crate::uart_rewait_fixture::run(state);
    let _ = gate::call(gate::PROBE_RESULT, 0, 0, 0);
    loop {
        core::hint::spin_loop();
    }
    }
}
