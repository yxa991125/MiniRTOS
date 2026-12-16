use super::*;

fn encode(input: &[u8]) -> [u8; REPLY_LEN] {
    handle_request(OP_PARSE_COMMAND, input).unwrap()
}

#[test]
fn v1_wire_bytes_and_classifications() {
    assert_eq!(
        (
            PROTOCOL_VERSION,
            OP_PARSE_COMMAND,
            REQUEST_MAX_LEN,
            REPLY_LEN
        ),
        (1, 1, 192, 16)
    );
    for (line, tag, value, start, len) in [
        ("PING", 1, 0, 0, 0),
        (" EChO EChO EChO ", 2, 0, 6, 9),
        (" ECHO ", 2, 0, 0, 0),
        ("LED ON", 3, 1, 0, 0),
        ("LED OFF", 3, 2, 0, 0),
        ("LED TOGGLE", 3, 3, 0, 0),
        ("PWM 0", 4, 0, 0, 0),
        ("PWM 100", 4, 100, 0, 0),
        ("STAT", 5, 0, 0, 0),
        ("", 6, 0, 0, 0),
        ("?", 7, 0, 0, 0),
        ("LED", 8, 0, 0, 0),
        ("PWM 101", 9, 0, 0, 0),
    ] {
        let input = line.as_bytes();
        let reply = encode(input);
        assert_eq!(
            reply,
            [1, tag, value, 0, start, 0, len, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            decode_and_recover(input, 7, 7, &reply),
            Ok(parse_command(line))
        );
    }
}

#[test]
fn request_and_original_validation() {
    let mut max = [b'a'; 192];
    max[..5].copy_from_slice(b"ECHO ");
    assert_eq!(&encode(&max)[4..8], &[5, 0, 187, 0]);
    assert_eq!(handle_request(0, &max), Err(Error::BadOpcode));
    for (input, error) in [
        (&[0xff][..], Error::InvalidUtf8),
        (&[0; 193][..], Error::PayloadTooLong),
    ] {
        assert_eq!(handle_request(1, input), Err(error));
        assert_eq!(
            decode_and_recover(input, 1, 1, &encode(b"PING")),
            Err(error)
        );
        assert_eq!(LocalDirectAdapter.parse(input), Err(error));
        assert_eq!(LocalWireAdapter::default().parse(input), Err(error));
    }
}

#[test]
fn reject_malformed_headers_and_reserved_bytes() {
    let decode = |reply: &[u8]| decode_and_recover(b"PING", 7, 7, reply);
    let ping = encode(b"PING");
    assert_eq!(
        decode_and_recover(b"PING", 7, 8, &ping),
        Err(Error::IdMismatch)
    );
    for n in 0..16 {
        assert_eq!(decode(&ping[..n]), Err(Error::BadReplyLen));
    }
    assert_eq!(decode(&[0; 17]), Err(Error::BadReplyLen));
    for (index, value, error) in [
        (0, 0, Error::BadVersion),
        (0, 2, Error::BadVersion),
        (1, 0, Error::BadTag),
        (1, 255, Error::BadTag),
        (3, 1, Error::NonZeroReserved),
    ] {
        let mut reply = ping;
        reply[index] = value;
        assert_eq!(decode(&reply), Err(error));
    }
    for index in 8..16 {
        let mut reply = ping;
        reply[index] = 1;
        assert_eq!(decode(&reply), Err(Error::NonZeroReserved));
    }
}

#[test]
fn reject_noncanonical_fields_on_success_and_business_errors() {
    for line in [
        "PING", "ECHO", "LED ON", "PWM 0", "STAT", "", "?", "LED", "PWM",
    ] {
        let reply = encode(line.as_bytes());
        let decode = |r: &[u8]| decode_and_recover(line.as_bytes(), 2, 2, r);
        for value in 0..=255 {
            let error = match reply[1] {
                LED if !(1..=3).contains(&value) => Error::BadEnum,
                PWM if value > 100 => Error::BadEnum,
                LED | PWM => continue,
                _ if value != 0 => Error::NonZeroReserved,
                _ => continue,
            };
            let mut bad = reply;
            bad[2] = value;
            assert_eq!(decode(&bad), Err(error));
        }
        for index in 4..8 {
            if reply[1] == ECHO && index >= 6 {
                continue;
            }
            let mut bad = reply;
            bad[index] = 1;
            assert_eq!(decode(&bad), Err(Error::InvalidRange));
        }
    }
}

#[test]
fn echo_requires_checked_bounds_and_both_utf8_boundaries() {
    let text = "ECHO \u{e9}!".as_bytes();
    let mut reply = encode(text);
    for (start, len, error) in [
        (6u16, 1u16, Error::InvalidUtf8Boundary),
        (5, 1, Error::InvalidUtf8Boundary),
        (5, 4, Error::InvalidRange),
        (9, 1, Error::InvalidRange),
        (5, 0, Error::InvalidRange),
        (u16::MAX, 2, Error::InvalidRange),
        (1, u16::MAX, Error::InvalidRange),
    ] {
        reply[4..6].copy_from_slice(&start.to_le_bytes());
        reply[6..8].copy_from_slice(&len.to_le_bytes());
        assert_eq!(decode_and_recover(text, 4, 4, &reply), Err(error));
    }
}

#[test]
fn abandon_resubmit_and_delayed_replies() {
    let mut session = CallerSession::default();
    let mut first = session.submit(b"ECHO old").unwrap();
    let old = first.request_id();
    let late = encode(b"ECHO old");
    first.abandon();
    assert_eq!(first.receive(old, &late), Err(Error::StaleReply));

    let mut second = session.submit(b"ECHO new").unwrap();
    let id = second.request_id();
    let reply = encode(b"ECHO new");
    assert_ne!(old, id);
    assert_eq!(second.receive(old, &late), Err(Error::StaleReply));
    assert_eq!(second.receive(id + 1, &reply), Err(Error::IdMismatch));
    assert_eq!(second.receive(id, &[]), Err(Error::BadReplyLen));
    assert_eq!(
        second.receive(id, &reply),
        Ok(Ok(ParsedCommand::Echo("new")))
    );
    assert_eq!(second.receive(id, &reply), Err(Error::StaleReply));

    let mut third = session.submit(b"").unwrap();
    let id = third.request_id();
    assert_eq!(third.receive(id, &encode(b"")), Ok(Err(ParseError::Empty)));
    assert_eq!(third.receive(id, &encode(b"")), Err(Error::StaleReply));
}

#[test]
fn id_exhaustion_fails_closed() {
    let mut session = CallerSession {
        last_id: u32::MAX - 1,
    };
    assert_eq!(session.submit(b"").unwrap().request_id(), u32::MAX);
    assert!(matches!(session.submit(b""), Err(Error::Unavailable)));
}
