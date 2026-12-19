//! Poison-tolerant locking (HOST-05).
//!
//! A panic while a `std` lock is held poisons it, and every later `.lock().expect(..)`
//! panics too: one bad request used to disable tiles, the detail solver or a whole project
//! for the rest of the session. The host's shared state stays usable after a panic (caches
//! are rebuilt on demand, registries hold `Arc`s), so these helpers take the guard anyway
//! and clear the poison flag, so code that still uses `expect` keeps working as well.

use std::collections::BTreeSet;
use std::sync::{Condvar, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

pub trait MutexExt<T: ?Sized> {
    /// Locks, recovering from poisoning.
    fn lck(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> MutexExt<T> for Mutex<T> {
    fn lck(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| {
            self.clear_poison();
            e.into_inner()
        })
    }
}

pub trait RwLockExt<T: ?Sized> {
    /// Read-locks, recovering from poisoning.
    fn rd(&self) -> RwLockReadGuard<'_, T>;
    /// Write-locks, recovering from poisoning.
    fn wr(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T: ?Sized> RwLockExt<T> for RwLock<T> {
    fn rd(&self) -> RwLockReadGuard<'_, T> {
        self.read().unwrap_or_else(|e| {
            self.clear_poison();
            e.into_inner()
        })
    }
    fn wr(&self) -> RwLockWriteGuard<'_, T> {
        self.write().unwrap_or_else(|e| {
            self.clear_poison();
            e.into_inner()
        })
    }
}

/// Runs `f`, turning a panic into an error message (the host keeps serving requests).
pub fn catch<T>(what: &str, f: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|p| {
        let msg = p
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| p.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".into());
        format!("{what}: internal error ({msg})")
    })
}

/// Bounds how many closures run at once; when a slot frees, the most recent waiter goes
/// first (HOST-16: while the map pans, the newest tile requests are the visible ones, and
/// requests the webview already gave up on are the oldest).
pub struct LifoGate {
    max: usize,
    state: Mutex<GateState>,
    free: Condvar,
}

#[derive(Default)]
struct GateState {
    busy: usize,
    next_ticket: u64,
    waiting: BTreeSet<u64>,
}

impl LifoGate {
    pub fn new(max: usize) -> Self {
        Self {
            max: max.max(1),
            state: Mutex::default(),
            free: Condvar::new(),
        }
    }

    /// Runs `f` once a slot is free (waiting newest-first).
    pub fn run<T>(&self, f: impl FnOnce() -> T) -> T {
        {
            let mut st = self.state.lck();
            let ticket = st.next_ticket;
            st.next_ticket += 1;
            st.waiting.insert(ticket);
            while st.busy >= self.max || st.waiting.last() != Some(&ticket) {
                st = self
                    .free
                    .wait(st)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            st.waiting.remove(&ticket);
            st.busy += 1;
            if st.busy < self.max && !st.waiting.is_empty() {
                self.free.notify_all();
            }
        }
        struct Release<'a>(&'a LifoGate);
        impl Drop for Release<'_> {
            fn drop(&mut self) {
                self.0.state.lck().busy -= 1;
                self.0.free.notify_all();
            }
        }
        let _release = Release(self);
        f()
    }

    /// Closures waiting for a slot.
    pub fn waiting(&self) -> usize {
        self.state.lck().waiting.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With every slot busy, later arrivals run before earlier ones.
    #[test]
    fn lifo_gate_serves_the_newest_waiter_first() {
        let gate = std::sync::Arc::new(LifoGate::new(1));
        let order = std::sync::Arc::new(Mutex::new(Vec::new()));
        let (hold_tx, hold_rx) = std::sync::mpsc::channel::<()>();
        let blocker = {
            let gate = gate.clone();
            std::thread::spawn(move || gate.run(|| hold_rx.recv().ok()))
        };
        while gate.state.lck().busy == 0 {
            std::thread::yield_now();
        }
        let mut waiters = Vec::new();
        for index in 0..4 {
            let (waiter_gate, order) = (gate.clone(), order.clone());
            waiters.push(std::thread::spawn(move || {
                waiter_gate.run(|| order.lck().push(index));
            }));
            while gate.waiting() < index + 1 {
                std::thread::yield_now();
            }
        }
        hold_tx.send(()).expect("blocker waits");
        blocker.join().expect("blocker");
        for w in waiters {
            w.join().expect("waiter");
        }
        assert_eq!(*order.lck(), vec![3, 2, 1, 0]);
    }

    #[test]
    fn lifo_gate_bounds_concurrency() {
        let gate = std::sync::Arc::new(LifoGate::new(2));
        let live = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let peak = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let (gate, live, peak) = (gate.clone(), live.clone(), peak.clone());
                std::thread::spawn(move || {
                    gate.run(|| {
                        use std::sync::atomic::Ordering::SeqCst;
                        let now = live.fetch_add(1, SeqCst) + 1;
                        peak.fetch_max(now, SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(5));
                        live.fetch_sub(1, SeqCst);
                    })
                })
            })
            .collect();
        for t in threads {
            t.join().expect("thread");
        }
        assert!(peak.load(std::sync::atomic::Ordering::SeqCst) <= 2);
    }

    #[test]
    fn recovers_poisoned_locks() {
        let m = std::sync::Arc::new(Mutex::new(1));
        let r = std::sync::Arc::new(RwLock::new(2));
        let (m2, r2) = (m.clone(), r.clone());
        let _ = std::thread::spawn(move || {
            let _a = m2.lock().unwrap();
            let _b = r2.write().unwrap();
            panic!("boom");
        })
        .join();
        assert!(m.is_poisoned() && r.is_poisoned());
        assert_eq!(*m.lck(), 1);
        assert_eq!(*r.rd(), 2);
        // Poison is cleared: plain `lock()` works again.
        assert!(m.lock().is_ok());
        assert!(r.write().is_ok());
        assert!(catch("x", || panic!("bad")).unwrap_err().contains("bad"));
    }
}
