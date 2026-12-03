#![allow(dead_code)]
#[path = "../../src/app_protocol.rs"]
mod app_protocol;
#[path = "../../src/app_state.rs"]
mod app_state;
#[path = "../../src/cnc_gcode.rs"]
mod cnc_gcode;
#[path = "../../src/cnc_state.rs"]
mod cnc_state;
#[path = "../../src/task/domain.rs"]
mod domain;
#[path = "../../src/task/image.rs"]
mod image;

use app_state::{CommandPrivate, HealthPrivate, RxPrivate, TxPrivate};
use cnc_state::SenderPrivate;
use domain::{Domain, F411_DOMAINS, Region};
use image::{BootImage, ImageError, ImageLayout, validate_batch};

const USER: Region = Region {
    start: 0x2001_0000,
    size: 56 * 1024,
};
const HOST_CODE: Region = Region {
    start: 0,
    size: usize::MAX,
};
fn entry<T>(_: &'static mut T) -> ! {
    panic!("host tests never enter a task")
}

fn descriptor(domain: Domain, priority: u8) -> BootImage {
    // u32 has an all-zero-valid representation; description does not access RAM.
    unsafe { BootImage::zeroed::<u32>(domain, priority, entry).unwrap() }
}

#[test]
fn boot_identity_preview_skips_occupied_holes_without_reserving_them() {
    let images = [
        descriptor(F411_DOMAINS[0], 1),
        descriptor(F411_DOMAINS[1], 2),
    ];
    let occupied = Region {
        start: 0x2000_0000,
        size: 512,
    };
    let allocations = [Some(occupied), None, Some(occupied), None];
    for _ in 0..2 {
        assert_eq!(
            image::plan_batch(&images, &allocations, 8, USER, HOST_CODE),
            Ok([1, 3])
        );
    }
    assert_eq!(allocations, [Some(occupied), None, Some(occupied), None]);
}

#[test]
fn boot_identity_preview_rejects_last_bad_image_without_partial_ids() {
    let mut images = [
        descriptor(F411_DOMAINS[0], 1),
        descriptor(F411_DOMAINS[1], 8),
    ];
    let slots = [
        Some(Region {
            start: 0x2000_0000,
            size: 512,
        }),
        None,
        None,
    ];
    assert_eq!(
        image::plan_batch(&images, &slots, 8, USER, HOST_CODE),
        Err(ImageError::InvalidPriority)
    );
    images[1] = descriptor(F411_DOMAINS[1], 2);
    assert_eq!(
        image::plan_batch(&images, &slots, 8, USER, HOST_CODE),
        Ok([1, 2])
    );
    images[1] = images[0];
    assert_eq!(
        image::plan_batch(&images, &slots, 8, USER, HOST_CODE),
        Err(ImageError::Overlap)
    );
}

#[test]
fn changed_slot_snapshot_changes_preview_instead_of_reusing_old_identity() {
    let images = [descriptor(F411_DOMAINS[0], 1)];
    let occupied = Region {
        start: 0x2000_0000,
        size: 512,
    };
    let mut slots = [Some(occupied), None, None];
    assert_eq!(
        image::plan_batch(&images, &slots, 8, USER, HOST_CODE),
        Ok([1])
    );
    slots[1] = Some(occupied);
    assert_eq!(
        image::plan_batch(&images, &slots, 8, USER, HOST_CODE),
        Ok([2])
    );
    slots[2] = Some(occupied);
    assert_eq!(
        image::plan_batch(&images, &slots, 8, USER, HOST_CODE),
        Err(ImageError::TaskCapacity)
    );
}

#[test]
fn preview_validates_existing_memory_and_empty_batches_before_assignment() {
    let images = [descriptor(F411_DOMAINS[0], 1)];
    assert_eq!(
        image::plan_batch(
            &images,
            &[Some(F411_DOMAINS[0].arena), None],
            8,
            USER,
            HOST_CODE
        ),
        Err(ImageError::Overlap)
    );
    assert_eq!(
        image::plan_batch::<0, 2>(&[], &[None, None], 8, USER, HOST_CODE),
        Err(ImageError::TaskCapacity)
    );
    assert_eq!(
        image::plan_batch::<1, 0>(&images, &[], 8, USER, HOST_CODE),
        Err(ImageError::TaskCapacity)
    );
}

