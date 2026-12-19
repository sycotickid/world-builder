//! Poison-tolerant locking (HOST-05).
//!
//! A panic while a `std` lock is held poisons it, and every later `.lock().expect(..)`
//! panics too: one bad request used to disable tiles, the detail solver or a whole project
//! for the rest of the session. The host's shared state stays usable after a panic (caches
//! are rebuilt on demand, registries hold `Arc`s), so these helpers take the guard anyway
//! and clear the poison flag, so code that still uses `expect` keeps working as well.

use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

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

#[cfg(test)]
mod tests {
    use super::*;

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
