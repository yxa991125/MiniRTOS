use std::{
    env, fs,
    path::{Path, PathBuf},
};
#[path = "src/firmware_identity.rs"]
mod firmware_identity;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(cortexos_mpu_probe)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_uart_fixture)");
    println!("cargo:rustc-check-cfg=cfg(cortexos_rpc_identity_fixture)");
    println!("cargo:rustc-check-cfg=cfg(context_native_irq)");
    println!("cargo:rerun-if-env-changed=CORTEXOS_MAP_PATH");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let map = env::var_os("CORTEXOS_MAP_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| out.join("CortexOS.map"));
    println!("cargo:rustc-link-arg=-Map={}", map.display());
    let board = select_board();
    let feature = |name: &str| env::var_os(format!("CARGO_FEATURE_{name}")).is_some();
    let role = firmware_identity::role(firmware_identity::Features {
        mpu: feature("MPU"),
        bench: feature("BENCH"),
        reference: feature("MPU_REFERENCE"),
        protected_bench: feature("MPU_BENCH"),
    }).expect("choose app, bench, mpu-reference or mpu-bench; mpu alone has no application");
    let board_id = match board.as_str() {
        "f411-nucleo" => 1, "f407vet6-c63a" => 2,
        _ => panic!("unknown firmware identity board"),
    };
    let identity = firmware_identity::encode(board_id, role, 0)
        .expect("unsupported firmware board/mode identity");
    fs::write(out.join("firmware_identity.bin"), identity).unwrap();
    fs::copy("memory/firmware_identity.x", out.join("firmware_identity.x")).unwrap();
    println!("cargo:rustc-link-arg=-Tfirmware_identity.x");
    println!("cargo:rerun-if-changed=src/firmware_identity.rs");
    println!("cargo:rerun-if-changed=memory/firmware_identity.x");
    let board_memory = if env::var_os("CARGO_FEATURE_MPU").is_some() && board == "f411-nucleo" {
        "memory/f411-protected.x".to_string()
    } else {
        format!("memory/{board}.x")
    };
    if !Path::new(&board_memory).exists() {
        panic!(
            "missing memory script for board feature '{board}': expected {}",
            board_memory
        );
    }

    fs::copy(&board_memory, out.join("memory.x")).unwrap();

    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed={}", board_memory);
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/arch/cortex_m/boot.S");
    println!("cargo:rerun-if-changed=src/arch/cortex_m/pendsv.S");

    let mut asm = cc::Build::new();
    if feature("MPU") { asm.define("CORTEXOS_MPU", None); }
    asm.file("src/arch/cortex_m/boot.S")
        .file("src/arch/cortex_m/pendsv.S");
    if env::var_os("CARGO_FEATURE_MPU").is_some() {
        asm.file("src/arch/cortex_m/fault.S");
        asm.file("src/arch/cortex_m/msp.S");
        println!("cargo:rustc-link-arg=--undefined=__cortexos_msp_paint");
    }
    println!("cargo:rerun-if-changed=src/arch/cortex_m/fault.S");
    println!("cargo:rerun-if-changed=src/arch/cortex_m/msp.S");
    asm.compile("cortexos_asm");
}

fn select_board() -> String {
    let mut boards: Vec<String> = env::vars_os()
        .filter_map(|(key, _)| {
            let key = key.to_string_lossy();
            let suffix = key.strip_prefix("CARGO_FEATURE_BOARD_")?;
            Some(suffix.to_ascii_lowercase().replace('_', "-"))
        })
        .collect();

    boards.sort();
    boards.dedup();

    match boards.as_slice() {
        [] => panic!("no board feature enabled"),
        [single] => single.clone(),
        many => panic!("multiple board features enabled: {}", many.join(", ")),
    }
}
