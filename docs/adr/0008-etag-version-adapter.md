# ADR-0008: Normalize the ETag-derived version in a transport adapter

- Status: locked
- Date: 2026-12-08

## Context

G4's real-server test exposed a contract mismatch: `planner-server` returns
`"v{n}"` in the `ETag` header but deliberately omits `version` from the
task's `attributes` (see `planner-server/src/api/jsonapi.rs::task_resource`).
`planner-client` 0.2.0 requires `attributes.version` when decoding a task, so
every real GET/POST/PATCH failed with `Decode("missing field version")`. The
mock upstream used by earlier groups included the field and hid the mismatch.
Changing the sibling library would violate the "adopt as-is" decision in
ADR-0001, but the upstream wire contract is authoritative.

## Decision

`src/client/version_transport.rs` wraps any `Transport` and, on a response
carrying an `ETag: "v{n}"` header, injects `n` into `data.attributes.version`
of the JSON body when that field is absent. This is a transport-level
normalization only: no validation, transition decision or business logic is
added. `main` builds the bundled `reqwest`/rustls transport with timeout and
optional CA certificate, wraps it in the adapter, and passes it to
`Client::new`.

The adapter's tests use a fake inner transport with real server-shaped JSON,
so the gap cannot regress silently.

## Consequences

- Task versions and ETags returned to the AI come from the server's header,
  which is the authoritative source; writes still echo the ETag verbatim.
- `ReqwestTransport::with_client` means this crate now names `reqwest`
  directly for CA and timeout configuration; it is the same rustls-only stack
  the library uses, not a second HTTP stack.
- If the upstream later adds `version` to attributes, the adapter becomes a
  no-op and can be removed in a reviewed change.
