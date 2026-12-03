#![allow(dead_code)]
#[path = "../../src/task/message.rs"]
mod message;
use message::{ChannelSpec as Spec, MessageBank, MessageError as Error, Received};

#[test]
fn recycled_queue_and_mailbox_cells_have_no_payload_residue() {
    for mailbox in [false, true] {
        let mut bank = MessageBank::<1, 3, 1536>::new();
        bank.configure(&[spec(0, 3, 512)]).unwrap();
        if mailbox { bank.configure_mailbox(0).unwrap(); }
        for len in [512, 1, 0, 7, 512, 0, 1] {
            for index in 0..3 {
                if mailbox {
                    bank.mailbox_write(0, index, 1, &vec![0xa5; len]).unwrap();
                    bank.mailbox_take(0, index, 1).unwrap();
                } else {
                    bank.send(0, 1, &vec![0xa5; len]).unwrap();
                    bank.pop(0).unwrap();
                }
                assert!(bank.is_empty(0).unwrap());
                assert!(bank.storage_is_clear());
            }
        }
    }
}

#[test]
fn direct_handoff_matches_queue_statistics_and_refuses_invalid_state() {
    for (sent, received) in [(0, 0), (u32::MAX - 1, u32::MAX - 1), (u32::MAX, 0), (0, u32::MAX)] {
        let mut direct = MessageBank::<1, 3, 1536>::new();
        let mut queued = MessageBank::<1, 3, 1536>::new();
        for bank in [&mut direct, &mut queued] {
            bank.configure(&[spec(0, 3, 512)]).unwrap();
            bank.seed_transfer_counts(0, sent, received);
        }
        for len in [0, 1, 512] {
            direct.account_direct_handoff(0, len).unwrap();
            queued.send(0, 7, &vec![0xff; len]).unwrap();
            queued.pop(0).unwrap();
            assert_eq!(direct.stats(0), queued.stats(0));
            assert!(direct.storage_is_clear());
        }
        for bank in [&mut direct, &mut queued] {
            for _ in 0..2 { bank.send(0, 1, b"peak").unwrap(); }
            for _ in 0..2 { bank.pop(0).unwrap(); }
        }
        direct.account_direct_handoff(0, 0).unwrap();
        queued.send(0, 1, &[]).unwrap();
        queued.pop(0).unwrap();
        assert_eq!(direct.stats(0), queued.stats(0));
        assert_eq!(direct.stats(0).unwrap().high_water, 2);
        let before = direct.stats(0).unwrap();
        assert_eq!(direct.account_direct_handoff(1, 0), Err(Error::NotConfigured));
        assert_eq!(direct.is_empty(1), Err(Error::NotConfigured));
        assert_eq!(direct.account_direct_handoff(0, 513), Err(Error::TooLong(512)));
        assert_eq!(direct.stats(0).unwrap(), before);
        direct.send(0, 1, b"queued").unwrap();
        let before = direct.stats(0).unwrap();
        assert_eq!(direct.account_direct_handoff(0, 1), Err(Error::Full));
        assert_eq!(direct.stats(0).unwrap(), before);
        assert_eq!(direct.front(0, 520).unwrap().bytes, b"queued");
        direct.pop(0).unwrap();
        direct.configure_mailbox(0).unwrap();
        let before = direct.stats(0).unwrap();
        assert_eq!(direct.account_direct_handoff(0, 1), Err(Error::WrongMode));
        assert_eq!(direct.stats(0).unwrap(), before);
    }
}

