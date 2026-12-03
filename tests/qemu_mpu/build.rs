use std::{env, fs, path::PathBuf};
#[path="src/case_kind.rs"]
mod case_kind;
fn main() {
    let case = env::var("CORTEXOS_MPU_CASE").unwrap_or("core".into());
    if env::var_os("CARGO_FEATURE_REFERENCE_AUTHORIZATION").is_some() {
        assert_eq!(case, "reference-app", "Reference authorization requires the reference binary");
        for feature in ["MPU_PROBE", "MPU_TIMING", "REFERENCE_PRESSURE", "REFERENCE_ISOLATION", "REFERENCE_PREFLIGHT"] {
            assert!(env::var_os(format!("CARGO_FEATURE_{feature}")).is_none(),
                "Reference authorization is an exclusive non-timing fixture");
        }
    }
    if env::var_os("CARGO_FEATURE_REFERENCE_ISOLATION").is_some() {
        assert_eq!(case, "reference-app", "Reference isolation requires the reference binary");
        for feature in ["MPU_PROBE", "MPU_TIMING", "REFERENCE_PRESSURE"] {
            assert!(env::var_os(format!("CARGO_FEATURE_{feature}")).is_none(),
                "Reference isolation cannot mix prototype, timing or pressure fixtures");
        }
    }
    assert!(env::var_os("CARGO_FEATURE_UART_PRESSURE").is_none() || case == "uart-wrap",
        "UART pressure is an explicit uart-wrap-only fixture");
    assert!(env::var_os("CARGO_FEATURE_QUEUE_PRESSURE").is_none() || case == "queue-wrap",
        "Queue pressure is an explicit queue-wrap-only fixture");
    assert!(env::var_os("CARGO_FEATURE_RPC_REPLY_PRESSURE").is_none() || case == "rpc-wrap",
        "RPC reply pressure is an explicit rpc-wrap-only fixture");
    assert!(env::var_os("CARGO_FEATURE_RPC_SUBMIT_PRESSURE").is_none() || case == "rpc-submit",
        "RPC submit pressure is an explicit rpc-submit-only fixture");
    assert!(env::var_os("CARGO_FEATURE_WAIT_PRESSURE").is_none() || case == "wait-wrap",
        "Wait pressure is an explicit wait-wrap-only fixture");
    assert!(env::var_os("CARGO_FEATURE_OUTPUT_PRESSURE").is_none() || case == "tx-worker",
        "Output pressure is an explicit tx-worker-only fixture");
    if env::var_os("CARGO_FEATURE_REFERENCE_PRESSURE").is_some(){
        assert_eq!(case,"reference-app","Reference pressure requires the reference binary");
        assert!(env::var_os("CARGO_FEATURE_MPU_PROBE").is_none()&&env::var_os("CARGO_FEATURE_MPU_TIMING").is_none(),
            "Reference pressure cannot enable prototype dispatch or timing instrumentation");
    }
    if case == "protected-startup" {
        assert!(env::var_os("CARGO_FEATURE_MPU_PROBE").is_none(),
            "production startup fixture must not compile prototype dispatch");
    }
    println!("cargo:rustc-check-cfg=cfg(cortexos_timing_fixture)");
    let timing = env::var_os("CARGO_FEATURE_TIMING_HOOKS").is_some();
    let reference_timing=env::var_os("CARGO_FEATURE_MPU_REFERENCE_TIMING").is_some();
    let svc_envelope=env::var_os("CARGO_FEATURE_MPU_SVC_ENVELOPE").is_some();
    assert!(!svc_envelope || reference_timing,"SVC envelope requires reference timing test I/O");
    let svc_entry_scratch=env::var_os("CARGO_FEATURE_SVC_ENTRY_SCRATCH").is_some();
    assert!(!svc_entry_scratch || svc_envelope,"SVC scratch fixture requires reference envelope test I/O");
    assert_eq!(timing,env::var_os("CARGO_FEATURE_MPU_TIMING").is_some(),"timing hooks require the fixture feature");
    if timing {
        assert_eq!(case,if reference_timing{"reference-app"}else{"protected-startup"},"timing hooks require the selected production startup");
        assert!(env::var_os("CARGO_FEATURE_MPU_PROBE").is_none(),"timing fixture must use normal authorization");
        println!("cargo:rustc-cfg=cortexos_timing_fixture");
    }
    let cases = [
        "core",
        "kernel",
        "cross-domain",
        "peripheral",
        "guard",
        "execute",
        "stale-region",
        "rpc",
        "rpc-identity",
        "rpc-deadline",
        "rpc-wrap",
        "rpc-accept",
        "rpc-submit",
        "sender",
        "uart",
        "uart-wrap",
        "queue-wrap",
        "wait-wrap",
        "uart-multi",
        "normal-abi",
        "snapshot-context",
        "data-context",
        "data-errors",
        "output",
        "health",
        "rx-stats",
        "health-worker",
        "tx-worker",
        "sender-worker",
        "rx-worker",
        "command-worker",
        "boot-pending",
        "boot-rollback",
        "protected-startup",
        "fp-context",
        "fp-denied",
        "fp-revoked",
        "domain-matrix",
        "fault-matrix",
        "irq-context",
        "msp-watermark",
        "timing-epoch",
        "reference-app",
    ];
    assert!(cases.contains(&case.as_str()), "unsupported QEMU MPU case");
    let reference = env::var_os("CARGO_FEATURE_MPU_REFERENCE").is_some();
    assert_eq!(reference, case == "reference-app", "reference case requires its own feature and binary");
    if reference {
        assert!(env::var_os("CARGO_FEATURE_MPU_PROBE").is_none(), "reference must not compile prototype dispatch");
        println!("cargo:rustc-link-arg=--wrap=__cortexos_syscall");
    }
    if case == "fault-matrix" {
        println!("cargo:rustc-link-arg=--wrap=__cortexos_memory_fault");
        println!("cargo:rustc-link-arg=--wrap=__cortexos_switch_context");
    }
    assert_eq!(env::var_os("CARGO_FEATURE_TIMING_EPOCH").is_some(), case == "timing-epoch",
        "timing epoch requires its own binary and case");
    if case == "timing-epoch" {
        assert!(env::var_os("CARGO_FEATURE_MPU").is_none(), "clock component fixture is not an MPU firmware");
    }
    println!("cargo:rerun-if-changed=src/case_kind.rs");
    println!("cargo:rustc-check-cfg=cfg(cortexos_success_fixture)");
    if case_kind::reports_success(&case){println!("cargo:rustc-cfg=cortexos_success_fixture");}
    assert!(env::var_os("CARGO_FEATURE_JOINT_LOAD").is_none() || case == "protected-startup",
        "joint load is a protected-startup-only fixture family");
    if case == "normal-abi" {
        assert!(env::var_os("CARGO_FEATURE_NORMAL_ABI").is_some(), "normal ABI binary required");
        assert!(env::var_os("CARGO_FEATURE_MPU_PROBE").is_none(), "normal ABI must not compile prototype dispatch");
    } else {
        assert!(env::var_os("CARGO_FEATURE_NORMAL_ABI").is_none(), "normal ABI feature requires its dedicated case");
    }
    assert_eq!(env::var_os("CARGO_FEATURE_SNAPSHOT_CONTEXT").is_some(),case=="snapshot-context",
        "snapshot context requires its dedicated feature and case");
    if case=="snapshot-context"{assert!(env::var_os("CARGO_FEATURE_MPU_PROBE").is_none(),"snapshot context must not compile prototype dispatch");}
    assert_eq!(env::var_os("CARGO_FEATURE_DATA_CONTEXT").is_some(),matches!(case.as_str(),"data-context"|"data-errors"),
        "data context requires its dedicated feature and case");
    assert_eq!(env::var_os("CARGO_FEATURE_DATA_ERRORS").is_some(),case=="data-errors","data errors requires its own compilation family");
    if matches!(case.as_str(),"data-context"|"data-errors"){assert!(env::var_os("CARGO_FEATURE_MPU_PROBE").is_none(),"data context must not compile prototype dispatch");}
    let values = cases.map(|value| format!("\"{value}\"")).join(",");
    println!("cargo:rustc-check-cfg=cfg(cortexos_case, values({values}))");
    println!("cargo:rustc-cfg=cortexos_case=\"{case}\"");
    println!("cargo:rustc-check-cfg=cfg(cortexos_uart_deadline_fixture)");
    if matches!(case.as_str(),"uart"|"uart-wrap") {println!("cargo:rustc-cfg=cortexos_uart_deadline_fixture");}
    println!("cargo:rustc-check-cfg=cfg(cortexos_rpc_deadline_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_rpc_identity_fixture)");
    if case == "rpc-identity" {
        assert!(env::var_os("CARGO_FEATURE_MPU_PROBE").is_some(), "RPC identity uses the bounded probe result transport");
        println!("cargo:rustc-cfg=cortexos_rpc_identity_fixture");
    }
    if matches!(case.as_str(), "rpc-deadline" | "rpc-wrap") {
        println!("cargo:rustc-cfg=cortexos_rpc_deadline_fixture");
    }
    println!("cargo:rustc-check-cfg=cfg(board_f103)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_uart_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_rx_worker_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_command_worker_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_fp_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_base_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_probe_frame_fixture)");
    if matches!(case.as_str(), "core" | "kernel" | "cross-domain" | "peripheral" | "guard" | "execute" | "uart") {
        println!("cargo:rustc-cfg=cortexos_probe_frame_fixture");
    }
    if matches!(
        case.as_str(),
        "core"
            | "kernel"
            | "cross-domain"
            | "peripheral"
            | "guard"
            | "execute"
            | "stale-region"
            | "rpc"
            | "sender"
    ) {
        println!("cargo:rustc-cfg=cortexos_base_fixture");
    }
    if matches!(case.as_str(), "fp-context" | "fp-denied" | "fp-revoked") {
        println!("cargo:rustc-cfg=cortexos_fp_fixture");
    }
    if matches!(case.as_str(), "command-worker" | "boot-pending" | "boot-rollback" | "protected-startup") {
        println!("cargo:rustc-cfg=cortexos_command_worker_fixture");
    }
    if case == "rx-worker" {
        println!("cargo:rustc-cfg=cortexos_rx_worker_fixture");
    }
    println!("cargo:rustc-cfg=cortexos_uart_fixture");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy("../../memory/f411-protected.x", out.join("memory.x")).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed=../../memory/f411-protected.x");
    println!("cargo:rerun-if-env-changed=CORTEXOS_MPU_CASE");
    println!("cargo:rustc-env=CORTEXOS_MPU_CASE={}", case);
    if case == "timing-epoch" { return; }
    let mut asm = cc::Build::new();
    if env::var_os("CARGO_FEATURE_MPU").is_some() { asm.define("CORTEXOS_MPU", None); }
    if timing { asm.define("CORTEXOS_MPU_TIMING", None); }
    if svc_envelope { asm.define("CORTEXOS_SVC_ENVELOPE", None); }
    if svc_entry_scratch {
        asm.file("src/svc_entry_scratch.S");
        println!("cargo:rerun-if-changed=src/svc_entry_scratch.S");
        println!("cargo:rustc-link-arg=--wrap=SVCall");
    }
    let map = env::var_os("CORTEXOS_QEMU_MAP_PATH").map(PathBuf::from)
        .unwrap_or_else(|| out.join("firmware.map"));
    println!("cargo:rerun-if-env-changed=CORTEXOS_QEMU_MAP_PATH");
    println!("cargo:rustc-link-arg=-Map={}", map.display());
    if timing {
        let file=if reference_timing{"../../src/arch/cortex_m/timing_mask_reference.S"}else{"../../src/arch/cortex_m/timing_mask.S"};
        asm.file(file);
        println!("cargo:rerun-if-changed={file}");
        println!("cargo:rustc-link-arg=--wrap=__cpsid");
        println!("cargo:rustc-link-arg=--wrap=__cpsie");
        if reference_timing {
            println!("cargo:rustc-link-arg=--wrap=__basepri_max");
            println!("cargo:rustc-link-arg=--wrap=__basepri_w");
        }
    }
    if matches!(case.as_str(),"data-context"|"data-errors"){println!("cargo:rerun-if-changed=src/data_context.S");asm.file("src/data_context.S");}
    if case=="snapshot-context"{
        println!("cargo:rerun-if-changed=src/snapshot_context.S");
        asm.file("src/snapshot_context.S");
    }
    if case == "irq-context" {
        println!("cargo:rerun-if-changed=src/irq_fixture.S");
        asm.file("src/irq_fixture.S");
    }
    if matches!(case.as_str(), "fp-context" | "fp-denied" | "fp-revoked") {
        println!("cargo:rerun-if-changed=src/fp_fixture.S");
        asm.file("src/fp_fixture.S");
    }
    if case == "fp-context" {
        println!("cargo:rustc-cfg=context_trusted_mixed");
        println!("cargo:rustc-link-arg=--wrap=__cortexos_switch_context");
        for file in ["../fixtures/context_probe/src/mixed.rs", "../fixtures/context_probe/src/mixed.S"] {
            println!("cargo:rerun-if-changed={file}");
        }
        asm.file("../fixtures/context_probe/src/mixed.S");
    }
    println!("cargo:rustc-check-cfg=cfg(context_trusted_mixed)");
    println!("cargo:rustc-link-arg=--undefined=__cortexos_msp_paint");
    for file in ["boot.S", "pendsv.S", "fault.S", "msp.S"] {
        let file = format!("../../src/arch/cortex_m/{file}");
        println!("cargo:rerun-if-changed={file}");
        asm.file(file);
    }
    asm.compile("cortexos_asm");
}
