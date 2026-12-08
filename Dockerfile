# syntax=docker/dockerfile:1
#
# Build context must be the PARENT directory containing both this repository
# and ../planner-client-rust (the Cargo path dependency, ADR-0009):
#   podman build -f planner-client-mcp/Dockerfile -t planner-client-mcp:ci ..
# Works unchanged with Docker. No port is exposed: the bridge speaks stdio.

FROM rust:1.100.1-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates cmake pkg-config \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build
COPY planner-client-mcp/Cargo.toml planner-client-mcp/Cargo.lock \
     planner-client-mcp/rust-toolchain.toml ./planner-client-mcp/
COPY planner-client-mcp/src ./planner-client-mcp/src
COPY planner-client-rust ./planner-client-rust

RUN cd planner-client-mcp && cargo build --release --locked

FROM debian:bookworm-slim AS runtime

LABEL org.opencontainers.image.source="https://github.com/Opendojo/planner-client-mcp"
LABEL org.opencontainers.image.licenses="AGPL-3.0-or-later"

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /build/planner-client-mcp/target/release/planner-client-mcp \
    /usr/local/bin/planner-client-mcp

# Numeric UID keeps the image compatible with rootless Podman and bind mounts.
RUN mkdir -p /data && chown -R 10001:10001 /data
USER 10001:10001
WORKDIR /data

# Non-secret defaults only. The key must be mounted read-only at runtime;
# no credential is ever baked into an image layer.
ENV PLANNER_BASE_URL=http://127.0.0.1:8080 \
    PLANNER_SCOPE=read \
    PLANNER_KEY_LABEL=container-agent \
    PLANNER_KEY_FILE=/run/secrets/planner-key \
    PLANNER_AUDIT_FILE=/data/audit.jsonl \
    RUST_LOG=info

ENTRYPOINT ["/usr/local/bin/planner-client-mcp"]
