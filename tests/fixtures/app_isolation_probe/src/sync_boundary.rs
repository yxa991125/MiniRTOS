#[path = "../../../../src/sync/event.rs"] pub mod event;
#[path = "../../../../src/sync/semaphore.rs"] pub mod semaphore;
pub mod mutex {
    include!("../../../../src/sync/mutex.rs");
    pub(crate) fn boundary_held<T>(lock:&IrqMutex<T>) -> bool {
        free(|cs| lock.inner.borrow(cs).try_borrow().is_err())
    }
}
