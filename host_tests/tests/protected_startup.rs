//! Production orchestration with host doubles; no hardware/MPU execution claim.
#![allow(dead_code, non_snake_case)]
extern crate self as cortex_m;

use std::cell::RefCell;

use cortexos_types::startup_config;
#[path = "../../tests/fixtures/f411_memory.rs"]
mod memory;
#[path = "../../crates/cortexos-bsp/src/f4_memory.rs"]
mod board_memory;
#[path = "../../crates/cortexos-bsp/src/f411_interrupt_policy.rs"]
mod board_policy;
#[path = "../../apps/app-protected-ref/src/protected_startup.rs"]
mod protected_startup;

#[derive(Default)]
struct Fixture {
    fail: Option<&'static str>,
    calls: Vec<&'static str>,
    policy_address: usize,
}
thread_local! { static STATE: RefCell<Fixture> = RefCell::new(Fixture::default()); }

fn call(name: &'static str) -> bool {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.calls.push(name);
        state.fail == Some(name)
    })
}
fn calls() -> Vec<&'static str> {
    STATE.with(|state| state.borrow().calls.clone())
}
fn reset(fail: Option<&'static str>) {
    STATE.with(|state| *state.borrow_mut() = Fixture { fail, ..Fixture::default() });
}

pub struct Peripherals {
    SCB: (),
    SYST: (),
}
impl Peripherals {
    fn take() -> Option<Self> {
        if call("core") { None } else { Some(Self { SCB: (), SYST: (),
        }) }
    }
}
impl Drop for Peripherals {
    fn drop(&mut self) { call("drop-core"); }
}
mod bsp {
    pub mod current {
        pub struct BoardContext;
        impl BoardContext {
            pub fn memory_topology(&self) -> crate::memory::MemoryTopology {
                crate::board_memory::PROTECTED_TOPOLOGY
            }
            pub fn take() -> Option<Self> {
                if crate::call("board") { None } else { Some(Self) }
            }
            pub fn emit_boot_banner(&self) { crate::call("banner"); }
            pub fn sysclk_hz(&self) -> u32 {
                if crate::call("clock") { 0 } else { 84_000_000 }
            }
            pub fn reset_reason(&self) -> u32 {
                crate::call("reset-source");
                42
            }
            pub fn interrupt_policy(&self) -> &'static crate::kernel::InterruptPolicy {
                crate::call("policy");
                let policy = &crate::board_policy::POLICY;
                crate::STATE.with(|state| state.borrow_mut().policy_address = policy as *const _ as usize);
                policy
            }
        }
        impl Drop for BoardContext {
            fn drop(&mut self) { crate::call("drop-board"); }
        }
    }
}
mod log {
    pub fn init() { crate::call("log"); }
}
#[derive(Debug)]
struct Injected;
#[derive(Debug)]
struct Started;
mod kernel {
    pub use crate::startup_config::{InterruptPolicy, IrqPriority, TickConfig};
    pub const TICK_HZ: u32 = 1000;
    pub struct PreparedStart;
    pub fn configure_systick(_: &mut (), _: &mut (), tick: TickConfig) -> Result<(), crate::Injected> {
        assert_eq!(tick.reload(), 83_999);
        if crate::call("configure") { Err(crate::Injected) } else { Ok(()) }
    }
    pub fn init() { crate::call("kernel"); }
    pub fn set_reset_reason(reason: u32) {
        assert_eq!(reason, 42);
        crate::call("reset-install");
    }
    pub fn linked_topology() -> crate::memory::MemoryTopology {
        let mut map = crate::memory::TOPOLOGY;
        if crate::STATE.with(|state| state.borrow().fail == Some("linker")) {
            map.msp.start = 0x1000_0000;
        }
        map
    }
    pub fn init_protection(map: crate::memory::MemoryTopology) -> Result<(), crate::Injected> {
        assert_eq!(map, crate::memory::TOPOLOGY);
        assert!(crate::calls().contains(&"drop-core"));
        assert!(crate::calls().contains(&"drop-board"));
        if crate::call("mpu") { Err(crate::Injected) } else { Ok(()) }
    }
    pub fn prepare_start_with_interrupts(policy: &'static InterruptPolicy) -> Result<PreparedStart, crate::Injected> {
        crate::STATE.with(|state| assert_eq!(policy as *const _ as usize, state.borrow().policy_address));
        if crate::call("prepare") { Err(crate::Injected) } else { Ok(PreparedStart) }
    }
    pub fn start_prepared(_: PreparedStart) -> ! {
        crate::call("start");
        std::panic::panic_any(crate::Started)
    }
}
mod reference_boot {
    pub fn register() -> Result<[usize; 4], crate::Injected> {
        if crate::call("register") { Err(crate::Injected) } else { Ok([1, 2, 3, 4]) }
    }
}
const PREFIX: &[&str] = &[
    "core", "board", "banner",
    "clock", "configure", "log", "kernel",
    "reset-source", "reset-install", "policy", "drop-board", "drop-core",
];
const SUFFIX: &[&str] = &[
    "mpu", "prepare",
    "register", "start",
];

