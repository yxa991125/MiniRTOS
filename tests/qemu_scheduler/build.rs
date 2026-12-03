use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rustc-check-cfg=cfg(cortexos_uart_fixture)");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy("memory.x", out.join("memory.x")).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed=memory.x");
    for source in ["boot.S", "pendsv.S"] {
        println!("cargo:rerun-if-changed=../../src/arch/cortex_m/{source}");
    }
    cc::Build::new()
        .file("../../src/arch/cortex_m/boot.S")
        .file("../../src/arch/cortex_m/pendsv.S")
        .compile("cortexos_asm");
}
