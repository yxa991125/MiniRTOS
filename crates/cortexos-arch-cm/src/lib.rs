//! Cortex-M hardware and exception entry points for CortexOS.
#![no_std]
#![cfg(target_arch = "arm")]

pub mod cpu;
pub mod critical;
pub mod interrupts;
#[cfg(feature = "mpu")]
pub mod mpu;
#[cfg(feature = "mpu")]
pub mod msp;
pub mod startup;
