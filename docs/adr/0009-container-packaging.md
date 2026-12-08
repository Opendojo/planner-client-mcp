# ADR-0009: Container packaging for the stdio bridge

- Status: locked
- Date: 2026-12-08

## Context

The bridge is a local binary spawned by an AI client over stdio. Containerized
AI clients cannot spawn a host binary directly, so a small image makes the
bridge usable there. The sibling `planner-server` has a multi-stage Dockerfile
and a published GHCR image; its packaging conventions are a useful baseline.
The bridge, however, exposes no HTTP port, runs no daemon and must never carry
a credential in an image layer.

The path dependency on `../planner-client-rust` (ADR-0001) means the Docker
build context must include the sibling checkout. A context rooted only at this
repository cannot see it.

## Decision

Add a standard Dockerfile usable with both Docker and Podman:

- build context is the **parent directory** containing both sibling checkouts;
  `docker build -f planner-client-mcp/Dockerfile ..` (or `podman build`).
- builder `rust:1.100.1-bookworm`, `cargo build --release --locked`;
  runtime `debian:bookworm-slim`, non-root numeric user, bridge as
  `ENTRYPOINT`, no `EXPOSE`, no healthcheck, no key material in the image.
- configuration comes only from env and mounted `0600` files:
  `PLANNER_KEY_FILE` under `/run/secrets`, `PLANNER_AUDIT_FILE` under `/data`.
- `script/docker-smoke.sh` accepts either engine and verifies `--version`
  plus secret-free layers. `docker.yml` builds on packaging-path changes;
  publishing to GHCR remains a separate, opt-in step.

Decision #23 is locked; the container is additive, not a v1 gate.

## Consequences

- Podman rootless needs `:z`/`:Z` on bind mounts where SELinux is enforced;
  the README documents both engines and a one-command helper.
- No port is published; the AI client passes `-i` and speaks stdio through
  `docker run`/`podman run`.
- Image size stays small and the credential boundary is unchanged: key file
  mounted read-only, audit directory writable, redaction writer still active.
