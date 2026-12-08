# ADR-0005: Coverage thresholds after library reuse

- Status: locked
- Date: 2026-12-08

## Context

Decision #16 proposed domain ≥ 90 / client ≥ 80 / mcp ≥ 70 / config ≥ 80.
ADR-0001 moved the domain and HTTP implementation into `planner-client`, so
`domain` is now a re-export façade with no executable logic; measuring it here
would be meaningless. The local code that needs floors is config, audit, retry
and the MCP layer.

## Decision

Enforce per-module floors with `cargo llvm-cov`: `config ≥ 80`, `audit ≥ 80`,
`client/retry ≥ 80`, `mcp ≥ 70`. The façade modules are excluded. Coverage is a
merge gate in CI alongside fmt, clippy, tests, docs, OpenAPI drift, `cargo
audit` and `cargo deny`; `script/coverage-check.sh` parses the LCOV report.

## Consequences

- Decision #16 is locked with thresholds that match the actual code boundary.
- The library's own coverage floors continue to be enforced in its repository;
  this project does not re-measure vendored behavior.
- A new module with logic needs a threshold in the same PR.
