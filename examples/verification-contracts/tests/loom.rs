use loom::{sync::Arc, thread};
use verification_contracts::{
    atomic::{AtomicUsize, Ordering},
    PermitPool,
};

#[test]
fn one_permit_bounds_two_competing_workers() {
    let mut model = loom::model::Builder::new();
    model.max_threads = 3; // model thread plus two workers
    model.preemption_bound = Some(2);
    model.max_branches = 100;
    model.check(|| {
        let pool = Arc::new(PermitPool::new(1));
        let active = Arc::new(AtomicUsize::new(0));
        let workers: Vec<_> = (0..2)
            .map(|_| {
                let pool = Arc::clone(&pool);
                let active = Arc::clone(&active);
                thread::spawn(move || {
                    if pool.try_acquire() {
                        assert_eq!(
                            active.fetch_add(1, Ordering::SeqCst),
                            0,
                            "capacity exceeded"
                        );
                        thread::yield_now();
                        assert_eq!(active.fetch_sub(1, Ordering::SeqCst), 1);
                        pool.release();
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        assert_eq!(active.load(Ordering::SeqCst), 0);
        assert!(pool.try_acquire(), "permit leaked");
        assert!(!pool.try_acquire(), "extra permit created");
    });
}
