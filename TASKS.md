# Tasks

Implementation checklist for `planner-client-mcp`. **This file is the single
source of truth for implementation status**: AGENTS.md states the direction and
rules; README.md is the operator guide; ARCHITECTURE.md is the mental model.
Every step below carries a `[ ]` / `[x]` marker; do not restate progress in the
other three documents. All boxes start unchecked — this is a proposal until G0
begins.

**Working protocol**

- **Checkpoints (⏸)**: after each group the agent **asks the maintainer to
  continue** before starting the next group — it never jumps across groups on
  its own (keeps the work reviewable).
- TDD per AGENTS.md §12: failing test first, then minimal code, same PR.
- **Session hygiene:** at session start run `./script/files-checksum.sh` and
  keep the output as a baseline; at session end re-run and diff (AGENTS.md §5,
  "Working-tree sanity check").
- Every group ends with: gates green (`fmt --check` · `clippy -D warnings` ·
  `test` · `cargo doc`), a `CHANGELOG.md` dated release section (AGENTS.md
  §14), and this file updated.
- Open decisions (AGENTS.md §16) are consulted **at the group that needs
  them**, at the preceding ⏸ checkpoint. Dependencies to install/check at G0:
  a running `planner-server` (binary or Docker) and a synthetic read/write key
  for e2e — never a real operator key in tests.

## Decisions locked at the outset

Confirmed with the maintainer before drafting these docs (do not reopen
without an ADR):

