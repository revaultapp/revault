//! Global cap on pixels decoded at once. `MAX_DECODE_PIXELS` bounds one
//! image; this bounds the sum across batch workers, thumbnails and dedupe, so
//! N workers each holding a ~100 MP buffer cannot exhaust a low-RAM machine.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use crate::image::io::MAX_DECODE_PIXELS;
use crate::Error;

/// Two full-budget photos (~2 GB peak; 2.5 GB measured in a Similar scan of
/// 48 MP photos), or ~20 12 MP phone photos at once, so batches of ordinary
/// images keep full parallelism.
const MAX_PIXELS_IN_FLIGHT: u64 = 2 * MAX_DECODE_PIXELS;

static BUDGET: DecodeBudget = DecodeBudget::new(MAX_PIXELS_IN_FLIGHT);

thread_local! {
    // Pixels this thread holds; None outside a budget scope, where decodes
    // are not counted (one-off PDF/IPC calls that never run in a batch).
    static HELD: Cell<Option<u64>> = const { Cell::new(None) };
    // Memory per decoded pixel relative to the JPEG/WebP/PNG paths, set by an
    // item before its decode (`weigh`) and reset when a scope starts.
    static WEIGHT: Cell<u64> = const { Cell::new(1) };
    // How far above the cap this thread may still start a decode.
    static HEADROOM: Cell<u64> = const { Cell::new(0) };
    // The cancel flag of the batch this item belongs to (`tracked`), cleared with the scope.
    static CANCEL: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// rav1e peaks at ~5x the memory per pixel of the other encoders (a 48 MP
/// photo: ~2.5 GB to AVIF, ~450 MB to JPEG, WebP or PNG).
pub(crate) const AVIF_WEIGHT: u64 = 5;

struct DecodeBudget {
    in_flight: Mutex<u64>,
    freed: Condvar,
    cap: u64,
}

impl DecodeBudget {
    const fn new(cap: u64) -> Self {
        Self {
            in_flight: Mutex::new(0),
            freed: Condvar::new(),
            cap,
        }
    }

    fn reserve(&self, pixels: u64) {
        let Some(held) = HELD.get() else { return };
        let pixels = pixels.saturating_mul(WEIGHT.get());
        // A fallback decode of the same image (mozjpeg → image crate) reuses
        // what the thread already holds.
        let extra = pixels.saturating_sub(held);
        if extra == 0 {
            return;
        }
        let mut in_flight = self
            .in_flight
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Only empty-handed threads outside rayon wait: a holder waiting on
        // another holder could deadlock, and a blocked rayon worker can sit on
        // top of a stolen job a holder's oxipng/ravif work is waiting for.
        if held == 0 && rayon::current_thread_index().is_none() {
            // `n > 0`: an image larger than the whole cap still runs, alone.
            in_flight = self
                .freed
                .wait_while(in_flight, |n| {
                    *n > 0 && *n + extra > self.cap + HEADROOM.get()
                })
                .unwrap_or_else(PoisonError::into_inner);
        }
        *in_flight += extra;
        HELD.set(Some(held + extra));
    }

    fn scope<R>(&self, headroom: u64, f: impl FnOnce() -> R) -> R {
        if HELD.get().is_some() {
            return f();
        }
        struct Release<'a>(&'a DecodeBudget);
        impl Drop for Release<'_> {
            fn drop(&mut self) {
                CANCEL.take();
                let held = HELD.take().unwrap_or(0);
                if held > 0 {
                    *self
                        .0
                        .in_flight
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner) -= held;
                    self.0.freed.notify_all();
                }
            }
        }
        HELD.set(Some(0));
        WEIGHT.set(1);
        HEADROOM.set(headroom);
        let _release = Release(self);
        f()
    }
}

/// Counts `pixels` against the global budget, blocking until it fits, when the
/// current thread is inside `with_decode_budget`. Called by every decode path
/// right after the header is read, before the pixel buffer is allocated.
pub(crate) fn reserve(pixels: u64) {
    BUDGET.reserve(pixels);
}

