use cortexos_types::firmware_identity::{self, PROTECTED_BENCH, PROTECTED_REFERENCE};
use std::{env, fs, path::PathBuf};

pub fn build(role: u32) {
    let (board, memory) = match (cfg!(feature = "f411"), cfg!(feature = "f407")) {
        (true, false) => (1, "f411-nucleo.x"),
        (false, true) => (2, "f407vet6-c63a.x"),
        _ => panic!("select exactly one of f411 or f407"),
    };
    let memory = if matches!(role, PROTECTED_REFERENCE | PROTECTED_BENCH) {
        // Both parts have 512 KiB flash and 128 KiB contiguous main SRAM.
        "f411-protected.x"
    } else {
        memory
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let identity = firmware_identity::encode(board, role, 0).expect("invalid board/role");
    fs::write(out.join("firmware_identity.bin"), identity).unwrap();
    for (src, dest) in [
        (memory, "memory.x"),
        ("firmware_identity.x", "firmware_identity.x"),
    ] {
        let path = format!("../../memory/{src}");
        fs::copy(&path, out.join(dest)).unwrap();
        println!("cargo:rerun-if-changed={path}");
    }
    let map = env::var_os("CORTEXOS_MAP_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| out.join("CortexOS.map"));
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg-bins=-Map={}", map.display());
    println!("cargo:rustc-link-arg-bins=-Tfirmware_identity.x");
    println!("cargo:rerun-if-env-changed=CORTEXOS_MAP_PATH");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../shared/build.rs");
}