- Language/runtime: **Rust**, edition 2024, toolchain `1.100.1` (§16#2).
- Transport: **stdio only** in v1; no open ports (§16#3).
- Tool surface: **six thin per-operation tools** — `planner_list_tasks`,
  `planner_get_task`, `planner_create_task`, `planner_update_task`,
  `planner_delete_task`, `planner_health` (§16#4). Resources/prompts deferred.

Also locked at G0: license (#1) and reuse of the sibling `planner-client`
library (#21, ADR-0001) — the latter settles decision #6: the HTTP stack is the
library's `reqwest` 0.13 + rustls, so no second stack is chosen here. Still
open at G0: MCP SDK crate (#5), default scope gating (#8), tool annotations
(#14), coverage thresholds (#16), MCP spec version (#20).

## G0 — Foundation: dependency, façades, leaves

Needs decisions: **#1, #5, #8, #14, #16, #20**. #6 is settled by ADR-0001:
the upstream client is the `planner-client` library, not a local module tree.

- [x] `ARCHITECTURE.md`, `README.md`, `AGENTS.md`, `TASKS.md` updated for
      ADR-0001; ADR filed before code (license and library reuse locked)
- [x] `Cargo.toml`: single package, lib + bin, edition 2024, metadata,
      `planner-client = { version = "0.2", path = "../planner-client-rust" }`
      with §13/ADR-0001 justification; `Cargo.lock` updated with the graph
- [x] `rust-toolchain.toml`: channel `1.100.1` (match `planner-server`)
- [x] `.gitignore`: add `/data` and `/config/*.local.*`
- [x] `src/lib.rs` crate docs + façade module tree; `src/domain.rs` re-exports
      the library's pure `model`; `src/client.rs` re-exports its typed client
- [x] `src/main.rs` composition root: `--version`, `doctor` (config/key
      presence only), builds the upstream client (including `PLANNER_CA_FILE`
      via `ClientBuilder::ca_file`) and injects it into MCP state; no business
      logic
- [x] `src/mcp.rs` state holder only — stdio tools arrive in G2
- [x] `src/config.rs` + `config/{env,credentials}.rs` — typed env parsing,
      credential precedence, `0600` file, key label; config is a leaf
- [x] `src/audit.rs` — leaf: redacted append-only JSONL, mode `0600`
- [x] `config/client.example.env` + `config/mcp.example.json` — placeholders
      only, no secrets
- [x] `script/files-checksum.sh` + `script/ci-local.sh`
- [x] gates green; `CHANGELOG.md` versioned dated entry (`[0.0.1]`)
- ⏸ checkpoint: review G0 wiring, then proceed to G1 (library contract tests
      and the gaps listed in ADR-0001: retry, CA file, 5xx/tool-error mapping).

**G0 exit criterion:** library client is constructed in `main` and injected
into MCP state; pure `domain` remains I/O-free (inherited from the library);
`config` and `audit` are leaves; no MCP tools or local HTTP code yet.

## G1 — Upstream contract verification and retry

Decision #12 was locked before code by ADR-0002. The wire implementation is
the `planner-client` library (ADR-0001), so this group verifies it from this
crate rather than duplicating `jsonapi`/`auth`/`http`/`error` modules.

- [x] RED `tests/upstream_contract.rs`: drive the façade `Client` with a fake
      `Transport` and assert exact vendor media type, `Accept`, Bearer shape,
      literal `page[number]`/`page[size]` keys, create/patch envelopes,
      id-matches-path, `If-Match`, ETag derivation and numeric problem-detail /
      `Retry-After` parsing
- [x] `src/client/retry.rs` — `RetryPolicy`: max 2, only `is_retryable()`,
      sleeps `retry_after()`, never retries 409/412/TLS (ADR-0002)
- [x] vendored `openapi/planner.openapi.yaml` copied from `planner-server`;
      drift test against the sibling artifact
- [x] no local `jsonapi`/`auth`/`http`/`error` modules; stable tool-error
      mapping and annotations (#14) move to G2
- [x] gates green; `CHANGELOG.md` entry; TASKS.md updated
- ⏸ checkpoint: G1 review before G2.

**G1 exit criterion:** fake-transport contract suite green; retries bounded
and tested; vendored spec matches upstream; no secret in any error message.

## G2 — MCP layer: tools over stdio

- [x] RED `tests/mcp_tools.rs` — drive `initialize` / `tools/list` /
      `tools/call` over real stdio pipes against the mock upstream
- [x] `src/mcp/server.rs` — `rmcp` 3.12.1 stdio server, tool registry,
      annotations, `openWorldHint: false`
- [x] `src/mcp/handlers/tasks.rs` — the five task tools, with `etag` required
      on update/delete and scope gating (`read` → write tools removed from the
      router)
- [x] `src/mcp/handlers/health.rs` — `planner_health`
- [x] `src/mcp/content.rs` — untrusted task text framed as quoted data;
      control/tag-like sequences escaped; never in tool descriptions/prompts
- [x] `src/mcp/error.rs` — stable tool errors with `isError: true`; no raw
      upstream bodies/headers
- [x] tool tests assert `isError`, annotations, missing `etag` rejection,
      `read`-scope gating, and data framing of injected task text
- [x] gates green; `CHANGELOG.md` entry; TASKS.md updated
- ⏸ checkpoint: credential precedence locked by ADR-0006; proceed to G3.

**G2 exit criterion:** `tools/list` shows exactly the tools allowed by scope;
every result is framed; every failure is a safe tool error.

## G3 — Security hardening

Needs decision: **#13** (local audit format).

- [x] `tracing` redaction writer: strips `planner_…`, `sha256=` / `pepper=`,
      URLs with userinfo; verified by redaction tests
- [x] `src/audit.rs` implementation: `{label, tool, outcome, status, duration}`,
      mode `0600`, append-only, no description/reason text; failed append
      fails the tool call (tool test added)
- [x] TLS verification enforced; `PLANNER_CA_FILE` wired via
      `ClientBuilder::ca_file`; config rejects non-loopback plaintext and URL
      userinfo; no insecure flag
- [x] `planner-client-mcp doctor`: config, key presence (never value), `/readyz`
- [x] `tests/security.rs`: (a) secret-leak sweeps across schemas/results/
      errors/logs/audit, (b) prompt-injection fixtures prove task text cannot
      alter tool behavior, (c) redaction tests
- [x] `PLANNER_SCOPE=write` path uses a distinct test key; `write` implies read
- [x] gates green; `CHANGELOG.md` entry; TASKS.md updated
- ⏸ checkpoint: final scope check before G4.

**G3 exit criterion:** §11 checklist passes for all six tools; no secret can
leave the process through any observed channel.

## G4 — Integration & e2e

- [x] `tests/e2e.rs`: spawn a real `planner-server` on a loopback port with a
      synthetic key, then drive a real stdio MCP session
- [x] Walkthrough covered: list → get (capture `etag`) → create → patch →
      delete; assert ETag/`If-Match`, `409` illegal transition, `412` stale
      ETag, `429` + `Retry-After` with a low-limit test config
- [x] Assert no key material in stdout/stderr/audit during e2e
- [x] Real server exposed the missing `attributes.version`; added the
      transport adapter from ADR-0008 and a regression test
- [x] README quickstart and tool table verified against the real behavior
- [x] gates green; `CHANGELOG.md` entry; TASKS.md updated
- ⏸ checkpoint: release readiness before G5.

## G5 — Release readiness

- [x] GitHub Actions: fmt, clippy, tests, `cargo doc`, OpenAPI drift,
      `cargo audit` + `cargo deny`, coverage thresholds (#16),
      secret-leak/injection tests, plus a separate real-server e2e job
- [x] Coverage enforced with `cargo llvm-cov`: config 80 / audit 80 /
      client.retry 80 / mcp 70 (ADR-0005)
- [x] Docs warning-free; doc examples compile; ARCHITECTURE diagrams match code
- [x] Release `0.1.0` (dated `## Release [0.1.0] - YYYY-MM-DD`, bump
      `Cargo.toml`, annotated tag `v0.1.0` — §14 ceremony)
- [x] Final audit of README credentials section: no real keys, no insecure TLS
      guidance, key rotation instructions (generate new → deploy → revoke old)

## G6 — Container packaging (proposed next step, not a v1 gate)

A `Dockerfile` is worthwhile now: it lets containerized AI clients spawn the
bridge with `docker run -i`, and it mirrors the sibling server's packaging.
It must stay stdio-only — no `EXPOSE`, no daemon, no baked credential. The
build context has to include the sibling `planner-client-rust` checkout
because of the path dependency (AGENTS.md §17).

- [x] RED `script/docker-smoke.sh`: image answers `--version`, accepts a
      synthetic key through env/file, and contains no key material in layers
- [x] `Dockerfile`: `rust:1.100.1-bookworm` builder with sibling source in
      context, `cargo build --release --locked`; `debian:bookworm-slim`
      runtime, non-root user, bridge as `ENTRYPOINT`, no `EXPOSE`
- [x] `.dockerignore`: exclude `target/`, `data/`, `config/*.local.*`, `.git/`
- [x] README "Docker / Podman" section: Docker and Podman `run -i` examples,
      SELinux `:z` note and AI-client registration; bare binary remains the
      primary install
- [x] `script/docker-build.sh` helper and optional path-gated `docker.yml` CI
      job; publishing to GHCR remains opt-in
- [x] gates green; `CHANGELOG.md` entry; TASKS.md updated
- ⏸ checkpoint: confirm demand before publishing an image to GHCR.

**G6 exit criterion:** smoke test passes; stdio verified under `podman run -i`
with a mounted key and writable audit dir; no ports, no daemon, no secret in
the image. Decision #23 locked by ADR-0009.

## G7 — Opt-in MCP Streamable HTTP transport (planned)

Decisions #17 and #25 are locked by ADR-0010 and ADR-0011. The tool handlers,
retry, framing, tool-error mapping and audit are transport-independent and
MUST NOT be duplicated or changed here; only configuration, the composition
root and per-transport modules change.

**⏸ REVIEW GATE: do not start implementation until the maintainer has
approved this task list.**

- [ ] RED `tests/mcp_http.rs`: spawn the binary with
      `PLANNER_MCP_TRANSPORT=http` on a loopback port, drive `rmcp`'s
      Streamable HTTP client through `initialize` / `tools/list` /
      `tools/call`, and assert the same annotations, framing, `isError` codes
      and read-scope gating as the stdio suite
- [ ] RED config tests: parse `stdio`/`http`, default to `stdio`, reject a
      non-loopback `PLANNER_MCP_ADDR`, validate allowed hosts/origins, and
      prove no credential enters config
- [ ] `src/config/env.rs`: add `PLANNER_MCP_TRANSPORT`, `PLANNER_MCP_ADDR`
      (default `127.0.0.1:8081`) and loopback-only host/origin allowlists
- [ ] `Cargo.toml`: enable `rmcp/transport-streamable-http-server`, add `axum`
      and `tokio/net`; no second HTTP stack for the upstream client
- [ ] `src/mcp/stdio.rs`: move the current `stdio()` + `waiting()` wiring out
      of `main.rs`
- [ ] `src/mcp/http.rs`: `StreamableHttpService` factory from a cloned
      `Server<T>`, axum router at `/mcp`, host/origin validation, graceful
      shutdown
- [ ] `src/mcp/transport.rs`: `TransportConfig` enum, `ServeError`, one
      `serve(server, config)` dispatch; `main.rs` reduced to a single call
- [ ] `tests/mcp_http.rs` security: no key in HTTP headers/logs, non-loopback
      bind rejected, foreign origin rejected, request-size limits inherited
- [ ] Docs: AGENTS.md §3 map / §5 commands / §11 checklist / §16, README
      config table plus HTTP and container registration examples,
      ARCHITECTURE diagram; `CHANGELOG.md` `[0.3.0]` and tag `v0.3.0`
- [ ] CI: add HTTP suite to gates; extend e2e to the HTTP transport
- [ ] gates green; coverage floors not regressed; TASKS.md updated
- ⏸ checkpoint: review before merge.

**G7 exit criterion:** both transports expose the same six tools with the same
safety properties; HTTP is opt-in and loopback-only; stdio registrations are
unchanged.

Rough estimate for G0–G7: **~6–9 PRs / 4–7 focused days** for G0–G5, a small
packaging PR for G6, and ~2–4 focused days for G7; resources/prompts and
multi-instance state remain deferred/out of scope.

## Decisions (mirrors AGENTS.md §16 — see the register for full text)

| # | Decision | Default | Needed by / status |
|---|---|---|---|
| 1 | License | AGPL-3.0-or-later (match upstream and `planner-client`) | locked — G0 |
| 2 | Language / toolchain | Rust, edition 2024, 1.100.1 | locked |
| 3 | MCP transport | stdio only in v1 | locked |
| 4 | Tool surface | 6 thin tools; resources/prompts deferred | locked |
| 5 | MCP SDK crate | `rmcp` pinned to `=3.12.1` | locked — ADR-0003 |
| 6 | HTTP client stack | inherited from `planner-client`: `reqwest` 0.13 + rustls | locked — ADR-0001 |
| 7 | Credential source precedence | env → `0600` file → keychain (deferred) | locked — ADR-0006 |
| 8 | Default scope / tool gating | `read`; write tools removed from router | locked — ADR-0004 |
| 9 | ETag exposure | explicit `etag` arg; returned by get/create/update | locked |
| 10 | Untrusted content policy | fenced data block, never instructions | locked |
| 11 | Upstream contract source | vendored OpenAPI, drift-checked | locked |
| 12 | Retry policy | max 2 retries via `RetryPolicy`, honor `Retry-After` | locked — ADR-0002 |
| 13 | Local audit | append-only redacted JSONL, label not value | locked — ADR-0007 |
| 14 | Tool annotations | readOnly / destructive / idempotent / openWorld=false | locked — ADR-0004 |
| 15 | Key issuance | client never generates keys | locked |
| 16 | Coverage thresholds | config 80 / audit 80 / client.retry 80 / mcp 70 | locked — ADR-0005 |
| 17 | Loopback HTTP/SSE transport | opt-in `http`, stdio default, loopback-only | locked — ADR-0010 |
| 18 | Resources + prompts | deferred to v1.1 | deferred |
| 19 | Multi-instance / offline cache | out of scope v1 | out of scope |
| 20 | MCP spec version | 2026-07-28 (legacy 2025-11-25 handshake) | locked — ADR-0003 |
| 21 | Reuse `planner-client` library | path + version dependency; façades, no local domain/client trees | locked — ADR-0001 |
| 22 | ETag version normalization | transport adapter injects version from header | locked — ADR-0008 |
| 23 | Container packaging (Dockerfile) | stdio-only image via parent build context; Docker + Podman | locked — ADR-0009 |
| 24 | CI toolchain / tool installation | `dtolnay/rust-toolchain@master` + `toolchain:`; prebuilt supply-chain tools | locked — AGENTS.md §17 |
| 25 | MCP transport module layout | `stdio.rs` + `http.rs` behind one `TransportConfig` enum | locked — ADR-0011 |
