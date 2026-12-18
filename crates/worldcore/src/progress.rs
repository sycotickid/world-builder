//! Progress reporting and cooperative cancellation for long-running stages.

use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cancelled")
    }
}
impl std::error::Error for Cancelled {}

pub type StageResult<T> = Result<T, Cancelled>;

/// Passed into every stage. `report(stage, fraction)` streams progress; `check()` returns
/// `Err(Cancelled)` once the host has requested cancellation.
pub struct Ctx<'a> {
    report: &'a (dyn Fn(&str, f64) + Sync),
    cancel: &'a AtomicBool,
}

static NEVER: AtomicBool = AtomicBool::new(false);
fn silent(_: &str, _: f64) {}

impl<'a> Ctx<'a> {
    pub fn new(report: &'a (dyn Fn(&str, f64) + Sync), cancel: &'a AtomicBool) -> Self {
        Self { report, cancel }
    }
    /// A context that never reports and is never cancelled (tests, quick previews).
    pub fn silent() -> Ctx<'static> {
        Ctx {
            report: &silent,
            cancel: &NEVER,
        }
    }
    pub fn report(&self, stage: &str, fraction: f64) {
        (self.report)(stage, fraction.clamp(0.0, 1.0));
    }
    pub fn check(&self) -> StageResult<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }
}
