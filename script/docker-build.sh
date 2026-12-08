#!/usr/bin/env bash
# Build the stdio bridge image with Docker or Podman from the parent context.
set -euo pipefail

ENGINE="${1:-podman}"
TAG="${2:-planner-client-mcp:local}"
HERE="$(cd "$(dirname "$0")/.." && pwd)"
CONTEXT="$(dirname "$HERE")"

command -v "$ENGINE" >/dev/null 2>&1 || {
    printf '%s is not installed\n' "$ENGINE" >&2
    exit 1
}

"$ENGINE" build -f "$HERE/Dockerfile" -t "$TAG" "$CONTEXT"
