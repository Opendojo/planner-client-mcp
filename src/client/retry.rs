//! Bounded, caller-owned retry policy (ADR-0002).
//!
//! `planner-client` classifies failures but never retries. This module adds
//! at most two repeats for transient errors only, reusing the exact same
//! arguments and ETag on every attempt.

use std::future::Future;

use super::Error;

const MAX_RETRIES: u8 = 2;

/// Number of additional attempts allowed for a transient failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetryPolicy {
    max_retries: u8,
}

impl RetryPolicy {
    /// Build a policy, clamping the bound to two retries.
    pub const fn new(max_retries: u8) -> Self {
        Self {
            max_retries: if max_retries > MAX_RETRIES {
                MAX_RETRIES
            } else {
                max_retries
            },
        }
    }

    /// Effective number of additional attempts.
    pub const fn max_retries(self) -> u8 {
        self.max_retries
    }

    /// Run the operation, repeating only retryable failures.
    ///
    /// `409`, `412`, TLS failures, validation errors and exhausted retries are
    /// returned as-is; the caller decides how to present them to the AI.
    pub async fn run<F, Fut, T>(&self, mut operation: F) -> Result<T, Box<Error>>
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = Result<T, Error>>,
    {
        let mut used = 0;
        loop {
            match operation().await {
                Ok(value) => return Ok(value),
                Err(error) if used < self.max_retries && error.is_retryable() => {
                    used += 1;
                    if let Some(delay) = error.retry_after() {
                        tokio::time::sleep(delay).await;
                    }
                }
                Err(error) => return Err(Box::new(error)),
            }
        }
    }
}
