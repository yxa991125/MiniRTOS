// Two adjacent model IRQs exercise bank masks and priority readback in QEMU.
pub const POLICY: InterruptPolicy = InterruptPolicy {
    implemented_bits: 4,
    irqs: &[
        IrqPriority { number: 37, priority: 0 },
        IrqPriority { number: 38, priority: 0 },
    ],
};
