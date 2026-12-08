# Architecture

Descriptive companion to [AGENTS.md](AGENTS.md). Division of labour:
**AGENTS.md is prescriptive** (binding rules), **this file is descriptive**
(how the pieces fit together), **README.md is for operators** (install,
configure, register with an AI client). Where this file and AGENTS.md disagree,
AGENTS.md wins; changing a diagram here requires the AGENTS.md / ADR update
that justifies it.

The diagrams are intentionally **light** — a mental model, not a spec.

## System overview

One Cargo package (one binary, one library). There are three participants, and
the middle one has two protocol faces:

```mermaid
flowchart LR
    AI["Local AI client<br/>(OpenCode, Claude Desktop, agent)"]

    subgraph PCM["planner-client-mcp (single binary, stdio or loopback HTTP)"]
        TRANS["transport.rs<br/>enum dispatch"]
        STDIO["stdio.rs<br/>default"]
        HTTP["http.rs<br/>/mcp on 127.0.0.1:8081"]
        MCP["mcp module<br/>scope gate · framing · tool errors"]
        DOM["domain façade<br/>re-export of library model"]
        CL["client façade<br/>retry · ETag version adapter"]
        CFG["config module"]
        AUD["audit module<br/>redacted JSONL"]
        LOG["logging module<br/>redacting writer"]
    end

    LIB["planner-client library<br/>model · JSON:API · Bearer · ETag"]
    PS["planner-server<br/>(separate process)"]
    FILE[("audit.jsonl<br/>local, 0600")]

    AI -- "stdio or HTTP /mcp" --> TRANS
    TRANS --> STDIO
    TRANS --> HTTP
    STDIO --> MCP
    HTTP --> MCP
    MCP --> DOM
    MCP --> CL
    MCP -- "redacted events" --> AUD
    AUD --> FILE
    DOM --> LIB
    CL --> LIB
    LIB -- "HTTPS /api/v1 + Bearer" --> PS
    CFG -. "transport config" .-> TRANS
    CFG -.-> CL
    CFG -. "log filter" .-> LOG
```

`VersionTransport` sits between the typed client and the bundled transport:
it injects `attributes.version` from the server's `ETag` header so the library
can decode real task responses (ADR-0008). The log writer redacts secrets
before any line reaches stderr.

The bridge holds the credential; the AI never does. The upstream server holds
the data; the bridge never does (no task cache in v1).

## Dual role in one sentence

- **Downstream (toward the AI):** MCP *server* — tools, JSON-RPC 2.0, stdio,
  `isError` tool results, annotations.
- **Upstream (toward planner-server):** HTTP *client* — Bearer key, JSON:API
  1.1 envelopes, `ETag` / `If-Match`, `Retry-After`.

Confusing the two is the most common design error: tool arguments are **not**
upstream JSON fields, and upstream JSON:API envelopes are **not** tool results.

## Process & transport

The AI client spawns the binary and owns its stdin/stdout. There is no port,
no daemon and no discovery step in v1.

```mermaid
sequenceDiagram
    participant C as AI client
    participant B as planner-client-mcp
    participant E as env / key file
    participant U as planner-server

    C->>B: spawn process (stdio pipes + env)
    B->>E: read PLANNER_* config + credential once
    E-->>B: base URL, scope, key (in memory only)
    B->>U: GET /readyz (doctor only; optional)
    C->>B: initialize / tools/list (JSON-RPC)
    B-->>C: tool schemas (write tools omitted if scope=read)
    C->>B: tools/call ...
    B->>U: authenticated HTTP request
    U-->>B: JSON:API response + ETag
    B-->>C: framed tool result (JSON as data) or isError
    Note over B: audit line appended; key never in any payload
    C->>B: shutdown (stdin EOF / SIGTERM)
```

## Module dependencies

