#![allow(dead_code)]
#[path = "../../crates/cortexos-bsp/src/f411_boot_banner.rs"]
mod banner;
use banner::{MAX_BYTES, MAX_RESET_BYTES, RECORD_BOUNDARY, Snapshot, render};

fn snapshot(value: u32) -> Snapshot {
    Snapshot { msp: value, psp: value, vtor: value, pendsv: value, systick: value, cpu_hz: value }
}

fn expected(reset: &str, s: &Snapshot) -> String {
    format!("boot ok (F411)\nreset={}\nMSP=0x{:08x} PSP=0x{:08x} VTOR=0x{:08x}\nVEC PendSV=0x{:08x} SysTick=0x{:08x}\ncpu={}Hz\n",
        reset, s.msp, s.psp, s.vtor, s.pendsv, s.systick, s.cpu_hz)
}

#[test]
fn all_current_reset_labels_preserve_the_legacy_text() {
    for reset in ["unknown", "power_on", "pin_reset", "software", "iwdg", "wwdg", "brownout", "low_power"] {
        let s = snapshot(84_000_000);
        let text = expected(reset, &s);
        assert_eq!(render(reset, s).unwrap().as_bytes(), text.as_bytes());
    }
}

#[test]
fn all_hex_digits_and_full_width_values_are_zero_padded_lowercase() {
    for value in [0, 1, 15, 16, 0x0123_4567, 0x89AB_CDEF, u32::MAX] {
        let s = snapshot(value);
        let text = expected("unknown", &s);
        assert_eq!(render("unknown", s).unwrap().as_bytes(), text.as_bytes());
    }
}

#[test]
fn decimal_boundaries_and_maximum_u32_preserve_the_legacy_text() {
    for value in [0, 1, 9, 10, 99, 100, 999, 1_000, 9_999, 10_000, 99_999, 100_000,
                  999_999, 1_000_000, 9_999_999, 10_000_000, 99_999_999, 100_000_000,
                  999_999_999, 1_000_000_000, u32::MAX] {
        let s = snapshot(value);
        let text = expected("unknown", &s);
        assert_eq!(render("unknown", s).unwrap().as_bytes(), text.as_bytes());
    }
}

#[test]
fn snapshot_fields_remain_distinct_in_the_wire_order() {
    let s = Snapshot { msp: 0x2001_FFF0, psp: 0x2001_7FE0, vtor: 0x0800_0000,
        pendsv: 0x0800_4321, systick: 0x0800_ABCD, cpu_hz: 84_000_000 };
    let text = expected("software", &s);
    assert_eq!(render("software", s).unwrap().as_bytes(), text.as_bytes());
}

#[test]
fn maximum_label_and_numbers_fit_the_fixed_storage_without_trailing_bytes() {
    assert_eq!(MAX_RESET_BYTES, 9);
    assert_eq!(MAX_BYTES, 160);
    let s = snapshot(u32::MAX);
    let text = expected("low_power", &s);
    let rendered = render("low_power", s).unwrap();
    assert_eq!(rendered.as_bytes(), text.as_bytes());
    assert!(text.len() <= MAX_BYTES);
    assert!(rendered.as_bytes().ends_with(b"Hz\n"));
    assert!(!rendered.as_bytes().contains(&0));
}

#[test]
fn invalid_labels_are_rejected_without_truncation_or_utf8_substitution() {
    assert!(render("0123456789", snapshot(0)).is_none());
    assert!(render("\u{00e9}", snapshot(0)).is_none());
}

#[test]
fn startup_boundary_separates_residual_bytes_without_changing_banner_text() {
    assert_eq!(RECORD_BOUNDARY, b"\n");
    for prefix in [b"".as_slice(), b"\0", b"\0\0", b"TASK pid=2 sta", b"\xff\r"] {
        let s = snapshot(84_000_000);
        let text = expected("software", &s);
        let rendered = render("software", s).unwrap();
        let mut wire = prefix.to_vec();
        wire.extend_from_slice(RECORD_BOUNDARY);
        wire.extend_from_slice(rendered.as_bytes());
        let mut lines = wire.split(|&byte| byte == b'\n');
        assert_eq!(lines.next().unwrap(), prefix);
        assert_eq!(lines.next().unwrap(), b"boot ok (F411)");
        assert_eq!(&wire[prefix.len()+RECORD_BOUNDARY.len()..], text.as_bytes());
        assert_eq!(&wire[..prefix.len()], prefix);
    }
}

#[test]
fn startup_boundary_does_not_repair_damage_inside_the_new_boot_record() {
    let mut wire = RECORD_BOUNDARY.to_vec();
    wire.extend_from_slice(b"\0boot ok (F411)\n");
    let lines: Vec<_> = wire.split(|&byte| byte == b'\n').collect();
    assert_ne!(lines[1], b"boot ok (F411)");
    assert_eq!(lines[1], b"\0boot ok (F411)");
}
