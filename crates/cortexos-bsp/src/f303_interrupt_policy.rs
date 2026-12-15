//! IRQ 37 is the shared USART1/EXTI25 vector, not the deferred EXTI0 IRQ.
use cortexos_types::startup_config::{InterruptPolicy, IrqPriority};

pub(crate) const POLICY: InterruptPolicy = InterruptPolicy {
    implemented_bits: 4,
    irqs: &[
        IrqPriority {
            number: 37,
            priority: 0,
        },
        IrqPriority {
            number: 6,
            priority: 0x20,
        },
        #[cfg(feature = "mpu-bench")]
        IrqPriority {
            number: 28,
            priority: 0x20,
        },
    ],
};
