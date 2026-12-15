use cortexos_types::startup_config;
use startup_config::{ClockStart as Clock, IrqPriority, Snapshot, StartError as Error, TickConfig, validate, validate_configuration, validate_irqs};

#[test]
fn svc_metadata_view_requires_completed_reference_svc_exclusion() {
    assert!(startup_config::svc_has_kernel_exclusion(3,11,0,16,16));
    for phase in [0,1,2,4,u8::MAX] {
        assert!(!startup_config::svc_has_kernel_exclusion(phase,11,0,16,16));
    }
    for exception in 0..512 {
        assert_eq!(startup_config::svc_has_kernel_exclusion(3,exception,0,16,16),exception==11);
    }
}

#[test]
fn svc_metadata_view_rejects_changed_group_or_priority() {
    for group in 0..=u8::MAX {
        assert_eq!(startup_config::svc_has_kernel_exclusion(3,11,group,16,16),group==0);
    }
    for priority in 0..=u8::MAX {
        assert_eq!(startup_config::svc_has_kernel_exclusion(3,11,0,priority,16),priority==16);
    }
}

#[test]
fn svc_metadata_view_never_assumes_the_legacy_primask_policy() {
    for mask in 0..=u8::MAX {
        assert_eq!(startup_config::svc_has_kernel_exclusion(3,11,0,16,mask),mask==16);
    }
    assert!(!startup_config::svc_has_kernel_exclusion(3,u32::MAX,0,16,16));
}
#[path = "../../crates/cortexos-bsp/src/f411_interrupt_policy.rs"]
mod f411_interrupt_policy;
#[path = "../../crates/cortexos-bsp/src/f407_interrupt_policy.rs"]
mod f407_interrupt_policy;
#[path = "../../crates/cortexos-bsp/src/f303_interrupt_policy.rs"]
mod f303_interrupt_policy;

#[test]
fn discovery_policy_requires_usart1_and_deferred_exti0_only() {
    let policy = f303_interrupt_policy::POLICY;
    assert_eq!(policy.implemented_bits, 4);
    assert_eq!(policy.irqs, &[
        IrqPriority { number: 37, priority: 0 },
        IrqPriority { number: 6, priority: 0x20 },
    ]);
    assert_eq!(policy.validate(96, interrupt_state()), Ok(()));
    for (bank, mask) in [(0, 1 << 6), (1, 1 << 5), (2, 0)] {
        assert_eq!(policy.validate_bank(96, bank, mask, 0), Ok(()));
    }
}

#[test]
fn c63a_policy_requires_uart4_and_deferred_exti0_only() {
    let policy = f407_interrupt_policy::POLICY;
    assert_eq!(policy.implemented_bits, 4);
    assert_eq!(policy.irqs, &[
        IrqPriority { number: 52, priority: 0 },
        IrqPriority { number: 6, priority: 0x20 },
    ]);
    assert_eq!(policy.validate(96, interrupt_state()), Ok(()));
    for (bank, mask) in [(0, 1 << 6), (1, 1 << 20), (2, 0)] {
        assert_eq!(policy.validate_bank(96, bank, mask, 0), Ok(()));
        for bit in 0..32 {
            assert_eq!(policy.validate_bank(96, bank, mask ^ (1 << bit), 0),
                Err(Error::InvalidInterruptState));
            assert_eq!(policy.validate_bank(96, bank, mask, 1 << bit),
                Err(Error::InvalidInterruptState));
        }
    }
}

const EXPECTED_SVC_PRIORITY: u8 = if cfg!(feature = "mpu-reference") { 0x10 } else { 0 };

fn interrupt_state() -> startup_config::InterruptState {
    startup_config::InterruptState {
        priority_group:0, svc_priority:EXPECTED_SVC_PRIORITY, systick_priority:0xF0, pendsv_priority:0xF0,
        fault_priorities:[0;3], debug_priority:0, shcsr:7<<16, ccr:1<<9, demcr:0,
    }
}

