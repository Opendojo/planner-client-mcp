# ADR-0002: Bounded caller-owned retry policy

- Status: locked
- Date: 2026-12-08

## Context

`planner-server` limits each key to 50 requests per second with a burst of
100 and answers `429` with `Retry-After`. `planner-client` classifies errors
(`is_retryable`, `retry_after`, `is_upstream_unavailable`, `is_tls_error`) but
deliberately never retries: a generic client cannot know whether repeating a
call is safe for the application. In particular `409` (illegal transition) and
`412` (stale ETag) are *not* safe to retry — the caller must change arguments
or re-fetch, and blindly refreshing an ETag could clobber a concurrent edit.
A TLS failure is a configuration problem, not a transient upstream outage.

## Decision

`src/client/retry.rs` owns a `RetryPolicy` with `max_retries` clamped to two.
Its `run` method repeats the same operation at most that many extra times, and
only when `Error::is_retryable()` is true. Between attempts it sleeps
`Error::retry_after()` when the server supplied it; no delay is invented when
the header is absent. The operation is a closure so every retry reuses the
identical arguments and ETag. TLS, `409`, `412`, validation and local schema
failures return immediately, as does exhaustion after two retries.

`tokio` is added as a direct dependency with `time`, `macros` and `rt`:
`time` provides the non-blocking `sleep`, while `macros`/`rt` support the
deterministic async tests. It replaces no existing dependency; the runtime is
already transitively present through the library's `reqwest` feature, and no
second HTTP stack is introduced.

## Consequences

- Decision #12 is locked; retries are bounded and observable, never loops.
- All 5xx and transient transport failures are retryable; certificate failures
  stay distinct and are never met with a suggestion to disable verification.
- The retry sleep is caller-side, so the library remains transport-agnostic;
  G4's e2e test verifies the `429` + `Retry-After` path against a real server.
- The MCP tool layer (G2) calls through `RetryPolicy` and still maps the final
  error to a safe tool error; raw driver text never reaches the AI.
