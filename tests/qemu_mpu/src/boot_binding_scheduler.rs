// Included only in the trusted boot-pending fixture, not production firmware.
pub(crate) fn assert_initial_binding(pid: usize, image: super::image::BootImage) -> usize {
    free(|cs| {
        assert_eq!(CURRENT_PID.load(Ordering::Relaxed), INVALID_PID);
        assert!(!SCHED_STARTED.load(Ordering::Relaxed));
        let tasks = TASKS.borrow(cs).borrow();
        let task = tasks[pid].as_ref().unwrap();
        assert_eq!(task.pid, pid);
        assert_eq!(task.privilege, TaskPrivilege::Protected(image.domain));
        assert_eq!(task.state, TaskState::Ready);
        assert!(task.in_ready_queue);
        assert_eq!(task.priority, image.priority);
        assert_eq!(task.base_priority, image.priority);
        assert_eq!(task.remaining_slice, DEFAULT_TIME_SLICE_TICKS);
        assert_eq!(task.entry as usize, image.trampoline as usize);
        assert_eq!(task.arg, image.layout.header.start);
        assert_eq!(task.stack_start as usize, image.layout.stack.start);
        assert_eq!(task.stack_end as usize, image.layout.stack.end().unwrap());
        assert_eq!(image.domain.permissions, 0);
        let expected_sp = (image.layout.stack.end().unwrap() & !7) - 72;
        assert_eq!(task.sp as usize, expected_sp);
        assert!(image.layout.stack.contains(expected_sp, 72));
        let actual = unsafe { core::slice::from_raw_parts(task.sp, 18) };
        // Independent fixed basic-frame expectation, not Layout::initialize.
        let mut expected = [0u32; 18];
        expected[8] = 3;
        expected[9] = 0xFFFF_FFFD;
        expected[10] = image.layout.header.start as u32;
        expected[15] = task_exit_trap as usize as u32 | 1;
        expected[16] = image.trampoline as usize as u32 | 1;
        expected[17] = 0x0100_0000;
        assert_eq!(actual, expected);
        for index in [8, 10, 16] {
            let mut wrong = expected;
            wrong[index] ^= 4;
            assert_ne!(actual, wrong);
        }
        expected_sp
    })
}