#[test]
fn diagnostic_drop_is_explicit_and_does_not_consume_reliable_storage_or_change_fifo() {
    let mut bank = MessageBank::<2, 16, 8192>::new();
    bank.configure(&[spec(0, 8, 512), spec(1, 8, 512)]).unwrap();
    for n in 0..8 {
        bank.send(0, n, &[1; 512]).unwrap();
        bank.send(1, n, &[2; 512]).unwrap();
    }
    let before = bank.stats(0).unwrap();
    assert_eq!(bank.send(1, 99, &[3; 512]), Err(Error::Full));
    bank.count_drop(1).unwrap();
    assert_eq!(bank.stats(0).unwrap(), before);
    let s = bank.stats(1).unwrap();
    assert_eq!(
        (
            s.queued,
            s.high_water,
            s.sent,
            s.received,
            s.dropped,
            s.saturated
        ),
        (8, 8, 8, 0, 1, false)
    );
    for n in 0..8 {
        assert_eq!(bank.front(1, 520).unwrap().tag, n);
        bank.pop(1).unwrap();
    }
    assert_eq!(bank.stats(1).unwrap().received, 8);
}

#[test]
fn diagnostic_stats_are_explicit_full_width_and_validate_lengths_and_flags() {
    use message::ChannelStats;
    let stats = ChannelStats {
        queued: 8,
        high_water: 8,
        sent: u32::MAX,
        received: u32::MAX,
        dropped: u32::MAX,
        saturated: true,
    };
    assert_eq!(ChannelStats::decode(&stats.encode()), Some(stats));
    assert_eq!(stats.encode()[16..20], u32::MAX.to_le_bytes());
    assert_eq!(ChannelStats::decode(&[0; 23]), None);
    let mut bytes = stats.encode();
    bytes[20..24].copy_from_slice(&2u32.to_le_bytes());
    assert_eq!(ChannelStats::decode(&bytes), None);
    bytes = stats.encode();
    bytes[4..8].copy_from_slice(&7u32.to_le_bytes());
    assert_eq!(ChannelStats::decode(&bytes), None);
}

fn spec(slot: usize, depth: usize, max_payload: usize) -> Spec {
    Spec {
        slot,
        depth,
        max_payload,
    }
}
type Bank = MessageBank<16, { message::POOL_SLOTS }, { message::POOL_BYTES }>;

#[test]
fn frozen_app_payloads_and_slot_budget_fit_exactly() {
    let specs = [
        spec(0, 8, 192),
        spec(1, 8, 192),
        spec(2, 1, 192),
        spec(3, 8, 512),
        spec(4, 8, 512),
        spec(5, 2, 16),
        spec(6, 2, 32),
    ];
    assert_eq!(
        specs.iter().map(|s| s.depth).sum::<usize>(),
        message::POOL_SLOTS
    );
    assert_eq!(
        specs.iter().map(|s| s.depth * s.max_payload).sum::<usize>(),
        message::POOL_BYTES
    );
    let mut bank = Bank::new();
    let mut over = specs;
    over[6].max_payload += 1;
    assert_eq!(bank.configure(&over), Err(Error::Capacity));
    assert_eq!(bank.stats(0), Err(Error::NotConfigured));
    bank.configure(&specs).unwrap();
    assert_eq!(bank.limit(3), Ok(512));
    assert_eq!(bank.configure(&specs), Err(Error::AlreadyConfigured));
}

#[test]
fn invalid_last_spec_never_publishes_earlier_channels() {
    for bad in [
        spec(16, 1, 1),
        spec(0, 1, 1),
        spec(1, 0, 192),
        spec(1, 1, 0),
        spec(1, 9, 192),
        spec(1, 1, 513),
    ] {
        let mut bank = Bank::new();
        assert!(bank.configure(&[spec(0, 8, 192), bad]).is_err());
        assert_eq!(bank.stats(0), Err(Error::NotConfigured));
        bank.configure(&[spec(0, 8, 192)]).unwrap();
        assert_eq!(bank.stats(0).unwrap().queued, 0);
    }
}

