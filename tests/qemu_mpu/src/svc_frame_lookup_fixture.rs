pub(crate) fn reference_frame_lookup(sp: usize, role: usize) {
    free(|cs| {
        let pid = CURRENT_PID.load(Ordering::Relaxed);
        let before = (
            cortex_m::register::basepri::read(),
            cortex_m::register::primask::read().is_active(),
            unsafe { (0xE000_ED04 as *const u32).read_volatile() } & (1 << 28),
        );
        let domain = crate::reference_app_config::DOMAINS[role];
        assert_eq!(pid, role + 1);
        let (start, end) = {
            let tasks = TASKS.borrow(cs).borrow();
            let task = tasks[pid].as_ref().unwrap();
            (task.stack_start as usize, task.stack_end as usize)
        };
        let expected = Some(TaskPrivilege::Protected(domain));
        let ranges = [
            (sp, 32, expected),
            (start, 32, expected),
            (end - 32, 32, expected),
            (start, 104, expected),
            (end - 104, 104, expected),
            (start - 4, 32, None),
            (end - 31, 32, None),
            (usize::MAX - 7, 32, None),
            (sp, usize::MAX, None),
            (end, 0, expected),
            // Alignment remains a separate dispatch check, as before.
            (start + 1, 32, expected),
            (domain.arena.start, 32, None),
        ];
        for (address, len, result) in ranges {
            let old = if current_stack_contains(address, len) {
                current_privilege()
            } else {
                None
            };
            assert_eq!(old, result);
            assert_eq!(current_frame_privilege(cs, address, len), result);
        }
        {
            let shared = TASKS.borrow(cs).borrow();
            assert_eq!(current_frame_privilege(cs, sp, 32), expected);
            core::hint::black_box(&*shared);
        }
        {
            let exclusive = TASKS.borrow(cs).borrow_mut();
            assert!(!current_stack_contains(sp, 32));
            assert_eq!(current_frame_privilege(cs, sp, 32), None);
            core::hint::black_box(&*exclusive);
        }
        CURRENT_PID.store(INVALID_PID, Ordering::Relaxed);
        assert_eq!(current_frame_privilege(cs, sp, 32), None);
        let empty = TASKS.borrow(cs).borrow().iter().position(Option::is_none).unwrap();
        CURRENT_PID.store(empty, Ordering::Relaxed);
        assert_eq!(current_frame_privilege(cs, sp, 32), None);
        CURRENT_PID.store(IDLE_PID, Ordering::Relaxed);
        let idle_start = TASKS.borrow(cs).borrow()[IDLE_PID].as_ref().unwrap().stack_start as usize;
        assert_eq!(current_frame_privilege(cs, idle_start, 32), Some(TaskPrivilege::Trusted));
        CURRENT_PID.store(pid, Ordering::Relaxed);
        assert_eq!(current_frame_privilege(cs, sp, 32), expected);
        assert!(TASKS.borrow(cs).try_borrow_mut().is_ok());
        assert_eq!(before, (
            cortex_m::register::basepri::read(),
            cortex_m::register::primask::read().is_active(),
            unsafe { (0xE000_ED04 as *const u32).read_volatile() } & (1 << 28),
        ));
    });
    cortex_m_semihosting::hprintln!(
        "REFERENCE_AUTH_LOOKUP role={} cases=18 legacy_equal=true borrowed_refused=true released=true masks_preserved=true state_preserved=true source=trusted-test-io target_timing=false",
        role
    );
}