Strictly one-way, per [AGENTS.md §6](AGENTS.md#6-architecture-rules)
(review-enforced convention inside a single crate — no compiler check):

```mermaid
flowchart TD
    main["main.rs<br/>(composition, CLI, stdio)"] --> mcp["mcp"]
    main --> client["client"]
    main --> cfg["config (leaf)"]
    main --> audit["audit (leaf)"]
    main --> logging["logging (leaf)"]
    mcp --> domain["domain (pure façade)"]
    mcp --> client
    mcp --> audit
    client --> lib["planner-client (external crate)"]
    domain --> lib
```

`config` is a leaf imported only by `main`, which injects the constructed
client and audit writer into `mcp::server`'s state. `domain` never sees HTTP,
MCP, env or keys — it is the library's pure `model` module re-exported. The
library owns the wire contract, Bearer injection, transport, CA trust and
error predicates; this crate owns config, audit, MCP presentation, retry
policy and error presentation (ADR-0001). File layout (`foo.rs` façade + `foo/` submodules, no
`mod.rs`): see the repository map in [AGENTS.md §3](AGENTS.md#3-repository-map).

## A tool call's life

```mermaid
sequenceDiagram
    participant C as Local AI
    participant T as mcp::handlers::tasks
    participant D as domain façade
    participant L as planner-client library
    participant U as planner-server
    participant A as audit.jsonl

    C->>T: tools/call planner_update_task {id, etag, status}
    Note over T: tool registered only if scope=write
    T->>D: validate args (status vocabulary, fields)
    D-->>T: ok / invalid_arguments
    T->>L: update_task(id, patch, ETag)
    Note over L: strict JSON:API envelope + Bearer + If-Match
    L->>U: PATCH /api/v1/tasks/{id}
    U-->>L: 200 JSON:API + ETag "v2" (or 409 / 412 / 429)
    L-->>T: Task + etag / typed Error + retry_after_secs
    T->>A: append {label, tool, outcome, status, duration}
    T->>T: frame task JSON as untrusted data
    T-->>C: tool result with etag "v2" / isError tool error
```

Two details matter for review:

1. The Bearer header is injected in exactly one place (inside `planner-client`),
   and this crate constructs the client once in `main`; no tool ever receives
   the credential.
2. The task JSON crosses into the AI only through `mcp::content`, which frames
   it as data. Task text never reaches a tool description or prompt.

## Credential & trust boundary

```mermaid
flowchart LR
    OP["Operator (server side)"] -- "planner-server keys generate" --> KEY[("planner_… plaintext<br/>0600 file / secret manager")]
    KEY -- "operator provision" --> ENV["PLANNER_API_KEY<br/>or PLANNER_KEY_FILE"]
    ENV -- "read once at startup" --> MEM["in-memory credential<br/>(config → main → client builder)"]
    MEM -- "Bearer header only" --> U["planner-server"]
    MEM -. "never" .-> TOOL["tool schemas / results / errors"]
    MEM -. "never" .-> LOG["tracing / audit.jsonl"]
    LABEL["PLANNER_KEY_LABEL<br/>(non-secret name)"] --> AUD["audit.jsonl"]
```

The AI is a local but **influenceable** caller; task text it reads may come
from another agent. The bridge is the trust boundary: credentials stop at it,
untrusted content crosses it as quoted data only. The framing layer
(`mcp::content`) is the enforcement point and is covered by regression tests
in `tests/security.rs` ([AGENTS.md §11](AGENTS.md#11-security-rules)).

## Concurrency & ETag flow

The upstream `ETag` is `"v{version}"`. The bridge does not remember it — the AI
does. This keeps concurrent writes safe without local state:

```mermaid
sequenceDiagram
    participant A1 as AI agent 1
    participant A2 as AI agent 2
    participant B as bridge
    participant U as planner-server

    A1->>B: get_task(id) → etag "v3"
    A2->>B: get_task(id) → etag "v3"
    A2->>B: update_task(id, etag "v3", status: IN-PROCESS) → "v4"
    A1->>B: update_task(id, etag "v3", status: COMPLETED)
    B->>U: PATCH + If-Match: "v3"
    U-->>B: 412 Precondition Failed
    B-->>A1: isError stale_etag — "get_task then retry"
    Note over B: no silent refresh; no clobber of v4
```

The client mirrors upstream's status vocabulary and transition graph for fast
local feedback, but the server decides: a local pass followed by upstream
`409` still surfaces `illegal_transition`.

## Upstream wire mapping

`planner-client` is the only translation point between the two protocols; this
crate maps its typed results and errors into framed tool results (G2):

| MCP tool | Upstream request | Upstream response → tool result |
|---|---|---|
| `planner_list_tasks` | `GET /api/v1/tasks?…` | `{data:[…],meta:{…}}` → framed JSON |
| `planner_get_task` | `GET /api/v1/tasks/{id}` | `{data:resource}` + `ETag` → resource + `etag` |
| `planner_create_task` | `POST /api/v1/tasks` with vendor media type | `201` + `Location` + `ETag` → resource + `etag` |
| `planner_update_task` | `PATCH /api/v1/tasks/{id}` + `If-Match` | `200` + `ETag` → resource + new `etag` |
| `planner_delete_task` | `DELETE /api/v1/tasks/{id}` + `If-Match` | `204` → acknowledgement |
| `planner_health` | `GET /healthz` + `/readyz` | liveness/readiness summary |

Every upstream error body is a JSON:API `errors` object with RFC 9457 members
(numeric `status`, `type`, `title`, `detail`, `instance`). `planner-client`
parses them into `ErrorKind`; `mcp::error` (G2) reduces that to a stable tool
error code (§9 of AGENTS.md) and never passes `detail` through.

## Deployment shape

- One binary installed by the local AI client (or at `/usr/local/bin`), one
  `0600` key file, one `0600` local audit file; no database, no port, no daemon.
- Two config templates under `config/` (env + sample MCP registration),
  placeholders only.
- Upstream connection: plaintext loopback for dev, HTTPS with verified certs
  for anything else; self-signed local certs trusted via `PLANNER_CA_FILE`.
- `planner-client-mcp doctor` is an operator sanity check (config, key
  presence, `/readyz`), not part of the MCP protocol.
- Contract source of truth is the upstream
  `openapi/planner.openapi.yaml`, vendored here and drift-checked in CI.
- Tests: mock upstream for contract/tool/security layers, real
  `planner-server` + real stdio session for `tests/e2e.rs`.

## Out of scope for v1

Loopback HTTP/SSE transport, `planner://tasks/{id}` resources and starter
prompts, multi-instance configuration, and an offline task cache are recorded
as deferred/out of scope in the [decision register](AGENTS.md#16-decision-register)
and tracked in [TASKS.md](TASKS.md). None of them changes the trust boundary
described above; any that does requires a new ADR first.
