#[cfg(any(feature = "board-f103c8-bluepill", feature = "board-f103rct6-generic"))]
pub mod f103c8_bluepill;
#[cfg(feature = "board-f303vct6-generic")]
pub mod f303vct6_generic;
#[cfg(feature = "board-f407vet6-c63a")]
pub mod f407vet6_c63a;
#[cfg(feature = "board-f411-nucleo")]
pub mod f411_nucleo;

#[cfg(any(feature = "board-f103c8-bluepill", feature = "board-f103rct6-generic"))]
pub use f103c8_bluepill as current;
#[cfg(feature = "board-f303vct6-generic")]
pub use f303vct6_generic as current;
#[cfg(feature = "board-f407vet6-c63a")]
pub use f407vet6_c63a as current;
#[cfg(feature = "board-f411-nucleo")]
pub use f411_nucleo as current;

#[cfg(not(any(
    feature = "board-f411-nucleo",
    feature = "board-f407vet6-c63a",
    feature = "board-f303vct6-generic",
    feature = "board-f103c8-bluepill",
    feature = "board-f103rct6-generic"
)))]
compile_error!("no board feature enabled");

#[cfg(any(
    all(feature = "board-f411-nucleo", feature = "board-f407vet6-c63a"),
    all(feature = "board-f411-nucleo", feature = "board-f303vct6-generic"),
    all(feature = "board-f411-nucleo", feature = "board-f103c8-bluepill"),
    all(feature = "board-f411-nucleo", feature = "board-f103rct6-generic"),
    all(feature = "board-f407vet6-c63a", feature = "board-f303vct6-generic"),
    all(feature = "board-f407vet6-c63a", feature = "board-f103c8-bluepill"),
    all(feature = "board-f407vet6-c63a", feature = "board-f103rct6-generic"),
    all(feature = "board-f303vct6-generic", feature = "board-f103c8-bluepill"),
    all(feature = "board-f303vct6-generic", feature = "board-f103rct6-generic"),
    all(feature = "board-f103c8-bluepill", feature = "board-f103rct6-generic")
))]
compile_error!("multiple board features enabled");
