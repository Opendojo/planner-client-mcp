# ADR-0001: Reuse `planner-client` as the upstream client and domain core

- Status: locked
- Date: 2026-12-08

## Context

`planner-client-mcp` is a greenfield scaffold. The original G0/G1 plan called
for implementing a pure `domain` module (status graph, ETag grammar, task
mirrors, validation) and an upstream `client` module (JSON:API envelopes,
Bearer injection, transport, error mapping) from scratch. The sibling
repository `../planner-client-rust` already publishes exactly that surface as
the library crate `planner-client` (now v0.3.0): a tagged, AGPL-3.0-or-later,
edition-2024, Rust-1.100.1 crate with tests, CI, and a public `Transport`
seam. Duplicating it would create two sources of truth for security-sensitive
wire rules and delay the MCP work that is this project's actual purpose.

## Decision

Depend on `planner-client` with both a version and a path:

```toml
planner-client = { version = "0.3", path = "../planner-client-rust" }
```

`src/domain.rs` and `src/client.rs` become documentation-bearing façades that
re-export the library's pure `model` and typed client; no local copies of the
model, envelopes, auth, transport or ETag logic are written. The library keeps
its default `reqwest` + rustls transport feature. This project keeps sole
ownership of configuration, credential loading, audit, MCP tools and
annotations, scope gating, untrusted-content framing, stable tool-error
mapping, retry policy and OpenAPI drift checking. CA trust is configured
through the library's `ClientBuilder::ca_file`; TLS verification is never
disabled. When the crate is published, the path component may be dropped
without changing any code.

No change to the sibling crate was required by this decision. The maintainer
subsequently released 0.2.0 (CA-file support, typed error predicates) and 0.3.0
(generic filters and multi-key sorting); this crate keeps its version
requirement in step. The 0.3 query grammar is additive — the legacy
`status`/`assignee`/`sort` aliases used by our tools remain supported.

## Consequences

- G0/G1 shrink from building the HTTP stack and domain core to integrating a
  reviewed dependency; effort moves to the MCP and security layers.
- A local checkout of `../planner-client-rust` is required until publication;
  CI and release docs must state this, and `Cargo.lock` pins the exact graph.
- The library owns wire fidelity. Contract changes land there first; this
  crate updates its dependency and drift check in the same change.
- The library still does not retry implicitly: `Error::is_retryable` and
  `Error::retry_after` give the policy data, while this crate owns sleep,
  bounds and audit. Its predicates cover every 5xx and transient transport
  failure (`is_upstream_unavailable`) and certificate failures (`is_tls_error`),
  so MCP must not match on status strings or disable verification.
- Remaining library gaps stay visible: the response `ETag` header is ignored in
  favour of `attributes.version`, and `Error::Api`'s `Display` contains raw
  problem detail. The MCP error/framing layers must never surface raw library
  text; a 409 hint must come from a fresh task, not the error body.
- The published crate is pre-1.0; version bumps are reviewed at each group.