#[test]
fn protected_board_policy_freezes_all_core_priorities_and_stack_rules() {
    let policy = f411_interrupt_policy::POLICY;
    assert_eq!(policy.implemented_bits, 4);
    assert_eq!(policy.irqs, &[IrqPriority {number:38,priority:0}, IrqPriority {number:6,priority:0x20}]);
    assert_eq!(policy.validate(96, interrupt_state()), Ok(()));
    for priority in 0..=u8::MAX {
        let mut s = interrupt_state();
        s.svc_priority = priority;
        let expected = if priority == EXPECTED_SVC_PRIORITY { Ok(()) } else { Err(Error::InvalidPriorities) };
        assert_eq!(policy.validate(96, s), expected);
    }
    for field in 0..8 {
        let mut s = interrupt_state();
        match field {
            0 => s.priority_group=1, 1 => s.svc_priority ^= 0x10,
            2 => s.systick_priority=0xE0, 3 => s.pendsv_priority=0xE0,
            4..=6 => s.fault_priorities[field-4]=0x10, _ => s.debug_priority=0x10,
        }
        assert_eq!(policy.validate(96,s), Err(Error::InvalidPriorities));
    }
    for field in 0..10 {
        let mut s = interrupt_state();
        match field {
            0..=2 => s.shcsr &= !(1<<(16+field)), 3 => s.ccr &= !(1<<9),
            4 => s.ccr|=1, 5 => s.ccr|=2, _ => s.demcr|=1<<(field+10),
        }
        assert_eq!(policy.validate(96,s), Err(Error::InvalidInterruptState));
    }
    let mut trace_enabled = interrupt_state();
    trace_enabled.demcr = 1<<24;
    trace_enabled.ccr |= (1<<3)|(1<<4)|(1<<8);
    assert_eq!(policy.validate(96,trace_enabled), Ok(()));
}

#[test]
fn protected_policy_checks_every_enabled_bank_and_disallows_all_active_irqs() {
    let policy = f411_interrupt_policy::POLICY;
    for count in [64u16,96,128,496] {
        for bank in 0..count.div_ceil(32) {
            let expected = if bank<=1 {1<<6} else {0};
            assert_eq!(policy.validate_bank(count,bank,expected,0),Ok(()));
            for bit in 0..32 {
                assert_eq!(policy.validate_bank(count,bank,expected^(1<<bit),0),Err(Error::InvalidInterruptState));
                assert_eq!(policy.validate_bank(count,bank,expected,1<<bit),Err(Error::InvalidInterruptState));
            }
        }
        assert_eq!(policy.validate_bank(count,count.div_ceil(32),0,0),Err(Error::InvalidIrqConfiguration));
    }
}

#[test]
fn protected_policy_validates_its_static_plan_before_hardware_indices() {
    use startup_config::InterruptPolicy;
    for policy in [
        InterruptPolicy {implemented_bits:0,irqs:&[]},
        InterruptPolicy {implemented_bits:4,irqs:&[IrqPriority{number:96,priority:0}]},
        InterruptPolicy {implemented_bits:4,irqs:&[IrqPriority{number:37,priority:1}]},
        InterruptPolicy {implemented_bits:4,irqs:&[IrqPriority{number:37,priority:0},IrqPriority{number:37,priority:0}]},
    ] {
        assert_eq!(policy.validate(96,interrupt_state()),Err(Error::InvalidIrqConfiguration));
        assert_eq!(policy.validate_bank(96,0,0,0),Err(Error::InvalidIrqConfiguration));
    }
}

#[test]
fn irq_plan_requires_canonical_implemented_priorities_and_unique_valid_numbers() {
    let plan = [IrqPriority {number:37,priority:0}, IrqPriority {number:38,priority:0}];
    assert_eq!(validate_irqs(boot(), 4, 96, &plan), Ok(()));
    for bits in 3..=8 {
        let mask = ((1u16 << (8 - bits)) - 1) as u8;
        for priority in 0..=255u8 {
            let plan = [IrqPriority {number:95,priority}];
            assert_eq!(validate_irqs(boot(), bits, 96, &plan),
                if priority & mask == 0 {Ok(())} else {Err(Error::InvalidIrqConfiguration)});
        }
    }
    for plan in [
        [IrqPriority {number:37,priority:0}, IrqPriority {number:96,priority:0}],
        [IrqPriority {number:37,priority:0}, IrqPriority {number:37,priority:0x80}],
        [IrqPriority {number:37,priority:0}, IrqPriority {number:38,priority:1}],
    ] {
        assert_eq!(validate_irqs(boot(), 4, 96, &plan), Err(Error::InvalidIrqConfiguration));
    }
    for bits in [0, 1, 2, 9, 255] {
        assert_eq!(validate_irqs(boot(), bits, 96, &plan), Err(Error::InvalidIrqConfiguration));
    }
    for count in [0, 497, u16::MAX] {
        assert_eq!(validate_irqs(boot(), 4, count, &plan), Err(Error::InvalidIrqConfiguration));
    }
    assert_eq!(validate_irqs(boot(), 8, 496, &[IrqPriority {number:495,priority:255}]), Ok(()));
}

