# ADR-0011: One MCP module per transport, enum dispatch at the root

- Status: locked
- Date: 2026-12-08

## Context

The composition root currently calls `rmcp::transport::stdio()` directly and
then waits for the service. Adding HTTP would put two transport lifecycles in
`main.rs` if we simply added another branch there: stdio waits for stdin EOF,
while HTTP binds a listener and owns session state until cancellation.
AGENTS.md §6 requires `main` to remain a composition root with no logic.

## Decision

Add three modules under `mcp`:

- `src/mcp/stdio.rs` — wraps `rmcp::transport::stdio()` and `waiting()`.
- `src/mcp/http.rs` — builds `StreamableHttpService` from a `Server<T>`
  factory, mounts it on an axum router at `/mcp`, binds `TcpListener`, and
  serves until shutdown. `Server<T>` is already `Clone`, so session creation
  can clone the same state.
- `src/mcp/transport.rs` — `TransportConfig { Stdio, Http { … } }` plus one
  `serve(server, config) -> Result<(), ServeError>` dispatcher.

No shared `Transport` trait is introduced: the two lifecycles differ and an
abstraction would hide real shutdown/session semantics. Configuration values
(`PLANNER_MCP_TRANSPORT`, `PLANNER_MCP_ADDR`, allowed hosts/origins) are parsed
and validated in the `config` leaf; `mcp::transport` receives only the derived
enum. MCP errors gain one `ServeError` enum with `stdio`/`http` variants,
replacing `StartupError::Mcp(String)`.

## Consequences

- `main.rs` ends with a single `mcp::transport::serve(server, config)` call.
- The existing `tests/mcp_tools.rs` continues to exercise stdio; HTTP gets a
  dedicated `tests/mcp_http.rs` with the same tool/framing/scope assertions.
- Documentation (AGENTS.md §3 map, §6) and TASKS.md G7 list these modules
  before implementation.
