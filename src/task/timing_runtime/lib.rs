//! Optional observer backend, optimized independently of the observed kernel.
#![no_std]
#![allow(dead_code)]

#[path = "../domain.rs"]
#[cfg(not(feature = "rx-latency"))]
mod domain;
#[path = "../timing_state.rs"]
#[cfg(not(feature = "rx-latency"))]
pub mod timing_state;
#[path = "../timing_window.rs"]
#[cfg(not(feature = "rx-latency"))]
pub mod timing_window;
#[path = "../../arch/cortex_m/timing_clock.rs"]
#[cfg(not(feature = "rx-latency"))]
pub mod clock;
#[cfg(not(feature = "rx-latency"))]
mod engine;
#[path = "../rx_latency_state.rs"]
#[cfg(feature = "rx-latency")]
pub mod rx_latency_state;
#[cfg(feature = "rx-latency")]
pub mod rx_latency;
#[cfg(not(feature = "rx-latency"))]
pub use engine::*;
#[path = "../timing_envelope_state.rs"]
#[cfg(feature = "svc-envelope")]
pub mod envelope_state;
#[path = "../../bsp/f411_lse_state.rs"]
#[cfg(feature = "lse-reference")]
pub mod lse_state;
#[cfg(feature = "lse-reference")]
pub mod lse;
pub const TEST_IO: bool = cfg!(feature = "test-io");
pub mod stages;