#[test]
fn actual_business_layouts_fit_the_frozen_five_domain_budgets() {
    let layouts = [
        ImageLayout::for_state::<SenderPrivate>(F411_DOMAINS[0]).unwrap(),
        ImageLayout::for_state::<CommandPrivate>(F411_DOMAINS[1]).unwrap(),
        ImageLayout::for_state::<HealthPrivate>(F411_DOMAINS[2]).unwrap(),
        ImageLayout::for_state::<RxPrivate>(F411_DOMAINS[3]).unwrap(),
        ImageLayout::for_state::<TxPrivate>(F411_DOMAINS[4]).unwrap(),
    ];
    for (layout, domain) in layouts.into_iter().zip(F411_DOMAINS) {
        assert!(
            domain
                .arena
                .contains(layout.header.start, layout.header.size)
        );
        assert!(domain.arena.contains(layout.state.start, layout.state.size));
        assert!(layout.state.end().unwrap() <= domain.stack.start);
        assert_eq!(layout.stack.start, domain.stack.start + 32);
        assert_eq!(layout.stack.size, domain.stack.size - 32);
        assert!(!layout.state.overlaps(layout.stack));
        assert!(!layout.header.overlaps(layout.state));
    }
    assert_eq!(cnc_gcode::MAX_GCODE_LINE_LEN, 120);
    assert_eq!(cnc_gcode::MAX_JOB_LINES, 128);
    assert_eq!(cnc_gcode::JOB_ARENA_BYTES, 8192);
    assert!(core::mem::size_of::<SenderPrivate>() > 8192);
}

#[test]
fn const_layout_uses_the_same_header_and_alignment_as_runtime_images() {
    const LAYOUT: Result<ImageLayout, ImageError> =
        ImageLayout::for_state::<SenderPrivate>(F411_DOMAINS[0]);
    let layout = LAYOUT.unwrap();
    let described =
        unsafe { BootImage::zeroed::<SenderPrivate>(F411_DOMAINS[0], 1, entry).unwrap() };
    assert_eq!(layout, described.layout());
    assert_eq!(layout.header.start, F411_DOMAINS[0].arena.start);
    assert_eq!(layout.header.size, 2 * core::mem::size_of::<usize>());
    assert_eq!(
        layout.state.start % core::mem::align_of::<SenderPrivate>(),
        0
    );
    let used = layout.state.end().unwrap() - F411_DOMAINS[0].arena.start;
    let free = F411_DOMAINS[0].stack.start - layout.state.end().unwrap();
    assert_eq!(used + free, layout.data_capacity);
}

#[test]
fn const_layout_counts_padding_and_preserves_exact_fit_boundary() {
    #[repr(align(32))]
    struct Aligned([u8; 32]);
    const LAYOUT: Result<ImageLayout, ImageError> =
        ImageLayout::for_state::<Aligned>(F411_DOMAINS[0]);
    let layout = LAYOUT.unwrap();
    let padding = layout.state.start - layout.header.end().unwrap();
    assert_eq!(padding, 32 - layout.header.size);
    assert_eq!(layout.state.start - F411_DOMAINS[0].arena.start, 32);
    assert_eq!(
        layout.state.end().unwrap() - F411_DOMAINS[0].arena.start,
        64
    );
    const EXACT: usize = 24 * 1024 - 2 * core::mem::size_of::<usize>();
    const FIT: Result<ImageLayout, ImageError> =
        ImageLayout::for_state::<[u8; EXACT]>(F411_DOMAINS[0]);
    const OVER: Result<ImageLayout, ImageError> =
        ImageLayout::for_state::<[u8; EXACT + 1]>(F411_DOMAINS[0]);
    assert_eq!(FIT.unwrap().state.end(), Some(F411_DOMAINS[0].stack.start));
    assert_eq!(OVER, Err(ImageError::StateCapacity));
}

#[test]
fn const_layout_rejects_invalid_or_overflowing_domains_and_zero_state() {
    const ZERO: Result<ImageLayout, ImageError> = ImageLayout::for_state::<()>(F411_DOMAINS[0]);
    const INVALID: Domain = Domain {
        arena: Region {
            start: usize::MAX - 31,
            size: 32,
        },
        ..F411_DOMAINS[0]
    };
    const REJECTED: Result<ImageLayout, ImageError> = ImageLayout::for_state::<u32>(INVALID);
    assert_eq!(ZERO, Err(ImageError::StateCapacity));
    assert_eq!(REJECTED, Err(ImageError::InvalidDomain));
}

