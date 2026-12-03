use std::{env, fs, path::PathBuf};
#[path = "src/contract.rs"]
mod contract;
#[path = "../../../src/firmware_identity.rs"]
mod identity;
fn main() {
    assert!(env::var_os("CARGO_FEATURE_BOARD_F411_NUCLEO").is_some());
    assert!(env::var_os("CARGO_FEATURE_MPU_REFERENCE").is_some());
    let name = env::var("CORTEXOS_UART_DEADLINE_CASE").expect("explicit native UART case required");
    let case = contract::named(&name).expect("unknown native UART case");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    for file in ["f411-protected.x", "firmware_identity.x"] {
        fs::copy(
            format!("../../../memory/{file}"),
            out.join(if file == "f411-protected.x" {
                "memory.x"
            } else {
                file
            }),
        )
        .unwrap();
    }
    fs::write(
        out.join("firmware_identity.bin"),
        identity::encode(1, identity::UART_DEADLINE_PROBE, case.0 as u32 + 1).unwrap(),
    )
    .unwrap();
    fs::write(
        out.join("selection.rs"),
        format!("pub const VARIANT:u32={};\n", case.0 + 1),
    )
    .unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tfirmware_identity.x");
    println!("cargo:rustc-link-arg=--undefined=UART_DEADLINE_SPEC");
    println!("cargo:rustc-link-arg=--undefined=__cortexos_msp_paint");
    println!("cargo:rustc-link-arg=--wrap=__cortexos_syscall");
    println!(
        "cargo:rustc-link-arg=-Map={}",
        env::var("CORTEXOS_MAP_PATH").unwrap()
    );
    println!("cargo:rustc-cfg=cortexos_uart_fixture");
    for cfg in [
        "board_f103",
        "cortexos_uart_fixture",
        "cortexos_timing_fixture",
        "context_native_irq",
    ] {
        println!("cargo:rustc-check-cfg=cfg({cfg})");
    }
    for name in ["CORTEXOS_UART_DEADLINE_CASE", "CORTEXOS_MAP_PATH"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let mut asm = cc::Build::new();
    asm.define("CORTEXOS_MPU", None);
    for name in ["boot.S", "pendsv.S", "fault.S", "msp.S"] {
        let path = format!("../../../src/arch/cortex_m/{name}");
        asm.file(&path);
        println!("cargo:rerun-if-changed={path}");
    }
    asm.compile("uart_deadline_asm");
    for name in [
        "src/contract.rs",
        "../../qemu_mpu/src/uart_deadline_case.rs",
        "../../../src/firmware_identity.rs",
        "../../../memory/f411-protected.x",
        "../../../memory/firmware_identity.x",
    ] {
        println!("cargo:rerun-if-changed={name}");
    }
}
