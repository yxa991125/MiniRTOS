use std::{env, fs, path::PathBuf};
#[path = "../../../src/firmware_identity.rs"]
mod identity;

fn main() {
    assert!(env::var_os("CARGO_FEATURE_BOARD_F411_NUCLEO").is_some(), "explicit F411 feature required");
    assert!(env::var_os("CARGO_FEATURE_TEST_IO").is_none(), "hardware probe cannot use test I/O");
    let name = env::var("CORTEXOS_TIMING_CASE").expect("formal TimingCase required");
    let variant = match name.as_str() {
        "wfi" => 1, "stopped" => 2, "prescaler" => 3, "sleep-gate" => 4,
        "reference-capture" => 5,
        "lse-capture" => 6,
        _ => panic!("unknown timing probe case"),
    };
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::copy("../../../memory/f411-nucleo.x", out.join("memory.x")).unwrap();
    fs::copy("../../../memory/firmware_identity.x", out.join("firmware_identity.x")).unwrap();
    fs::write(out.join("firmware_identity.bin"), identity::encode(1, identity::TIMING_PROBE, variant).unwrap()).unwrap();
    println!("cargo:rustc-env=CORTEXOS_TIMING_CASE={name}");
    println!("cargo:rustc-check-cfg=cfg(reference_capture)");
    println!("cargo:rustc-check-cfg=cfg(lse_capture)");
    if variant == 5 { println!("cargo:rustc-cfg=reference_capture"); }
    if variant == 6 { println!("cargo:rustc-cfg=lse_capture"); }
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tfirmware_identity.x");
    println!("cargo:rustc-link-arg=-Map={}", env::var("CORTEXOS_MAP_PATH").unwrap());
    println!("cargo:rerun-if-env-changed=CORTEXOS_TIMING_CASE");
    println!("cargo:rerun-if-env-changed=CORTEXOS_MAP_PATH");
    for path in ["../../../src/firmware_identity.rs", "../../../memory/f411-nucleo.x",
                 "../../../memory/firmware_identity.x", "../../../src/bsp/f411_timing.rs",
                 "../../../src/bsp/f411_timing_config.rs", "../../../src/arch/cortex_m/timing_clock.rs",
                 "../../../src/arch/cortex_m/timing_epoch.rs"] {
        println!("cargo:rerun-if-changed={path}");
    }
}