#[test]
fn exact_backing_pool_full_short_and_refill_preserve_every_cell() {
    let specs = [
        spec(0, 8, 192),
        spec(1, 8, 192),
        spec(2, 1, 192),
        spec(3, 8, 512),
        spec(4, 8, 512),
        spec(5, 2, 16),
        spec(6, 2, 32),
    ];
    assert_eq!(specs.iter().map(|s| s.depth).sum::<usize>(), 37);
    assert_eq!(specs.iter().map(|s| s.depth * s.max_payload).sum::<usize>(), 11552);
    let mut bank = Bank::new();
    bank.configure(&specs).unwrap();
    for round in 0..3u32 {
        for s in specs {
            for index in 0..s.depth {
                let tag = (round << 16) | ((s.slot as u32) << 8) | index as u32;
                let mut payload = [0u8; 512];
                for (i, byte) in payload[..s.max_payload].iter_mut().enumerate() {
                    *byte = (i as u8).wrapping_mul(17) ^ tag as u8 ^ s.slot as u8 ^ round as u8;
                }
                bank.send_meta(s.slot, tag, !tag, &payload[..s.max_payload]).unwrap();
                payload.fill(0xCC);
            }
        }
        assert_eq!(specs.iter().map(|s| bank.stats(s.slot).unwrap().queued).sum::<usize>(), 37);
        let before = specs.map(|s| bank.stats(s.slot).unwrap());
        for s in specs {
            assert_eq!(bank.send(s.slot, u32::MAX, b"extra"), Err(Error::Full));
            assert!(matches!(bank.front(s.slot, message::HEADER_BYTES + s.max_payload - 1),
                Err(Error::Short(required)) if required == message::HEADER_BYTES + s.max_payload));
        }
        assert_eq!(specs.map(|s| bank.stats(s.slot).unwrap()), before);
        for s in specs {
            for index in 0..s.depth {
                let tag = (round << 16) | ((s.slot as u32) << 8) | index as u32;
                let view = bank.front(s.slot, message::HEADER_BYTES + s.max_payload).unwrap();
                assert_eq!((view.tag, view.extra, view.bytes.len()), (tag, !tag, s.max_payload));
                for (i, byte) in view.bytes.iter().enumerate() {
                    assert_eq!(*byte, (i as u8).wrapping_mul(17) ^ tag as u8 ^ s.slot as u8 ^ round as u8);
                }
                bank.pop(s.slot).unwrap();
            }
            assert!(matches!(bank.front(s.slot, 520), Err(Error::Empty)));
            bank.send(s.slot, 0, b"").unwrap();
            assert!(bank.front(s.slot, message::HEADER_BYTES).unwrap().bytes.is_empty());
            bank.pop(s.slot).unwrap();
            let stats = bank.stats(s.slot).unwrap();
            assert_eq!((stats.queued, stats.high_water, stats.sent, stats.received, stats.dropped),
                (0, s.depth, (round + 1) * (s.depth as u32 + 1), (round + 1) * (s.depth as u32 + 1), 0));
        }
    }
}

#[test]
fn slot_exhaustion_is_independent_from_byte_exhaustion() {
    let mut slots = MessageBank::<2, 1, 4096>::new();
    assert_eq!(slots.configure(&[spec(0, 2, 1)]), Err(Error::Capacity));
    let mut bytes = MessageBank::<2, 16, 191>::new();
    assert_eq!(bytes.configure(&[spec(0, 1, 192)]), Err(Error::Capacity));
    bytes.configure(&[spec(0, 1, 191)]).unwrap();
    bytes.send(0, 0, &[1; 191]).unwrap();
    assert_eq!(bytes.send(0, 0, &[1; 192]), Err(Error::TooLong(191)));
}

#[test]
fn full_192_byte_message_is_copied_before_source_reuse() {
    let mut bank = Bank::new();
    bank.configure(&[spec(0, 8, 192)]).unwrap();
    let mut source = [b'x'; 192];
    source[..5].copy_from_slice(b"ECHO ");
    bank.send(0, u32::MAX, &source).unwrap();
    source.fill(b'y');
    let view = bank.front(0, 200).unwrap();
    assert_eq!(view.tag, u32::MAX);
    assert_eq!(&view.bytes[..5], b"ECHO ");
    assert!(view.bytes[5..].iter().all(|&b| b == b'x'));
    assert_eq!(bank.send(0, 0, &[0; 193]), Err(Error::TooLong(192)));
    assert_eq!(bank.stats(0).unwrap().queued, 1);
}

