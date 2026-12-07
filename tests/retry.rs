use std::future::Ready;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use planner_client_mcp::client::retry::RetryPolicy;
use planner_client_mcp::client::{Error, ErrorKind, Problem, TransportError, TransportErrorKind};

fn rate_limited(seconds: u64) -> Error {
    Error::Api {
        status: 429,
        kind: ErrorKind::TooManyRequests,
        problem: Problem {
            status: 429,
            retry_after_secs: Some(seconds),
            ..Problem::default()
        },
    }
}

fn conflict() -> Error {
    Error::Api {
        status: 409,
        kind: ErrorKind::Conflict,
        problem: Problem {
            status: 409,
            ..Problem::default()
        },
    }
}

fn stale_etag() -> Error {
    Error::Api {
        status: 412,
        kind: ErrorKind::PreconditionFailed,
        problem: Problem {
            status: 412,
            ..Problem::default()
        },
    }
}

fn tls() -> Error {
    Error::Transport(TransportError::with_kind(
        TransportErrorKind::Tls,
        "invalid certificate",
    ))
}

#[tokio::test]
async fn retries_transient_failures_then_succeeds() {
    let calls = Arc::new(AtomicU8::new(0));
    let counter = Arc::clone(&calls);
    let policy = RetryPolicy::new(2);

    let result: Result<&str, Box<Error>> = policy
        .run(move || {
            let attempt = counter.fetch_add(1, Ordering::SeqCst);
            std::future::ready(if attempt < 2 {
                Err(rate_limited(0))
            } else {
                Ok("ok")
            })
        })
        .await;

    assert!(matches!(result, Ok("ok")));
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn exhaustion_returns_the_last_error() {
    let calls = Arc::new(AtomicU8::new(0));
    let counter = Arc::clone(&calls);
    let result: Result<(), Box<Error>> = RetryPolicy::new(2)
        .run(move || {
            counter.fetch_add(1, Ordering::SeqCst);
            std::future::ready(Err(rate_limited(0)))
        })
        .await;

    assert_eq!(
        result.expect_err("exhausted").kind(),
        Some(ErrorKind::TooManyRequests)
    );
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn conflicts_stale_etags_and_tls_are_never_retried() {
    for kind in 0..3 {
        let calls = Arc::new(AtomicU8::new(0));
        let counter = Arc::clone(&calls);
        let result: Result<(), Box<Error>> = RetryPolicy::new(2)
            .run(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                let error = match kind {
                    0 => conflict(),
                    1 => stale_etag(),
                    _ => tls(),
                };
                std::future::ready(Err(error))
            })
            .await;

        assert!(result.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn honors_retry_after_before_the_next_attempt() {
    let started = Instant::now();
    let mut first = true;
    let result: Result<(), Box<Error>> = RetryPolicy::new(1)
        .run(move || {
            let delay = if first {
                first = false;
                1
            } else {
                0
            };
            let outcome = if delay == 1 {
                Err(rate_limited(1))
            } else {
                Ok(())
            };
            let future: Ready<Result<(), Error>> = std::future::ready(outcome);
            future
        })
        .await;

    assert!(result.is_ok());
    assert!(started.elapsed() >= Duration::from_secs(1));
}

#[test]
fn retry_count_is_clamped_to_two() {
    assert_eq!(RetryPolicy::new(9).max_retries(), 2);
    assert_eq!(RetryPolicy::new(0).max_retries(), 0);
}