#[test]
fn state_capacity_includes_header_alignment_and_rejects_one_extra_byte() {
    const EXACT: usize = 24 * 1024 - 2 * core::mem::size_of::<usize>();
    let layout = ImageLayout::for_state::<[u8; EXACT]>(F411_DOMAINS[0]).unwrap();
    assert_eq!(layout.state.end(), Some(F411_DOMAINS[0].stack.start));
    assert_eq!(
        ImageLayout::for_state::<[u8; EXACT + 1]>(F411_DOMAINS[0]),
        Err(ImageError::StateCapacity)
    );
    assert_eq!(
        ImageLayout::for_state::<()>(F411_DOMAINS[0]),
        Err(ImageError::StateCapacity)
    );
    #[repr(align(8192))]
    struct Overaligned(u8);
    assert_eq!(
        ImageLayout::for_state::<Overaligned>(F411_DOMAINS[1]),
        Err(ImageError::StateCapacity)
    );
}

#[test]
fn layout_rejects_bad_domain_and_insufficient_extended_context_stack() {
    let mut domain = F411_DOMAINS[0];
    domain.arena.start += 1;
    assert_eq!(
        ImageLayout::for_state::<u32>(domain),
        Err(ImageError::InvalidDomain)
    );
    domain = F411_DOMAINS[0];
    domain.stack.size = 128;
    assert!(domain.valid());
    assert_eq!(
        ImageLayout::for_state::<u32>(domain),
        Err(ImageError::InvalidDomain)
    );
}

#[test]
fn preflight_rejects_empty_batch_slots_priorities_ram_and_code() {
    let first = descriptor(F411_DOMAINS[0], 1);
    assert_eq!(
        validate_batch(&[], 8, 8, USER, HOST_CODE, &[]),
        Err(ImageError::TaskCapacity)
    );
    assert_eq!(
        validate_batch(&[first], 0, 8, USER, HOST_CODE, &[]),
        Err(ImageError::TaskCapacity)
    );
    assert_eq!(
        validate_batch(
            &[descriptor(F411_DOMAINS[0], 8)],
            8,
            8,
            USER,
            HOST_CODE,
            &[]
        ),
        Err(ImageError::InvalidPriority)
    );
    assert_eq!(
        validate_batch(&[first], 8, 8, F411_DOMAINS[1].arena, HOST_CODE, &[]),
        Err(ImageError::InvalidDomain)
    );
    assert_eq!(
        validate_batch(
            &[first],
            8,
            8,
            USER,
            Region {
                start: 0x0800_0000,
                size: 512 * 1024
            },
            &[]
        ),
        Err(ImageError::InvalidEntry)
    );
    let actual_entry_only = Region {
        start: entry::<u32> as usize & !1,
        size: 2,
    };
    assert_eq!(
        validate_batch(&[first], 8, 8, USER, actual_entry_only, &[]),
        Err(ImageError::InvalidEntry)
    );
}

#[test]
fn batch_checks_last_descriptor_and_all_existing_allocations() {
    let images = F411_DOMAINS.map(|domain| descriptor(domain, 1));
    assert_eq!(validate_batch(&images, 5, 8, USER, HOST_CODE, &[]), Ok(()));
    let mut overlap = images;
    overlap[4] = images[0];
    assert_eq!(
        validate_batch(&overlap, 5, 8, USER, HOST_CODE, &[]),
        Err(ImageError::Overlap)
    );
    for domain in F411_DOMAINS {
        assert_eq!(
            validate_batch(&images, 5, 8, USER, HOST_CODE, &[domain.arena]),
            Err(ImageError::Overlap)
        );
        assert_eq!(
            validate_batch(&images, 5, 8, USER, HOST_CODE, &[domain.stack]),
            Err(ImageError::Overlap)
        );
    }
    let adjacent = Region {
        start: USER.start - 64 * 1024,
        size: 64 * 1024,
    };
    assert_eq!(
        validate_batch(&images, 5, 8, USER, HOST_CODE, &[adjacent]),
        Ok(())
    );
}

#[repr(align(65536))]
struct HostRam([u8; 65536]);

fn witness<T, const TAG: u8>(state: &'static mut T) -> ! {
    std::panic::panic_any((TAG, state as *mut T as usize));
}

