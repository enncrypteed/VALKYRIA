//! CPU budget for independent background work.

/// Respect process affinity when Windows reports more CPUs than the process can use.
/// A zero mask also occurs on machines spanning multiple processor groups.
pub fn available_threads() -> usize {
    let reported = std::thread::available_parallelism().map_or(1, usize::from);
    #[cfg(not(windows))]
    let mask = 0;
    #[cfg(windows)]
    let mask = {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
            fn GetProcessAffinityMask(
                process: *mut std::ffi::c_void, allowed: *mut usize, system: *mut usize,
            ) -> i32;
        }
        let (mut allowed, mut system) = (0, 0);
        // SAFETY: the pseudo handle refers to this process and both out
        // pointers are valid word-sized slots. An empty mask provides no
        // usable bound on systems spanning processor groups.
        let ok = unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut allowed, &mut system) };
        if ok != 0 { allowed } else { 0 }
    };
    bounded_threads(reported, mask)
}

pub fn bounded_threads(reported: usize, mask: usize) -> usize {
    if mask == 0 { reported } else { reported.min(mask.count_ones() as usize) }
}

#[test]
fn affinity_never_increases_the_os_budget() {
    assert_eq!(bounded_threads(16, 0), 16);
    assert_eq!(bounded_threads(16, 0b0101), 2);
    assert_eq!(bounded_threads(2, 0xffff), 2);
}

// Helpers park between jobs. The caller also runs work, leaving two logical
// CPUs free on larger machines for other parts of the game.
use rayon_core::{ThreadPool, ThreadPoolBuilder};
use std::sync::{OnceLock, RwLock};
use std::sync::atomic::{AtomicUsize, Ordering};

static POOL: OnceLock<Option<ThreadPool>> = OnceLock::new();
static BACKGROUND: RwLock<()> = RwLock::new(());

fn helper_count(logical: usize) -> usize {
    logical.saturating_sub(3).min(9)
}

#[test]
fn foreground_threads_have_headroom() {
    for threads in 1..=64 {
        let helpers = helper_count(threads);
        assert!(helpers <= 9 && helpers <= threads.saturating_sub(3));
    }
}

fn helpers() -> Option<&'static ThreadPool> {
    POOL.get_or_init(|| {
        let count = helper_count(available_threads());
        if count == 0 {
            return None;
        }
        ThreadPoolBuilder::new()
            .num_threads(count)
            .thread_name(|i| format!("valk-cpu-{i}"))
            .build()
            .ok()
    }).as_ref()
}

/// Claim independent jobs dynamically but return their outputs in input order.
pub fn map_ordered<T: Sync, R: Send + Sync>(
    inputs: &[T],
    min_per_thread: usize,
    apply: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let lanes = inputs.len() / min_per_thread.max(1);
    let Some(pool) = (lanes >= 2).then(helpers).flatten() else {
        return inputs.iter().map(apply).collect();
    };
    let Ok(_active) = BACKGROUND.try_read() else {
        return inputs.iter().map(apply).collect();
    };
    let next = AtomicUsize::new(0);
    let results: Vec<_> = inputs.iter().map(|_| OnceLock::new()).collect();
    let run = || loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some(input) = inputs.get(i) else { break };
        let _ = results[i].set(apply(input));
    };
    pool.in_place_scope(|scope| {
        for _ in 0..pool.current_num_threads().min(lanes - 1) {
            scope.spawn(|_| run());
        }
        run();
    });
    results.into_iter().map(|r| r.into_inner().expect("completed batch")).collect()
}

/// Run all slices to completion or return false without touching any of them.
/// Short ticks can use their serial path if generation or saving is already busy.
#[must_use]
pub fn try_parallel_slices<T: Send>(
    slice: &mut [T],
    min_per_thread: usize,
    update: impl Fn(&mut [T]) + Sync,
) -> bool {
    let lanes = slice.len() / min_per_thread.max(1);
    let Some(pool) = (lanes >= 2).then(helpers).flatten() else {
        return false;
    };
    let Ok(_exclusive) = BACKGROUND.try_write() else {
        return false;
    };
    let size = slice.len().div_ceil(lanes.min(pool.current_num_threads() + 1));
    let (own, others) = slice.split_at_mut(size);
    pool.in_place_scope(|scope| {
        for part in others.chunks_mut(size) {
            scope.spawn(|_| update(part));
        }
        update(own);
    });
    true
}

#[test]
fn parallel_work_preserves_input_order_and_runs_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let inputs: Vec<_> = (0..259).collect();
    let calls = AtomicUsize::new(0);
    for grain in [1, 16, 300] {
        let got = map_ordered(&inputs, grain, |&i| {
            calls.fetch_add(1, Ordering::Relaxed);
            if i % 3 == 0 { std::thread::yield_now(); }
            i * i
        });
        assert!(got.iter().enumerate().all(|(i, &v)| v == i * i));
    }
    assert_eq!(calls.load(Ordering::Relaxed), inputs.len() * 3);
}
