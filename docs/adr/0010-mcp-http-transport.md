# ADR-0010: Opt-in loopback MCP Streamable HTTP transport

- Status: locked
- Date: 2026-12-08

## Context

Decision #17 deferred an HTTP/SSE transport and v1 shipped stdio-only. That
still serves local AI clients spawned from the same machine, but containerized
or centrally managed clients often cannot spawn a process and need an HTTP
endpoint. `rmcp` 3.12.1 already implements Streamable HTTP (with SSE fallback
and session support) behind `transport-streamable-http-server`; the bridge's
`Server<T>` is a plain `ServerHandler`, so tools, annotations, scope gating,
framing, error mapping, retry and audit are transport-independent.

An HTTP listener is a wider attack surface than stdio. It must not become a
general-purpose network service: no authentication is added in this step, and
the control plane is intended for one local client.

## Decision

Add an opt-in HTTP transport selected by `PLANNER_MCP_TRANSPORT=http`;
`stdio` remains the default, so existing AI-client registrations do not
change. `PLANNER_MCP_ADDR` defaults to `127.0.0.1:8081`; binding to a
non-loopback address is a configuration error. The router is mounted at
`/mcp` using `rmcp`'s `StreamableHttpService` on an axum `Router`.

`StreamableHttpServerConfig` keeps its default loopback-only `allowed_hosts`
(DNS-rebinding protection) and sets an explicit `allowed_origins` allowlist;
requests carrying other origins are rejected. No TLS option is added: HTTP is
plaintext only to loopback, consistent with the upstream dev rule. The
credential, key file, audit writer and redaction writer are unchanged; the
same tool errors and framed results cross either transport.

Transport selection is represented by a single enum dispatched from the
composition root (ADR-0011). This is a v1.1 feature released as `0.3.0`.

## Consequences

- Decision #17 is locked as "opt-in loopback HTTP, stdio default"; no open
  ports unless the operator explicitly opts in.
- §11 review applies to the new transport: host/origin validation, no key in
  HTTP headers or logs, request-size limits from `rmcp`, and loopback-only
  bind. `openWorldHint: false` stays accurate.
- Sessions are in-process only; multi-instance recovery is out of scope (#19).
- Docker needs no image change: `EXPOSE` is advisory, so `-p 8081:8081` plus
  `PLANNER_MCP_TRANSPORT=http` is enough; README gains the example.
- G7 adds an HTTP client test suite; stdio tests remain unchanged.
