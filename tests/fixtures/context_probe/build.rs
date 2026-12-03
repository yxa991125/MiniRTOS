use std::{env, fs, path::PathBuf};
#[path = "../../../src/firmware_identity.rs"] mod identity;
#[path = "src/contract.rs"] mod contract;

fn main() {
    assert!(env::var_os("CARGO_FEATURE_BOARD_F411_NUCLEO").is_some());
    assert!(env::var_os("CARGO_FEATURE_MPU_REFERENCE").is_some());
    let case = contract::Case::named(&env::var("CORTEXOS_CONTEXT_CASE").expect("explicit context case required"))
        .expect("unsupported context case");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::copy("../../../memory/f411-protected.x", out.join("memory.x")).unwrap();
    fs::copy("../../../memory/firmware_identity.x", out.join("firmware_identity.x")).unwrap();
    fs::write(out.join("firmware_identity.bin"), identity::encode(1, identity::CONTEXT_PROBE, case.0).unwrap()).unwrap();
    fs::write(out.join("selection.rs"), format!("pub const VARIANT:u32={};\n", case.0)).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg=-Tfirmware_identity.x");
    println!("cargo:rustc-link-arg=--undefined=CONTEXT_SPEC");
    println!("cargo:rustc-link-arg=--undefined=__cortexos_msp_paint");
    println!("cargo:rustc-link-arg=--wrap=SysTick");
    println!("cargo:rustc-link-arg=--wrap=__cortexos_memory_fault");
    println!("cargo:rustc-check-cfg=cfg(context_native_irq)");
    println!("cargo:rustc-check-cfg=cfg(context_trusted_mixed)");
    println!("cargo:rustc-check-cfg=cfg(context_native_boundary)");
    if case.0 >= 9 {
        println!("cargo:rustc-cfg=context_native_boundary");
        println!("cargo:rustc-link-arg=--wrap=__cortexos_switch_context");
    }
    if case.0 == 1 {
        println!("cargo:rustc-cfg=context_trusted_mixed");
        println!("cargo:rustc-link-arg=--wrap=__cortexos_switch_context");
        cc::Build::new().file("src/mixed.S").compile("mixed_context_asm");
    }
    for path in ["src/mixed.rs", "src/mixed.S", "src/boundary.rs"] { println!("cargo:rerun-if-changed={path}"); }
    if (5..=8).contains(&case.0) {
        println!("cargo:rustc-cfg=context_native_irq");
        cc::Build::new().file("../../qemu_mpu/src/irq_fixture.S")
            .define("NESTED_HANDLER", "EXTI0")
            .define("NESTED_PEND_ADDRESS", "0xE000E200")
            .define("NESTED_PEND_MASK", "64").compile("native_irq_asm");
    }
    println!("cargo:rustc-link-arg=-Map={}", env::var("CORTEXOS_MAP_PATH").unwrap());
    for key in ["CORTEXOS_CONTEXT_CASE", "CORTEXOS_MAP_PATH"] { println!("cargo:rerun-if-env-changed={key}"); }
    for cfg in ["board_f103", "cortexos_timing_fixture", "cortexos_uart_fixture"] {
        println!("cargo:rustc-check-cfg=cfg({cfg})");
    }
    let mut asm = cc::Build::new();
    asm.define("CORTEXOS_MPU", None);
    if case.0 == 1 {
        assert_eq!(contract::ROUNDS, 64);
        asm.define("CORTEXOS_FP_IDLE_WINDOW", None)
            .define("CORTEXOS_FP_IDLE_AFTER", "63")
            .define("CORTEXOS_FP_IDLE_MS", "10");
    }
    for name in ["boot.S", "pendsv.S", "fault.S", "msp.S"] {
        let path = format!("../../../src/arch/cortex_m/{name}");
        asm.file(&path);
        println!("cargo:rerun-if-changed={path}");
    }
    let shared = "../../qemu_mpu/src/fp_fixture.S";
    asm.file(shared).compile("context_probe_asm");
    for path in [shared, "../../qemu_mpu/src/irq_fixture.S", "../../qemu_mpu/src/irq_case.rs",
                 "src/contract.rs", "src/irq.rs", "../../../src/firmware_identity.rs",
                 "../../../memory/f411-protected.x", "../../../memory/firmware_identity.x"] {
        println!("cargo:rerun-if-changed={path}");
    }
}
