#!/usr/bin/env bash
# Smoke-test the stdio bridge image with Docker or Podman (ADR-0009).
set -euo pipefail

ENGINE="${1:-podman}"
IMAGE="${2:-planner-client-mcp:ci}"

fail() {
    printf 'smoke failed: %s\n' "$1" >&2
    exit 1
}

command -v "$ENGINE" >/dev/null 2>&1 || fail "$ENGINE is not installed"

version="$($ENGINE run --rm "$IMAGE" --version 2>&1)" || fail "image did not run"
[[ "$version" == planner-client-mcp\ * ]] || fail "unexpected --version output: $version"

key="planner_smoke_key"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
printf '%s\n' "$key" >"$tmp/key"
chmod 600 "$tmp/key"

output="$($ENGINE run --rm -i -e PLANNER_API_KEY="$key" "$IMAGE" --version 2>&1)" || fail "run with key failed"
if grep -q "$key" <<<"$output"; then
    fail "the key leaked into tool output"
fi

history="$($ENGINE history --no-trunc "$IMAGE" 2>/dev/null || true)"
if grep -q 'planner_' <<<"$history"; then
    fail "image history contains a credential-like token"
fi

ports="$($ENGINE inspect --format '{{json .Config.ExposedPorts}}' "$IMAGE" 2>/dev/null || true)"
if [[ "$ports" != "null" && "$ports" != "{}" ]]; then
    fail "image exposes ports: $ports"
fi

printf 'smoke ok: %s %s (%s)\n' "$ENGINE" "$IMAGE" "$version"
