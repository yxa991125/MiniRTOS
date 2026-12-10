use std::{
    env, fs,
    path::{Path, PathBuf},
};
#[path = "src/firmware_identity.rs"]
mod firmware_identity;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(cortexos_uart_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_rpc_identity_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_timing_fixture)");
    println!("cargo:rustc-check-cfg=cfg(context_native_irq)");
    println!("cargo:rerun-if-env-changed=CORTEXOS_MAP_PATH");
    println!("cargo:rerun-if-env-changed=CORTEXOS_IDLE_READ_MODE");
    println!("cargo:rerun-if-env-changed=CORTEXOS_MPU_CASE");
    if env::var_os("CARGO_FEATURE_MPU_PROBE").is_some() {
        let case = env::var("CORTEXOS_MPU_CASE").unwrap_or_else(|_| "core".into());
        assert!(
            matches!(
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
            ),
            "unknown MPU probe case"
        );
        println!("cargo:rustc-env=CORTEXOS_MPU_CASE={case}");
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let map = env::var_os("CORTEXOS_MAP_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| out.join("CortexOS.map"));
    println!("cargo:rustc-link-arg=-Map={}", map.display());
    let board = select_board();
    let feature = |name: &str| env::var_os(format!("CARGO_FEATURE_{name}")).is_some();
    if feature("MPU_IDLE_READ_DIAGNOSTIC") {
        assert!(board == "f411-nucleo" && feature("MPU_LSE_PREPARED")
            && feature("MPU_REFERENCE_TIMING") && !feature("MPU_QUEUE_COST")
            && !feature("MPU_SVC_STAGES") && env::var("PROFILE").as_deref() == Ok("release"),
            "Idle read diagnostic requires unsegmented prepared F411 Release timing");
        let instruction = match env::var("CORTEXOS_IDLE_READ_MODE").as_deref() {
            Ok("awake") => "nop",
            Ok("wfi") => "wfi",
            _ => panic!("Idle read diagnostic requires explicit awake or wfi mode"),
        };
        fs::write(out.join("idle_read_wait.S"), format!(
            ".syntax unified\n.thumb\n.section .text.cortexos_idle_read_wait,\"ax\",%progbits\n.balign 2\n.global cortexos_idle_read_wait\n.type cortexos_idle_read_wait,%function\n.thumb_func\ncortexos_idle_read_wait:\n{instruction}\nbx lr\n.size cortexos_idle_read_wait,.-cortexos_idle_read_wait\n"
        )).unwrap();
    } else {
        assert!(env::var_os("CORTEXOS_IDLE_READ_MODE").is_none(),
            "Idle read mode requires the dedicated diagnostic feature");
    }
    if feature("MPU_LSE_PREPARED") {
        assert!(board == "f411-nucleo" && feature("MPU_REFERENCE_TIMING")
            && !feature("MPU_QUEUE_COST") && !feature("MPU_SVC_STAGES"),
            "prepared LSE requires the unsegmented F411 reference timing configuration");
    }
    let mut role = firmware_identity::role(firmware_identity::Features {
        mpu: feature("MPU"), probe: feature("MPU_PROBE"), layout: feature("MPU_LAYOUT"),
        entry_layout: feature("MPU_ENTRY_LAYOUT"), bench: feature("BENCH"), uart: feature("UART_PROBE"),
        timing: feature("MPU_TIMING"),
        reference: feature("MPU_REFERENCE"),
        rx_latency: feature("MPU_RX_LATENCY"),
    }).expect("incompatible firmware modes");
    if feature("MPU_BENCH") {
        assert!(board == "f411-nucleo" && role == firmware_identity::PROTECTED_REFERENCE
            && !feature("MPU_TIMING") && !feature("MPU_RX_LATENCY") && !feature("MPU_QUEUE_COST"),
            "mpu-bench requires F411 protected-reference without other measurement modes");
        role = firmware_identity::PROTECTED_BENCH;
    }
    if feature("MPU_QUEUE_COST") {
        assert!(board == "f411-nucleo" && role == firmware_identity::REFERENCE_TIMING
            && feature("MPU_SVC_ENVELOPE"), "queue-cost requires F411 reference envelope");
        assert!(feature("MPU_LSE_REFERENCE") && env::var("PROFILE").as_deref() == Ok("release"),
            "native queue-cost requires the release LSE measurement configuration");
        assert!(!feature("MPU_QUEUE_COST_FINE") || feature("MPU_SVC_STAGES"));
        role = firmware_identity::QUEUE_COST_PROBE;
    }
    if feature("MPU_LSE_REFERENCE") {
        assert!(board == "f411-nucleo" && matches!(role, firmware_identity::REFERENCE_TIMING | firmware_identity::QUEUE_COST_PROBE)
            && feature("MPU_SVC_ENVELOPE"), "LSE reference requires F411 reference timing with SVC envelope");
    }
    let board_id = match board.as_str() {
        "f411-nucleo" => 1, "f407vet6-c63a" => 2, "f303vct6-generic" => 3,
        "f103c8-bluepill" => 4, "f103rct6-generic" => 5,
        _ => panic!("unknown firmware identity board"),
    };
    let variant = if role == firmware_identity::MPU_PROBE {
        match env::var("CORTEXOS_MPU_CASE").unwrap_or_else(|_| "core".into()).as_str() {
            "core" => 1, "kernel" => 2, "cross-domain" => 3, "peripheral" => 4,
            "guard" => 5, "execute" => 6, "stale-region" => 7, "rpc" => 8, "sender" => 9,
            _ => panic!("unknown firmware identity probe case"),
        }
    } else if role == firmware_identity::QUEUE_COST_PROBE {
        if feature("MPU_QUEUE_COST_FINE") { 2 } else if feature("MPU_SVC_STAGES") { 1 } else { 3 }
    } else { 0 };
    let identity = firmware_identity::encode(board_id, role, variant)
        .expect("unsupported firmware board/mode identity");
    fs::write(out.join("firmware_identity.bin"), identity).unwrap();
    fs::copy("memory/firmware_identity.x", out.join("firmware_identity.x")).unwrap();
    println!("cargo:rustc-link-arg=-Tfirmware_identity.x");
    println!("cargo:rerun-if-changed=src/firmware_identity.rs");
    println!("cargo:rerun-if-changed=memory/firmware_identity.x");
    let entry_audit = env::var_os("CARGO_FEATURE_MPU_ENTRY_LAYOUT").is_some();
    if entry_audit {
        assert!(board == "f411-nucleo", "normal-entry audit requires F411");
        for incompatible in ["MPU_PROBE", "BENCH", "UART_PROBE"] {
            assert!(
                env::var_os(format!("CARGO_FEATURE_{incompatible}")).is_none(),
                "normal-entry audit cannot be combined with {incompatible}"
            );
        }
        println!("cargo:rustc-link-arg=--wrap=Reset");
        println!("cargo:rustc-link-arg=--entry=__wrap_Reset");
        for root in [
            "CORTEXOS_ENTRY_AUDIT_RESET",
            "CORTEXOS_LAYOUT_ROOT",
            "CORTEXOS_LAYOUT_RECORDS",
            "CORTEXOS_CONTEXT_LAYOUT",
        ] {
            println!("cargo:rustc-link-arg=--undefined={root}");
        }
    }
    let board_memory = if env::var_os("CARGO_FEATURE_MPU").is_some() && board == "f411-nucleo" {
        "memory/f411-protected.x".to_string()
    } else {
        format!("memory/{board}.x")
    };
    if !Path::new(&board_memory).exists() {
        panic!(
            "missing memory script for board feature '{board}': expected {}",
            board_memory
        );
    }

    fs::copy(&board_memory, out.join("memory.x")).unwrap();

    println!("cargo:rustc-check-cfg=cfg(board_f103)");
    if board.starts_with("f103") {
        println!("cargo:rustc-cfg=board_f103");
    }
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed={}", board_memory);
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/arch/cortex_m/boot.S");
    println!("cargo:rerun-if-changed=src/arch/cortex_m/pendsv.S");

    // The standalone UART image has no scheduler or SVC service owner.
    if feature("UART_PROBE") {
        return;
    }
    let mut asm = cc::Build::new();
    if feature("MPU") { asm.define("CORTEXOS_MPU", None); }
    if feature("MPU_TIMING") { asm.define("CORTEXOS_MPU_TIMING", None); }
    if feature("MPU_SVC_ENVELOPE") { asm.define("CORTEXOS_SVC_ENVELOPE", None); }
    if feature("MPU_TIMING") {
        let mask_source=if feature("MPU_REFERENCE_TIMING") {"src/arch/cortex_m/timing_mask_reference.S"} else {"src/arch/cortex_m/timing_mask.S"};
        asm.file(mask_source);
        println!("cargo:rerun-if-changed={mask_source}");
        println!("cargo:rustc-link-arg=--wrap=__cpsid");
        println!("cargo:rustc-link-arg=--wrap=__cpsie");
        if feature("MPU_REFERENCE_TIMING") {
            println!("cargo:rustc-link-arg=--wrap=__basepri_max");
            println!("cargo:rustc-link-arg=--wrap=__basepri_w");
        }
    }
    asm.file("src/arch/cortex_m/boot.S")
        .file("src/arch/cortex_m/pendsv.S");
    if env::var_os("CARGO_FEATURE_MPU").is_some() {
        asm.file("src/arch/cortex_m/fault.S");
        asm.file("src/arch/cortex_m/msp.S");
        println!("cargo:rustc-link-arg=--undefined=__cortexos_msp_paint");
    }
    if entry_audit {
        asm.file("src/arch/cortex_m/audit_reset.S");
    }
    println!("cargo:rerun-if-changed=src/arch/cortex_m/fault.S");
    println!("cargo:rerun-if-changed=src/arch/cortex_m/msp.S");
    println!("cargo:rerun-if-changed=src/arch/cortex_m/audit_reset.S");
    asm.compile("cortexos_asm");
}

fn select_board() -> String {
    let mut boards: Vec<String> = env::vars_os()
        .filter_map(|(key, _)| {
            let key = key.to_string_lossy();
            let suffix = key.strip_prefix("CARGO_FEATURE_BOARD_")?;
            Some(suffix.to_ascii_lowercase().replace('_', "-"))
        })
        .collect();

    boards.sort();
    boards.dedup();

    match boards.as_slice() {
        [] => panic!("no board feature enabled"),
        [single] => single.clone(),
        many => panic!("multiple board features enabled: {}", many.join(", ")),
    }
}
