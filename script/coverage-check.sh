#!/usr/bin/env bash
# Enforce the per-module coverage floors locked in ADR-0005.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo llvm-cov --all-features --lcov --output-path target/coverage.lcov

awk -F: '
  /^SF:/ {
    file = $2
    sub(/^.*src\//, "", file)
    if (file ~ /^config\//) group = "config"
    else if (file == "audit.rs") group = "audit"
    else if (file == "client/retry.rs") group = "client.retry"
    else if (file ~ /^mcp\//) group = "mcp"
    else group = ""
  }
  /^LF:/ { if (group != "") lines[group] += $2 }
  /^LH:/ { if (group != "") hit[group] += $2 }
  END {
    n = split("config 80 audit 80 client.retry 80 mcp 70", target, " ")
    failed = 0
    for (i = 1; i <= n; i += 2) {
      group = target[i]; min = target[i + 1]
      if (lines[group] == 0) {
        printf "coverage: no data for %s\n", group
        failed = 1
        continue
      }
      pct = 100 * hit[group] / lines[group]
      printf "coverage %-14s %.1f%% (min %d%%)\n", group, pct, min
      if (pct + 0.0001 < min) failed = 1
    }
    exit failed
  }
' target/coverage.lcov
