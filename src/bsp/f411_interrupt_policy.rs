//! Static CPU interrupt contract; hardware operations stay in the architecture layer.
use crate::kernel::{InterruptPolicy, IrqPriority};

pub(crate) const REFERENCE_POLICY: InterruptPolicy = InterruptPolicy {
    implemented_bits: 4,
    irqs: &[
        IrqPriority { number: 38, priority: 0 },
        IrqPriority { number: 6, priority: 0x20 },
        #[cfg(feature = "mpu-lse-reference")]
        IrqPriority { number: 50, priority: 0 },
        #[cfg(feature = "mpu-bench")]
        IrqPriority { number: 28, priority: 0x20 },
    ],
};
#[cfg(feature = "mpu-reference")]
pub(crate) const POLICY: InterruptPolicy = REFERENCE_POLICY;
#[cfg(not(feature = "mpu-reference"))]
pub(crate) const POLICY: InterruptPolicy = InterruptPolicy {
    implemented_bits: 4,
    irqs: &[
        IrqPriority { number: 37, priority: 0 },
        IrqPriority { number: 38, priority: 0 },
    ],
};
