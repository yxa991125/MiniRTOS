#[path = "../../src/arch/cortex_m/msp_state.rs"]
mod model;
use model::{Error, Layout, STACK_BYTES};

#[test]
fn fixed_msp_bounds_cover_only_the_reserved_region() {
    let layout = Layout::new(0x2001e000, 0x20020000).unwrap();
    assert_eq!(layout.word_address(0), Some(0x2001e000));
    assert_eq!(layout.word_address(STACK_BYTES / 4 - 1), Some(0x2001fffc));
    assert_eq!(layout.word_address(STACK_BYTES / 4), None);
    assert_eq!(layout.word_address(usize::MAX), None);
}

#[test]
fn rejects_unaligned_wrong_capacity_and_wrapped_layouts() {
    for (start, end) in [(0x2001e004, 0x20020004), (0x2001e000, 0x2001f000),
        (0x20020000, 0x2001e000), (0, 0), (usize::MAX - 7, STACK_BYTES - 8)] {
        assert_eq!(Layout::new(start, end), Err(Error::InvalidLayout));
    }
}

#[test]
fn accepts_only_aligned_stack_positions_inside_the_region() {
    let layout = Layout::new(0x2001e000, 0x20020000).unwrap();
    for sp in [layout.start, layout.start + 4, layout.end] { assert!(layout.contains_sp(sp)); }
    for sp in [layout.start - 4, layout.end + 4, layout.start + 1, usize::MAX] {
        assert!(!layout.contains_sp(sp));
    }
}
