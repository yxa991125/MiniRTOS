use std::{env,fs,path::PathBuf};
#[path="../../../src/firmware_identity.rs"] mod identity;
#[path="src/contract.rs"] mod contract;
fn main() {
    assert!(env::var_os("CARGO_FEATURE_BOARD_F411_NUCLEO").is_some());
    assert!(env::var_os("CARGO_FEATURE_MPU_REFERENCE").is_some());
    let case=contract::Case::named(&env::var("CORTEXOS_STARTUP_CASE").expect("explicit startup case")).unwrap();
    let out=PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::copy("../../../memory/f411-protected.x",out.join("memory.x")).unwrap();
    fs::copy("../../../memory/firmware_identity.x",out.join("firmware_identity.x")).unwrap();
    fs::write(out.join("firmware_identity.bin"),identity::encode(1,identity::STARTUP_PROBE,case.0).unwrap()).unwrap();
    fs::write(out.join("selection.rs"),format!("pub const VARIANT:u32={};\n",case.0)).unwrap();
    println!("cargo:rustc-link-search={}",out.display());
    println!("cargo:rustc-link-arg=-Tfirmware_identity.x");
    println!("cargo:rustc-link-arg=--undefined=STARTUP_SPEC");
    println!("cargo:rustc-link-arg=--undefined=__cortexos_msp_paint");
    println!("cargo:rustc-link-arg=--wrap=SysTick");
    println!("cargo:rustc-link-arg=-Map={}",env::var("CORTEXOS_MAP_PATH").unwrap());
    for key in ["CORTEXOS_STARTUP_CASE","CORTEXOS_MAP_PATH"] {println!("cargo:rerun-if-env-changed={key}");}
    for cfg in ["board_f103","cortexos_uart_fixture","cortexos_timing_fixture","context_native_irq"] {
        println!("cargo:rustc-check-cfg=cfg({cfg})");}
    let mut asm=cc::Build::new();
    asm.define("CORTEXOS_MPU",None);
    for name in ["boot.S","pendsv.S","fault.S","msp.S"] {
        let path=format!("../../../src/arch/cortex_m/{name}");asm.file(&path);println!("cargo:rerun-if-changed={path}");}
    asm.compile("startup_probe_asm");
    for path in ["src/contract.rs","../../../src/firmware_identity.rs","../../../memory/f411-protected.x",
                 "../../../memory/firmware_identity.x"] {println!("cargo:rerun-if-changed={path}");}
}
