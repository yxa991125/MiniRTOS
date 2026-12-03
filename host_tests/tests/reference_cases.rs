#[path = "../../tests/qemu_mpu/src/reference_case.rs"]
mod plan;

#[test]
fn selectors_are_exact_and_bounded() {
    assert_eq!(plan::CASES, 2);
    for index in 0..plan::CASES {
        assert_eq!(
            plan::parse(format!("reference-app {index}").as_bytes()),
            Some(index)
        );
    }
    for bytes in [
        b"".as_slice(),
        b"reference-app",
        b"reference-app 2",
        b"reference-app 00",
        b"reference-app +1",
        b"reference-app -1",
        b"reference-app 1 ",
        b"reference-app 1\0",
        b"reference-app 0 extra",
        b"protected-startup 0",
        b"reference-app \xff",
    ] {
        assert_eq!(plan::parse(bytes), None);
    }
}

#[test]
fn every_input_fragment_is_bounded_and_invalid_coordinates_are_rejected() {
    assert_eq!(plan::STEPS, 17);
    assert_eq!((plan::MIN_TICKS, plan::DEADLINE_TICKS), (6000, 12000));
    for step in 0..plan::STEPS {
        for fragment in 0..plan::fragments(step) {
            let mut bytes = [0xA5; 200];
            let n = plan::input(step, fragment, &mut bytes).unwrap();
            assert!(n > 0 && n <= 200);
            assert!(bytes[n..].iter().all(|&b| b == 0xA5));
        }
        assert_eq!(
            plan::input(step, plan::fragments(step), &mut [0; 200]),
            None
        );
    }
    assert_eq!(plan::input(plan::STEPS, 0, &mut [0; 200]), None);
}

#[test]
fn framing_exercises_split_join_exact_limit_and_drop_then_recovery() {
    let mut bytes = [0; 200];
    let n = plan::input(12, 0, &mut bytes).unwrap();
    assert_eq!(&bytes[..n], b"PING\nECHO joined\n");
    let mut joined = Vec::new();
    for fragment in 0..4 {
        let n = plan::input(13, fragment, &mut bytes).unwrap();
        assert_eq!(bytes[..n].contains(&b'\n'), fragment == 3);
        joined.extend_from_slice(&bytes[..n]);
    }
    assert_eq!(joined, b"ECHO split\n");
    let n = plan::input(14, 0, &mut bytes).unwrap();
    assert_eq!(n, 193);
    assert_eq!(bytes.iter().position(|&b| b == b'\n'), Some(192));
    let n = plan::input(15, 0, &mut bytes).unwrap();
    assert_eq!(n, 199);
    assert_eq!(bytes.iter().position(|&b| b == b'\n'), Some(193));
    assert_eq!(&bytes[194..n], b"PING\n");
}

#[test]
fn exact_replies_reject_prefixes_wrong_case_and_extra_records() {
    let replies: [&[u8]; 14] = [
        b"PONG",
        b"reference",
        b"OK",
        b"OK",
        b"ERR pwm",
        b"ERR led",
        b"ERR unsupported",
        b"ERR unsupported",
        b"ERR unsupported",
        b"ERR unknown",
        b"ERR unknown",
        b"ERR unknown",
        b"PONG",
        b"split",
    ];
    for (step, reply) in replies.iter().enumerate() {
        assert!(plan::expected(step, 0, reply));
        assert!(!plan::expected(step, 0, &reply[..reply.len() - 1]));
        assert!(!plan::expected(step, 0, &[reply.as_ref(), b"x"].concat()));
        assert!(!plan::expected(step, 2, reply));
    }
    assert!(plan::expected(12, 1, b"joined"));
    assert!(!plan::expected(12, 1, b"PONG"));
    assert!(plan::expected(14, 0, &[b'x'; 187]));
    assert!(!plan::expected(14, 0, &[b'x'; 188]));
    assert!(!plan::expected(14, 1, &[b'x'; 187]));
    assert!(plan::expected(15, 0, b"PONG"));
    assert!(!plan::expected(16, 0, b"STAT"));
}
