//! Static CPU interrupt contract; hardware operations stay in the architecture layer.
use cortexos_types::startup_config::{InterruptPolicy, IrqPriority};

pub(crate) const REFERENCE_POLICY: InterruptPolicy = InterruptPolicy {
    implemented_bits: 4,
    irqs: &[
        IrqPriority { number: 52, priority: 0 },
        IrqPriority { number: 6, priority: 0x20 },
        #[cfg(feature = "mpu-bench")]
        IrqPriority { number: 28, priority: 0x20 },
    ],
};
pub(crate) const POLICY: InterruptPolicy = REFERENCE_POLICY;
