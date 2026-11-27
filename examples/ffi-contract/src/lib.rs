//! C ABI fixture with a Rust-owned opaque allocation and explicit error codes.
use std::{
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
};

static LIVE: AtomicUsize = AtomicUsize::new(0);

pub struct Record(u32);

impl Drop for Record {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

/// 0 = success, 1 = invalid input, 2 = contained Rust panic.
///
/// # Safety
/// `out` is null or points to one writable pointer slot with no concurrent access.
/// On success, ownership transfers to C until exactly one `rails_free` call.
#[no_mangle]
pub unsafe extern "C" fn rails_make(mode: u32, out: *mut *mut Record) -> i32 {
    if out.is_null() {
        return 1;
    }
    // SAFETY: caller supplies one writable pointer slot.
    unsafe {
        *out = ptr::null_mut();
    }
    let result = std::panic::catch_unwind(|| {
        if mode > 2 || mode == 1 {
            return Err(1);
        }
        LIVE.fetch_add(1, Ordering::SeqCst);
        let owned = Box::new(Record(42));
        if mode == 2 {
            panic!("intentional fixture panic after allocation");
        }
        Ok(owned)
    });
    match result {
        Ok(Ok(owned)) => {
            // SAFETY: same validated slot; allocation now transfers to C.
            unsafe {
                *out = Box::into_raw(owned);
            }
            0
        }
        Ok(Err(code)) => code,
        Err(_) => 2,
    }
}

/// # Safety
/// `record` is null or a live unreleased pointer returned by `rails_make`.
/// `out` is null or writable for one u32, without aliasing the record.
#[no_mangle]
pub unsafe extern "C" fn rails_read(record: *const Record, out: *mut u32) -> i32 {
    if record.is_null() || out.is_null() {
        return 1;
    }
    // SAFETY: caller supplies a live record and a separate writable result slot.
    unsafe {
        *out = (*record).0;
    }
    0
}

/// # Safety
/// `record` is null or the unique live pointer returned by `rails_make`.
/// Nonnull pointers must be freed once; all borrows must have ended.
#[no_mangle]
pub unsafe extern "C" fn rails_free(record: *mut Record) {
    if !record.is_null() {
        // SAFETY: sole owner returns the original Box pointer to its allocator.
        unsafe {
            drop(Box::from_raw(record));
        }
    }
}

#[no_mangle]
pub extern "C" fn rails_live() -> usize {
    LIVE.load(Ordering::SeqCst)
}
