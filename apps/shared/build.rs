use cortexos_types::firmware_identity::{self, PROTECTED_BENCH, PROTECTED_REFERENCE};
use std::{env, fs, io::Write, path::PathBuf};

pub fn build(role: u32) {
    let enabled = |feature| env::var_os(feature).is_some();
    let (board, normal, protected) = match (
        enabled("CARGO_FEATURE_F411"),
        enabled("CARGO_FEATURE_F407"),
        enabled("CARGO_FEATURE_F303"),
    ) {
        (true, false, false) => (1, "f411-nucleo.x", "f411-protected.x"),
        (false, true, false) => (2, "f407vet6-c63a.x", "f407-protected.x"),
        (false, false, true) if role == PROTECTED_REFERENCE && enabled("CARGO_FEATURE_P4_PARSE_REMOTE") =>
            (3, "f303-discovery.x", "f303-protected-p4.x"),
        (false, false, true) => (3, "f303-discovery.x", "f303-protected.x"),
        _ => panic!("select exactly one of f411, f407 or f303"),
    };
    let memory = if matches!(role, PROTECTED_REFERENCE | PROTECTED_BENCH) {
        protected
    } else {
        normal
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
    // Reject a swapped script even when both boards have identical geometry.
    let mut script = fs::OpenOptions::new()
        .append(true)
        .open(out.join("memory.x"))
        .unwrap();
    writeln!(
        script,
        "\nASSERT(__cortexos_board_id == {board}, \"wrong board memory script\");"
    )
    .unwrap();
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
