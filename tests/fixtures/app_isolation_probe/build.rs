use std::{env, fs, path::PathBuf};
use cortexos_types::firmware_identity as identity;
#[path = "src/contract.rs"]
mod contract;

fn main() {
    assert!(env::var_os("CARGO_FEATURE_BOARD_F411_NUCLEO").is_some());
    assert!(env::var_os("CARGO_FEATURE_MPU").is_some());
    let actor = env::var("CORTEXOS_APP_PROBE_ACTOR").expect("explicit actor required");
    let case = env::var("CORTEXOS_APP_PROBE_CASE").expect("explicit fault case required");
    assert!(env::var_os("CARGO_FEATURE_MPU_REFERENCE").is_some());
    let watchdog = env::var("CORTEXOS_APP_PROBE_WATCHDOG").expect("explicit watchdog policy required");
    let spec = contract::ReferenceSpec::named(&actor, &case, &watchdog).expect("unknown reference-fault selection");
    let role = identity::REFERENCE_FAULT_PROBE;
    let variant = spec.variant().unwrap();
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
    println!("cargo:rustc-check-cfg=cfg(cortexos_uart_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_reference_kernel_boundary)");
    if variant >= 65 {
        println!("cargo:rustc-cfg=cortexos_reference_kernel_boundary");
        println!("cargo:rustc-link-arg=--wrap=__cortexos_validate_bootstrap");
    }
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("arm") {
        cc::Build::new()
            .define("CORTEXOS_MPU", None)
            .define("CORTEXOS_REFERENCE_FAULT", None)
            .file("src/access.S")
            .compile("app_isolation_asm");
    }
    for path in ["../../../crates/cortexos-types/src/firmware_identity.rs", "../../../memory/f411-protected.x", "../../../memory/firmware_identity.x", "src/access.S"] {
        println!("cargo:rerun-if-changed={path}");
    }
}
