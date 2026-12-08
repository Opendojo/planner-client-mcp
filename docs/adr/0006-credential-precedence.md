# ADR-0006: Credential precedence and non-secret identity

- Status: locked
- Date: 2026-12-08

## Context

The AI client may read environment variables and tool schemas, so a Bearer
key must never be passed as a tool argument, printed in an error, or recorded
in audit. Operators need a simple precedence rule that works with both secret
managers and local key files. OS keychain support was deferred in the decision
register (#7).

## Decision

`config::Credential::load` checks `PLANNER_API_KEY` first, then a key file named
by `PLANNER_KEY_FILE`. The file must be private (`0600` on Unix); a more
permissive mode is an error, not a warning. The value is trimmed, checked for
control characters, wrapped in a type whose `Debug` is `<redacted>`, and
handed only to the client builder in `main`. No tool layer ever receives it.

`PLANNER_KEY_LABEL` (default `local-agent`) is the only identity written to
audit; it must not look like a key (`planner_…`). OS keychain integration
remains deferred; adding it does not change the precedence above.

## Consequences

- Decision #7 is locked; the env form wins when both sources are configured,
  so operators can override a file during rotation without editing it.
- Key generation stays with `planner-server` (#15); this crate never invents
  or persists a credential.
- G3 tests sweep every observed channel (tool results, errors, logs, audit)
  for the synthetic key value.