#[test]
fn real_startup_orders_all_phases_and_commits_without_post_register_work() {
    reset(None);
    let outcome = std::panic::catch_unwind(protected_startup::run);
    assert!(outcome.unwrap_err().is::<Started>());
    assert_eq!(calls(), [PREFIX, SUFFIX].concat());
}

#[test]
fn board_core_phase_returns_static_policy_before_protection_or_publication() {
    reset(None);
    let (policy, map) = protected_startup::initialize();
    assert_eq!(map, memory::TOPOLOGY);
    STATE.with(|state| assert_eq!(policy as *const _ as usize, state.borrow().policy_address));
    assert_eq!(policy.implemented_bits, board_policy::POLICY.implemented_bits);
    assert_eq!(policy.irqs, board_policy::POLICY.irqs);
    assert_eq!(calls(), PREFIX);
}

#[test]
fn reference_interrupt_plan_separates_capture_from_kernel_completion() {
    assert_eq!(board_policy::REFERENCE_POLICY.implemented_bits, 4);
    assert_eq!(board_policy::REFERENCE_POLICY.irqs, &[
        kernel::IrqPriority { number: 38, priority: 0 },
        kernel::IrqPriority { number: 6, priority: 0x20 },
    ]);
    assert_eq!(board_policy::POLICY.irqs, board_policy::REFERENCE_POLICY.irqs);
    assert_eq!(board_policy::POLICY.irqs.len(), 2);
}

fn rejects(failure: &'static str, last: &'static str) {
    reset(Some(failure));
    let outcome = std::panic::catch_unwind(protected_startup::run);
    assert!(!outcome.unwrap_err().is::<Started>());
    let actual: Vec<_> = calls().into_iter().filter(|call| !call.starts_with("drop-")).collect();
    let expected: Vec<_> = [PREFIX, SUFFIX].concat()
        .into_iter().filter(|call| !call.starts_with("drop-")).collect();
    let stop = expected.iter().position(|call| *call == last).unwrap();
    assert_eq!(actual, expected[..=stop]);
    assert!(!actual.contains(&"start"));
}

#[test]
fn unavailable_core_never_takes_board() { rejects("core", "core"); }
#[test]
fn linker_mismatch_stops_before_core_configuration() { rejects("linker", "banner"); }
#[test]
fn bench_maps_only_the_timer_and_keeps_the_f411_partition_contract() {
    reset(None);
    assert_eq!(board_memory::PROTECTED_DOMAINS, memory::F411_DOMAINS);
    let d = memory::F411_DOMAINS;
    assert_eq!(board_memory::REFERENCE_DOMAINS, [d[1], d[3], d[4], d[2]]);
    assert_eq!(board_memory::BENCH_DOMAINS, [d[1], d[2]]);
    let (_, map) = protected_startup::initialize_with(|board, _| {
        board.memory_topology().with_extra_ro_device(board_memory::BENCH_TIMER_REGION)
    });
    assert_eq!(map, memory::TOPOLOGY.with_extra_ro_device(
        memory::Region { start: 0x4000_0000, size: 1024 }
    ));
}
#[test]
fn unavailable_board_never_configures_core_or_kernel() { rejects("board", "board"); }
#[test]
fn invalid_board_clock_never_configures_core_or_kernel() { rejects("clock", "clock"); }
#[test]
fn invalid_core_configuration_never_initializes_kernel() { rejects("configure", "configure"); }
#[test]
fn missing_mpu_never_prepares_or_registers() { rejects("mpu", "mpu"); }
#[test]
fn invalid_interrupt_policy_never_registers() { rejects("prepare", "prepare"); }
#[test]
fn rejected_registration_never_starts_scheduler() { rejects("register", "register"); }
