#[path = "../../tests/qemu_mpu/src/irq_case.rs"]
mod cases;
use cases::{Case, Packet, State, COUNT, ROUNDS};
use std::mem::{align_of, offset_of, size_of};

#[test]
fn selectors_are_canonical_unique_and_complete() {
    let mut names = std::collections::BTreeSet::new();
    for index in 0..COUNT {
        let case = Case::from_index(index).unwrap();
        assert_eq!(Case::parse(format!("irq-context {index}").as_bytes()), Some(case));
        assert!(names.insert(case.name()));
    }
    for index in COUNT..=u8::MAX {
        assert_eq!(Case::from_index(index), None);
    }
}

#[test]
fn selectors_reject_foreign_trailing_and_noncanonical_input() {
    for text in [&b""[..], b"irq-context", b"irq-context ", b"irq-context 4",
        b"irq-context 00", b"irq-context -1", b"irq-context +1", b"irq-context 0 ",
        b"irq-context 0\n", b"irq-context 0\0", b"fault-matrix 0", b"irq-context \xff"] {
        assert_eq!(Case::parse(text), None);
    }
}

#[test]
fn frame_matrix_covers_both_fp_states_and_alignment_sizes() {
    let mut frames = std::collections::BTreeSet::new();
    for index in 0..COUNT {
        let case = Case::from_index(index).unwrap();
        assert_eq!(case.bytes(), if case.floating() { 104 } else { 32 });
        assert!(frames.insert(case.bytes() + case.padding()));
    }
    assert_eq!(frames, [32, 36, 104, 108].into_iter().collect());
    assert_eq!(ROUNDS, 64);
}

#[test]
fn actor_state_offsets_match_the_naked_assembly_abi() {
    assert_eq!((size_of::<State>(), align_of::<State>()), (360, 4));
    assert_eq!([offset_of!(State, initial), offset_of!(State, initial_fp),
        offset_of!(State, actual), offset_of!(State, actual_fp),
        offset_of!(State, rounds), offset_of!(State, irq_seen),
        offset_of!(State, control), offset_of!(State, status),
        offset_of!(State, forged), offset_of!(State, padding),
        offset_of!(State, initial_control), offset_of!(State, argument)],
        [0, 32, 164, 196, 328, 332, 336, 340, 344, 348, 352, 356]);
}

#[test]
fn irq_packet_offsets_match_the_naked_assembly_abi() {
    assert_eq!((size_of::<Packet>(), align_of::<Packet>()), (120, 4));
    assert_eq!([offset_of!(Packet, before_msp), offset_of!(Packet, after_msp),
        offset_of!(Packet, entry_sp), offset_of!(Packet, exc_return),
        offset_of!(Packet, xpsr), offset_of!(Packet, active), offset_of!(Packet, ipsr),
        offset_of!(Packet, count), offset_of!(Packet, control_before),
        offset_of!(Packet, fp_after), offset_of!(Packet, thread_parent),
        offset_of!(Packet, pid), offset_of!(Packet, rejected), offset_of!(Packet, expected_count)],
        [0, 4, 8, 12, 16, 20, 24, 28, 32, 36, 104, 108, 112, 116]);
}

#[test]
fn register_banks_are_distinct_and_match_the_assembly_patterns() {
    let mut values = std::collections::BTreeSet::new();
    for role in 1..=2 {
        for index in 0..8 {
            let expected = (if role == 1 { 0x41000000 } else { 0x52000000 }) + index as u32 * 0x10101;
            assert_eq!(cases::gpr(role, index), expected);
            assert!(values.insert(expected));
        }
    }
    for index in 0..32 {
        assert_eq!(cases::fp(index), 0x3F100000 + index as u32 * 0x10101);
        assert!(values.insert(cases::fp(index)));
    }
    for index in 0..16 {
        assert_eq!(cases::kernel_fp(index), 0x71000000 + index as u32 * 0x10101);
        assert!(values.insert(cases::kernel_fp(index)));
    }
}
