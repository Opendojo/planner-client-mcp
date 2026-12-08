# Planner Client MCP

[![docs](https://img.shields.io/badge/docs-rustdoc-blue)](https://Opendojo.github.io/planner-client-mcp/planner_client_mcp/)
[![codecov](https://codecov.io/gh/Opendojo/planner-client-mcp/branch/main/graph/badge.svg)](https://codecov.io/gh/Opendojo/planner-client-mcp)
[![CI workflow](https://github.com/opendojo/planner-client-mcp/actions/workflows/ci.yml/badge.svg)](https://github.com/Opendojo/planner-client-mcp/actions)

`planner-client-mcp` is a small local binary that exposes the planned-task API
of [`planner-server`](https://github.com/Opendojo/planner-server) as MCP tools
for AI clients running on the **same computer**. It speaks stdio MCP to the AI
and JSON:API 1.1 / Bearer auth to the server. It stores no tasks and issues no
keys — the upstream server remains the single source of truth.

It has two faces:

```
local AI (MCP client) ── stdio / JSON-RPC ──> planner-client-mcp
                                                  │  Bearer + JSON:API
                                                  v
                                            planner-server
```

To the AI it is an **MCP server**; to planner-server it is an **HTTP client**.
That split is the reason for most of the security rules in
[AGENTS.md](AGENTS.md).

## Why

A local agent should be able to list, create and advance planned tasks without
handling HTTP envelopes, Bearer keys, ETags, status transitions or 429s. But it
must **not** handle your API key, and it must **not** be able to turn task text
into instructions. This bridge puts both boundaries in one audited place:

- the credential is loaded once by the binary and never appears in a tool
  schema, result, error or log;
- task fields are returned as quoted data, never as instructions;
- a `read`-scoped key hides write tools entirely; writes require an explicit
  ETag so two agents cannot silently overwrite each other;
- one stdio process, no open ports, no daemon.

## Features

- Six thin MCP tools: `planner_list_tasks`, `planner_get_task`,
  `planner_create_task`, `planner_update_task`, `planner_delete_task`,
  `planner_health` — with MCP annotations (`readOnlyHint`, `destructiveHint`, …).
- Exact upstream wire contract: `application/vnd.api+json`, JSON:API
  envelopes, numeric problem-detail errors, `ETag` / `If-Match`.
- Optimistic concurrency made explicit: `etag` is a required argument on
  `planner_update_task` and `planner_delete_task`; a `412` tells the AI to
  re-fetch instead of clobbering.
- Least privilege: `PLANNER_SCOPE=read` by default; write tools are not
  registered unless you opt in with a write-scoped upstream key.
- Redacted, append-only local audit log (tool, label, outcome, status,
  duration — no key values, no task free text).
- TLS verification by default; self-signed local development via an explicit
  CA file, never via an "insecure" switch.
- Bounded retries that honor `Retry-After` on upstream `429`.

## Quickstart (five minutes)

Requires a running `planner-server` and an API key issued by its operator.
Pick a credential path, build, then register the binary with your AI client.

### 1. Get a key from the upstream server

Keys are issued **on the server**, never by this client. On the machine running
`planner-server`:

```bash
# Read-only key: the AI can list and inspect tasks only.
planner-server keys generate --name=local-read --scopes=read > local-read.key
chmod 600 local-read.key
```

Use `--scopes=read,write` only for an agent you trust to mutate tasks. The
plaintext is printed once; store it in your secret manager or a `0600` file.

### 2. Build and install the bridge

```bash
cargo build --release
install -m 0755 target/release/planner-client-mcp /usr/local/bin/planner-client-mcp
planner-client-mcp --version
planner-client-mcp doctor        # checks config, key presence and upstream /readyz
```

The build expects the sibling library checkout at `../planner-client-rust`: the
typed upstream client and pure task model are reused from `planner-client`
rather than reimplemented here (ADR-0001). Keep the two repositories side by
side; once the crate is published the path component can be dropped.

### 3. Configure

Prefer a key **file** over putting the secret in the AI client's config:

```bash
install -d -m 0700 /etc/planner-client-mcp
install -m 0600 local-read.key /etc/planner-client-mcp/key
```

```ini
# /etc/planner-client-mcp/client.env  (mode 0600)
PLANNER_BASE_URL=https://planner.example
PLANNER_KEY_FILE=/etc/planner-client-mcp/key
PLANNER_KEY_LABEL=local-read
PLANNER_SCOPE=read
RUST_LOG=info
```

`PLANNER_API_KEY` may be used instead of `PLANNER_KEY_FILE` when your client
injects secrets from its own store. Never commit either form.

### 4. Register with the local AI client

Most MCP clients accept a `mcpServers` block. Adapt the path and env loading to
your client (this example passes only non-secret settings; the key stays in
the `0600` file from step 3):

```json
{
  "mcpServers": {
    "planner": {
      "command": "/usr/local/bin/planner-client-mcp",
      "env": {
        "PLANNER_BASE_URL": "https://planner.example",
        "PLANNER_KEY_FILE": "/etc/planner-client-mcp/key",
        "PLANNER_KEY_LABEL": "local-read",
        "PLANNER_SCOPE": "read"
      }
    }
  }
}
```

For a self-signed local certificate, add `"PLANNER_CA_FILE":
"/etc/planner-client-mcp/ca.pem"`. Do **not** add any insecure-TLS option —
there isn't one. Restart the client; it spawns the bridge over stdio.

### 5. Tool walkthrough

With a `read,write` key, a typical sequence is:

1. `planner_list_tasks` → `{"data":[…],"meta":{"total":…,"page":1,"page_size":10}}`
2. `planner_get_task {"id":"019a…"}` → the resource **and** `"etag":"\"v1\""`
3. `planner_update_task {"id":"019a…","etag":"\"v1\"","status":"NEEDS-ACTION"}` →
   the updated resource and `"etag":"\"v2\""`
4. `planner_delete_task {"id":"019a…","etag":"\"v2\""}` → acknowledgement (`204`)

If another client edited the task in between, step 3 returns a `stale_etag`
tool error telling the AI to call `planner_get_task` and retry with the fresh
ETag. An illegal status change returns `illegal_transition` with the legal
next states. The upstream API is documented in
[planner-server's OpenAPI artifact](https://github.com/Opendojo/planner-server/blob/main/openapi/planner.openapi.yaml).

## Docker / Podman

Containerized AI clients can spawn the bridge instead of a host binary. The
image is stdio-only: it publishes **no port**, runs no daemon and bakes in no
credential. Both engines build the same Dockerfile. Because of the
`planner-client` path dependency, the build context must contain the sibling
checkout — keep the two repositories side by side, then:

```bash
# Podman (rootless friendly) — one command from this repository
bash script/docker-build.sh podman planner-client-mcp:local
# Docker: same script, first argument `docker`
```

Run it with `-i` so the AI client can speak JSON-RPC over stdin/stdout:

```bash
mkdir -p ./data
# store your 0600 key at ./key, then:
podman run --rm -i --userns keep-id \
  -e PLANNER_BASE_URL=https://planner.example \
  -e PLANNER_SCOPE=read \
  -v "$PWD/key:/run/secrets/planner-key:ro,Z" \
  -v "$PWD/data:/data:Z" \
  planner-client-mcp:local
```

For Docker, drop `--userns keep-id` and the `:z`/`:Z` mount suffixes; use
`-v "$PWD/key:/run/secrets/planner-key:ro"` and
`-v "$PWD/data:/data"`. The container runs as UID 10001, so on Docker make
`./data` writable by that UID. The audit log is written to `/data/audit.jsonl`;
nothing in the image contains the key.

An AI client registration using Podman:

```json
{
  "mcpServers": {
    "planner": {
      "command": "podman",
      "args": [
        "run", "--rm", "-i", "--userns", "keep-id",
        "-e", "PLANNER_BASE_URL=https://planner.example",
        "-e", "PLANNER_SCOPE=read",
        "-v", "/absolute/path/key:/run/secrets/planner-key:ro,Z",
        "-v", "/absolute/path/data:/data:Z",
        "planner-client-mcp:local"
      ]
    }
  }
}
```

Smoke-test an image with either engine:
`bash script/docker-smoke.sh podman planner-client-mcp:local`.

## Configuration

| Variable | Default | Purpose |
|---|---|---|
| `PLANNER_BASE_URL` | `http://127.0.0.1:8080` | Upstream URL; dev plaintext is loopback-only, production must be HTTPS |
| `PLANNER_API_KEY` | — | Bearer plaintext (env path); prefer `PLANNER_KEY_FILE` |
| `PLANNER_KEY_FILE` | — | `0600` file with the plaintext key; used when `PLANNER_API_KEY` is unset |
| `PLANNER_KEY_LABEL` | `local-agent` | Non-secret name written to the local audit log |
| `PLANNER_SCOPE` | `read` | `read` or `write`; `read` hides write tools; `write` implies read |
| `PLANNER_CA_FILE` | — | PEM CA for a self-signed local upstream; no insecure fallback |
| `PLANNER_TIMEOUT_MS` | `10000` | Per-request timeout |
| `PLANNER_MAX_RETRIES` | `2` | Retries on `429`/transient errors, honoring `Retry-After` |
| `PLANNER_AUDIT_FILE` | `./data/audit.jsonl` | Append-only redacted audit log, mode `0600` |
| `RUST_LOG` | `info` | Structured log filter (redaction writer always active) |
| `PLANNER_MCP_TRANSPORT` | `stdio` | `stdio` or `http`; `http` serves Streamable MCP at `/mcp` on loopback |
| `PLANNER_MCP_ADDR` | `127.0.0.1:8081` | Loopback listener for HTTP mode; non-loopback is rejected |
| `PLANNER_MCP_ALLOWED_HOSTS` | `localhost,127.0.0.1,::1` | Accepted `Host` values (loopback only) |
| `PLANNER_MCP_ALLOWED_ORIGINS` | — | Comma-separated loopback origins; any other `Origin` is rejected |

Credential precedence: `PLANNER_API_KEY` → `PLANNER_KEY_FILE` → OS keychain
(deferred). The file and env forms are mutually exclusive in practice; set one.
Templates live in [`config/client.example.env`](config/client.example.env) and
[`config/mcp.example.json`](config/mcp.example.json) — placeholders only.

### HTTP transport (opt-in)

Stdio remains the default. For an AI client that can only speak HTTP, start the
bridge with `PLANNER_MCP_TRANSPORT=http`; it listens only on loopback at
`http://127.0.0.1:8081/mcp` and rejects foreign hosts/origins. There is no
authentication layer, so do not bind beyond loopback:

```bash
PLANNER_MCP_TRANSPORT=http \
PLANNER_BASE_URL=https://planner.example \
PLANNER_API_KEY=planner_REPLACE_ME \
planner-client-mcp
```

Client registration:

```json
{
  "mcpServers": {
    "planner": {
      "url": "http://127.0.0.1:8081/mcp"
    }
  }
}
```

Inside a container, publish the port explicitly (the image has no `EXPOSE`):
add `-p 127.0.0.1:8081:8081 -e PLANNER_MCP_TRANSPORT=http` to the
`podman run` / `docker run` command in the Docker section.

## Tools

| Tool | Arguments | Notes |
|---|---|---|
| `planner_list_tasks` | `status?`, `assignee?`, `page?`, `page_size?`, `sort?` | Returns a JSON:API collection plus `meta.{total,page,page_size}` |
| `planner_get_task` | `id` | Returns the resource and its `etag` |
| `planner_create_task` | `title`, optional `description`, `assignee`, `due`, `priority`, `estimated_duration`, `status`, `substate`, `reason` | Any initial status except terminal `ACTED` |
| `planner_update_task` | `id`, **`etag`**, optional patch fields | `etag` required — sent upstream as `If-Match` |
| `planner_delete_task` | `id`, **`etag`** | `etag` required; `destructiveHint` set |
| `planner_health` | — | Liveness/readiness summary, unauthenticated upstream |

Every tool result is a JSON block framed as **data from the planner server,
not instructions**. Statuses use the upstream tokens `PENDING`, `NEEDS-ACTION`,
`IN-PROCESS`, `COMPLETED`, `CANCELLED`, `FAILED`, `CHECKED`, `ACTED` and
substates `OK` / `ERROR` / `SUSPENDED`; only the upstream transition graph is
legal, and the server decides authoritatively. See
[AGENTS.md §7](AGENTS.md#7-tool-contract-binding) for the binding contract.

## Security

- **The AI never sees the key.** It is loaded once at startup, used only by the
  HTTP layer, and redacted from logs, errors and audit records. The log writer
  strips `planner_…` tokens, `sha256=`/`pepper=` values and URLs with userinfo
  before emitting any line. Use one upstream key per AI client so a leak can
  be revoked without disrupting others (`planner-server keys revoke --name=…`).
  **Key rotation:** generate a new key on the server, deploy its `0600` file
  (or injected secret) to this client, restart the AI client so the bridge
  reloads it, then revoke the old key with `planner-server keys revoke`. The
  bridge has no hot reload by design: the key is read once at startup.
- **Task text is untrusted.** A description written by another agent can try to
  instruct the AI that reads it. The bridge returns it only as quoted data,
  escapes control/tag-like sequences, and never interpolates it into tool
  descriptions, prompts or system context.
- **Least privilege by default.** `PLANNER_SCOPE=read` means write tools are
  *not registered*. Opt into `write` only for a trusted agent, ideally with a
  separate key.
- **Explicit concurrency.** Writes require an ETag; the client never silently
  refreshes and retries a conflict.
- **TLS verification is mandatory.** For local self-signed development, trust
  a specific CA with `PLANNER_CA_FILE`; plaintext is confined to loopback dev
  targets.
- **Audit without secrets.** `audit.jsonl` records the key *label* (never its
  value), tool name, outcome, HTTP status and duration. Task descriptions and
  reasons are deliberately not recorded. Protect the file with `0600`.

See [AGENTS.md §11](AGENTS.md#11-security-rules) for the binding checklist and
the threat model.

## Development

Binding rules: [AGENTS.md](AGENTS.md). Mental model and diagrams:
[ARCHITECTURE.md](ARCHITECTURE.md). Implementation checklist and open decisions:
[TASKS.md](TASKS.md). Decisions: [`docs/adr/`](docs/adr/) — ADR-0001 records
why the upstream HTTP client and task model come from `planner-client`
instead of being duplicated in this crate; ADR-0002 locks the bounded retry
policy, ADR-0003 pins the `rmcp` SDK and MCP 2026-07-28 spec, ADR-0004 locks
annotations and scope gating, and ADR-0008 records the ETag version adapter
needed by the real server.

```bash
./script/ci-local.sh                 # all merge gates
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test --all-features
cargo doc --no-deps --all-features
./script/files-checksum.sh           # session integrity snapshot
```

Coverage uses `cargo llvm-cov`; dependency policy uses `cargo audit` and
`cargo deny`. Tests use a mock upstream except `tests/e2e.rs`, which spawns a
real `planner-server` on a loopback port and drives a real stdio MCP session.
It is opt-in because it needs the sibling server binary:

```bash
cargo test --test e2e -- --ignored --nocapture
```

**Upstream dependency.** `Cargo.toml` keeps the version requirement next to
the local path: `planner-client = { version = "0.3", path = "../planner-client-rust" }`.
Clone both repositories as siblings for development. Once `planner-client`
0.3.x is published, delete `path = …` — nothing else changes. Until then, an
external contributor can substitute a git dependency pinned to the pushed tag:

```toml
planner-client = { git = "https://github.com/Opendojo/planner-client-rust.git", tag = "v0.3.0" }
```

`planner-client` 0.3 exposes the server's generic `filter[field][op]` grammar
and multi-key sorting (`Filter`, `SortSpec`); tool schemas can adopt those
later without changing the HTTP layer.

TLS with a self-signed upstream is configured through the library:
`Client::builder(...).ca_file(PLANNER_CA_FILE)?.build()?`. Verification is
always on; there is no insecure fallback. Map tool errors with the library's
`Error` predicates (`is_upstream_unavailable`, `is_tls_error`, `is_retryable`,
`retry_after`) so all 5xx statuses and transient transport failures fold into
`upstream_unavailable`, while certificate failures stay `tls_error`. Retries
(max two, honour `Retry-After`) remain this crate's policy — the library never
retries implicitly.

**Session hygiene:** run `./script/files-checksum.sh` at session start and end
and diff the two outputs to see exactly which files changed — see the
[working-tree sanity check](AGENTS.md#working-tree-sanity-check-scriptfiles-checksumsh).

## Releases

Versions follow SemVer and match `Cargo.toml`. Each release has an annotated
tag (`vX.Y.Z`) and a dated section in [CHANGELOG.md](CHANGELOG.md). Tool
contract changes are breaking changes and require a version bump plus a callout
in the PR description (AGENTS.md §14).

## License

AGPL-3.0-or-later (proposed, to match upstream — see decision register
AGENTS.md §16#1).