#[test]
fn irq_plan_rejects_nonzero_group_and_all_wrong_contexts_without_using_clock_state() {
    let plan = [IrqPriority {number:37,priority:0}];
    for group in 1..=255 {
        let mut s = boot();
        s.priority_group = group;
        assert_eq!(validate_irqs(s, 4, 96, &plan), Err(Error::InvalidPriorities));
    }
    for field in 0..5 {
        let mut s = boot();
        match field {0 => s.exception=11, 1 => s.control=3, 2 => s.primask=1, 3 => s.faultmask=1, _ => s.basepri=0x80};
        assert_eq!(validate_irqs(s, 4, 96, &plan), Err(if field<2 {Error::WrongContext} else {Error::InterruptsMasked}));
    }
    let mut reset = boot();
    reset.svc_priority = 0;
    reset.systick_priority = 0;
    reset.pendsv_priority = 0;
    reset.systick_reload = 0;
    assert_eq!(validate_irqs(reset, 4, 96, &plan), Ok(()));
}

#[test]
fn systick_cycles_use_exact_24_bit_reload_without_underflow_or_truncation() {
    for cycles in [0, 1, 0x100_0001, u32::MAX] {
        assert_eq!(TickConfig::from_cycles(cycles), Err(Error::InvalidReload));
    }
    for cycles in [2, 16_000, 84_000, 160_000, 1_600_000, 0x100_0000] {
        assert_eq!(TickConfig::from_cycles(cycles).unwrap().reload(), cycles - 1);
    }
}

#[test]
fn board_clock_to_tick_conversion_is_exact_and_rejects_fractional_rates() {
    for hz in [8_000_000, 72_000_000, 84_000_000, 100_000_000, 168_000_000] {
        assert_eq!(TickConfig::for_frequency(hz, 1000).unwrap().reload(), hz / 1000 - 1);
    }
    for (hz, tick) in [(0, 0), (84_000_000, 0), (84_000_001, 1000), (1, 2)] {
        assert_eq!(TickConfig::for_frequency(hz, tick), Err(Error::InvalidFrequency));
    }
    for (hz, tick) in [(0, 1000), (1000, 1000), (u32::MAX, 1)] {
        assert_eq!(TickConfig::for_frequency(hz, tick), Err(Error::InvalidReload));
    }
}

#[test]
fn configuration_checks_planned_priorities_but_preserves_actual_clock_and_masks() {
    let tick = TickConfig::from_cycles(84_000).unwrap();
    for group in 0..=7 {
        let mut s = boot();
        s.priority_group = group;
        s.svc_priority = 255;
        s.systick_priority = 0;
        s.pendsv_priority = 0;
        s.systick_reload = 0;
        assert_eq!(validate_configuration(s, tick), if group == 7 {Err(Error::InvalidPriorities)} else {Ok(())});
        assert_eq!((s.svc_priority, s.systick_priority, s.pendsv_priority, s.systick_reload), (255, 0, 0, 0));
    }
    for flag in [1, 2, 3] {
        let mut s = boot();
        s.systick_control |= flag;
        assert_eq!(validate_configuration(s, tick), Err(Error::ClockAlreadyRunning));
    }
    for field in 0..3 {
        let mut s = boot();
        match field {0 => s.primask = 1, 1 => s.faultmask = 1, _ => s.basepri = 0x80};
        assert_eq!(validate_configuration(s, tick), Err(Error::InterruptsMasked));
    }
}

#[test]
fn hardware_configuration_is_not_a_handler_or_task_side_reconfiguration_api() {
    let tick = TickConfig::from_cycles(84_000).unwrap();
    for exception in [1, 11, 15, 16, u32::MAX] {
        let mut s = boot();
        s.exception = exception;
        assert_eq!(validate_configuration(s, tick), Err(Error::WrongContext));
    }
    for control in [1, 2, 3, 5, 6, 7] {
        let mut s = boot();
        s.control = control;
        assert_eq!(validate_configuration(s, tick), Err(Error::WrongContext));
    }
}

