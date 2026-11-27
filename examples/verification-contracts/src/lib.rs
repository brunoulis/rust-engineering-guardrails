//! Small independent verification subjects; no dependency on the auditor.

/// Sum without accepting overflow.
pub fn checked_total(values: &[u32]) -> Option<u32> {
    values
        .iter()
        .try_fold(0_u32, |total, &value| total.checked_add(value))
}

/// Exclusive ownership of a heap byte.
pub struct OwnedByte(std::ptr::NonNull<u8>);

impl OwnedByte {
    pub fn new(value: u8) -> Self {
        Self(std::ptr::NonNull::new(Box::into_raw(Box::new(value))).expect("Box is nonnull"))
    }
    pub fn get(&self) -> u8 {
        // SAFETY: new transfers a live initialized Box to this unique owner;
        // no mutable reference is exposed and Drop runs only after this borrow.
        unsafe { *self.0.as_ref() }
    }
}

impl Drop for OwnedByte {
    fn drop(&mut self) {
        // SAFETY: this non-Clone owner holds the original Box pointer and is
        // its sole deallocator. No capacity/layout reconstruction is needed.
        unsafe {
            drop(Box::from_raw(self.0.as_ptr()));
        }
    }
}

#[cfg(feature = "loom")]
pub use loom::sync::atomic;
#[cfg(not(feature = "loom"))]
pub use std::sync::atomic;

pub struct PermitPool(atomic::AtomicUsize);

impl PermitPool {
    pub fn new(capacity: usize) -> Self {
        Self(atomic::AtomicUsize::new(capacity))
    }
    pub fn try_acquire(&self) -> bool {
        self.0
            .fetch_update(
                atomic::Ordering::Acquire,
                atomic::Ordering::Relaxed,
                |remaining| remaining.checked_sub(1),
            )
            .is_ok()
    }
    /// Return exactly one previously acquired permit.
    pub fn release(&self) {
        self.0.fetch_add(1, atomic::Ordering::Release);
    }
}
