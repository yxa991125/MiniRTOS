#![allow(dead_code)]
#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../src/arch/cortex_m/task_frame.rs"]
mod task_frame;
use task_frame::Layout;

#[test]
fn initial_frames_have_exact_control_return_and_complete_zeroed_fp_bank() {
    for unprivileged in [false, true] {
        for floating in [false, true] {
            let layout = Layout::new(unprivileged, floating);
            let mut frame = [0xA5A5_A5A5; 54];
            assert!(layout.initialize(&mut frame, 0x0800_0200, 0x2001_0000, 0x0800_0400));
            assert_eq!(layout.words(), if floating { 52 } else { 18 });
            assert_eq!(
                frame[8],
                2 | unprivileged as u32 | if floating { 4 } else { 0 }
            );
            assert_eq!(frame[9], if floating { 0xFFFF_FFED } else { 0xFFFF_FFFD });
            let core = layout.software_words;
            for (index, &word) in frame[..layout.words()].iter().enumerate() {
                let expected = match index {
                    8 => layout.control,
                    9 => layout.exception_return,
                    i if i == core => 0x2001_0000,
                    i if i == core + 5 => 0x0800_0401,
                    i if i == core + 6 => 0x0800_0201,
                    i if i == core + 7 => 0x0100_0000,
                    _ => 0,
                };
                assert_eq!(word, expected, "frame index {index}, floating={floating}");
            }
            assert!(frame[layout.words()..].iter().all(|&v| v == 0xA5A5_A5A5));
        }
    }
}

#[test]
fn short_initial_frame_is_rejected_before_any_write() {
    for floating in [false, true] {
        let layout = Layout::new(true, floating);
        for length in 0..layout.words() {
            let mut frame = [0xA5A5_A5A5; 52];
            assert!(!layout.initialize(&mut frame[..length], 1, 2, 3));
            assert_eq!(frame, [0xA5A5_A5A5; 52]);
        }
    }
}

#[test]
fn protected_context_cannot_change_privilege_stack_or_static_fp_shape() {
    for floating in [false, true] {
        let layout = Layout::new(true, floating);
        for control in 0..256 {
            for value in [
                0xFFFF_FFFD,
                0xFFFF_FFED,
                0xFFFF_FFF9,
                0xFFFF_FFE9,
                0,
                u32::MAX,
            ] {
                let expected = matches!(control, 3 | 7) && value == layout.exception_return;
                assert_eq!(layout.accepts_protected(control, value), expected);
            }
        }
    }
}

#[test]
fn fpu_is_separate_static_capability_and_not_granted_by_default() {
    for mut domain in domain::F411_DOMAINS {
        assert!(!domain.allows_fpu());
        domain.permissions = domain::Domain::PROBE;
        assert!(!domain.allows_fpu());
        domain.permissions = domain::Domain::FPU;
        assert!(domain.valid() && domain.allows_fpu());
        assert_eq!(domain.permissions & domain::Domain::PROBE, 0);
        domain.permissions |= 0x8000_0000;
        assert!(!domain.valid());
    }
}