impl image::StaticTask for CommandPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = witness::<_, 1>;
}
impl image::StaticTask for RxPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = witness::<_, 2>;
}
impl image::StaticTask for TxPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = witness::<_, 3>;
}
impl image::StaticTask for HealthPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = witness::<_, 4>;
}
impl image::StaticTask for SenderPrivate {
    const ENTRY: fn(&'static mut Self) -> ! = witness::<_, 5>;
}

fn static_images(domains: [Domain; 5]) -> [BootImage; 5] {
    unsafe {
        [
            BootImage::zeroed_static::<CommandPrivate>(domains[1], 1).unwrap(),
            BootImage::zeroed_static::<RxPrivate>(domains[3], 2).unwrap(),
            BootImage::zeroed_static::<TxPrivate>(domains[4], 3).unwrap(),
            BootImage::zeroed_static::<HealthPrivate>(domains[2], 4).unwrap(),
            BootImage::zeroed_static::<SenderPrivate>(domains[0], 5).unwrap(),
        ]
    }
}

#[test]
fn static_images_enter_all_five_bound_workers_without_changing_layout() {
    let domains = owned_test_domains();
    let images = static_images(domains);
    let dynamic = unsafe { BootImage::zeroed::<RxPrivate>(domains[3], 2, witness::<_, 2>).unwrap() };
    assert_eq!(images[1].layout(), dynamic.layout());
    let ram = Region { start: domains[0].arena.start, size: USER.size };
    validate_batch(&images, 5, 8, ram, HOST_CODE, &[]).unwrap();
    assert_eq!(image::plan_batch(&images, &[None; 6], 8, ram, HOST_CODE), Ok([0, 1, 2, 3, 4]));
    for (i, image) in images.into_iter().enumerate() {
        unsafe { image.initialize() };
        assert_eq!(entered(image), (i as u8 + 1, image.layout().state.start));
    }
}

#[test]
fn static_entry_ignores_a_replaced_header_callback() {
    let domains = owned_test_domains();
    let image = unsafe { BootImage::zeroed_static::<RxPrivate>(domains[3], 2).unwrap() };
    unsafe { image.initialize() };
    // Locate the real function-pointer word without assuming Rust field order.
    // Both values have the correct ABI/type; the state pointer remains intact.
    let words = unsafe { core::slice::from_raw_parts_mut(
        image.layout().header.start as *mut usize,
        image.layout().header.size / core::mem::size_of::<usize>(),
    ) };
    let matches: Vec<_> = words.iter().enumerate()
        .filter_map(|(i, &v)| (v == witness::<RxPrivate, 2> as usize).then_some(i)).collect();
    assert_eq!(matches.len(), 1);
    words[matches[0]] = witness::<RxPrivate, 99> as usize;
    assert_eq!(entered(image), (2, image.layout().state.start));
}

#[test]
fn static_description_rejects_bad_layout_and_preflight_still_rejects_bad_priority() {
    let domains = owned_test_domains();
    let mut invalid = domains[3];
    invalid.stack.size = 1;
    assert!(matches!(unsafe { BootImage::zeroed_static::<RxPrivate>(invalid, 2) },
        Err(ImageError::InvalidDomain)));
    assert!(matches!(unsafe { BootImage::zeroed_static::<SenderPrivate>(domains[3], 2) },
        Err(ImageError::StateCapacity)));
    let mut images = static_images(domains);
    images[4] = unsafe { BootImage::zeroed_static::<SenderPrivate>(domains[0], 8).unwrap() };
    let ram = Region { start: domains[0].arena.start, size: USER.size };
    assert_eq!(validate_batch(&images, 5, 8, ram, HOST_CODE, &[]), Err(ImageError::InvalidPriority));
    // Merely describing a batch or rejecting it must not zero any domain RAM.
    assert!(unsafe { core::slice::from_raw_parts(ram.start as *const u8, ram.size) }
        .iter().all(|&v| v == 0xDD));
}

fn owned_test_domains() -> [Domain; 5] {
    let mut ram = Box::<HostRam>::new_uninit();
    unsafe { ram.as_mut_ptr().cast::<u8>().write_bytes(0xDD, 65536) };
    // The entry contract passes a static reference; keep this small, bounded
    // fixture allocation alive until the test process exits.
    let ram = Box::leak(unsafe { ram.assume_init() });
    let start = ram.0.as_mut_ptr() as usize;
    F411_DOMAINS.map(|mut domain| {
        domain.arena.start = start + domain.arena.start - USER.start;
        domain.stack.start = start + domain.stack.start - USER.start;
        domain
    })
}

fn entered(image: BootImage) -> (u8, usize) {
    let result = std::panic::catch_unwind(move || (image.trampoline)(image.layout().header.start));
    *result.unwrap_err().downcast::<(u8, usize)>().unwrap()
}

#[test]
fn initialized_trampolines_enter_the_typed_worker_with_its_own_state() {
    let domains = owned_test_domains();
    let images = unsafe {
        [
            BootImage::zeroed::<CommandPrivate>(domains[1], 1, witness::<_, 1>).unwrap(),
            BootImage::zeroed::<RxPrivate>(domains[3], 2, witness::<_, 2>).unwrap(),
            BootImage::zeroed::<TxPrivate>(domains[4], 3, witness::<_, 3>).unwrap(),
            BootImage::zeroed::<HealthPrivate>(domains[2], 4, witness::<_, 4>).unwrap(),
            BootImage::zeroed::<SenderPrivate>(domains[0], 5, witness::<_, 5>).unwrap(),
        ]
    };
    let ram = Region { start: domains[0].arena.start, size: USER.size };
    validate_batch(&images, 5, 8, ram, HOST_CODE, &[]).unwrap();
    for image in images { unsafe { image.initialize() } }
    for (i, image) in images.into_iter().enumerate() {
        assert_eq!(entered(image), (i as u8 + 1, image.layout().state.start));
    }
}

#[test]
fn shared_trampoline_does_not_confuse_distinct_same_type_entry_headers() {
    let domains = owned_test_domains();
    let first = unsafe { BootImage::zeroed::<u32>(domains[3], 2, witness::<_, 42>).unwrap() };
    let second = unsafe { BootImage::zeroed::<u32>(domains[4], 3, witness::<_, 99>).unwrap() };
    assert_eq!(first.trampoline as usize, second.trampoline as usize);
    unsafe { first.initialize(); second.initialize(); }
    assert_eq!(entered(second), (99, second.layout().state.start));
    assert_eq!(entered(first), (42, first.layout().state.start));
}

#[test]
fn real_states_initialize_in_place_without_touching_other_domains_or_msp() {
    // Allocate over-aligned fixture RAM directly on the heap. A 64 KiB-aligned
    // stack temporary is not supported by every Windows test-thread stack.
    let mut ram = Box::<HostRam>::new_uninit();
    unsafe {
        ram.as_mut_ptr().cast::<u8>().write_bytes(0xDD, 65536);
    }
    let mut ram = unsafe { ram.assume_init() };
    let start = ram.0.as_mut_ptr() as usize;
    let domains = F411_DOMAINS.map(|mut domain| {
        domain.arena.start = start + domain.arena.start - USER.start;
        domain.stack.start = start + domain.stack.start - USER.start;
        domain
    });
    // Every field in these stored states is an integer, byte array or bool,
    // recursively including LineAssembler, JobStore and SenderCore.
    let images = unsafe {
        [
            BootImage::zeroed::<SenderPrivate>(domains[0], 1, entry).unwrap(),
            BootImage::zeroed::<CommandPrivate>(domains[1], 2, entry).unwrap(),
            BootImage::zeroed::<HealthPrivate>(domains[2], 3, entry).unwrap(),
            BootImage::zeroed::<RxPrivate>(domains[3], 4, entry).unwrap(),
            BootImage::zeroed::<TxPrivate>(domains[4], 5, entry).unwrap(),
        ]
    };
    let region = Region {
        start,
        size: USER.size,
    };
    assert_eq!(
        validate_batch(&images, 5, 8, region, HOST_CODE, &[]),
        Ok(())
    );
    let mut invalid = images;
    invalid[4] = descriptor(domains[4], 8);
    assert_eq!(
        validate_batch(&invalid, 5, 8, region, HOST_CODE, &[]),
        Err(ImageError::InvalidPriority)
    );
    assert!(ram.0.iter().all(|&v| v == 0xDD));
    for (index, image) in images.into_iter().enumerate() {
        unsafe {
            image.initialize();
        }
        let end = domains[index].arena.end().unwrap() - start;
        assert!(ram.0[end..].iter().all(|&v| v == 0xDD));
        let layout = image.layout();
        assert!(
            ram.0[layout.state.start - start..domains[index].stack.start - start]
                .iter()
                .all(|&v| v == 0)
        );
        let guard = domains[index].guard();
        assert!(ram.0[guard.start - start..guard.end().unwrap() - start]
            .iter().all(|&v| v == 0xDD));
        assert!(ram.0[layout.stack.start - start..end].iter().all(|&v| v == 0));
    }
    let sender = unsafe { &mut *(images[0].layout().state.start as *mut SenderPrivate) };
    assert!(!sender.runtime_online && sender.transport_code == 0 && sender.bridge_sequence == 0);
    assert_eq!(sender.core.state(), cnc_state::SenderState::Disconnected);
    assert_eq!(sender.job.job_lines, 0);
    assert!(sender.job.push_line(b"G1X1").is_ok());
    let mut line = [0; 120];
    assert_eq!(sender.job.copy_line(0, &mut line), Some(4));
    assert_eq!(&line[..4], b"G1X1");
    let rx = unsafe { &mut *(images[3].layout().state.start as *mut RxPrivate) };
    assert!(!rx.assembler.has_partial_line());
    let _ = rx.assembler.push_byte(b'P');
    assert!(rx.assembler.has_partial_line());
    assert_eq!(sender.job.job_lines, 1);
    assert!(ram.0[USER.size..].iter().all(|&v| v == 0xDD));
}

#[test]
fn static_initialization_preserves_guard_and_every_byte_outside_its_arena() {
    let domains = owned_test_domains();
    let ram_start = domains[0].arena.start;
    for image in static_images(domains) {
        let domain = image.domain;
        let before = unsafe { core::slice::from_raw_parts(ram_start as *const u8, 65536) }.to_vec();
        unsafe { image.initialize() };
        let after = unsafe { core::slice::from_raw_parts(ram_start as *const u8, 65536) };
        let guard = domain.guard();
        assert_eq!(
            &after[guard.start - ram_start..guard.end().unwrap() - ram_start],
            &before[guard.start - ram_start..guard.end().unwrap() - ram_start],
            "initialization changed the reserved no-access guard"
        );
        for (offset, (&old, &new)) in before.iter().zip(after).enumerate() {
            let at = ram_start + offset;
            if !domain.arena.contains(at, 1) {
                assert_eq!(new, old, "initialization escaped its arena at {offset}");
            } else if !guard.contains(at, 1) && !image.layout().header.contains(at, 1) {
                assert_eq!(new, 0, "writable arena byte was not initialized at {offset}");
            }
        }
    }
}

#[test]
fn initialization_preserves_an_internal_guard_and_clears_the_tail_after_the_stack() {
    let mut domain = owned_test_domains()[0];
    domain.stack.start = domain.arena.start + 16 * 1024;
    let image = unsafe { BootImage::zeroed::<u32>(domain, 1, entry).unwrap() };
    unsafe { image.initialize() };
    let guard = unsafe { core::slice::from_raw_parts(domain.guard().start as *const u8, Domain::GUARD_BYTES) };
    assert!(guard.iter().all(|&v| v == 0xDD));
    let end = domain.arena.end().unwrap();
    let writable = unsafe { core::slice::from_raw_parts(image.layout().state.start as *const u8,
        domain.stack.start - image.layout().state.start) };
    assert!(writable.iter().all(|&v| v == 0));
    let tail = unsafe { core::slice::from_raw_parts(image.layout().stack.start as *const u8,
        end - image.layout().stack.start) };
    assert!(tail.iter().all(|&v| v == 0));
}

#[test]
fn sender_job_and_inflight_algorithms_keep_capacity_and_accounting() {
    let mut sender = SenderPrivate::new();
    for _ in 0..cnc_gcode::MAX_JOB_LINES {
        sender.job.push_line(b"G1").unwrap();
    }
    assert_eq!(
        sender.job.push_line(b"G1"),
        Err(cnc_state::SenderCommandError::JobFull)
    );
    sender.job.clear();
    for _ in 0..68 {
        sender.job.push_line(&[b'X'; 120]).unwrap();
    }
    sender.job.push_line(&[b'X'; 32]).unwrap();
    assert_eq!(sender.job.arena_used, 8192);
    assert_eq!(
        sender.job.push_line(b"X"),
        Err(cnc_state::SenderCommandError::JobArenaFull)
    );
    for index in 0..32 {
        sender.core.push_inflight(index, 3);
    }
    assert_eq!(sender.core.inflight_total_bytes, 96);
    for index in 0..32 {
        assert_eq!(sender.core.pop_inflight(), Some(index));
    }
    assert_eq!(sender.core.pop_inflight(), None);
    assert_eq!(sender.core.inflight_total_bytes, 0);
    assert_eq!(sender.core.acked_lines, 32);
}