/// Runs one item (decode + encode) holding its decoded pixels against the
/// budget until it returns. Call it on a non-rayon thread so it can wait.
pub(crate) fn with_decode_budget<R>(f: impl FnOnce() -> R) -> R {
    BUDGET.scope(0, f)
}

/// `with_decode_budget` for interactive calls (thumbnails, dimension reads):
/// one image of headroom above the cap, so they never queue behind a batch.
pub(crate) fn with_interactive_budget<R>(f: impl FnOnce() -> R) -> R {
    BUDGET.scope(MAX_DECODE_PIXELS, f)
}

/// Multiplies what the rest of the current item reserves. Call it before the
/// decode so the item waits for room for its encoder as well.
pub(crate) fn weigh(weight: u64) {
    WEIGHT.set(weight);
}

#[cfg(test)]
pub(crate) fn held() -> Option<u64> {
    HELD.get()
}

/// Order-preserving parallel map for batches whose items decode images. Runs
/// on scoped OS threads, not rayon workers, so an item waiting on the budget
/// blocks only its own thread while holders' nested rayon work keeps going.
pub(crate) fn par_map<T: Send, R: Send>(items: Vec<T>, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    let threads = rayon::current_num_threads().min(items.len());
    let queue = Mutex::new(items.into_iter().enumerate());
    let mut done: Vec<(usize, R)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let next = queue.lock().unwrap_or_else(PoisonError::into_inner).next();
                        let Some((i, item)) = next else { break };
                        out.push((i, with_decode_budget(|| f(item))));
                    }
                    out
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    done.sort_unstable_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

/// Stops the current item if its batch was cancelled. Call it between the decode and the
/// encode: an item can wait minutes for room in the budget, and must not start its work then.
pub(crate) fn check_cancelled() -> Result<(), Error> {
    let cancelled = |c: &Option<Arc<AtomicBool>>| matches!(c, Some(c) if c.load(Ordering::Relaxed));
    if CANCEL.with_borrow(cancelled) {
        return Err(Error::Cancelled);
    }
    Ok(())
}

