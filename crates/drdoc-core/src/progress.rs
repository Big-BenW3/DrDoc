//! Progress reporting and cooperative cancellation (FR-4.2).
//!
//! Operations check the [`CancellationToken`] between pages and images and
//! report progress through a [`ProgressSink`] so the CLI and desktop UI can
//! show per-file progress and offer a working Cancel button.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{DrDocError, Result};

/// Receiver for progress callbacks. Implementations must be cheap and
/// non-blocking; they run on the worker thread.
pub trait ProgressSink: Send + Sync {
    /// `done` units (pages/images processed) out of `total`.
    fn on_progress(&self, done: u64, total: u64, message: &str);
}

/// A [`ProgressSink`] that discards all events.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopProgress;

impl ProgressSink for NoopProgress {
    fn on_progress(&self, _done: u64, _total: u64, _message: &str) {}
}

/// A [`ProgressSink`] forwarding to a closure (handy for tests and the CLI).
pub struct FnProgress<F: Fn(u64, u64, &str) + Send + Sync> {
    f: F,
}

impl<F: Fn(u64, u64, &str) + Send + Sync> FnProgress<F> {
    /// Create a sink from a closure.
    pub fn new(f: F) -> Self {
        Self { f }
    }
}

impl<F: Fn(u64, u64, &str) + Send + Sync> ProgressSink for FnProgress<F> {
    fn on_progress(&self, done: u64, total: u64, message: &str) {
        (self.f)(done, total, message)
    }
}

/// Shared cancellation flag. Clone it into worker closures; calling
/// [`CancellationToken::cancel`] from any clone stops cooperative checks.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    /// Create a fresh, un-cancelled token.
    pub fn new() -> Self {
        Self::default()
    }

    /// Request cancellation.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// Whether cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Return `Err(DrDocError::Cancelled)` if cancellation was requested.
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(DrDocError::Cancelled)
        } else {
            Ok(())
        }
    }
}
