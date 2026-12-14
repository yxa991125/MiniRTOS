#[cfg(feature = "board-f407vet6-c63a")]
pub mod f407vet6_c63a;
#[cfg(feature = "board-f411-nucleo")]
pub mod f411_nucleo;

#[cfg(feature = "board-f407vet6-c63a")]
pub use f407vet6_c63a as current;
#[cfg(feature = "board-f411-nucleo")]
pub use f411_nucleo as current;

#[cfg(not(any(
    feature = "board-f411-nucleo",
    feature = "board-f407vet6-c63a",
)))]
compile_error!("no board feature enabled");

#[cfg(all(feature = "board-f411-nucleo", feature = "board-f407vet6-c63a"))]
compile_error!("multiple board features enabled");