fn boot() -> Snapshot {
    Snapshot {
        exception: 0,
        control: 0,
        primask: 0,
        faultmask: 0,
        basepri: 0,
        priority_group: 0,
        svc_priority: 0,
        systick_priority: 0xE0,
        pendsv_priority: 0xF0,
        systick_control: 4,
        systick_reload: 159_999,
    }
}

#[test]
fn final_commit_requires_unmasked_privileged_msp_and_the_owned_basepri() {
    use startup_config::PreparedConfig;
    for clock in [Clock::Unchanged, Clock::StartConfigured] {
        let config = PreparedConfig::capture(boot(), clock).unwrap();
        assert_eq!(config.mask(), 0xE0);
        assert_eq!(config.clock(), clock);
        let mut ready = boot();
        ready.basepri = config.mask() as u32;
        assert_eq!(config.validate_commit(ready), Ok(()));
        ready.control = 4;
        assert_eq!(config.validate_commit(ready), Ok(()));
        for field in 0..5 {
            let mut s = ready;
            match field {0 => s.exception=11, 1 => s.control=3, 2 => s.primask=1, 3 => s.faultmask=1, _ => s.basepri=0x80}
            assert_eq!(config.validate_commit(s), Err(if field<2 {Error::WrongContext} else {Error::InterruptsMasked}));
        }
        let mut s = ready;
        s.basepri=0;
        assert_eq!(config.validate_commit(s), Err(Error::InterruptsMasked));
    }
}

#[test]
fn final_commit_freezes_exact_core_priorities_even_without_a_board_policy() {
    let config = startup_config::PreparedConfig::capture(boot(), Clock::Unchanged).unwrap();
    for field in 0..4 {
        for priority in 0..=255 {
            let mut s = boot();
            s.basepri = config.mask() as u32;
            let target = match field {0 => &mut s.priority_group, 1 => &mut s.svc_priority,
                2 => &mut s.systick_priority, _ => &mut s.pendsv_priority};
            let original = *target;
            *target = priority;
            assert_eq!(config.validate_commit(s), if original==priority {Ok(())} else {Err(Error::InvalidPriorities)});
        }
    }
}

#[test]
fn configured_commit_rejects_changed_reload_source_or_enable_without_repair() {
    for source in [0,4] {
        let mut initial = boot();
        initial.systick_control=source;
        let config = startup_config::PreparedConfig::capture(initial, Clock::StartConfigured).unwrap();
        initial.basepri=config.mask() as u32;
        for control in [0,1,2,3,4,5,6,7,0x10000,0x10004] {
            let mut s = initial;
            s.systick_control=control;
            let expected=if control&3!=0 {Err(Error::ClockAlreadyRunning)}
                else if control&4!=source {Err(Error::ClockChanged)} else {Ok(())};
            assert_eq!(config.validate_commit(s),expected);
            assert_eq!(s.systick_control,control);
        }
        for reload in [0,1,159_998,159_999,160_000,0xFF_FFFF,u32::MAX] {
            let mut s = initial;
            s.systick_reload=reload;
            assert_eq!(config.validate_commit(s),if reload==159_999 {Ok(())} else {Err(Error::ClockChanged)});
            assert_eq!(s.systick_reload,reload);
        }
    }
}

#[test]
fn unchanged_commit_never_takes_ownership_of_legacy_clock_configuration() {
    let config = startup_config::PreparedConfig::capture(boot(), Clock::Unchanged).unwrap();
    for ctrl in [0,1,2,3,4,7,0x10007,u32::MAX] {
        for reload in [0,1,159_999,u32::MAX] {
            let mut s = boot();
            s.basepri=config.mask() as u32;
            s.systick_control=ctrl;
            s.systick_reload=reload;
            assert_eq!(config.validate_commit(s),Ok(()));
        }
    }
}

