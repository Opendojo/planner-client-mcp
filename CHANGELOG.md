# Changelog

All notable changes to this project are documented here. Sections are newest
first, follow SemVer, and match `version` in `Cargo.toml`. Binding rules:
[AGENTS.md §14](AGENTS.md#14-changelog).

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
