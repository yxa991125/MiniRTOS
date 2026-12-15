//! F303 USART v2: separate data registers and write-one-to-clear ICR.
use crate::pac::usart1::RegisterBlock;
use core::mem::offset_of;

pub const STATUS: usize = offset_of!(RegisterBlock, isr);
pub const RX: usize = offset_of!(RegisterBlock, rdr);
pub const TX: usize = offset_of!(RegisterBlock, tdr);
pub const CR1: usize = offset_of!(RegisterBlock, cr1);
pub const ICR: usize = offset_of!(RegisterBlock, icr);
#[cfg(feature = "mpu")]
pub const CLOCK_GATE: usize = 0x4002_1018; // RCC_APB2ENR
#[cfg(feature = "mpu")]
pub const UE_TE: u32 = 1 | (1 << 3);
