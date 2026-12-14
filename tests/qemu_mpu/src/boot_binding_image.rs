use core::mem::size_of;
use cortexos_core::task::image::fixture::{Binding, Bootstrap, initializer, static_trampoline};
use super::domain::Domain;
#[derive(Clone, Copy)]
struct CapturedHeader {
    address: usize,
    bytes: [u8; 8],
}
static BINDING_HEADERS: cortex_m::interrupt::Mutex<core::cell::RefCell<Option<[CapturedHeader; 5]>>> =
    cortex_m::interrupt::Mutex::new(core::cell::RefCell::new(None));
static BINDING_CHECKED: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

fn unexpected<T>(_: &'static mut T) -> ! { loop { core::hint::spin_loop() } }
fn unexpected_trampoline(_: usize) -> ! { loop { core::hint::spin_loop() } }

fn description_matches<T: StaticTask>(image: Binding, domain: Domain, priority: u8,
                                    worker: fn(&'static mut T) -> !) -> bool {
    image.domain == domain && image.priority == priority
        && ImageLayout::for_state::<T>(domain) == Ok(image.layout)
        && image.entry_address == worker as usize
        && image.trampoline == static_trampoline::<T>()
        && T::ENTRY as usize == worker as usize
        && image.initialize_header == initializer::<T>()
}

unsafe fn header_matches<T: 'static>(image: BootImage, worker: fn(&'static mut T) -> !) -> bool {
    // Called only after production registration, before any task can run; the
    // observer checks the fixed trusted domain/ranges before this private read.
    let header = unsafe { (image.layout().header.start as *const Bootstrap<T>).read() };
    header.entry as usize == worker as usize && header.state as usize == image.layout().state.start
}

fn check<T: StaticTask>(role: &str, pid: usize, image: BootImage, domain: Domain,
                     priority: u8, worker: fn(&'static mut T) -> !) -> CapturedHeader {
    assert!(description_matches(image.binding(), domain, priority, worker));
    assert_eq!(image.layout().header.size, 8);
    assert!(domain.arena.contains(image.layout().header.start, 8));
    assert!(domain.arena.contains(image.layout().state.start, size_of::<T>()));
    assert!(image.layout().state.end().unwrap() <= domain.stack.start);
    assert!(unsafe { header_matches(image, worker) });
    let state = unsafe { core::slice::from_raw_parts(image.layout().state.start as *const u8, size_of::<T>()) };
    assert!(state.iter().all(|&b| b == 0));
    // Negative controls change expectations or a metadata copy, never the live
    // initialized header/TCB. This is not a kernel rejection of own-arena writes.
    assert!(!description_matches(image.binding(), domain, priority + 1, worker));
    let mut changed = image.binding();
    changed.layout.state.start += 4;
    assert!(!description_matches(changed, domain, priority, worker));
    changed = image.binding();
    changed.trampoline = unexpected_trampoline as usize;
    assert!(!description_matches(changed, domain, priority, worker));
    assert!(!description_matches(image.binding(), domain, priority, unexpected::<T>));
    assert!(!unsafe { header_matches(image, unexpected::<T>) });
    let sp = crate::task::scheduler::assert_initial_binding(pid, image);
    let mut bytes = [0; 8];
    unsafe { core::ptr::copy_nonoverlapping(image.layout().header.start as *const u8, bytes.as_mut_ptr(), 8) };
    cortex_m_semihosting::hprintln!(
        "BOOT_IMAGE_BINDING role={} pid={} arena={:#x} priority={} header={:#x} state={:#x} worker={:#x} trampoline={:#x} sp={:#x} control=0x3 exc=0xfffffffd valid=true",
        role, pid, domain.arena.start, priority, image.layout().header.start, image.layout().state.start,
        worker as usize, image.trampoline_address(), sp);
    CapturedHeader { address: image.layout().header.start, bytes }
}

#[inline(never)]
pub(crate) fn assert_production_bindings(ids: crate::fixture_policy::TaskIds) {
    let images = crate::fixture_boot::images().unwrap();
    let pids = ids.as_array();
    let captured = [
        check("command", pids[0], images[0], super::domain::F411_DOMAINS[1], 1, crate::reference_app::command),
        check("rx", pids[1], images[1], super::domain::F411_DOMAINS[3], 2, crate::reference_app::rx),
        check("tx", pids[2], images[2], super::domain::F411_DOMAINS[4], 3, crate::reference_app::tx),
        check("health", pids[3], images[3], super::domain::F411_DOMAINS[2], 4, crate::reference_app::health),
        check("peer", pids[4], images[4], super::domain::F411_DOMAINS[0], 5, crate::fixture_boot::peer),
    ];
    cortex_m::interrupt::free(|cs| {
        let mut headers = BINDING_HEADERS.borrow(cs).borrow_mut();
        assert!(headers.is_none());
        *headers = Some(captured);
    });
}

pub(crate) fn assert_headers_unchanged() {
    assert_eq!(BINDING_CHECKED.load(core::sync::atomic::Ordering::Relaxed), 0);
    cortex_m::interrupt::free(|cs| {
        let headers = BINDING_HEADERS.borrow(cs).borrow();
        for header in headers.as_ref().unwrap() {
            let current = unsafe { core::slice::from_raw_parts(header.address as *const u8, 8) };
            assert_eq!(current, header.bytes);
        }
    });
    BINDING_CHECKED.store(5, core::sync::atomic::Ordering::Release);
    cortex_m_semihosting::hprintln!("BOOT_BINDING_RESULT images=5 frames=5 negative_controls=40 headers_unchanged=5 valid=true");
}

pub(crate) fn bindings_verified() -> bool {
    BINDING_CHECKED.load(core::sync::atomic::Ordering::Acquire) == 5
}
