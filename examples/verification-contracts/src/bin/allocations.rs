//! Deterministic allocation events for this workload, not a timing benchmark.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
};

struct Counter;
static ENABLED: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every allocation/deallocation is forwarded with the unchanged layout
// and pointer to System. Counters do not allocate or change returned memory.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if ENABLED.load(Ordering::Relaxed) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: caller supplies the GlobalAlloc layout contract; forwarded intact.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: pointer and original layout are forwarded to the same allocator.
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if ENABLED.load(Ordering::Relaxed) {
            REALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: caller's original allocation/layout and valid new size are intact.
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counter = Counter;

fn measure(work: impl FnOnce() -> usize) -> (usize, usize, usize) {
    ALLOCS.store(0, Ordering::Relaxed);
    REALLOCS.store(0, Ordering::Relaxed);
    ENABLED.store(true, Ordering::Relaxed);
    let checksum = black_box(work());
    ENABLED.store(false, Ordering::Relaxed);
    (
        ALLOCS.load(Ordering::Relaxed),
        REALLOCS.load(Ordering::Relaxed),
        checksum,
    )
}

fn main() {
    // Single-threaded process; setup/reporting allocations are excluded.
    let payload = Arc::new(vec![7_u8; 4096]);
    let arc = measure(|| {
        (0..32)
            .map(|_| {
                let shared = black_box(Arc::clone(&payload));
                shared.len() + usize::from(shared[0])
            })
            .sum()
    });
    let copied = measure(|| {
        (0..32)
            .map(|_| {
                let copy = black_box(payload.as_ref().clone());
                copy.len() + usize::from(copy[0])
            })
            .sum()
    });
    let exact_collect = measure(|| {
        let values: Vec<_> = (0..256_usize).map(black_box).collect();
        values.iter().sum()
    });
    let growing_collect = measure(|| {
        let values: Vec<_> = (0..256_usize).filter(|_| black_box(true)).collect();
        values.iter().sum()
    });
    assert_eq!(arc.2, copied.2);
    assert_eq!(arc.0 + arc.1, 0, "Arc clones should share the allocation");
    assert_eq!(copied.0, 32, "nonempty Vec clones copy each payload");
    assert_eq!(exact_collect.2, growing_collect.2);
    assert_eq!(
        exact_collect.1, 0,
        "known length reserves once on this toolchain"
    );
    assert!(
        growing_collect.1 > exact_collect.1,
        "unknown lower size hint grows on this toolchain"
    );
    println!("{{\"arc\":{{\"alloc\":{},\"realloc\":{}}},\"vec\":{{\"alloc\":{},\"realloc\":{}}},\"exactCollect\":{{\"alloc\":{},\"realloc\":{}}},\"growingCollect\":{{\"alloc\":{},\"realloc\":{}}},\"checksum\":{}}}", arc.0, arc.1, copied.0, copied.1, exact_collect.0, exact_collect.1, growing_collect.0, growing_collect.1, exact_collect.2);
}
