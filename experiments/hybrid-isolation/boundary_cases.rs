// Host-only consumer. A dependency's lint level does not propagate to callers.
#![no_std]
#![forbid(unsafe_code)]

use cortexos_command_parser::{ParseError, ParsedCommand, parse_command};

pub fn narrow(line: &str) -> Result<ParsedCommand<'_>, ParseError> {
    parse_command(line)
}

#[cfg(fail_unsafe)]
pub fn unchecked(bytes: &[u8]) -> &str {
    unsafe { core::str::from_utf8_unchecked(bytes) }
}

#[cfg(fail_kernel_bsp_access)]
use cortexos_bsp as bsp;
#[cfg(fail_kernel_bsp_access)]
use cortexos_core as kernel;

#[cfg(any(fail_host_private_state, control_exposed_interface_passes))]
mod caller {
    pub struct Host {
        #[cfg(fail_host_private_state)]
        device: u32,
        #[cfg(control_exposed_interface_passes)]
        pub device: u32,
    }
}

// Identical operation in both builds. Only field visibility changes.
#[cfg(any(fail_host_private_state, control_exposed_interface_passes))]
pub fn with_device(host: &mut caller::Host, line: &str) {
    if let Ok(ParsedCommand::Pwm(value)) = narrow(line) {
        host.device = u32::from(value);
    }
}
