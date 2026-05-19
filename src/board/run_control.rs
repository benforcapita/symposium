use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tokio_util::sync::CancellationToken;

/// Tracks cancellable agent runs so HTTP controls can stop live processes.
#[derive(Clone, Default)]
pub struct RunCancellationRegistry {
    tokens: Arc<Mutex<HashMap<String, CancellationToken>>>,
}

impl RunCancellationRegistry {
    /// Registers a run cancellation token for later lookup by run id.
    pub fn register(&self, run_id: impl Into<String>, token: CancellationToken) {
        if let Ok(mut tokens) = self.tokens.lock() {
            tokens.insert(run_id.into(), token);
        }
    }

    /// Cancels a live run if it is currently registered.
    pub fn cancel(&self, run_id: &str) -> bool {
        let token = self
            .tokens
            .lock()
            .ok()
            .and_then(|tokens| tokens.get(run_id).cloned());
        if let Some(token) = token {
            token.cancel();
            true
        } else {
            false
        }
    }

    /// Removes a run token after the run has completed.
    pub fn unregister(&self, run_id: &str) {
        if let Ok(mut tokens) = self.tokens.lock() {
            tokens.remove(run_id);
        }
    }

    /// Cancels all live runs in the given list by their run ids.
    pub fn cancel_runs(&self, run_ids: &[String]) {
        for run_id in run_ids {
            self.cancel(run_id);
        }
    }
}
