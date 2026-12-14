use std::env;

fn main() {
    for file in ["asm/boot.S", "asm/pendsv.S", "asm/fault.S", "asm/msp.S"] {
        println!("cargo:rerun-if-changed={file}");
    }
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("arm") {
        return;
    }

    let mut asm = cc::Build::new();
    asm.file("asm/boot.S").file("asm/pendsv.S");
    if env::var_os("CARGO_FEATURE_MPU").is_some() {
        asm.define("CORTEXOS_MPU", None)
            .file("asm/fault.S")
            .file("asm/msp.S");
    }
    // cortex-m-rt's PROVIDE defaults do not force archive member extraction.
    asm.link_lib_modifier("+whole-archive").compile("cortexos_asm");
}
