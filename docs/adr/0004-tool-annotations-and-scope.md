# ADR-0004: Tool annotations and scope gating

- Status: locked
- Date: 2026-12-08

## Context

MCP clients use tool annotations to decide whether to ask before calling a
tool. The §7 contract fixes the annotations, and §10 requires `PLANNER_SCOPE=read`
to hide write tools entirely rather than rejecting them at call time.

## Decision

Every tool sets `openWorldHint: false` (one local planner instance). `list`,
`get` and `health` set `readOnlyHint: true`; `get`, `delete` and `health` set
`idempotentHint: true`; only `delete` sets `destructiveHint: true`. Input types
derive `schemars::JsonSchema` with `#[serde(deny_unknown_fields)]`, which makes
each generated schema carry `additionalProperties: false`.

Scope gating is structural: `main` builds one of two servers. With `read`, the
write tools are removed from the `ToolRouter` with `with_disabled`, so
`tools/list` omits them and `tools/call` cannot route to them. `write` implies
`read` and registers all six tools. `etag` remains a required argument on
update and delete, checked by the SDK schema before any network call.

## Consequences

- Decisions #8 and #14 are locked; a read-scoped key never sees write tools.
- Annotation assertions live in `tests/mcp_tools.rs` alongside scope gating,
  so a schema/annotation drift fails the same gate.
- Tool descriptions are static literals; untrusted task text never enters
  them.
