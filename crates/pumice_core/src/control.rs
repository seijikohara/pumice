//! The cancellation of long functions.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Cancels a function that runs in another thread. All copies are the same
/// control.
#[derive(Clone, Debug, Default)]
pub struct Control {
    is_canceled: Arc<AtomicBool>,
}

impl Control {
    /// Ends the function as soon as possible.
    pub fn cancel(&self) {
        self.is_canceled.store(true, Ordering::Relaxed);
    }

    /// Returns whether [`Self::cancel`] was called.
    pub fn is_canceled(&self) -> bool {
        self.is_canceled.load(Ordering::Relaxed)
    }
}
