# ADR-0003: Pin the MCP SDK and spec version

- Status: locked
- Date: 2026-12-08

## Context

Decision #5 left the MCP SDK open and #20 required a date-stamped spec version.
The server is stdio-only, must expose typed tool schemas and annotations, and
runs on Rust 1.100.1. Hand-writing JSON-RPC framing would mean a custom
transport, contrary to the rule that v1 uses the SDK's framing.

## Decision

Use the official Rust SDK `rmcp`, pinned exactly at **3.12.1** (MSRV 1.88,
edition 2024). The runtime dependency disables default features and enables
`base64`, `macros`, `server` and `transport-io`; the dev dependency adds
`client` and `transport-child-process` so tests drive the real binary over its
stdio transport. `schemars` derives tool argument schemas; `tokio` gains
`rt-multi-thread` and `process` for `#[tokio::main]` and child-process tests.

The implemented spec is **MCP 2026-07-28** (`ProtocolVersion::LATEST`). The SDK
still performs the legacy `initialize` handshake for compatibility and names
`2025-11-25` in that reply; tools and schemas use the current spec. Both
versions are recorded in the changelog.

## Consequences

- No custom JSON-RPC framing in this crate; the SDK owns stdio messages.
- Protocol-level errors (`Err(ErrorData)`) are reserved for routing failures;
  actionable tool failures use `CallToolResult::error` so clients see
  `isError: true` with our safe hint (§9).
- Exact pin means upgrades are reviewed explicitly, including spec-version and
  advisory changes.
