//! F4 USART v1: shared data register, SR then DR clears receive errors.
pub const STATUS: usize = 0;
pub const RX: usize = 4;
pub const TX: usize = 4;
pub const CR1: usize = 0x0c;
#[cfg(feature = "mpu")]
pub const CLOCK_GATE: usize = 0x4002_3840; // RCC_APB1ENR
#[cfg(feature = "mpu")]
pub const UE_TE: u32 = (1 << 13) | (1 << 3);
