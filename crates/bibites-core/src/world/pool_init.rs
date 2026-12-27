//! The global worker pool, built with a hook that runs on each of its threads (SPEC-051).
//!
//! The ticks run their parallel work on rayon's global pool. The thread that hands a batch of ticks to it asks the OS for a fast core
//! (no efficiency cores, no power throttling); the pool's own threads, which do the work, were left with the OS defaults, so a tick
//! lasted as long as its slowest worker and the speed moved with whatever the system did (a notification wakes the shell and the
//! scheduler places the threads differently). This builds the pool once, before its first use, so that every worker runs the same
//! request. Nothing here changes a value the simulation can observe.

use std::sync::atomic::{AtomicBool, Ordering};

static INSTALLED: AtomicBool = AtomicBool::new(false);

/// Builds the global pool with `on_thread_start` run on each worker as it starts. The thread count is rayon's own (`RAYON_NUM_THREADS`
/// is respected). Returns `true` when this call built the pool; `false` when a pool already existed (built here or used before): the
/// existing one is left as it is.
pub fn install_global_pool(on_thread_start: impl Fn() + Send + Sync + 'static) -> bool {
    if INSTALLED.swap(true, Ordering::AcqRel) {
        return false;
    }
    rayon::ThreadPoolBuilder::new()
        .start_handler(move |_| on_thread_start())
        .build_global()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn every_thread_of_a_built_pool_runs_the_hook_and_the_pool_keeps_its_size() {
        // A local pool: the global one is built once per process and the other tests may have used it.
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(3)
            .start_handler(move |_| {
                seen.fetch_add(1, Ordering::SeqCst);
            })
            .build()
            .unwrap();
        assert_eq!(pool.current_num_threads(), 3);
        // The workers start on their own: wait (bounded) for the three hooks.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while calls.load(Ordering::SeqCst) < 3 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_second_install_leaves_the_pool_alone() {
        let first = install_global_pool(|| {});
        let second = install_global_pool(|| panic!("a second install must not run its hook"));
        assert!(!second);
        // `first` is false only when another test installed it before; either way the pool works.
        let _ = first;
        let sum: u64 = rayon::scope(|_| (0..1000_u64).sum());
        assert_eq!(sum, 499_500);
    }
}