/// The work of one batch item, `f`, as a batch a person watches and can stop needs it: `None`
/// for an item the cancel left undone, and `on_progress(done, total)` for the others, failed
/// ones included. It is called about 100 times per batch, or thousands of photos would flood
/// the interface. Run the result inside a budget scope, as `par_map` does.
pub(crate) fn tracked<T, R>(
    total: usize,
    on_progress: impl FnMut(usize, usize) + Send,
    cancel: &Arc<AtomicBool>,
    f: impl Fn(T) -> Option<R> + Sync,
) -> impl Fn(T) -> Option<R> + Sync {
    let progress = Mutex::new((0usize, on_progress));
    let step = total.div_ceil(100);
    let cancel = cancel.clone();
    move |item| {
        CANCEL.set(Some(cancel.clone()));
        check_cancelled().ok()?;
        let result = f(item)?;
        let mut progress = progress.lock().unwrap_or_else(PoisonError::into_inner);
        progress.0 += 1;
        let done = progress.0;
        if done.is_multiple_of(step) || done == total {
            (progress.1)(done, total);
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn in_flight(b: &DecodeBudget) -> u64 {
        *b.in_flight.lock().unwrap()
    }

    #[test]
    fn scope_holds_pixels_until_it_returns() {
        let b = DecodeBudget::new(100);
        b.reserve(40); // outside a scope: not counted
        assert_eq!(in_flight(&b), 0);
        b.scope(0, || {
            b.reserve(60);
            b.reserve(30); // fallback decode of the same image: no extra
            assert_eq!(in_flight(&b), 60);
            b.reserve(90); // holder takes more without waiting
            assert_eq!(in_flight(&b), 90);
        });
        assert_eq!(in_flight(&b), 0);
    }

    #[test]
    fn image_larger_than_cap_runs_alone() {
        let b = DecodeBudget::new(100);
        b.scope(0, || b.reserve(500));
        assert_eq!(in_flight(&b), 0);
    }

    #[test]
    fn waiter_blocks_until_holder_releases() {
        let b = DecodeBudget::new(100);
        let (held_tx, held_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        std::thread::scope(|s| {
            // Inside the scope so a failed assert drops it and frees the holder.
            let (go_tx, go_rx) = mpsc::channel::<()>();
            let b = &b;
            s.spawn(move || {
                b.scope(0, || {
                    b.reserve(80);
                    held_tx.send(()).unwrap();
                    go_rx.recv().unwrap();
                })
            });
            held_rx.recv().unwrap();
            s.spawn(move || {
                b.scope(0, || b.reserve(50));
                done_tx.send(()).unwrap();
            });
            assert!(done_rx.recv_timeout(Duration::from_millis(100)).is_err());
            go_tx.send(()).unwrap();
            done_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        });
        assert_eq!(in_flight(&b), 0);
    }

    #[test]
    fn weight_scales_the_item_and_resets_per_scope() {
        let b = DecodeBudget::new(100);
        b.scope(0, || {
            weigh(3);
            b.reserve(20);
            assert_eq!(in_flight(&b), 60);
        });
        b.scope(0, || {
            b.reserve(20);
            assert_eq!(in_flight(&b), 20);
        });
    }

    #[test]
    fn headroom_starts_while_the_cap_is_full() {
        let b = DecodeBudget::new(100);
        let (done_tx, done_rx) = mpsc::channel();
        std::thread::scope(|s| {
            b.scope(0, || {
                b.reserve(100);
                s.spawn(|| {
                    b.scope(50, || b.reserve(50));
                    done_tx.send(()).unwrap();
                });
                // Panicking here releases the holder, so a failure cannot hang.
                done_rx.recv_timeout(Duration::from_secs(10)).unwrap();
            });
        });
        assert_eq!(in_flight(&b), 0);
    }

    #[test]
    fn rayon_worker_never_blocks() {
        let b = DecodeBudget::new(100);
        b.scope(0, || {
            b.reserve(100);
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(1)
                .build()
                .unwrap();
            pool.install(|| b.scope(0, || b.reserve(50)));
        });
        assert_eq!(in_flight(&b), 0);
    }

    #[test]
    fn many_contending_workers_all_finish() {
        let b = DecodeBudget::new(100);
        std::thread::scope(|s| {
            for _ in 0..16 {
                s.spawn(|| b.scope(0, || b.reserve(60)));
            }
        });
        assert_eq!(in_flight(&b), 0);
    }

    #[test]
    fn par_map_keeps_input_order() {
        let out = par_map((0..100).collect(), |i: u32| i * 2);
        assert_eq!(out, (0..100).map(|i| i * 2).collect::<Vec<_>>());
        assert!(par_map(Vec::<u32>::new(), |i| i).is_empty());
    }

    #[test]
    fn tracked_reports_every_item_without_flooding() {
        for total in [1, 7, 100, 250, 5000] {
            let mut seen = Vec::new();
            let run = tracked(total, |d, t| seen.push((d, t)), &Arc::default(), Some);
            assert_eq!(par_map((0..total).collect(), &run).len(), total);
            drop(run);
            assert!(seen.len() <= 100, "{} events for {total}", seen.len());
            assert!(seen.is_sorted() && total.min(50) <= seen.len());
            assert_eq!(seen.last(), Some(&(total, total)));
        }
    }

    #[test]
    fn a_cancel_does_not_outlive_its_item() {
        let cancel = Arc::new(AtomicBool::new(true));
        let run = tracked(1, |_, _| panic!("nothing was done"), &cancel, Some);
        assert_eq!(with_decode_budget(|| run(1)), None);
        assert!(check_cancelled().is_ok(), "the next job on this thread");
    }
}