#[test]
fn eight_entries_are_fifo_and_the_ninth_fails_without_overwriting() {
    let mut bank = Bank::new();
    bank.configure(&[spec(0, 8, 192)]).unwrap();
    for tag in 0..8 {
        bank.send(0, tag, &[tag as u8; 192]).unwrap();
    }
    assert_eq!(bank.send(0, 99, b"extra"), Err(Error::Full));
    assert_eq!(bank.stats(0).unwrap().high_water, 8);
    for tag in 0..8 {
        let view = bank.front(0, 200).unwrap();
        assert_eq!(view.tag, tag);
        assert_eq!(view.bytes, &[tag as u8; 192]);
        bank.pop(0).unwrap();
    }
    assert!(matches!(bank.front(0, 200), Err(Error::Empty)));
    assert_eq!(bank.stats(0).unwrap().sent, 8);
    assert_eq!(bank.stats(0).unwrap().received, 8);
}

#[test]
fn short_receive_preserves_head_and_all_counters() {
    let mut bank = Bank::new();
    bank.configure(&[spec(0, 8, 192)]).unwrap();
    bank.send(0, 42, &[7; 192]).unwrap();
    let before = bank.stats(0).unwrap();
    for capacity in [0, 7, 8, 199] {
        assert!(matches!(bank.front(0, capacity), Err(Error::Short(200))));
        assert_eq!(bank.stats(0).unwrap(), before);
    }
    assert_eq!(bank.front(0, 200).unwrap().tag, 42);
    bank.pop(0).unwrap();
    bank.send(0, 43, b"short").unwrap();
    assert_eq!(bank.front(0, 13).unwrap().bytes, b"short");
}

#[test]
fn channels_have_separate_storage_fifo_and_capacity() {
    let mut bank = Bank::new();
    bank.configure(&[spec(1, 8, 192), spec(9, 1, 512)]).unwrap();
    bank.send(1, 1, b"command").unwrap();
    bank.send(9, 2, &[3; 512]).unwrap();
    assert_eq!(bank.send(9, 3, b"full"), Err(Error::Full));
    bank.pop(1).unwrap();
    assert!(matches!(bank.front(1, 200), Err(Error::Empty)));
    assert_eq!(bank.front(9, 520).unwrap().bytes, &[3; 512]);
    assert_eq!(bank.stats(2), Err(Error::NotConfigured));
}

#[test]
fn zero_payload_is_a_real_message_and_wraparound_preserves_accounting() {
    let mut bank = Bank::new();
    bank.configure(&[spec(0, 2, 192)]).unwrap();
    for tag in 0..10_000 {
        let bytes = if tag % 2 == 0 { &b""[..] } else { &b"abc"[..] };
        bank.send(0, tag, bytes).unwrap();
        assert_eq!(bank.front(0, 200).unwrap().bytes, bytes);
        bank.pop(0).unwrap();
    }
    let stats = bank.stats(0).unwrap();
    assert_eq!(stats.sent, 10_000);
    assert_eq!(stats.received, 10_000);
    assert_eq!(stats.queued, 0);
    assert!(!stats.saturated);
}

#[test]
fn packet_header_is_explicit_and_decoder_never_exposes_tail_or_invalid_lengths() {
    let mut packet = [0xDD; 200];
    packet[..8].copy_from_slice(&message::header(0x1234_5678, 3));
    packet[8..11].copy_from_slice(b"abc");
    let received = Received::decode(&packet, 3).unwrap();
    assert_eq!(received.tag, 0x1234_5678);
    assert_eq!(received.payload(&packet), Some(&b"abc"[..]));
    assert!(Received::decode(&packet, 4).is_none());
    assert!(Received::decode(&packet[..10], 3).is_none());
    packet[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(Received::decode(&packet, u32::MAX).is_none());
    assert!(
        Received {
            tag: 0,
            len: usize::MAX
        }
        .payload(&packet)
        .is_none()
    );
}
