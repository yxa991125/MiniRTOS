#[test]
fn boundary_modules_bind_production_implementations_without_a_second_kernel() {
    let original=include_str!("../../apps/shared/task.rs").replace("\r\n", "\n");
    let overlay=include_str!("../../tests/fixtures/app_isolation_probe/src/task_boundary.rs");
    for name in ["context", "protection"] {
        let direct = format!("#[path = \"{name}.rs\"]\npub mod {name};");
        let binding = format!("#[path = \"../../../../apps/shared/{name}.rs\"] pub mod {name};");
        assert_eq!(original.matches(&direct).count(), 1);
        assert_eq!(overlay.matches(&binding).count(), 1);
    }
    let sync=include_str!("../../tests/fixtures/app_isolation_probe/src/sync_boundary.rs");
    for name in ["event", "semaphore", "mutex"] {
        assert_eq!(sync.matches(&format!("pub use cortexos_core::sync::{name};")).count(), 1);
    }
    assert_eq!(sync.lines().count(), 3);
    assert!(original.contains("pub use cortexos_core::task::{scheduler, tcb};"));
    for binding in ["cortexos_core::task::scheduler", "cortexos_core::task::image",
        "cortexos_core::task::tcb", "cortexos_arch_cm::critical", "cortexos_isolation::fault"] {
        assert_eq!(overlay.matches(&format!("use {binding};")).count(), 1);
    }
    for name in ["diagnostics", "domain", "fault_text", "health", "stack_sample", "message",
                 "rpc", "service_policy", "syscall_abi", "user_buffer", "uart", "wait"] {
        assert_eq!(overlay.matches(&format!("pub use cortexos_types::{name};")).count(), 1);
    }
    assert_eq!(overlay.lines().count(), 19);
    assert!(!overlay.contains("include!(") && !sync.contains("include!("));
    let wrapper = include_str!("../../tests/fixtures/app_isolation_probe/src/trusted_boundary.rs");
    assert!(wrapper.contains("scheduler::boundary_table_fault(||"));
    assert!(wrapper.contains("held_then_fault(crate::task::scheduler::boundary_table_held())"));
    assert_eq!(wrapper.matches("scheduler::boundary_table_held()").count(), 2);
    for main in [
        include_str!("../../apps/app-protected-ref/src/main.rs"),
        include_str!("../../apps/app-protected-bench/src/main.rs"),
        include_str!("../../apps/app-bench/src/main.rs"),
        include_str!("../../apps/app-default/src/main.rs"),
    ] {
        for layer in ["core", "isolation", "services"] {
            assert!(main.contains(&format!("assert!(!cortexos_{layer}::FIXTURES_ENABLED")));
        }
    }
    assert!(!cortexos_core::FIXTURES_ENABLED);
    assert!(!cortexos_isolation::FIXTURES_ENABLED);
    assert!(!cortexos_services::FIXTURES_ENABLED);
    assert!(original.contains("pub use cortexos_isolation::fault;"));
    assert!(include_str!("../../apps/shared/log.rs").contains("log::fault_write_record::<Platform>"));
    let log=include_str!("../../tests/fixtures/app_isolation_probe/src/log_boundary.rs");
    assert_eq!(log.matches("include!(\"../../../../apps/shared/log.rs\")").count(),1);
    assert_eq!(log.matches("use cortexos_services::log::boundary_logger_held;").count(), 1);
    assert!(!log.contains("LOG_LOCK"));
    assert!(log.find("record_published(record)").unwrap()<log.find("production::fault_write_record(record,privilege)").unwrap());
    assert!(log.find("production::fault_write_record(record,privilege)").unwrap()<log.find("diagnostic_returned()").unwrap());
}

#[test]
fn privileged_test_bindings_require_the_dedicated_build_cfg_and_wrap() {
    let main=include_str!("../../tests/fixtures/app_isolation_probe/src/main.rs");
    let build=include_str!("../../tests/fixtures/app_isolation_probe/build.rs");
    let reference = build.find(r#"assert!(env::var_os("CARGO_FEATURE_MPU_REFERENCE").is_some())"#).unwrap();
    assert!(reference < build.find("if variant >= 65").unwrap());
    assert!(build.contains("--wrap=__cortexos_validate_bootstrap"));
    for path in ["task_boundary.rs","sync_boundary.rs","log_boundary.rs"] {
        let at=main.find(path).unwrap();
        let prefix=&main[..at];
        assert!(prefix.rsplit_once("#[cfg(").unwrap().1.starts_with("cortexos_reference_kernel_boundary)"));
    }
    let wrapper=include_str!("../../tests/fixtures/app_isolation_probe/src/trusted_boundary.rs");
    assert!(wrapper.find("__real___cortexos_validate_bootstrap();").unwrap()<wrapper.find("APP_BOUNDARY_STATE[0].store").unwrap());
    assert!(wrapper.find("IndependentWatchdog {return;}").unwrap()<wrapper.find("APP_BOUNDARY_STATE[0].store").unwrap());
}
#[allow(dead_code)]
use cortexos_types::startup_config;


#[test]
fn boundary_observation_uses_prepared_boot_mask_not_runtime_critical_mask() {
    use startup_config::{ClockStart,PreparedConfig,Snapshot};
    let implemented=0xF0;
    let state=Snapshot {exception:0,control:0,primask:0,faultmask:0,basepri:0,priority_group:0,
        svc_priority:0x10,systick_priority:0xFE & implemented,pendsv_priority:0xFF & implemented,
        systick_control:4,systick_reload:83999};
    let prepared=PreparedConfig::capture(state,ClockStart::StartConfigured).unwrap();
    assert_eq!(prepared.mask(),0xF0);
    assert_ne!(prepared.mask(),0x10);
    let fixture=include_str!("../../tests/fixtures/app_isolation_probe/src/trusted_boundary.rs");
    assert!(fixture.contains("assert_eq!(bootstrap_mask,0xF0)"));
    assert!(fixture.contains("store(bootstrap_mask as u32"));
}
