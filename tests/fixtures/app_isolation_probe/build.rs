use std::{env, fs, path::PathBuf};
#[path = "../../../src/firmware_identity.rs"]
mod identity;
#[path = "src/contract.rs"]
mod contract;

fn main() {
    assert!(env::var_os("CARGO_FEATURE_BOARD_F411_NUCLEO").is_some());
    assert!(env::var_os("CARGO_FEATURE_MPU").is_some());
    let actor = env::var("CORTEXOS_APP_PROBE_ACTOR").expect("explicit actor required");
    let case = env::var("CORTEXOS_APP_PROBE_CASE").expect("explicit fault case required");
    let reference = env::var_os("CARGO_FEATURE_MPU_REFERENCE").is_some();
    let (role, variant) = if reference {
        let watchdog = env::var("CORTEXOS_APP_PROBE_WATCHDOG").expect("explicit watchdog policy required");
        let spec = contract::ReferenceSpec::named(&actor, &case, &watchdog).expect("unknown reference-fault selection");
        (identity::REFERENCE_FAULT_PROBE, spec.variant().unwrap())
    } else {
        assert!(env::var_os("CORTEXOS_APP_PROBE_WATCHDOG").is_none(), "watchdog policy belongs only to reference-fault-probe");
        (identity::APP_ISOLATION_PROBE, contract::Spec::named(&actor, &case).expect("unknown app-isolation selection").variant().unwrap())
    };
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::copy("../../../memory/f411-protected.x", out.join("memory.x")).unwrap();
    fs::copy("../../../memory/firmware_identity.x", out.join("firmware_identity.x")).unwrap();
    fs::write(out.join("firmware_identity.bin"), identity::encode(1, role, variant).unwrap()).unwrap();
    fs::write(out.join("selection.rs"), format!("pub const VARIANT:u32={variant};\n")).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tfirmware_identity.x");
    println!("cargo:rustc-link-arg=--undefined=APP_ISOLATION_SPEC");
    println!("cargo:rustc-link-arg=-Map={}", env::var("CORTEXOS_MAP_PATH").unwrap());
    for key in ["CORTEXOS_APP_PROBE_ACTOR", "CORTEXOS_APP_PROBE_CASE", "CORTEXOS_APP_PROBE_WATCHDOG", "CORTEXOS_MAP_PATH"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    println!("cargo:rustc-check-cfg=cfg(board_f103)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_timing_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_uart_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_reference_kernel_boundary)");
    if reference && variant >= 65 {
        println!("cargo:rustc-cfg=cortexos_reference_kernel_boundary");
        println!("cargo:rustc-link-arg=--wrap=__cortexos_validate_bootstrap");
    }
    let mut asm = cc::Build::new();
    asm.define("CORTEXOS_MPU", None);
    if reference { asm.define("CORTEXOS_REFERENCE_FAULT", None); }
    for name in ["boot.S", "pendsv.S", "fault.S", "msp.S"] {
        let path = format!("../../../src/arch/cortex_m/{name}");
        asm.file(&path);
        println!("cargo:rerun-if-changed={path}");
    }
    asm.file("src/access.S").compile("app_isolation_asm");
    println!("cargo:rustc-link-arg=--undefined=__cortexos_msp_paint");
    for path in ["../../../src/firmware_identity.rs", "../../../memory/f411-protected.x", "../../../memory/firmware_identity.x", "src/access.S"] {
        println!("cargo:rerun-if-changed={path}");
    }
}