#[test]
fn mask_blocks_both_switching_exceptions_but_never_the_bootstrap_svc() {
    for tick in 0..=255u8 {
        for pend in 0..=255u8 {
            let mut s = boot();
            s.systick_priority = tick;
            s.pendsv_priority = pend;
            let min = (tick & !1).min(pend & !1);
            assert_eq!(
                validate(s, Clock::StartConfigured),
                if min == 0 {
                    Err(Error::InvalidPriorities)
                } else {
                    Ok(min)
                }
            );
            if min != 0 {
                s.svc_priority = min - 1;
                assert_eq!(validate(s, Clock::StartConfigured), Ok(min));
                s.svc_priority = min;
                assert_eq!(
                    validate(s, Clock::StartConfigured),
                    Err(Error::InvalidPriorities)
                );
                s.svc_priority = 255;
                assert_eq!(validate(s, Clock::Unchanged), Err(Error::InvalidPriorities));
            }
        }
    }
}
#[test]
fn only_privileged_thread_using_msp_can_prepare_first_entry() {
    for exception in [1, 2, 3, 11, 14, 15, 16, u32::MAX] {
        let mut s = boot();
        s.exception = exception;
        assert_eq!(
            validate(s, Clock::StartConfigured),
            Err(Error::WrongContext)
        );
    }
    for control in [1, 2, 3, 5, 6, 7, u32::MAX] {
        let mut s = boot();
        s.control = control;
        assert_eq!(validate(s, Clock::Unchanged), Err(Error::WrongContext));
    }
    let mut s = boot();
    s.control = 4;
    assert_eq!(validate(s, Clock::StartConfigured), Ok(0xE0));
}
#[test]
fn masked_svc_or_fault_context_is_rejected_without_silently_unmasking() {
    for mask in [1, 0x80, 0xF0, u32::MAX] {
        for field in 0..3 {
            let mut s = boot();
            match field {
                0 => s.primask = mask,
                1 => s.faultmask = mask,
                _ => s.basepri = mask,
            };
            assert_eq!(
                validate(s, Clock::StartConfigured),
                Err(Error::InterruptsMasked)
            );
        }
    }
}
#[test]
fn configured_clock_requires_stopped_counter_and_interrupt_and_valid_reload() {
    for source in [0, 4] {
        for enabled in 0..4 {
            let mut s = boot();
            s.systick_control = source | enabled;
            assert_eq!(
                validate(s, Clock::StartConfigured),
                if enabled == 0 {
                    Ok(0xE0)
                } else {
                    Err(Error::ClockAlreadyRunning)
                }
            );
        }
    }
    for reload in [0, 0x100_0000, u32::MAX] {
        let mut s = boot();
        s.systick_reload = reload;
        assert_eq!(
            validate(s, Clock::StartConfigured),
            Err(Error::InvalidReload)
        );
    }
    for reload in [1, 159_999, 0xFF_FFFF] {
        let mut s = boot();
        s.systick_reload = reload;
        assert_eq!(validate(s, Clock::StartConfigured), Ok(0xE0));
    }
}
#[test]
fn legacy_start_leaves_clock_configuration_and_running_policy_to_the_caller() {
    for ctrl in [0, 3, 4, 7, 0x10007] {
        for reload in [0, 1, u32::MAX] {
            let mut s = boot();
            s.systick_control = ctrl;
            s.systick_reload = reload;
            assert_eq!(validate(s, Clock::Unchanged), Ok(0xE0));
        }
    }
}

#[test]
fn grouping_uses_preemption_bits_not_a_favorable_subpriority() {
    for implemented in 3..=8u8 {
        for group in 0..=7u8 {
            let preempt = (7 - group).min(implemented);
            let sub = implemented - preempt;
            for priority in 0..(1u16 << implemented) {
                let raw = (priority << (8 - implemented)) as u8;
                let expected = ((priority >> sub) << (sub + 8 - implemented)) as u8;
                let mut s = boot();
                s.priority_group = group;
                s.systick_priority = raw;
                s.pendsv_priority = raw;
                assert_eq!(
                    validate(s, Clock::StartConfigured),
                    if expected == 0 {
                        Err(Error::InvalidPriorities)
                    } else {
                        Ok(expected)
                    }
                );
                s.svc_priority = expected;
                assert_eq!(
                    validate(s, Clock::StartConfigured),
                    Err(Error::InvalidPriorities)
                );
            }
        }
    }
    for group in [8, u8::MAX] {
        let mut s = boot();
        s.priority_group = group;
        assert_eq!(
            validate(s, Clock::StartConfigured),
            Err(Error::InvalidPriorities)
        );
    }
    let mut s = boot();
    s.priority_group = 4;
    s.systick_priority = 0x30;
    s.pendsv_priority = 0x30;
    s.svc_priority = 0x20;
    assert_eq!(
        validate(s, Clock::StartConfigured),
        Err(Error::InvalidPriorities)
    );
}
