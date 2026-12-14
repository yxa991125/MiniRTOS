//! Shared data types and hardware-independent CortexOS logic.
#![no_std]
#![forbid(unsafe_code)]

pub mod backend;
pub mod config;
pub mod diagnostics;
pub mod domain;
pub mod fault;
pub mod fault_state;
pub mod fault_text;
pub mod firmware_identity;
pub mod health;
pub mod message;
pub mod mpu_region;
pub mod msp_state;
pub mod policy;
pub mod ringbuf_core;
pub mod rpc;
pub mod rx_spsc;
pub mod rx_stream;
pub mod service_policy;
pub mod slot;
pub mod stack_sample;
pub mod startup_config;
pub mod syscall_abi;
pub mod task_frame;
pub mod task_state;
pub mod trace;
pub mod uart;
pub mod user_buffer;
pub mod wait;
