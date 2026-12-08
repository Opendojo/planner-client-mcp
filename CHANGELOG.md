# Changelog

All notable changes to this project are documented here. Sections are newest
first, follow SemVer, and match `version` in `Cargo.toml`. Binding rules:
[AGENTS.md §14](AGENTS.md#14-changelog).

## Release [0.3.1] - 2026-12-08

### [0.3.1] 2026-12-08 — Track planner-client and planner-server 0.3.0

- Raised the `planner-client` requirement to `0.3` and pinned both sibling
  checkouts (client and server) to tag `v0.3.0` in CI.
- Refreshed the vendored OpenAPI artifact from the server 0.3.0 contract; its
  new `filter[...]` parameters are additive and the legacy aliases used by the
  MCP tools remain valid.
- Updated the ADRs and AGENTS.md guardrails to keep the pins, vendored spec and
  client version moving together.

## Release [0.3.0] - 2026-12-08

### [0.3.0] 2026-12-08 — Opt-in loopback HTTP MCP transport

- Added `PLANNER_MCP_TRANSPORT` (`stdio` default, `http` opt-in),
  `PLANNER_MCP_ADDR` (loopback only) and loopback host/origin allowlists;
  non-loopback binds are rejected (ADR-0010).
- Added `src/mcp/stdio.rs`, `src/mcp/http.rs` and `src/mcp/transport.rs`;
  `main` now calls one `serve` dispatcher and holds no transport logic
  (ADR-0011).
- Serves Streamable HTTP at `/mcp` with explicit origin validation; tools,
  annotations, framing, scope gating, errors, retry and audit are unchanged.
- Added HTTP transport tests, a real-server HTTP e2e case, README config and
  client registration examples, and a Docker port-mapping note.

## Release [0.2.0] - 2026-12-08

### [0.2.0] 2026-12-08 — Container packaging for stdio AI clients

- Added a multi-stage Dockerfile built from the parent context so the
  `planner-client` path dependency is available; no port, daemon or credential
  is baked into the image (ADR-0009).
- Added `script/docker-build.sh` and `script/docker-smoke.sh`, both working
  with Docker and rootless Podman (SELinux `:z` mounts documented).
- Added a path-gated Docker CI job and a README section showing one-command
  builds and AI-client registration with `podman run -i`.
- Verified a real Podman image: `initialize`, `tools/list` and a tool call work
  over stdio with a read-only mounted key and a writable audit directory.

## Release [0.1.0] - 2026-12-08

### [0.1.0] 2026-12-08 — First public release of the local MCP bridge

- Promoted the 0.0.1 development line to the first public release: six thin
  stdio tools over the typed `planner-client` library.
- Shipped structural scope gating, annotated and strictly typed tool schemas,
  safe untrusted-content framing and stable `isError` tool errors.
- Shipped bounded retries, CA-file trust, redacted audit and logs, and the
  real-server e2e walkthrough including 409/412/429 paths.
- Added CI gates for fmt, clippy, tests, docs, OpenAPI drift, coverage floors,
  dependency audit/policy and the security suites (ADR-0005).
- Documented per-client key rotation; no insecure TLS option exists.

## Release [0.0.1] - 2026-12-08

### [0.0.1] 2026-12-08 — Foundation with the planner-client library

- Adopted the sibling `planner-client` crate as the typed upstream client and
  pure task model instead of duplicating domain and HTTP layers (ADR-0001).
- Added `domain.rs` and `client.rs` façades; no local wire, auth or transport
  code (ADR-0001).
- Added typed environment configuration with loopback-plaintext and userinfo
  checks, scope, timeout, retry bound and non-secret key label.
- Added credential loading with env precedence, `0600` key-file enforcement
  and redacted `Debug`.
- Added the append-only redacted JSONL audit writer with private file mode.
- Added the `main` composition root with `--version` and key-presence `doctor`,
  injecting the upstream client into MCP state; stdio tools arrive in G2.
- Added the local CI mirror, config templates and the session integrity
  snapshot script.
- Raised the `planner-client` requirement to 0.2 for CA trust and typed error
  predicates (`is_retryable`, `retry_after`, `is_upstream_unavailable`,
  `is_tls_error`) (ADR-0001).
- Wired `PLANNER_CA_FILE` through `ClientBuilder::ca_file`; TLS verification
  stays on and the crate never exposes an insecure option.
- Added a fake-transport contract suite for the exact vendor media type, Bearer
  shape, JSON:API envelopes, `If-Match`, ETag derivation and problem details.
- Added `RetryPolicy`: at most two retries, honoring `Retry-After`, with no
  retry on 409/412/TLS (ADR-0002).
- Vendored `openapi/planner.openapi.yaml` from `planner-server` with a drift
  test.
- Added the stdio MCP server on `rmcp` 3.12.1 (MCP spec 2026-07-28; legacy
  2025-11-25 handshake) with six thin tools, annotations and typed schemas
  (ADR-0003, ADR-0004).
- Gated tools structurally: a `read` scope removes write tools from
  `tools/list` and rejects their calls; `etag` is required on update/delete.
- Added untrusted-content framing and stable `isError` tool errors; raw task
  text and upstream detail never reach tool descriptions or prompts.
- Added real-stdio tool tests with a mock upstream, including scope gating,
  annotations, injected text framing and audit redaction.
- Added a redacting log writer that strips key tokens, hashes/peppers and URL
  userinfo before any log line is emitted (§11).
- Added `tests/security.rs`: secret sweeps over schemas, errors, logs and
  audit, plus prompt-injection framing fixtures and TLS/URL guards.
- Made a failed audit append fail the tool call and verified it over stdio.
- `doctor` now checks configuration, key presence and upstream `/readyz`
  without echoing the credential.
- Added opt-in e2e tests that spawn a real planner-server with a synthetic key
  and drive a real stdio MCP session: create → get → patch → delete, plus
  409, 412 and 429 with `Retry-After`.
- Added an ETag version transport adapter: the real server omits
  `attributes.version`, so it is reconstructed from the authoritative `ETag`
  header before decoding (ADR-0008).
